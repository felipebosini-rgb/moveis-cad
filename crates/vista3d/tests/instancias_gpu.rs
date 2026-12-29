//! Testes de aceite do Q9: instanciamento na placa de vídeo para decorações repetidas em `vista3d`.
//!
//! Valida:
//! - Redução de memória de GPU em cena com 20 cópias de um bloco decorativo de 100 mil triângulos
//!   (<= 25 % da memória usada sem instanciamento, na prática ~5 %), mantendo o total de 2 milhões
//!   de triângulos desenhados e o comportamento do teto `TETO_TOTAL_TRIANGULOS`.
//! - Equivalência visual no lavapipe entre cena instanciada e cena equivalente com malhas copiadas
//!   em todos os modos de vista (incluindo Realista, seleção e imagem de IDs).
//! - Chapas de móveis e decorações únicas permanecem diretas; partição em blocos pequenos funciona
//!   para malhas-base instanciadas.
//! - `CenaVista::montar_com_cache` agrupa automaticamente decorações repetidas numa única malha-base.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use modelo::{Id, PadraoMaterial, ParteDaMalha, Transformacao};
use vista3d::cena::GrupoInterno;
use vista3d::limite_de_malha::BYTES_POR_TRIANGULO;
use vista3d::realista::texturas::TexturaCena;
use vista3d::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
use vista3d::wgpu as wgpu_;
use vista3d::{
    Aparencia, CameraVista, CenaVista, CenasImportadas, ChaveCena, ImagemCor, MalhaMundo,
    ModoVista, OpcoesDesenho, OpcoesRealista, OrigemDoSol, QualidadeRealista, ReferenciaObjeto,
    Renderizador, VarianteMaquete, camera_isometrica,
};

fn criar_dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let instancia =
        wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
        power_preference: wgpu_::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
        required_limits: wgpu_::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

fn dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    static DISPOSITIVO: OnceLock<Option<(wgpu_::Device, wgpu_::Queue)>> = OnceLock::new();
    DISPOSITIVO.get_or_init(criar_dispositivo).clone()
}

fn trava_de_gpu() -> MutexGuard<'static, ()> {
    static TRAVA: Mutex<()> = Mutex::new(());
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// Constrói uma malha decorativa local com exatamente `2 * nx * ny` triângulos (uma superfície
/// ondulada sobre o plano XY, com normais bem definidas).
fn malha_grade(
    nx: usize,
    ny: usize,
    largura: f64,
    profundidade: f64,
    altura: f64,
    cor: [u8; 4],
) -> MalhaMundo {
    let mut posicoes = Vec::with_capacity((nx + 1) * (ny + 1));
    for iy in 0..=ny {
        let fy = iy as f64 / ny as f64;
        for ix in 0..=nx {
            let fx = ix as f64 / nx as f64;
            let z = altura * (fx * std::f64::consts::PI).sin() * (fy * std::f64::consts::PI).sin();
            posicoes.push([(fx - 0.5) * largura, (fy - 0.5) * profundidade, z]);
        }
    }
    let mut triangulos = Vec::with_capacity(2 * nx * ny);
    let passo = nx + 1;
    for iy in 0..ny {
        for ix in 0..nx {
            let a = (iy * passo + ix) as u32;
            let b = a + 1;
            let c = a + passo as u32;
            let d = c + 1;
            triangulos.push([a, b, d]);
            triangulos.push([a, d, c]);
        }
    }
    let n = triangulos.len();
    MalhaMundo {
        posicoes,
        triangulos,
        cores: vec![cor; n],
        aparencias: Vec::new(),
        uvs: Vec::new(),
        arestas: Vec::new(),
    }
}

/// Constrói uma caixa local (12 triângulos, 12 arestas) centrada em XY e apoiada em Z = 0.
fn malha_caixa_local(l: f64, p: f64, a: f64, cor: [u8; 4]) -> MalhaMundo {
    let (hx, hy) = (l * 0.5, p * 0.5);
    let posicoes = vec![
        [-hx, -hy, 0.0],
        [hx, -hy, 0.0],
        [hx, hy, 0.0],
        [-hx, hy, 0.0],
        [-hx, -hy, a],
        [hx, -hy, a],
        [hx, hy, a],
        [-hx, hy, a],
    ];
    let triangulos = vec![
        [0, 2, 1],
        [0, 3, 2], // fundo (-Z)
        [4, 5, 6],
        [4, 6, 7], // topo (+Z)
        [0, 1, 5],
        [0, 5, 4], // frente (-Y)
        [2, 3, 7],
        [2, 7, 6], // trás (+Y)
        [0, 4, 7],
        [0, 7, 3], // esquerda (-X)
        [1, 2, 6],
        [1, 6, 5], // direita (+X)
    ];
    let arestas = vec![
        [0, 1],
        [1, 2],
        [2, 3],
        [3, 0],
        [4, 5],
        [5, 6],
        [6, 7],
        [7, 4],
        [0, 4],
        [1, 5],
        [2, 6],
        [3, 7],
    ];
    MalhaMundo {
        posicoes,
        triangulos,
        cores: vec![cor; 12],
        aparencias: Vec::new(),
        uvs: Vec::new(),
        arestas,
    }
}

/// Converte uma cena instanciada em uma cena equivalente **sem** instanciamento (todas as cópias
/// como malhas diretas copiadas no mundo, mantendo mesmos IDs, referências e aparências).
fn clonar_sem_instanciamento(origem: &CenaVista) -> CenaVista {
    let mut c = CenaVista::vazia();
    c.aparencias = origem.aparencias.clone();
    c.texturas = origem.texturas.clone();
    for o in &origem.objetos {
        c.adicionar(o.referencia, o.nome.clone(), o.malha.clone());
    }
    c
}

/// Confere a imagem de cor de uma vista nas duas cenas: a diferença média e a fração de pixels acima
/// de `limiar` têm que ficar dentro de 0,5 e 0,5 % (ver [`diferenca_de_imagem`]).
fn conferir_cor(img_inst: &ImagemCor, img_dir: &ImagemCor, limiar: u8, modo: &str) {
    let (media, frac) = diferenca_de_imagem(img_inst, img_dir, limiar);
    assert!(
        media <= 0.5 && frac <= 0.005,
        "divergência visual no modo {modo}: media={media:.4}, frac_pixels={:.4}%",
        frac * 100.0
    );
}

/// Confere a imagem de id: no máximo 0,2 % dos pixels diferentes.
fn conferir_id<T: PartialEq>(id_inst: &[T], id_dir: &[T], modo: &str) {
    let ids_diff = id_inst.iter().zip(id_dir).filter(|(a, b)| a != b).count();
    let frac_id = ids_diff as f64 / id_inst.len() as f64;
    assert!(
        frac_id <= 0.002,
        "divergência na imagem de ID no modo {modo}: {ids_diff} pixels ({:.4}%)",
        frac_id * 100.0
    );
}

/// Diferença média absoluta por canal (0..255) e fração de pixels que diferem em mais de `limiar`.
fn diferenca_de_imagem(a: &ImagemCor, b: &ImagemCor, limiar: u8) -> (f64, f64) {
    assert_eq!(a.largura, b.largura);
    assert_eq!(a.altura, b.altura);
    assert_eq!(a.dados.len(), b.dados.len());
    let n_pixels = (a.largura as usize) * (a.altura as usize);
    let mut soma = 0u64;
    let mut divergentes = 0usize;
    for (pa, pb) in a
        .dados
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.dados.as_chunks::<4>().0.iter())
    {
        let mut max_c = 0u8;
        for k in 0..3 {
            let d = pa[k].abs_diff(pb[k]);
            soma += u64::from(d);
            max_c = max_c.max(d);
        }
        if max_c > limiar {
            divergentes += 1;
        }
    }
    let media = soma as f64 / (n_pixels * 3).max(1) as f64;
    let frac = divergentes as f64 / n_pixels.max(1) as f64;
    (media, frac)
}

#[test]
fn vinte_copias_de_cem_mil_triangulos_usam_menos_de_25_por_cento_da_memoria_de_gpu() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste de instâncias pulado");
        return;
    };

    // Bloco decorativo base com exatamente 100.000 triângulos (200 x 250 quads x 2 tris).
    let cor = [194, 148, 107, 255];
    let malha_base = malha_grade(200, 250, 350.0, 350.0, 180.0, cor);
    assert_eq!(malha_base.triangulos.len(), 100_000);

    let mut cena_inst = CenaVista::vazia();
    let id_base = cena_inst.registrar_malha_base(malha_base);

    let n_copias = 20usize;
    for i in 0..n_copias {
        let col = (i % 5) as f64;
        let lin = (i / 5) as f64;
        // Graus (0,31 rad = 17,76°).
        let rot = Transformacao::rotacao_z((i as f64) * 17.76);
        let tr = Transformacao::translacao(col * 500.0, lin * 500.0, 0.0);
        let t = tr.compor(&rot);
        cena_inst.adicionar_instancia_decoracao(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("Vaso decorativo {}", i + 1),
            id_base,
            t,
        );
    }

    let cena_inst = Arc::new(cena_inst);
    let total_tris: usize = cena_inst
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len())
        .sum();
    assert_eq!(total_tris, 2_000_000);

    let mut r = Renderizador::novo(&device, &queue);
    let alvo = [1000.0, 750.0, 90.0];
    r.definir_cena(Arc::clone(&cena_inst), alvo);

    let mem = r.memoria_geometria_gpu();
    assert_eq!(mem.triangulos_desenhados, 2_000_000);
    assert_eq!(mem.grupos_instanciados, 1);
    assert_eq!(mem.total_instancias, 20);
    assert_eq!(
        mem.bytes_vertices_sem_instanciamento,
        2_000_000 * BYTES_POR_TRIANGULO
    );

    let bytes_com = mem.bytes_vertices_com_instanciamento();
    let bytes_sem = mem.bytes_vertices_sem_instanciamento;
    let razao = bytes_com as f64 / bytes_sem as f64;

    eprintln!(
        "Q9 métricas (20 x 100k tris): com_inst={} B ({:.2} MiB), sem_inst={} B ({:.2} MiB), razao={:.2}%, buffer_instancias={} B",
        bytes_com,
        bytes_com as f64 / (1024.0 * 1024.0),
        bytes_sem,
        bytes_sem as f64 / (1024.0 * 1024.0),
        razao * 100.0,
        mem.buffer_instancias,
    );
    if let Some(rel) = device.generate_allocator_report() {
        eprintln!(
            "Q9 alocador Vulkan após cena instanciada: total_allocated={} B ({:.2} MiB)",
            rel.total_allocated_bytes,
            rel.total_allocated_bytes as f64 / (1024.0 * 1024.0),
        );
    }

    assert!(
        razao <= 0.25,
        "memória de GPU com instanciamento ({bytes_com} B) excedeu 25% da sem instanciamento ({bytes_sem} B): {:.2}%",
        razao * 100.0,
    );
    // Deve ficar em torno de ~5% (1/20 + 20 * 88 B).
    assert!(
        razao <= 0.06,
        "esperado ~5-6% para 20 cópias idênticas, obtido {:.2}%",
        razao * 100.0,
    );

    // Verifica que a cena realmente desenha sem erros no lavapipe.
    let camera = camera_isometrica(&cena_inst.caixa(), 160.0 / 120.0);
    r.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: ModoVista::Sombreado,
            ..OpcoesDesenho::default()
        },
        160,
        120,
    );
    let ids = r.ler_imagem_id().expect("imagem de id");
    assert!(
        ids.dados.iter().any(|&id| id > 0),
        "nenhuma instância foi rasterizada na imagem de ID"
    );

    // Verifica que o teto de triângulos continua contando N x triângulos da malha (2.000.000).
    r.definir_teto_total_de_triangulos(1_500_000);
    r.definir_cena(Arc::clone(&cena_inst), alvo);
    let excesso = r
        .malha_acima_do_limite()
        .expect("teto de 1,5M deve acionar excesso em cena de 2M triângulos");
    assert_eq!(excesso.triangulos, 2_000_000);
    assert_eq!(excesso.limite_de_triangulos, 1_500_000);
    assert_eq!(excesso.omitidos.len(), 5);

    let mem_cortada = r.memoria_geometria_gpu();
    assert_eq!(mem_cortada.triangulos_desenhados, 1_500_000);
    assert_eq!(mem_cortada.total_instancias, 15);
    assert_eq!(mem_cortada.grupos_instanciados, 1);
}

#[test]
fn imagem_instanciada_bate_com_sem_instanciamento_em_todos_os_modos_e_no_realista() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste visual de instâncias pulado");
        return;
    };

    let mut cena_inst = CenaVista::vazia();
    let ap_piso =
        cena_inst.adicionar_aparencia(Aparencia::opaca("Piso", [217, 217, 212], 0.65, 0.0));
    let ap_deco =
        cena_inst.adicionar_aparencia(Aparencia::opaca("Deco", [61, 122, 173], 0.35, 0.1));

    // 1 chapa de piso (direta, não instanciada).
    let mut malha_piso = malha_caixa_local(2200.0, 1600.0, 20.0, [217, 217, 212, 255]);
    malha_piso.aparencias = vec![ap_piso; malha_piso.triangulos.len()];
    cena_inst.adicionar(
        ReferenciaObjeto::Chapa {
            movel: Id::novo(),
            chapa: Id::novo(),
        },
        "Piso".into(),
        malha_piso,
    );

    // 6 cópias de uma decoração com rotações diferentes.
    let mut malha_base = malha_caixa_local(240.0, 180.0, 320.0, [61, 122, 173, 255]);
    malha_base.aparencias = vec![ap_deco; malha_base.triangulos.len()];
    let id_base = cena_inst.registrar_malha_base(malha_base);

    let posicoes = [
        (-650.0, -350.0, 20.0, 0.0_f64),
        (0.0, -350.0, 20.0, 26.0),
        (650.0, -350.0, 20.0, 63.0),
        (-650.0, 350.0, 20.0, 90.0),
        (0.0, 350.0, 20.0, 132.0),
        (650.0, 350.0, 20.0, 172.0),
    ];
    let mut ids_instancias = Vec::new();
    for (i, &(x, y, z, ang)) in posicoes.iter().enumerate() {
        let t = Transformacao::translacao(x, y, z).compor(&Transformacao::rotacao_z(ang));
        let id = cena_inst.adicionar_instancia_decoracao(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("Bloco {}", i + 1),
            id_base,
            t,
        );
        ids_instancias.push(id);
    }

    let cena_direta = Arc::new(clonar_sem_instanciamento(&cena_inst));
    let cena_inst = Arc::new(cena_inst);

    let (largura, altura) = (256, 192);
    let camera = camera_isometrica(&cena_inst.caixa(), f64::from(largura) / f64::from(altura));
    let selecionados = [ids_instancias[2]];

    let modos = [
        ModoVista::Sombreado,
        ModoVista::SombreadoComArestas,
        ModoVista::RaioX,
        ModoVista::SoArestas,
        ModoVista::Maquete {
            variante: VarianteMaquete::Colorida,
        },
    ];

    let mut r_inst = Renderizador::novo(&device, &queue);
    r_inst.definir_cena(Arc::clone(&cena_inst), camera.alvo);
    let mem_inst = r_inst.memoria_geometria_gpu();
    assert_eq!(mem_inst.grupos_instanciados, 1);
    assert_eq!(mem_inst.total_instancias, 6);

    let mut r_dir = Renderizador::novo(&device, &queue);
    r_dir.definir_cena(Arc::clone(&cena_direta), camera.alvo);
    let mem_dir = r_dir.memoria_geometria_gpu();
    assert_eq!(mem_dir.grupos_instanciados, 0);
    assert_eq!(
        mem_dir.triangulos_desenhados,
        mem_inst.triangulos_desenhados
    );

    for modo in modos {
        let opcoes = OpcoesDesenho {
            modo,
            selecionados: &selecionados,
            ..OpcoesDesenho::default()
        };
        r_inst.desenhar(&camera, &opcoes, largura, altura);
        let img_inst = r_inst.ler_imagem_cor().expect("cor instanciada");
        let id_inst = r_inst.ler_imagem_id().expect("id instanciado");

        r_dir.desenhar(&camera, &opcoes, largura, altura);
        let img_dir = r_dir.ler_imagem_cor().expect("cor direta");
        let id_dir = r_dir.ler_imagem_id().expect("id direto");

        conferir_cor(&img_inst, &img_dir, 2, &format!("{modo:?}"));
        conferir_id(&id_inst.dados, &id_dir.dados, &format!("{modo:?}"));
    }

    // Modo Realista (navegação, sem luz indireta para comparação direta da fase A).
    let op_realista = OpcoesRealista {
        qualidade: QualidadeRealista::navegacao(),
        luz_indireta: false,
        ..OpcoesRealista::default()
    };
    let opcoes_r = OpcoesDesenho {
        modo: ModoVista::Realista,
        realista: Some(&op_realista),
        ..OpcoesDesenho::default()
    };
    r_inst.desenhar(&camera, &opcoes_r, largura, altura);
    let img_inst_r = r_inst.ler_imagem_cor().expect("realista instanciado");

    r_dir.desenhar(&camera, &opcoes_r, largura, altura);
    let img_dir_r = r_dir.ler_imagem_cor().expect("realista direto");

    conferir_cor(&img_inst_r, &img_dir_r, 3, "Realista");
}

/// Cena das cópias internas: um trecho próprio (12 triângulos, uma caixa de 100 mm), UMA decoração
/// feita à mão com 5 trechos de uma grade de 1.200 triângulos (o primeiro sem giro, os outros em
/// giros diferentes, e o último tombado 90 graus em X), com UV e textura, uma caixa própria e um
/// vidro (decoração própria, transparência 0,8). A decoração leva o grupo interno dos 5 trechos, que
/// começa depois do trecho próprio: a base é 12..1212 e as cópias começam em 12 + k * 1200. Devolve a
/// cena e o id da decoração.
fn cena_de_copias_internas() -> (CenaVista, u32) {
    let mut cena = CenaVista::vazia();
    let ap_piso = cena.adicionar_aparencia(Aparencia::opaca("Piso", [217, 217, 212], 0.65, 0.0));
    let textura = cena.adicionar_textura(TexturaCena::gerada(PadraoMaterial::Azulejo {
        cor_peca: [220, 218, 210],
        cor_rejunte: [150, 148, 140],
        peca_mm: [100.0, 100.0],
        rejunte_mm: 12.0,
        semente: 21,
    }));
    let mut ap_deco = Aparencia::opaca("Deco", [61, 122, 173], 0.35, 0.1);
    ap_deco.textura_cor = Some(textura);
    let ap_deco = cena.adicionar_aparencia(ap_deco);

    let mut malha_piso = malha_caixa_local(2200.0, 1600.0, 20.0, [217, 217, 212, 255]);
    malha_piso.aparencias = vec![ap_piso; malha_piso.triangulos.len()];
    cena.adicionar(
        ReferenciaObjeto::Chapa {
            movel: Id::novo(),
            chapa: Id::novo(),
        },
        "Piso".into(),
        malha_piso,
    );

    // Trecho próprio, antes dos 5 trechos: 12 triângulos de uma caixa de 100 mm na mesma malha da
    // decoração, somados [0, -650, 20], com a aparência do piso e sem UV. Por isso a base começa em 12.
    let cor_deco = [61, 122, 173, 255];
    let mut sopa = Vec::new();
    let caixa_propria = malha_caixa_local(100.0, 100.0, 100.0, cor_deco);
    for &tri in &caixa_propria.triangulos {
        let mundo = tri.map(|i| {
            let p = caixa_propria.posicoes[i as usize];
            [p[0], p[1] - 650.0, p[2] + 20.0]
        });
        sopa.push((mundo, cor_deco, ap_piso, None));
    }
    let base = sopa.len() as u32;

    // Os 5 trechos: o primeiro na origem, sem giro (é a base); os outros com giros diferentes. O último
    // tomba 90 graus em torno de X (linhas), para a cópia não ser só um giro em Z.
    let trechos = [
        Transformacao::default(),
        Transformacao::translacao(-650.0, -350.0, 20.0).compor(&Transformacao::rotacao_z(26.0)),
        Transformacao::translacao(650.0, -350.0, 20.0).compor(&Transformacao::rotacao_z(63.0)),
        Transformacao::translacao(-650.0, 350.0, 20.0).compor(&Transformacao::rotacao_z(132.0)),
        Transformacao {
            translacao: [650.0, 350.0, 200.0],
            rotacao: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        },
    ];
    let grade = malha_grade(20, 30, 240.0, 180.0, 320.0, [61, 122, 173, 255]);
    // Cada triângulo com os seus três vértices (o montador solda); o UV sai da posição local, então
    // as cópias têm o mesmo UV da base.
    for t in &trechos {
        for (j, &tri) in grade.triangulos.iter().enumerate() {
            let locais = tri.map(|i| grade.posicoes[i as usize]);
            let uv = locais.map(|p| [(p[0] / 240.0 + 0.5) as f32, (p[1] / 180.0 + 0.5) as f32]);
            let mundo = locais.map(|p| t.aplicar(p));
            sopa.push((mundo, grade.cores[j], ap_deco, Some(uv)));
        }
    }
    let malha_deco = MalhaMundo::de_sopa_com_uvs(sopa);
    assert_eq!(
        malha_deco.triangulos.len(),
        base as usize + trechos.len() * grade.triangulos.len(),
        "a sopa não pode perder triângulos"
    );
    let id = cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Decoracao".into(),
        malha_deco,
    );
    let n = grade.triangulos.len() as u32;
    let copias = trechos
        .iter()
        .enumerate()
        .skip(1)
        .map(|(k, t)| {
            let ini = base + k as u32 * n;
            (ini..ini + n, *t)
        })
        .collect();
    cena.objetos
        .last_mut()
        .expect("a decoração")
        .grupos_internos = vec![GrupoInterno {
        base: base..base + n,
        copias,
    }];

    // Uma caixa própria, deslocada para longe dos trechos, sem grupo.
    let mut caixa = malha_caixa_local(240.0, 180.0, 320.0, [61, 122, 173, 255]);
    for p in caixa.posicoes.iter_mut() {
        p[0] += 1500.0;
    }
    caixa.aparencias = vec![ap_piso; caixa.triangulos.len()];
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Caixa".into(),
        caixa,
    );

    // Um vidro: outra decoração, sem grupo, de 300 x 20 x 400 em [0, 500, 20], com transparência 0,8.
    let mut ap_vidro = Aparencia::opaca("Vidro", [200, 220, 230], 0.05, 0.0);
    ap_vidro.transparencia = 0.8;
    let ap_vidro = cena.adicionar_aparencia(ap_vidro);
    let mut vidro = malha_caixa_local(300.0, 20.0, 400.0, [200, 220, 230, 255]);
    for p in vidro.posicoes.iter_mut() {
        p[1] += 500.0;
        p[2] += 20.0;
    }
    vidro.aparencias = vec![ap_vidro; vidro.triangulos.len()];
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Vidro".into(),
        vidro,
    );
    (cena, id)
}

/// Teto de bloco pequeno do teste das cópias internas (em bytes).
const TETO_PEQUENO_DE_BLOCO: u64 = 100_000;
/// Triângulos da base das cópias internas (a grade de 20 x 30 células).
const TRIANGULOS_DA_BASE_DAS_COPIAS: u64 = 2 * 20 * 30;
/// A base tem de passar de um bloco com o teto pequeno (checado em tempo de compilação).
const _: () = assert!(TRIANGULOS_DA_BASE_DAS_COPIAS * BYTES_POR_TRIANGULO > TETO_PEQUENO_DE_BLOCO);

/// Confere as duas cenas (a instanciada e a direta) em todos os modos de vista, com a seleção, e no
/// Realista de navegação: a cor tem de bater e o id também.
fn conferir_cenas(
    r_inst: &mut Renderizador,
    r_dir: &mut Renderizador,
    camera: &CameraVista,
    selecionados: &[u32],
    largura: u32,
    altura: u32,
) {
    let modos = [
        ModoVista::Sombreado,
        ModoVista::SombreadoComArestas,
        ModoVista::RaioX,
        ModoVista::SoArestas,
        ModoVista::Maquete {
            variante: VarianteMaquete::Colorida,
        },
    ];

    for modo in modos {
        let opcoes = OpcoesDesenho {
            modo,
            selecionados,
            ..OpcoesDesenho::default()
        };
        r_inst.desenhar(camera, &opcoes, largura, altura);
        let img_inst = r_inst.ler_imagem_cor().expect("cor instanciada");
        let id_inst = r_inst.ler_imagem_id().expect("id instanciado");

        r_dir.desenhar(camera, &opcoes, largura, altura);
        let img_dir = r_dir.ler_imagem_cor().expect("cor direta");
        let id_dir = r_dir.ler_imagem_id().expect("id direto");

        conferir_cor(&img_inst, &img_dir, 2, &format!("{modo:?}"));
        conferir_id(&id_inst.dados, &id_dir.dados, &format!("{modo:?}"));
    }

    let op_realista = OpcoesRealista {
        qualidade: QualidadeRealista::navegacao(),
        luz_indireta: false,
        ..OpcoesRealista::default()
    };
    let opcoes_r = OpcoesDesenho {
        modo: ModoVista::Realista,
        realista: Some(&op_realista),
        ..OpcoesDesenho::default()
    };
    r_inst.desenhar(camera, &opcoes_r, largura, altura);
    let img_inst_r = r_inst.ler_imagem_cor().expect("realista instanciado");
    r_dir.desenhar(camera, &opcoes_r, largura, altura);
    let img_dir_r = r_dir.ler_imagem_cor().expect("realista direto");
    conferir_cor(&img_inst_r, &img_dir_r, 3, "Realista");
}

#[test]
fn imagem_das_copias_internas_bate_com_a_direta_em_todos_os_modos() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste de cópias internas pulado");
        return;
    };

    let (cena, id_deco) = cena_de_copias_internas();
    // A mesma cena sem o grupo interno: cada trecho vai direto para o buffer.
    let cena_direta = Arc::new(clonar_sem_instanciamento(&cena));
    let cena_inst = Arc::new(cena);

    let (largura, altura) = (256, 192);
    let camera = camera_isometrica(&cena_inst.caixa(), f64::from(largura) / f64::from(altura));
    let selecionados = [id_deco];

    let mut r_inst = Renderizador::novo(&device, &queue);
    r_inst.definir_cena(Arc::clone(&cena_inst), camera.alvo);
    let mem_inst = r_inst.memoria_geometria_gpu();
    assert_eq!(mem_inst.grupos_instanciados, 1);
    assert_eq!(mem_inst.total_instancias, 5);

    let mut r_dir = Renderizador::novo(&device, &queue);
    r_dir.definir_cena(Arc::clone(&cena_direta), camera.alvo);
    let mem_dir = r_dir.memoria_geometria_gpu();
    assert_eq!(mem_dir.grupos_instanciados, 0);
    assert_eq!(
        mem_dir.triangulos_desenhados,
        mem_inst.triangulos_desenhados
    );
    assert!(
        mem_inst.bytes_vertices_com_instanciamento() < mem_dir.bytes_vertices_com_instanciamento(),
        "instanciada: {} B, direta: {} B",
        mem_inst.bytes_vertices_com_instanciamento(),
        mem_dir.bytes_vertices_com_instanciamento()
    );

    conferir_cenas(
        &mut r_inst,
        &mut r_dir,
        &camera,
        &selecionados,
        largura,
        altura,
    );

    // Com o teto de bloco pequeno, a base tem de passar de um bloco: as cópias saem de blocos
    // diferentes e a imagem não pode mudar.
    r_inst.definir_teto_do_bloco(TETO_PEQUENO_DE_BLOCO);
    r_dir.definir_teto_do_bloco(TETO_PEQUENO_DE_BLOCO);
    conferir_cenas(
        &mut r_inst,
        &mut r_dir,
        &camera,
        &selecionados,
        largura,
        altura,
    );
}

#[test]
fn chapas_e_decoracao_unica_ficam_diretas_e_blocos_pequenos_instanciados_batem() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste de blocos instanciados pulado");
        return;
    };

    // 1. Apenas chapas e uma decoração única: nada deve ser instanciado.
    let mut cena_unica = CenaVista::vazia();
    cena_unica.adicionar(
        ReferenciaObjeto::Chapa {
            movel: Id::novo(),
            chapa: Id::novo(),
        },
        "Base".into(),
        malha_caixa_local(800.0, 600.0, 18.0, [230, 230, 230, 255]),
    );
    let base_unica = cena_unica.registrar_malha_base(malha_caixa_local(
        150.0,
        150.0,
        200.0,
        [153, 102, 76, 255],
    ));
    cena_unica.adicionar_instancia_decoracao(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Vaso único".into(),
        base_unica,
        Transformacao::translacao(0.0, 0.0, 18.0),
    );
    let mut r = Renderizador::novo(&device, &queue);
    r.definir_cena(Arc::new(cena_unica), [0.0; 3]);
    let mem_unica = r.memoria_geometria_gpu();
    assert_eq!(mem_unica.grupos_instanciados, 0);
    assert_eq!(mem_unica.total_instancias, 0);
    assert_eq!(mem_unica.buffer_instancias, 0);

    // 2. Malha-base com 200 triângulos e 4 cópias partida em blocos de 50 triângulos.
    let malha_200 = malha_grade(10, 10, 220.0, 220.0, 140.0, [76, 153, 128, 255]);
    assert_eq!(malha_200.triangulos.len(), 200);
    let mut cena_blocos = CenaVista::vazia();
    let id_base = cena_blocos.registrar_malha_base(malha_200);
    for i in 0..4 {
        let t = Transformacao::translacao((i as f64) * 300.0, 0.0, 0.0);
        cena_blocos.adicionar_instancia_decoracao(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("Peça {}", i + 1),
            id_base,
            t,
        );
    }
    let cena_blocos = Arc::new(cena_blocos);
    let camera = camera_isometrica(&cena_blocos.caixa(), 160.0 / 120.0);

    let mut r_unico = Renderizador::novo(&device, &queue);
    r_unico.definir_cena(Arc::clone(&cena_blocos), camera.alvo);
    r_unico.desenhar(&camera, &OpcoesDesenho::default(), 160, 120);
    let img_unico = r_unico.ler_imagem_cor().expect("bloco único");

    let mut r_partido = Renderizador::novo(&device, &queue);
    r_partido.definir_teto_do_bloco(50 * BYTES_POR_TRIANGULO);
    r_partido.definir_cena(Arc::clone(&cena_blocos), camera.alvo);
    assert_eq!(r_partido.memoria_geometria_gpu().grupos_instanciados, 1);
    r_partido.desenhar(&camera, &OpcoesDesenho::default(), 160, 120);
    let img_partido = r_partido.ler_imagem_cor().expect("blocos partidos");

    assert_eq!(
        img_unico.dados, img_partido.dados,
        "malha-base instanciada partida em blocos pequenos deve gerar imagem idêntica"
    );
}

/// OBJ com dois `o` (dois nós, um tetraedro cada): ocultar o nó 0 deixa o nó 1 visível.
const OBJ_DOIS_NOS: &[u8] = b"o primeiro
v 0 0 0
v 100 0 0
v 100 100 0
v 0 100 100
f 1 2 3
f 1 2 4
f 2 3 4
f 3 1 4
o segundo
v 300 0 0
v 400 0 0
v 400 100 0
v 300 100 100
f 5 6 7
f 5 6 8
f 6 7 8
f 7 5 8
";

/// OBJ de um nó só (um tetraedro).
const OBJ_UM_NO: &[u8] =
    b"v 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 100\nf 1 2 3\nf 1 2 4\nf 2 3 4\nf 3 1 4\n";

/// Monta a cena de decorações do OBJ `obj`: uma decoração por entrada de `objetos` (posição na
/// obra e partes ocultas dela). Todas do mesmo recurso, em 1 mm por unidade.
fn montar_decoracoes(obj: &[u8], objetos: &[(Transformacao, Vec<ParteDaMalha>)]) -> CenaVista {
    let cena_imp = importador::ler_bytes(
        importador::Formato::Obj,
        obj,
        &importador::recursos::SemRecursos,
        &importador::Opcoes {
            mm_por_unidade_padrao: 1.0,
            ..importador::Opcoes::default()
        },
    )
    .expect("obj válido");
    montar_decoracoes_de(cena_imp, objetos)
}

/// Como [`montar_decoracoes`], com a cena importada pronta (o caso texturizado monta a sua).
fn montar_decoracoes_de(
    cena_imp: importador::Cena,
    objetos: &[(Transformacao, Vec<ParteDaMalha>)],
) -> CenaVista {
    use modelo::{Ambiente, ObjetoMalha, Projeto, Recurso};

    let mut projeto = Projeto::novo("Teste instâncias");
    let recurso = projeto
        .transacao("montar", |tx| {
            let recurso = tx.inserir(Recurso {
                hash: "hash-vaso-q9".into(),
                extensao: "obj".into(),
                nome_original: "vaso.obj".into(),
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            for (posicao, ocultas) in objetos {
                tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: "Vaso".into(),
                    posicao: *posicao,
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: ocultas.clone(),
                    mm_por_unidade: Some(1.0),
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
            }
            Ok(recurso)
        })
        .unwrap()
        .0;

    let mut cenas = CenasImportadas::new();
    cenas.insert(
        ChaveCena::nova(recurso, Some(1.0)),
        std::sync::Arc::new(cena_imp),
    );
    CenaVista::montar(&projeto, &cenas)
}

/// Posição com rotação e deslocamento (graus em `rotacao_z`).
fn posicao_com_giro() -> Transformacao {
    Transformacao::translacao(1200.0, -450.0, 0.0).compor(&Transformacao::rotacao_z(30.0))
}

#[test]
fn decoracao_unica_nao_guarda_malha_base_e_sai_igual_a_da_cena_com_duas() {
    let unica = montar_decoracoes(OBJ_DOIS_NOS, &[(posicao_com_giro(), vec![])]);
    assert!(unica.malhas_base.is_empty());
    assert_eq!(unica.objetos.len(), 1);
    assert!(unica.objetos[0].instancia.is_none());

    let duas = montar_decoracoes(
        OBJ_DOIS_NOS,
        &[(posicao_com_giro(), vec![]), (posicao_com_giro(), vec![])],
    );
    let (a, b) = (&unica.objetos[0].malha, &duas.objetos[0].malha);
    assert_eq!(a, b);
    assert_eq!(unica.objetos[0].caixa, duas.objetos[0].caixa);
}

#[test]
fn duas_copias_iguais_usam_uma_malha_base_e_as_duas_instanciam() {
    let cena = montar_decoracoes(
        OBJ_DOIS_NOS,
        &[(posicao_com_giro(), vec![]), (posicao_com_giro(), vec![])],
    );
    assert_eq!(cena.malhas_base.len(), 1);
    assert_eq!(cena.objetos.len(), 2);
    for o in &cena.objetos {
        let inst = o
            .instancia
            .as_ref()
            .expect("cópia repetida deve referenciar malha-base");
        assert_eq!(inst.base, 0);
    }
}

/// PNG 4 x 4 opaca (a textura de cor do material).
fn textura_png() -> Vec<u8> {
    use image::ImageEncoder;
    let imagem = image::RgbaImage::from_fn(4, 4, |x, y| {
        image::Rgba([(x * 60) as u8, (y * 60) as u8, 90, 255])
    });
    let mut saida = Vec::new();
    image::codecs::png::PngEncoder::new(&mut saida)
        .write_image(imagem.as_raw(), 4, 4, image::ExtendedColorType::Rgba8)
        .expect("PNG de teste");
    saida
}

/// Cena importada com dois nós de um triângulo cada, os dois no material 0 (cor e textura PNG).
fn cena_importada_texturizada() -> importador::Cena {
    use importador::Formato;
    use importador::candidatas::Triangulo;
    use importador::cena::{Eixo, Malha, Material, No, Textura};

    const IDENTIDADE: [f64; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let t = |p: [[f64; 3]; 3]| Triangulo {
        posicoes: p,
        uvs: Some([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
        uv_para_veio: true,
        material: Some(0),
    };
    importador::Cena {
        formato: Formato::Glb,
        nos: vec![
            No {
                indice_origem: 0,
                nome: Some("primeiro".into()),
                pai: None,
                filhos: Vec::new(),
                matriz_local: IDENTIDADE,
                matriz_global: IDENTIDADE,
                malha: Some(0),
                extras: None,
                candidata: None,
                corpos: Vec::new(),
            },
            No {
                indice_origem: 1,
                nome: Some("segundo".into()),
                pai: None,
                filhos: Vec::new(),
                matriz_local: IDENTIDADE,
                matriz_global: IDENTIDADE,
                malha: Some(1),
                extras: None,
                candidata: None,
                corpos: Vec::new(),
            },
        ],
        raizes: vec![0, 1],
        malhas: vec![
            Malha {
                nome: Some("a".into()),
                triangulos: vec![t([[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]])],
                extras: None,
            },
            Malha {
                nome: Some("b".into()),
                triangulos: vec![t([
                    [300.0, 0.0, 0.0],
                    [400.0, 0.0, 0.0],
                    [300.0, 100.0, 0.0],
                ])],
                extras: None,
            },
        ],
        materiais: vec![Material {
            nome: Some("Madeira".into()),
            cor_base: [0.8, 0.4, 0.2, 1.0],
            textura_cor_base: Some(0),
            opacidade: 1.0,
            vidro: false,
            extras: None,
        }],
        texturas: vec![Textura {
            nome: Some("cor".into()),
            arquivo: None,
            bytes: Some(Arc::from(textura_png())),
        }],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: Some("teste".to_owned()),
        extras: None,
        medicao_incompleta: None,
    }
}

#[test]
fn texturas_nao_se_repetem_entre_copias_com_partes_ocultas_diferentes() {
    let cena = montar_decoracoes_de(
        cena_importada_texturizada(),
        &[
            (posicao_com_giro(), vec![]),
            (
                posicao_com_giro(),
                vec![ParteDaMalha { no: 0, corpo: None }],
            ),
            (posicao_com_giro(), vec![]),
        ],
    );
    assert_eq!(cena.objetos.len(), 3);
    assert_eq!(
        cena.texturas.len(),
        1,
        "a textura do modelo entra uma vez só"
    );
    assert_eq!(
        cena.malhas_base.len(),
        1,
        "só as duas cópias iguais ficam na base"
    );
    for (i, a) in cena.aparencias.iter().enumerate() {
        for b in &cena.aparencias[i + 1..] {
            assert_ne!(a, b, "aparência repetida: {a:?}");
        }
    }
}

#[test]
fn decoracao_com_partes_ocultas_diferentes_fica_fora_da_base() {
    let oculta_no_zero = vec![ParteDaMalha { no: 0, corpo: None }];
    let cena = montar_decoracoes(
        OBJ_DOIS_NOS,
        &[
            (posicao_com_giro(), vec![]),
            (posicao_com_giro(), oculta_no_zero),
            (posicao_com_giro(), vec![]),
        ],
    );
    assert_eq!(cena.malhas_base.len(), 1, "a do meio não entra na base");
    assert_eq!(cena.objetos.len(), 3);
    // A cena segue a ordem dos ids, que são sorteados: a do meio é achada pela falta de instância.
    let (sem, com): (Vec<_>, Vec<_>) = cena.objetos.iter().partition(|o| o.instancia.is_none());
    assert_eq!((sem.len(), com.len()), (1, 2));
    assert!(com.iter().all(|o| o.instancia.is_some_and(|i| i.base == 0)));
    assert!(!sem[0].malha.triangulos.is_empty());
    assert!(sem[0].malha.triangulos.len() < com[0].malha.triangulos.len());
}

#[test]
fn decoracao_unica_com_tudo_oculto_nao_gera_objeto() {
    let tudo = vec![
        ParteDaMalha { no: 0, corpo: None },
        ParteDaMalha { no: 1, corpo: None },
    ];
    let cena = montar_decoracoes(OBJ_DOIS_NOS, &[(posicao_com_giro(), tudo)]);
    assert!(cena.objetos.is_empty());
    assert!(cena.malhas_base.is_empty());
}

#[test]
fn montar_agrupa_decoracoes_repetidas_em_uma_unica_malha_base() {
    let objetos: Vec<(Transformacao, Vec<ParteDaMalha>)> = (0..3)
        .map(|i| {
            (
                Transformacao::translacao((i as f64) * 300.0, 0.0, 0.0),
                vec![],
            )
        })
        .collect();
    let cena = montar_decoracoes(OBJ_UM_NO, &objetos);

    assert_eq!(cena.malhas_base.len(), 1);
    assert_eq!(cena.objetos.len(), 3);
    for o in &cena.objetos {
        let inst = o
            .instancia
            .as_ref()
            .expect("decoração repetida deve referenciar malha-base");
        assert_eq!(inst.base, 0);
    }
}

/// Cena toda agrupada: uma decoração sem piso e sem trecho próprio, com 4 trechos iguais de uma
/// grade de 40 triângulos por linha (20 colunas e `triangulos_da_peca / 40` linhas). As cópias ficam
/// em [0,0,0] (a base), [500,0,0], [0,500,0] e [0,0,500] (esta fica sobre a base, em mm). Assim a
/// cena não tem nenhum triângulo direto: tudo vai pelo grupo instanciado.
fn cena_toda_agrupada(triangulos_da_peca: usize) -> CenaVista {
    let grade = malha_grade(
        20,
        triangulos_da_peca / 40,
        240.0,
        180.0,
        320.0,
        [61, 122, 173, 255],
    );
    let n = grade.triangulos.len() as u32;
    let trechos = [
        Transformacao::default(),
        Transformacao::translacao(500.0, 0.0, 0.0),
        Transformacao::translacao(0.0, 500.0, 0.0),
        Transformacao::translacao(0.0, 0.0, 500.0),
    ];
    let mut cena = CenaVista::vazia();
    let ap = cena.adicionar_aparencia(Aparencia::opaca("Deco", [61, 122, 173], 0.35, 0.1));
    let mut sopa = Vec::with_capacity(trechos.len() * grade.triangulos.len());
    for t in &trechos {
        for &tri in &grade.triangulos {
            let locais = tri.map(|i| grade.posicoes[i as usize]);
            let mundo = locais.map(|p| t.aplicar(p));
            sopa.push((mundo, grade.cores[0], ap, None));
        }
    }
    let malha = MalhaMundo::de_sopa_com_uvs(sopa);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Agrupada".into(),
        malha,
    );
    let copias = trechos
        .iter()
        .enumerate()
        .skip(1)
        .map(|(k, t)| {
            let ini = k as u32 * n;
            (ini..ini + n, *t)
        })
        .collect();
    cena.objetos
        .last_mut()
        .expect("a decoração")
        .grupos_internos = vec![GrupoInterno { base: 0..n, copias }];
    cena
}

/// Imagem do Realista de navegação (sem luz indireta) da cena na câmera dada.
fn imagem_realista(
    r: &mut Renderizador,
    camera: &CameraVista,
    op: &OpcoesRealista,
    largura: u32,
    altura: u32,
) -> ImagemCor {
    let opcoes = OpcoesDesenho {
        modo: ModoVista::Realista,
        realista: Some(op),
        ..OpcoesDesenho::default()
    };
    r.desenhar(camera, &opcoes, largura, altura);
    r.ler_imagem_cor().expect("imagem do Realista")
}

/// Quantos pixels diferem em mais de `limiar` em algum canal de cor.
fn pixels_diferentes(a: &ImagemCor, b: &ImagemCor, limiar: u8) -> usize {
    a.dados
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.dados.as_chunks::<4>().0.iter())
        .filter(|(pa, pb)| (0..3).any(|k| pa[k].abs_diff(pb[k]) > limiar))
        .count()
}

fn opcoes_de_navegacao() -> OpcoesRealista {
    OpcoesRealista {
        qualidade: QualidadeRealista::navegacao(),
        luz_indireta: false,
        ..OpcoesRealista::default()
    }
}

#[test]
fn realista_com_sol_em_cena_toda_agrupada_bate_com_a_direta() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste de cena toda agrupada pulado");
        return;
    };

    let cena = cena_toda_agrupada(1200);
    let cena_direta = Arc::new(clonar_sem_instanciamento(&cena));
    let cena_inst = Arc::new(cena);
    let (largura, altura) = (256, 192);
    let camera = camera_isometrica(&cena_inst.caixa(), f64::from(largura) / f64::from(altura));

    let mut r_inst = Renderizador::novo(&device, &queue);
    r_inst.definir_cena(Arc::clone(&cena_inst), camera.alvo);
    assert_eq!(r_inst.memoria_geometria_gpu().grupos_instanciados, 1);
    let mut r_dir = Renderizador::novo(&device, &queue);
    r_dir.definir_cena(Arc::clone(&cena_direta), camera.alvo);
    assert_eq!(r_dir.memoria_geometria_gpu().grupos_instanciados, 0);

    // Sol quase a pino: a cópia de cima faz sombra na base, e a câmera isométrica a vê de cima.
    let mut com_sol = opcoes_de_navegacao();
    com_sol.sol.origem = OrigemDoSol::Manual {
        azimute_graus: 225.0,
        altura_graus: 80.0,
    };

    let img_inst = imagem_realista(&mut r_inst, &camera, &com_sol, largura, altura);
    let img_dir = imagem_realista(&mut r_dir, &camera, &com_sol, largura, altura);
    conferir_cor(&img_inst, &img_dir, 3, "Realista com sol");

    // Prova de que o sol pesa nesta cena: a direta com o sol desligado tem de sair diferente.
    // (Com `alcance_sombra_mm = 1.0` a diferença ficou abaixo do limite, então usa-se `ligado`.)
    let mut sem_sol = opcoes_de_navegacao();
    sem_sol.sol = com_sol.sol;
    sem_sol.sol.ligado = false;
    let dir_sem_sol = imagem_realista(&mut r_dir, &camera, &sem_sol, largura, altura);
    let (media, frac) = diferenca_de_imagem(&img_dir, &dir_sem_sol, 3);
    assert!(
        media > 0.5 || frac > 0.005,
        "o sol não muda a imagem direta: media={media:.4}, frac_pixels={:.4}%",
        frac * 100.0
    );
}

#[test]
fn niveis_em_cena_toda_agrupada_aparecem() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste de níveis pulado");
        return;
    };

    // Peça de 3.000 triângulos, com a configuração de tests/blocos_gpu.rs (níveis a partir de 1000).
    let cena = Arc::new(cena_toda_agrupada(3000));
    let config = ConfigNiveis {
        triangulos_minimos: 1000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let niveis = Arc::new(NiveisDaCena::gerar(&cena, &CacheDeNiveis::novo(), &config));
    assert!(niveis.objetos_com_niveis() > 0, "a peça não ganhou níveis");
    let cena_direta = Arc::new(clonar_sem_instanciamento(&cena));

    let (largura, altura) = (256, 192);
    let perto = camera_isometrica(&cena.caixa(), f64::from(largura) / f64::from(altura));
    // Câmera apontada para longe da peça: alvo e olho deslocados 1.000.000 mm em X.
    let mut longe = perto;
    longe.alvo[0] += 1_000_000.0;
    longe.olho[0] += 1_000_000.0;

    let mut r_inst = Renderizador::novo(&device, &queue);
    r_inst.definir_cena(Arc::clone(&cena), perto.alvo);
    let mut r_dir = Renderizador::novo(&device, &queue);
    r_dir.definir_cena(Arc::clone(&cena_direta), perto.alvo);
    r_inst.definir_niveis(Arc::clone(&niveis));
    r_dir.definir_niveis(Arc::clone(&niveis));

    let op = opcoes_de_navegacao();
    let com_inst = imagem_realista(&mut r_inst, &perto, &op, largura, altura);
    let com_dir = imagem_realista(&mut r_dir, &perto, &op, largura, altura);
    let com_nivel = r_inst
        .estatisticas_realista()
        .expect("estatísticas do Realista")
        .com_nivel;
    assert!(com_nivel > 0, "nenhum objeto em nível na navegação");
    conferir_cor(&com_inst, &com_dir, 3, "Realista com níveis");

    // Prova de que o objeto aparece: a câmera longe não o vê, então as duas imagens têm de diferir.
    let longe_inst = imagem_realista(&mut r_inst, &longe, &op, largura, altura);
    let trocados = pixels_diferentes(&longe_inst, &com_inst, 3);
    assert!(
        trocados >= 50,
        "o objeto da cena agrupada não aparece: {trocados} pixels diferentes da vista para longe"
    );
}

/// Os modos comuns de vista, em que o recorte pela câmera vale sempre.
fn modos_comuns() -> [ModoVista; 5] {
    [
        ModoVista::Sombreado,
        ModoVista::SombreadoComArestas,
        ModoVista::RaioX,
        ModoVista::SoArestas,
        ModoVista::Maquete {
            variante: VarianteMaquete::Colorida,
        },
    ]
}

/// Câmera em perspectiva de olho e alvo dados (o resto, fixo para os testes de recorte).
fn camera_perspectiva(olho: [f64; 3], alvo: [f64; 3]) -> CameraVista {
    CameraVista {
        olho,
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: modelo::Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 50.0,
        longe: 20_000.0,
    }
}

/// Quantas posições diferem entre duas listas (uma a mais ou a menos também conta).
fn quantos_diferem<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    a.iter().zip(b).filter(|(x, y)| x != y).count() + a.len().abs_diff(b.len())
}

/// A imagem é só o fundo: todos os pixels iguais ao primeiro.
fn so_fundo(img: &ImagemCor) -> bool {
    let primeiro = &img.dados[0..4];
    img.dados.as_chunks::<4>().0.iter().all(|p| p == primeiro)
}

#[test]
fn recorte_pela_camera_nao_muda_a_imagem() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste do recorte pela câmera pulado");
        return;
    };

    let (cena, id_deco) = cena_de_copias_internas();
    let total: u64 = cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();
    let cena = Arc::new(cena);
    let (largura, altura) = (256, 192);
    // Câmera dentro da cena, perto da cópia em [650, -350, 20], olhando para -X: as cópias da direita
    // (x = 650) ficam de fora e as da esquerda, dentro.
    let camera = camera_perspectiva([650.0, -700.0, 150.0], [-300.0, -700.0, 150.0]);
    let selecionados = [id_deco];

    let mut r_recorta = Renderizador::novo(&device, &queue);
    r_recorta.definir_cena(Arc::clone(&cena), camera.alvo);
    let mut r_inteira = Renderizador::novo(&device, &queue);
    r_inteira.definir_cena(Arc::clone(&cena), camera.alvo);
    r_inteira.definir_recorte_da_vista(false);

    // Modos comuns: a imagem de cor e a de id têm de ser iguais byte a byte.
    for modo in modos_comuns() {
        let opcoes = OpcoesDesenho {
            modo,
            selecionados: &selecionados,
            ..OpcoesDesenho::default()
        };
        r_recorta.desenhar(&camera, &opcoes, largura, altura);
        let cor_recorta = r_recorta.ler_imagem_cor().expect("cor com recorte");
        let id_recorta = r_recorta.ler_imagem_id().expect("id com recorte");
        let est = r_recorta
            .estatisticas_da_vista()
            .expect("com recorte há estatísticas da vista");
        assert!(
            est.triangulos > 0
                && total - u64::from(est.triangulos) >= TRIANGULOS_DA_BASE_DAS_COPIAS,
            "{modo:?}: o recorte tem de tirar pelo menos uma cópia inteira: {est:?} de {total} triângulos"
        );

        r_inteira.desenhar(&camera, &opcoes, largura, altura);
        assert!(
            r_inteira.estatisticas_da_vista().is_none(),
            "sem recorte não há estatísticas da vista"
        );
        let cor_inteira = r_inteira.ler_imagem_cor().expect("cor sem recorte");
        let id_inteira = r_inteira.ler_imagem_id().expect("id sem recorte");

        let difere_cor = quantos_diferem(&cor_recorta.dados, &cor_inteira.dados);
        assert_eq!(difere_cor, 0, "cor diferente no modo {modo:?}");
        let difere_id = quantos_diferem(&id_recorta.dados, &id_inteira.dados);
        assert_eq!(difere_id, 0, "id diferente no modo {modo:?}");
    }

    // Realista: a cor e o id batem byte a byte.
    let qualidade_com = QualidadeRealista::navegacao();
    let qualidade_sem = QualidadeRealista {
        recorte_pela_visao: false,
        ..QualidadeRealista::navegacao()
    };
    let op_com = OpcoesRealista {
        qualidade: qualidade_com,
        luz_indireta: false,
        ..OpcoesRealista::default()
    };
    let op_sem = OpcoesRealista {
        qualidade: qualidade_sem,
        luz_indireta: false,
        ..OpcoesRealista::default()
    };
    let od_com = OpcoesDesenho {
        modo: ModoVista::Realista,
        realista: Some(&op_com),
        selecionados: &selecionados,
        ..OpcoesDesenho::default()
    };
    let od_sem = OpcoesDesenho {
        modo: ModoVista::Realista,
        realista: Some(&op_sem),
        selecionados: &selecionados,
        ..OpcoesDesenho::default()
    };
    r_recorta.desenhar(&camera, &od_com, largura, altura);
    let cor_recorta = r_recorta.ler_imagem_cor().expect("realista com recorte");
    let id_recorta = r_recorta.ler_imagem_id().expect("id realista com recorte");
    let est = r_recorta
        .estatisticas_da_vista()
        .expect("realista com recorte tem estatísticas");
    assert!(
        est.triangulos > 0 && total - u64::from(est.triangulos) >= TRIANGULOS_DA_BASE_DAS_COPIAS,
        "Realista: o recorte tem de tirar pelo menos uma cópia inteira: {est:?} de {total} triângulos"
    );
    r_inteira.desenhar(&camera, &od_sem, largura, altura);
    let cor_inteira = r_inteira.ler_imagem_cor().expect("realista sem recorte");
    let id_inteira = r_inteira.ler_imagem_id().expect("id realista sem recorte");
    assert_eq!(
        quantos_diferem(&cor_recorta.dados, &cor_inteira.dados),
        0,
        "Realista: a cor tem de ser igual byte a byte"
    );
    assert_eq!(
        quantos_diferem(&id_recorta.dados, &id_inteira.dados),
        0,
        "id diferente no Realista"
    );
}

#[test]
fn recorte_com_a_camera_de_costas_para_a_cena_nao_desenha_nada() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste da câmera de costas pulado");
        return;
    };

    let (cena, id_deco) = cena_de_copias_internas();
    let cena = Arc::new(cena);
    let (largura, altura) = (256, 192);
    // A cena fica toda atrás do olho (ela está em y até cerca de 800 mm; o olho está em y = 4.000).
    let camera = camera_perspectiva([0.0, 4000.0, 300.0], [0.0, 8000.0, 300.0]);
    let selecionados = [id_deco];

    let mut r_recorta = Renderizador::novo(&device, &queue);
    r_recorta.definir_cena(Arc::clone(&cena), camera.alvo);
    let mut r_inteira = Renderizador::novo(&device, &queue);
    r_inteira.definir_cena(Arc::clone(&cena), camera.alvo);
    r_inteira.definir_recorte_da_vista(false);

    for modo in modos_comuns() {
        let opcoes = OpcoesDesenho {
            modo,
            selecionados: &selecionados,
            ..OpcoesDesenho::default()
        };
        r_recorta.desenhar(&camera, &opcoes, largura, altura);
        let est = r_recorta
            .estatisticas_da_vista()
            .expect("com recorte há estatísticas da vista");
        assert_eq!(est.triangulos, 0, "{modo:?}: nada na frente da câmera");
        let cor_recorta = r_recorta.ler_imagem_cor().expect("cor com recorte");
        assert!(
            so_fundo(&cor_recorta),
            "{modo:?}: a imagem tem de ser só o fundo"
        );

        r_inteira.desenhar(&camera, &opcoes, largura, altura);
        let cor_inteira = r_inteira.ler_imagem_cor().expect("cor sem recorte");
        assert_eq!(
            quantos_diferem(&cor_recorta.dados, &cor_inteira.dados),
            0,
            "cor diferente no modo {modo:?}"
        );
        let id_recorta = r_recorta.ler_imagem_id().expect("id com recorte");
        let id_inteira = r_inteira.ler_imagem_id().expect("id sem recorte");
        assert_eq!(
            quantos_diferem(&id_recorta.dados, &id_inteira.dados),
            0,
            "id diferente no modo {modo:?}"
        );
    }
}

/// Câmera ortográfica com a mesma base de [`camera_perspectiva`]; `altura` é a altura da área visível em mm.
fn camera_ortogonal(olho: [f64; 3], alvo: [f64; 3], altura: f64) -> CameraVista {
    CameraVista {
        olho,
        alvo,
        cima: [0.0, 0.0, 1.0],
        projecao: modelo::Projecao::Ortogonal { altura },
        perto: 50.0,
        longe: 20_000.0,
    }
}

#[test]
fn recorte_pela_camera_ortogonal_nao_muda_a_imagem() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste do recorte ortográfico pulado");
        return;
    };

    let (cena, id_deco) = cena_de_copias_internas();
    let total: u64 = cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();
    let cena = Arc::new(cena);
    let (largura, altura) = (256, 192);
    // Ortográfica a partir de x = 650, olhando para -X, com 1.000 mm de altura visível: parte das cópias
    // (as de um lado da área visível) fica de fora e parte fica dentro. O teste confere as duas coisas.
    let camera = camera_ortogonal([650.0, -700.0, 150.0], [-300.0, -700.0, 150.0], 1000.0);
    let selecionados = [id_deco];

    let mut r_recorta = Renderizador::novo(&device, &queue);
    r_recorta.definir_cena(Arc::clone(&cena), camera.alvo);
    let mut r_inteira = Renderizador::novo(&device, &queue);
    r_inteira.definir_cena(Arc::clone(&cena), camera.alvo);
    r_inteira.definir_recorte_da_vista(false);

    for modo in modos_comuns() {
        let opcoes = OpcoesDesenho {
            modo,
            selecionados: &selecionados,
            ..OpcoesDesenho::default()
        };
        r_recorta.desenhar(&camera, &opcoes, largura, altura);
        let cor_recorta = r_recorta.ler_imagem_cor().expect("cor com recorte");
        let id_recorta = r_recorta.ler_imagem_id().expect("id com recorte");
        let est = r_recorta
            .estatisticas_da_vista()
            .expect("com recorte há estatísticas da vista");
        assert!(
            est.triangulos > 0
                && total - u64::from(est.triangulos) >= TRIANGULOS_DA_BASE_DAS_COPIAS,
            "{modo:?}: a ortográfica tem de deixar de fora pelo menos uma cópia inteira e manter alguma: {est:?} de {total} triângulos"
        );

        r_inteira.desenhar(&camera, &opcoes, largura, altura);
        let cor_inteira = r_inteira.ler_imagem_cor().expect("cor sem recorte");
        let id_inteira = r_inteira.ler_imagem_id().expect("id sem recorte");
        assert_eq!(
            quantos_diferem(&cor_recorta.dados, &cor_inteira.dados),
            0,
            "cor diferente no modo {modo:?} (ortográfica)"
        );
        assert_eq!(
            quantos_diferem(&id_recorta.dados, &id_inteira.dados),
            0,
            "id diferente no modo {modo:?} (ortográfica)"
        );
    }
}

#[test]
fn raio_x_com_dois_grupos_nao_muda_com_o_recorte() {
    let _trava = trava_de_gpu();
    let Some((device, queue)) = dispositivo() else {
        assert!(!exigir_gpu(), "sem adaptador GPU disponível");
        eprintln!("aviso: sem adaptador GPU; teste da ordem entre grupos do Raio X pulado");
        return;
    };

    // Duas malhas-base registradas nessa ordem (A vermelha, B azul) e quatro cópias sobrepostas na tela,
    // na ordem B, A, B, A. O Raio X é translúcido: a cor depende da ordem entre os grupos. Com e sem recorte
    // (a câmera vê todas as cópias), a imagem tem de ser a mesma.
    let mut cena = CenaVista::vazia();
    let ap_a = cena.adicionar_aparencia(Aparencia::opaca("A", [220, 30, 30], 0.35, 0.1));
    let ap_b = cena.adicionar_aparencia(Aparencia::opaca("B", [30, 60, 220], 0.35, 0.1));
    let mut malha_a = malha_caixa_local(240.0, 180.0, 320.0, [220, 30, 30, 255]);
    malha_a.aparencias = vec![ap_a; malha_a.triangulos.len()];
    let mut malha_b = malha_caixa_local(240.0, 180.0, 320.0, [30, 60, 220, 255]);
    malha_b.aparencias = vec![ap_b; malha_b.triangulos.len()];
    let base_a = cena.registrar_malha_base(malha_a);
    let base_b = cena.registrar_malha_base(malha_b);
    let pecas = [
        (base_b, 0.0),
        (base_a, 60.0),
        (base_b, 120.0),
        (base_a, 180.0),
    ];
    for (k, (base, x)) in pecas.into_iter().enumerate() {
        cena.adicionar_instancia_decoracao(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("Peca {}", k + 1),
            base,
            Transformacao::translacao(x, 0.0, 20.0),
        );
    }
    let cena = Arc::new(cena);
    let (largura, altura) = (256, 192);
    let camera = camera_perspectiva([120.0, -2500.0, 200.0], [120.0, 0.0, 200.0]);
    let opcoes = OpcoesDesenho {
        modo: ModoVista::RaioX,
        ..OpcoesDesenho::default()
    };

    let mut r_recorta = Renderizador::novo(&device, &queue);
    r_recorta.definir_cena(Arc::clone(&cena), camera.alvo);
    let mut r_inteira = Renderizador::novo(&device, &queue);
    r_inteira.definir_cena(Arc::clone(&cena), camera.alvo);
    r_inteira.definir_recorte_da_vista(false);

    r_recorta.desenhar(&camera, &opcoes, largura, altura);
    let cor_recorta = r_recorta.ler_imagem_cor().expect("cor com recorte");
    r_inteira.desenhar(&camera, &opcoes, largura, altura);
    let cor_inteira = r_inteira.ler_imagem_cor().expect("cor sem recorte");
    assert_eq!(
        quantos_diferem(&cor_recorta.dados, &cor_inteira.dados),
        0,
        "a ordem entre os grupos mudou a cor do Raio X"
    );
}
