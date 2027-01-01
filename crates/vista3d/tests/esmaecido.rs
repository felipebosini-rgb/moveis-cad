//! Objeto esmaecido (`ObjetoVista::esmaecido`) na GPU: o objeto esmaecido mistura-se com o fundo (55 %), e onde a
//! face dele coincide com a de outro objeto, o outro aparece (o recuo no passe de id e de cor). Cena de duas caixas
//! de 600 x 300 x 700 mm. Sem adaptador, o teste avisa e passa (como em `destaques_gpu.rs`); com o lavapipe ele roda
//! de verdade.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use vista3d::wgpu as wgpu_;

use modelo::{Id, Transformacao};
use vista3d::gpu::COR_DO_CONTORNO_DE_SELECAO;
use vista3d::limite_de_malha::ajustar_ao_teto_de_triangulos;
use vista3d::{
    CameraVista, CenaVista, ImagemCor, ImagemId, MalhaMundo, ModoVista, OpcoesDesenho,
    PecaDoObjeto, PlanoDeCorte, Projecao, ReferenciaObjeto, Renderizador, VarianteMaquete,
};

const LARGURA: u32 = 240;
const ALTURA: u32 = 180;
const VERMELHO: [u8; 4] = [200, 60, 60, 255];
const AZUL: [u8; 4] = [50, 90, 210, 255];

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

macro_rules! precisa_de_gpu {
    () => {{
        let guarda = trava_de_gpu();
        match dispositivo() {
            Some((device, queue)) => (guarda, device, queue),
            None => {
                eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
                return;
            }
        }
    }};
}

/// Câmera com o olho em `olho` olhando para a origem (eixo Z para cima): perspectiva a 45 graus, ou paralela.
fn camera(olho: [f64; 3], paralela: bool) -> CameraVista {
    CameraVista {
        olho,
        alvo: [0.0, 0.0, 0.0],
        cima: [0.0, 0.0, 1.0],
        projecao: if paralela {
            Projecao::Ortogonal { altura: 1500.0 }
        } else {
            Projecao::Perspectiva {
                campo_de_visao: 45.0,
            }
        },
        perto: 100.0,
        longe: 30_000.0,
    }
}

/// As três câmeras do teste a): de frente a 2 m, em ângulo a 4 m, longe a 15 m.
fn cameras_a() -> [[f64; 3]; 3] {
    [
        [0.0, -2000.0, 0.0],
        [2667.0, -2667.0, 1333.0],
        [0.0, -15000.0, 0.0],
    ]
}

/// Uma caixa de 600 x 300 x 700 mm, com o canto em (-300, -150, -350) mais `deslocamento`.
fn malha_da_caixa(deslocamento: [f64; 3], cor: [u8; 4]) -> MalhaMundo {
    MalhaMundo::caixa_orientada(
        &Transformacao::translacao(
            -300.0 + deslocamento[0],
            -150.0 + deslocamento[1],
            -350.0 + deslocamento[2],
        ),
        600.0,
        300.0,
        700.0,
        cor,
    )
}

struct Caixa {
    esmaecida: bool,
    deslocamento: [f64; 3],
    cor: [u8; 4],
}

/// Monta a cena com as caixas na ordem dada. Com `instanciada`, todas são cópias de uma mesma malha-base (a da
/// caixa na origem). Devolve a cena e os ids na ordem das caixas.
fn cena_de(caixas: &[Caixa], instanciada: bool) -> (Arc<CenaVista>, Vec<u32>) {
    let mut c = CenaVista::vazia();
    let base = instanciada.then(|| c.registrar_malha_base(malha_da_caixa([0.0; 3], caixas[0].cor)));
    let mut ids = Vec::new();
    for (i, cx) in caixas.iter().enumerate() {
        let referencia = ReferenciaObjeto::Decoracao { malha: Id::novo() };
        let nome = format!("caixa{i}");
        let d = cx.deslocamento;
        let id = match base {
            Some(b) => c.adicionar_instancia_decoracao(
                referencia,
                nome,
                b,
                Transformacao::translacao(d[0], d[1], d[2]),
            ),
            None => c.adicionar(referencia, nome, malha_da_caixa(d, cx.cor)),
        };
        c.objetos[(id - 1) as usize].esmaecido = cx.esmaecida;
        ids.push(id);
    }
    (Arc::new(c), ids)
}

/// Desenha a cena (e a seleção) e devolve a imagem de id e a de cor.
fn quadro(
    r: &mut Renderizador,
    cena: &Arc<CenaVista>,
    cam: &CameraVista,
    modo: ModoVista,
    selecionados: &[u32],
) -> (ImagemId, ImagemCor) {
    r.definir_cena(Arc::clone(cena), [0.0; 3]);
    let opcoes = OpcoesDesenho {
        modo,
        selecionados,
        ..Default::default()
    };
    let _ = r.desenhar(cam, &opcoes, LARGURA, ALTURA);
    (
        r.ler_imagem_id().expect("imagem de id"),
        r.ler_imagem_cor().expect("imagem de cor"),
    )
}

fn centro() -> (u32, u32) {
    (LARGURA / 2, ALTURA / 2)
}

fn cor_em(img: &ImagemCor, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.largura + x) * 4) as usize;
    [img.dados[i], img.dados[i + 1], img.dados[i + 2]]
}

/// Na imagem de id, nenhum pixel é do `esmaecido`, e todo pixel de objeto é do `outro`.
fn so_o_outro_aparece(img: &ImagemId, esmaecido: u32, outro: u32) -> Result<(), String> {
    let mut do_outro = 0usize;
    for (i, &d) in img.dados.iter().enumerate() {
        if d == esmaecido {
            return Err(format!("pixel {i} ainda é do esmaecido"));
        }
        if d == outro {
            do_outro += 1;
        } else if d != 0 {
            return Err(format!("pixel {i} tem um id estranho: {d}"));
        }
    }
    if do_outro == 0 {
        return Err("o outro objeto não aparece".into());
    }
    Ok(())
}

#[test]
fn a_objeto_de_tras_aparece_onde_o_esmaecido_coincide() {
    let (_g, device, queue) = precisa_de_gpu!();
    let modos = [
        ModoVista::Sombreado,
        ModoVista::SombreadoComArestas,
        ModoVista::Maquete {
            variante: VarianteMaquete::default(),
        },
    ];
    let esmaecida = || Caixa {
        esmaecida: true,
        deslocamento: [0.0; 3],
        cor: VERMELHO,
    };
    let outra = || Caixa {
        esmaecida: false,
        deslocamento: [0.0; 3],
        cor: AZUL,
    };
    for instanciada in [false, true] {
        for esmaecida_primeira in [true, false] {
            let caixas = if esmaecida_primeira {
                [esmaecida(), outra()]
            } else {
                [outra(), esmaecida()]
            };
            let (cena, ids) = cena_de(&caixas, instanciada);
            let (id_esm, id_outro) = if esmaecida_primeira {
                (ids[0], ids[1])
            } else {
                (ids[1], ids[0])
            };
            let mut r = Renderizador::novo(&device, &queue);
            for olho in cameras_a() {
                for paralela in [false, true] {
                    let cam = camera(olho, paralela);
                    for modo in modos {
                        let (img, _) = quadro(&mut r, &cena, &cam, modo, &[]);
                        let ok = so_o_outro_aparece(&img, id_esm, id_outro);
                        assert!(
                            ok.is_ok(),
                            "instanciada={instanciada} primeira_esmaecida={esmaecida_primeira} olho={olho:?} paralela={paralela} modo={modo:?}: {}",
                            ok.unwrap_err()
                        );
                    }
                }
            }
        }
    }
    drop(queue);
}

#[test]
fn b_caixa_esmaecida_sozinha_mistura_com_o_fundo() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let cam = camera([0.0, -2000.0, 0.0], false);
    let sem = Caixa {
        esmaecida: false,
        deslocamento: [0.0; 3],
        cor: VERMELHO,
    };
    let com = Caixa {
        esmaecida: true,
        deslocamento: [0.0; 3],
        cor: VERMELHO,
    };
    let (cena_sem, _) = cena_de(&[sem], false);
    let (cena_com, ids) = cena_de(&[com], false);
    let (id_ref, cor_ref) = quadro(&mut r, &cena_sem, &cam, ModoVista::Sombreado, &[]);
    let (id_esm, cor_esm) = quadro(&mut r, &cena_com, &cam, ModoVista::Sombreado, &[]);
    let (x, y) = centro();
    assert_eq!(id_esm.id_em(x, y), ids[0], "o centro é da caixa esmaecida");
    let fundo = OpcoesDesenho::default().fundo;
    let antes = cor_em(&cor_ref, x, y);
    let depois = cor_em(&cor_esm, x, y);
    for (k, f) in fundo.iter().enumerate() {
        let esperado = 0.45 * f64::from(antes[k]) + 0.55 * f64::from(*f);
        assert!(
            (f64::from(depois[k]) - esperado).abs() <= 2.0,
            "canal {k}: saiu {} e o esperado era {esperado:.1}",
            depois[k]
        );
    }
    for y in 0..ALTURA {
        for x in 0..LARGURA {
            if id_ref.id_em(x, y) == 0 {
                assert_eq!(
                    cor_em(&cor_esm, x, y),
                    cor_em(&cor_ref, x, y),
                    "pixel do fundo ({x}, {y}) mudou"
                );
            }
        }
    }
}

#[test]
fn c_o_recuo_nao_atravessa_20_mm() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    // A caixa esmaecida fica 20 mm à frente da outra (mais perto do olho, que está em -y).
    let (cena, ids) = cena_de(
        &[
            Caixa {
                esmaecida: true,
                deslocamento: [0.0, -20.0, 0.0],
                cor: VERMELHO,
            },
            Caixa {
                esmaecida: false,
                deslocamento: [0.0; 3],
                cor: AZUL,
            },
        ],
        false,
    );
    let (x, y) = centro();
    for distancia in [4000.0, 10_000.0] {
        let cam = camera([0.0, -distancia, 0.0], false);
        let (img, _) = quadro(&mut r, &cena, &cam, ModoVista::Sombreado, &[]);
        assert_eq!(
            img.id_em(x, y),
            ids[0],
            "a {distancia} mm a caixa esmaecida deixou de estar à frente"
        );
    }
}

#[test]
fn d_sem_esmaecido_a_imagem_nao_muda() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let (cena, _) = cena_de(
        &[
            Caixa {
                esmaecida: false,
                deslocamento: [0.0; 3],
                cor: VERMELHO,
            },
            Caixa {
                esmaecida: false,
                deslocamento: [0.0, -20.0, 0.0],
                cor: AZUL,
            },
        ],
        false,
    );
    // A mesma cena, copiada pelo filtro (que não mexe em nada): tem de sair igual pixel a pixel.
    let copia = Arc::new(cena.filtrada(|_| true));
    let modos = [
        ModoVista::Sombreado,
        ModoVista::SombreadoComArestas,
        ModoVista::Maquete {
            variante: VarianteMaquete::default(),
        },
    ];
    for modo in modos {
        let cam = camera([0.0, -4000.0, 0.0], false);
        let (id_a, cor_a) = quadro(&mut r, &cena, &cam, modo, &[]);
        let (id_b, cor_b) = quadro(&mut r, &copia, &cam, modo, &[]);
        assert_eq!(id_a, id_b, "imagem de id ({modo:?})");
        assert_eq!(cor_a, cor_b, "imagem de cor ({modo:?})");
    }
}

#[test]
fn e_a_selecao_da_esmaecida_sai_com_a_cor_cheia() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    // Uma caixa só, esmaecida e selecionada: aparece inteira (com a outra, coincidente, ela some).
    let (cena, ids) = cena_de(
        &[Caixa {
            esmaecida: true,
            deslocamento: [0.0; 3],
            cor: VERMELHO,
        }],
        false,
    );
    let cam = camera([0.0, -2000.0, 0.0], false);
    let (id, cor) = quadro(&mut r, &cena, &cam, ModoVista::Sombreado, &[ids[0]]);
    let laranja = COR_DO_CONTORNO_DE_SELECAO;
    let contorno = (0..ALTURA)
        .flat_map(|y| (0..LARGURA).map(move |x| (x, y)))
        .filter(|&(x, y)| cor_em(&cor, x, y) == laranja)
        .count();
    assert!(contorno > 0, "a seleção não desenhou o contorno laranja");
    // O interior da caixa continua esmaecido: não é laranja.
    let (x, y) = centro();
    assert_eq!(id.id_em(x, y), ids[0]);
    assert_ne!(cor_em(&cor, x, y), laranja, "o interior ficou laranja");
    // O centro continua com a cor misturada: 0,45 x a cor da caixa comum + 0,55 x fundo.
    let (comum, _) = cena_de(
        &[Caixa {
            esmaecida: false,
            deslocamento: [0.0; 3],
            cor: VERMELHO,
        }],
        false,
    );
    let (_, cor_comum) = quadro(&mut r, &comum, &cam, ModoVista::Sombreado, &[]);
    let fundo = OpcoesDesenho::default().fundo;
    for (k, f) in fundo.iter().enumerate() {
        let esperado = 0.45 * f64::from(cor_em(&cor_comum, x, y)[k]) + 0.55 * f64::from(*f);
        assert!(
            (f64::from(cor_em(&cor, x, y)[k]) - esperado).abs() <= 2.0,
            "centro, canal {k}"
        );
    }
}

#[test]
fn f_filtrada_teto_e_sem_objetos_mantem_o_campo() {
    let (cena, ids) = cena_de(
        &[
            Caixa {
                esmaecida: true,
                deslocamento: [0.0; 3],
                cor: VERMELHO,
            },
            Caixa {
                esmaecida: false,
                deslocamento: [0.0, -20.0, 0.0],
                cor: AZUL,
            },
        ],
        false,
    );
    let filtrada = cena.filtrada(|_| true);
    assert!(filtrada.objetos[0].esmaecido, "filtrada perdeu o esmaecido");
    assert!(!filtrada.objetos[1].esmaecido);

    let sem = cena.sem_objetos_ids(&BTreeSet::from([ids[1]]));
    assert_eq!(sem.objetos.len(), 1);
    assert!(
        sem.objetos[0].esmaecido,
        "sem_objetos_ids perdeu o esmaecido"
    );

    // Teto de 12 triângulos (a caixa tem 12): uma das caixas sai do desenho.
    let (teto, _) = ajustar_ao_teto_de_triangulos(Arc::clone(&cena), 12);
    assert_eq!(teto.objetos.len(), 2);
    for o in &teto.objetos {
        assert_eq!(
            o.esmaecido,
            o.nome == "caixa0",
            "o teto de triângulos perdeu o campo em {}",
            o.nome
        );
    }
}

/// Duas caixas que se encostam na imagem: a esmaecida na frente, a outra (não esmaecida) 100 mm atrás e 300 mm
/// para o lado, então o grupo de uma e o da outra se tocam no desenho. Devolve a cena e o id da outra.
fn vizinhas(esmaecida_primeira: bool, com_esmaecido: bool) -> (Arc<CenaVista>, u32) {
    let esm = Caixa {
        esmaecida: com_esmaecido,
        deslocamento: [0.0, 0.0, 0.0],
        cor: VERMELHO,
    };
    let outra = Caixa {
        esmaecida: false,
        deslocamento: [300.0, 100.0, 0.0],
        cor: AZUL,
    };
    let caixas = if esmaecida_primeira {
        [esm, outra]
    } else {
        [outra, esm]
    };
    let (cena, ids) = cena_de(&caixas, false);
    let id_outra = if esmaecida_primeira { ids[1] } else { ids[0] };
    (cena, id_outra)
}

#[test]
fn g_maquete_agrupa_o_esmaecido_como_antes() {
    // O grupo (bits 1 a 30 da marca) tem de sair igual com o esmaecido: a silhueta do vizinho de outro grupo não
    // muda. A variante Esboço tem traço de raio diferente por dentro e por fora, então o grupo errado aparece.
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let cam = camera([0.0, -2000.0, 0.0], false);
    let modo = ModoVista::Maquete {
        variante: VarianteMaquete::Esboco,
    };
    for esmaecida_primeira in [true, false] {
        let (com, id_outra) = vizinhas(esmaecida_primeira, true);
        let (sem, _) = vizinhas(esmaecida_primeira, false);
        let (id_com, cor_com) = quadro(&mut r, &com, &cam, modo, &[]);
        let (_, cor_sem) = quadro(&mut r, &sem, &cam, modo, &[]);
        let mut pixels_da_outra = 0usize;
        for y in 0..ALTURA {
            for x in 0..LARGURA {
                if id_com.id_em(x, y) == id_outra {
                    pixels_da_outra += 1;
                    assert_eq!(
                        cor_em(&cor_com, x, y),
                        cor_em(&cor_sem, x, y),
                        "primeira_esmaecida={esmaecida_primeira}: o vizinho mudou em ({x}, {y})"
                    );
                }
            }
        }
        assert!(pixels_da_outra > 0, "a outra caixa não apareceu");
    }
}

// ---- Correções da 1ª revisão: parede, piso, móvel, linhas, corte, limite de 16 ----

const LINHA: [u8; 3] = [38, 38, 46];
/// Mínimo de pixels do interior por combinação de câmera e modo (h e i). Vale metade do menor valor medido nas 80
/// contagens de h e i: 1050 px, logo 525.
const MINIMO_INTERIOR: usize = 525;
const PERTO: f64 = 40.0;

/// Caixa de `dims` (mm) com o canto em `canto`; cada face dividida em `nu` x `nv` células (vértices novos); girada
/// `giro_graus` em torno de Z. Os triângulos saem com a normal para fora.
fn caixa_grade(
    canto: [f64; 3],
    dims: [f64; 3],
    nu: usize,
    nv: usize,
    cor: [u8; 4],
    giro_graus: f64,
) -> MalhaMundo {
    let mut posicoes: Vec<[f64; 3]> = Vec::new();
    let mut triangulos: Vec<[u32; 3]> = Vec::new();
    for eixo in 0..3 {
        let (u, v) = ((eixo + 1) % 3, (eixo + 2) % 3);
        for lado in [0usize, 1] {
            let base = posicoes.len() as u32;
            for j in 0..=nv {
                for i in 0..=nu {
                    let mut p = [0.0; 3];
                    p[eixo] = canto[eixo] + dims[eixo] * lado as f64;
                    p[u] = canto[u] + dims[u] * i as f64 / nu as f64;
                    p[v] = canto[v] + dims[v] * j as f64 / nv as f64;
                    posicoes.push(p);
                }
            }
            let ind = |i: usize, j: usize| base + (j * (nu + 1) + i) as u32;
            let para_fora = if lado == 1 { 1.0 } else { -1.0 };
            for j in 0..nv {
                for i in 0..nu {
                    let (a, b, c, d) = (ind(i, j), ind(i + 1, j), ind(i + 1, j + 1), ind(i, j + 1));
                    for mut t in [[a, b, c], [a, c, d]] {
                        let (p0, p1, p2) = (
                            posicoes[t[0] as usize],
                            posicoes[t[1] as usize],
                            posicoes[t[2] as usize],
                        );
                        let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                        let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
                        let n_eixo = e1[(eixo + 1) % 3] * e2[(eixo + 2) % 3]
                            - e1[(eixo + 2) % 3] * e2[(eixo + 1) % 3];
                        if n_eixo * para_fora < 0.0 {
                            t.swap(1, 2);
                        }
                        triangulos.push(t);
                    }
                }
            }
        }
    }
    let (sen, cos) = giro_graus.to_radians().sin_cos();
    for p in &mut posicoes {
        let (x, y) = (p[0], p[1]);
        p[0] = x * cos - y * sen;
        p[1] = x * sen + y * cos;
    }
    let mut arestas: BTreeSet<[u32; 2]> = BTreeSet::new();
    for t in &triangulos {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            arestas.insert([a.min(b), a.max(b)]);
        }
    }
    let n = triangulos.len();
    MalhaMundo {
        posicoes,
        triangulos,
        cores: vec![cor; n],
        arestas: arestas.into_iter().collect(),
        ..Default::default()
    }
}

/// Cena com as malhas na ordem dada: (malha, esmaecida, instanciada). Instanciada = base própria com uma cópia de
/// identidade. Devolve a cena e os ids na ordem.
fn cena_com(objetos: Vec<(MalhaMundo, bool, bool)>) -> (Arc<CenaVista>, Vec<u32>) {
    let mut c = CenaVista::vazia();
    let mut ids = Vec::new();
    // As cópias de fora entram depois de todas as visíveis, para que as visíveis tenham os ids 1..n.
    let mut fora = Vec::new();
    for (i, (malha, esmaecida, instanciada)) in objetos.into_iter().enumerate() {
        let referencia = ReferenciaObjeto::Decoracao { malha: Id::novo() };
        let nome = format!("obj{i}");
        let id = if instanciada {
            let base = c.registrar_malha_base(malha);
            fora.push((base, esmaecida, nome.clone()));
            c.adicionar_instancia_decoracao(
                referencia,
                nome,
                base,
                Transformacao::translacao(0.0, 0.0, 0.0),
            )
        } else {
            c.adicionar(referencia, nome, malha)
        };
        c.objetos[(id - 1) as usize].esmaecido = esmaecida;
        ids.push(id);
    }
    // O layout só instancia com duas cópias ou mais: a segunda fica bem fora da tela. Se a base é esmaecida, a cópia
    // também é e conta nas 16 vagas.
    for (base, esmaecida, nome) in fora {
        let id = c.adicionar_instancia_decoracao(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("{nome}-fora"),
            base,
            Transformacao::translacao(1.0e5, 0.0, 0.0),
        );
        c.objetos[(id - 1) as usize].esmaecido = esmaecida;
    }
    (Arc::new(c), ids)
}

/// Câmera para o olho dado, olhando para a origem. `altura` é a da paralela.
fn camera_com(olho: [f64; 3], paralela: bool, altura: f64) -> CameraVista {
    CameraVista {
        olho,
        alvo: [0.0; 3],
        cima: [0.0, 0.0, 1.0],
        projecao: if paralela {
            Projecao::Ortogonal { altura }
        } else {
            Projecao::Perspectiva {
                campo_de_visao: 45.0,
            }
        },
        perto: PERTO,
        longe: 60_000.0,
    }
}

/// Olho a `dist` da origem, de frente (-y) ou em ângulo de 60 graus, na altura `h`.
fn olho_de(dist: f64, oblqua: bool, h: f64) -> [f64; 3] {
    if oblqua {
        [
            dist * 60f64.to_radians().sin(),
            -dist * 60f64.to_radians().cos(),
            h,
        ]
    } else {
        [0.0, -dist, h]
    }
}

/// Pixels do interior de `alvo` na imagem `sem`: o alvo em volta num raio de 2 px, e nada mais.
fn interior(sem: &ImagemId, alvo: u32) -> Vec<(u32, u32)> {
    let mut v = Vec::new();
    for y in 2..ALTURA - 2 {
        for x in 2..LARGURA - 2 {
            let ok = (-2i64..=2).all(|dy| {
                (-2i64..=2)
                    .all(|dx| sem.id_em((x as i64 + dx) as u32, (y as i64 + dy) as u32) == alvo)
            });
            if ok {
                v.push((x, y));
            }
        }
    }
    v
}

/// Dentro da face do objeto `comum` (id 1), sem o esmaecido: o id e a cor são os da cena sem o esmaecido.
fn confere_interior(
    r: &mut Renderizador,
    com: &Arc<CenaVista>,
    sem: &Arc<CenaVista>,
    cam: &CameraVista,
    modo: ModoVista,
    ctx: &str,
) -> usize {
    let (id_sem, cor_sem) = quadro(r, sem, cam, modo, &[]);
    let (id_com, cor_com) = quadro(r, com, cam, modo, &[]);
    let pontos = interior(&id_sem, 1);
    for &(x, y) in &pontos {
        assert_eq!(
            id_com.id_em(x, y),
            1,
            "{ctx}: o id do interior ({x}, {y}) não é o da comum"
        );
        assert_eq!(
            cor_em(&cor_com, x, y),
            cor_em(&cor_sem, x, y),
            "{ctx}: a cor do interior ({x}, {y}) mudou"
        );
    }
    pontos.len()
}

#[test]
fn h_parede_esmaecida_coincidente_deixa_a_comum_inteira() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let modos = [
        ModoVista::SombreadoComArestas,
        ModoVista::Sombreado,
        ModoVista::Maquete {
            variante: VarianteMaquete::default(),
        },
    ];
    let mut total = 0;
    for dist in [4000.0, 10_000.0, 20_000.0] {
        for oblqua in [false, true] {
            for paralela in [false, true] {
                for (comum_inst, esm_inst) in [(false, true), (true, false)] {
                    let comum = || {
                        caixa_grade(
                            [-2500.0, -75.0, -1350.0],
                            [5000.0, 150.0, 2700.0],
                            1,
                            1,
                            AZUL,
                            23.0,
                        )
                    };
                    let esm = || {
                        caixa_grade(
                            [-1500.0, -75.0, -1350.0],
                            [3000.0, 150.0, 2700.0],
                            7,
                            5,
                            VERMELHO,
                            23.0,
                        )
                    };
                    let (com, _) =
                        cena_com(vec![(comum(), false, comum_inst), (esm(), true, esm_inst)]);
                    let (sem, _) = cena_com(vec![(comum(), false, comum_inst)]);
                    let cam = camera_com(olho_de(dist, oblqua, 1500.0), paralela, 6000.0);
                    for modo in modos {
                        let ctx = format!(
                            "dist={dist} oblqua={oblqua} paralela={paralela} comum_inst={comum_inst} esm_inst={esm_inst} modo={modo:?}"
                        );
                        let n = confere_interior(&mut r, &com, &sem, &cam, modo, &ctx);
                        assert!(n >= MINIMO_INTERIOR, "{ctx}: só {n} pixels do interior");
                        if comum_inst || esm_inst {
                            assert!(
                                r.memoria_geometria_gpu().grupos_instanciados >= 1,
                                "{ctx}: sem grupo instanciado"
                            );
                        }
                        total += n;
                    }
                }
            }
        }
    }
    assert!(total > 0, "nenhum pixel do interior foi conferido");
}

#[test]
fn i_piso_esmaecido_coincidente_deixa_o_comum_inteiro() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let mut total = 0;
    for paralela in [false, true] {
        for (comum_inst, esm_inst) in [(false, true), (true, false)] {
            let comum = || {
                caixa_grade(
                    [-2000.0, -2000.0, -100.0],
                    [4000.0, 4000.0, 100.0],
                    1,
                    1,
                    AZUL,
                    0.0,
                )
            };
            let esm = || {
                caixa_grade(
                    [-2000.0, -2000.0, -100.0],
                    [4000.0, 4000.0, 100.0],
                    7,
                    5,
                    VERMELHO,
                    0.0,
                )
            };
            let (com, _) = cena_com(vec![(comum(), false, comum_inst), (esm(), true, esm_inst)]);
            let (sem, _) = cena_com(vec![(comum(), false, comum_inst)]);
            let cam = camera_com([0.0, -3000.0, 1500.0], paralela, 4000.0);
            for modo in [ModoVista::SombreadoComArestas, ModoVista::Sombreado] {
                let ctx = format!(
                    "paralela={paralela} comum_inst={comum_inst} esm_inst={esm_inst} modo={modo:?}"
                );
                let n = confere_interior(&mut r, &com, &sem, &cam, modo, &ctx);
                assert!(n >= MINIMO_INTERIOR, "{ctx}: só {n} pixels do interior");
                if comum_inst || esm_inst {
                    assert!(
                        r.memoria_geometria_gpu().grupos_instanciados >= 1,
                        "{ctx}: sem grupo instanciado"
                    );
                }
                total += n;
            }
        }
    }
    assert!(total > 0, "nenhum pixel do interior foi conferido");
}

#[test]
fn j_movel_na_frente_da_parede_esmaecida_tem_as_linhas_iguais() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let movel = || {
        caixa_grade(
            [-400.0, -1275.0, -400.0],
            [800.0, 600.0, 800.0],
            1,
            1,
            AZUL,
            0.0,
        )
    };
    let parede = || {
        caixa_grade(
            [-2500.0, -75.0, -1350.0],
            [5000.0, 150.0, 2700.0],
            7,
            5,
            VERMELHO,
            0.0,
        )
    };
    // Móvel 600 mm à frente da parede. Com a parede esmaecida (A) e sem ela (B).
    let (com, _) = cena_com(vec![(movel(), false, false), (parede(), true, false)]);
    let (sem, _) = cena_com(vec![(movel(), false, false)]);
    let cam = camera_com([0.0, -4000.0, 300.0], false, 2500.0);
    let (id_a, cor_a) = quadro(&mut r, &com, &cam, ModoVista::SombreadoComArestas, &[]);
    let (id_b, cor_b) = quadro(&mut r, &sem, &cam, ModoVista::SombreadoComArestas, &[]);
    let mut conferidos = 0usize;
    for y in 0..ALTURA {
        for x in 0..LARGURA {
            let linha_em_b = cor_em(&cor_b, x, y) == LINHA;
            if id_a.id_em(x, y) == 1 || linha_em_b {
                if id_a.id_em(x, y) == 1 {
                    assert_eq!(
                        id_b.id_em(x, y),
                        1,
                        "a cena sem a parede tem outro id em ({x}, {y})"
                    );
                }
                assert_eq!(
                    cor_em(&cor_a, x, y),
                    cor_em(&cor_b, x, y),
                    "linha do móvel mudou em ({x}, {y})"
                );
                conferidos += 1;
            }
        }
    }
    assert!(conferidos > 0, "nenhum pixel do móvel foi conferido");
}

#[test]
fn k_linhas_da_esmaecida_sozinha_saem_misturadas() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let malha = || {
        caixa_grade(
            [-300.0, -150.0, -350.0],
            [600.0, 300.0, 700.0],
            7,
            5,
            VERMELHO,
            0.0,
        )
    };
    let (esm, _) = cena_com(vec![(malha(), true, false)]);
    let (comum, _) = cena_com(vec![(malha(), false, false)]);
    let cam = camera_com([0.0, -2000.0, 0.0], false, 1500.0);
    let (_, cor_e) = quadro(&mut r, &esm, &cam, ModoVista::SombreadoComArestas, &[]);
    let (_, cor_c) = quadro(&mut r, &comum, &cam, ModoVista::SombreadoComArestas, &[]);
    // 0,45 x a linha (38, 38, 46) + 0,55 x fundo (236, 238, 242).
    let mistura = [147.0, 148.0, 154.0];
    let perto = |c: [u8; 3]| (0..3).all(|k| (f64::from(c[k]) - mistura[k]).abs() <= 2.0);
    let (mut linhas_comum, mut misturadas, mut cheias) = (0usize, 0usize, 0usize);
    for y in 0..ALTURA {
        for x in 0..LARGURA {
            let (c_c, c_e) = (cor_em(&cor_c, x, y), cor_em(&cor_e, x, y));
            if c_c == LINHA {
                linhas_comum += 1;
                assert!(
                    perto(c_e),
                    "linha da comum em ({x}, {y}) não saiu misturada: {c_e:?}"
                );
            }
            if c_e == LINHA {
                cheias += 1;
            }
            if perto(c_e) {
                misturadas += 1;
            }
        }
    }
    assert!(linhas_comum > 0, "a caixa comum não tem linha");
    assert_eq!(cheias, 0, "há linha com a cor cheia");
    assert_eq!(
        linhas_comum, misturadas,
        "linhas da comum {linhas_comum}, misturadas na esmaecida {misturadas}"
    );
}

#[test]
fn l_dezessete_esmaecidos_so_os_16_primeiros_misturam() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let caixas = |esm: bool| -> Vec<(MalhaMundo, bool, bool)> {
        (0..17)
            .map(|i| {
                let x = -2400.0 + 300.0 * i as f64;
                (
                    caixa_grade([x, -150.0, -350.0], [100.0, 300.0, 700.0], 1, 1, AZUL, 0.0),
                    esm,
                    false,
                )
            })
            .collect()
    };
    let (com, _) = cena_com(caixas(true));
    let (sem, _) = cena_com(caixas(false));
    let cam = camera_com([0.0, -10_000.0, 0.0], false, 3000.0);
    let (id_a, cor_a) = quadro(&mut r, &com, &cam, ModoVista::SombreadoComArestas, &[]);
    let (id_b, cor_b) = quadro(&mut r, &sem, &cam, ModoVista::SombreadoComArestas, &[]);
    let (mut misturados, mut iguais) = (0usize, 0usize);
    for y in 0..ALTURA {
        for x in 0..LARGURA {
            let id = id_a.id_em(x, y);
            if id == 0 {
                continue;
            }
            assert_eq!(id_b.id_em(x, y), id, "o id mudou em ({x}, {y})");
            if id <= 16 {
                let fundo = OpcoesDesenho::default().fundo;
                for (k, f) in fundo.iter().enumerate() {
                    let esperado = 0.45 * f64::from(cor_em(&cor_b, x, y)[k]) + 0.55 * f64::from(*f);
                    assert!(
                        (f64::from(cor_em(&cor_a, x, y)[k]) - esperado).abs() <= 2.0,
                        "id {id} misturado errado em ({x}, {y})"
                    );
                }
                misturados += 1;
            } else {
                assert_eq!(
                    cor_em(&cor_a, x, y),
                    cor_em(&cor_b, x, y),
                    "o 17º deveria sair igual ao comum em ({x}, {y})"
                );
                iguais += 1;
            }
        }
    }
    assert!(
        misturados > 0 && iguais > 0,
        "faltou pixel de um dos lados: {misturados} / {iguais}"
    );
}

#[test]
fn m_corte_a_tampa_do_esmaecido_sai_misturada() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let (cena, ids) = cena_com(vec![(
        caixa_grade(
            [-300.0, -150.0, -350.0],
            [600.0, 300.0, 700.0],
            7,
            5,
            VERMELHO,
            0.0,
        ),
        true,
        false,
    )]);
    r.definir_corte(Some(PlanoDeCorte::horizontal(0.0)));
    let cam = camera_com([0.0, -2000.0, 1500.0], false, 1500.0);
    let (id, cor) = quadro(&mut r, &cena, &cam, ModoVista::Sombreado, &[]);
    r.definir_corte(None);
    // 0,45 x a tampa (214, 206, 190) + 0,55 x fundo (236, 238, 242).
    let tampa = [226.0, 224.0, 219.0];
    let mut na_tampa = 0usize;
    for y in 0..ALTURA {
        for x in 0..LARGURA {
            if id.id_em(x, y) == ids[0] {
                let c = cor_em(&cor, x, y);
                assert_ne!(c, [214, 206, 190], "tampa cheia em ({x}, {y})");
                if (0..3).all(|k| (f64::from(c[k]) - tampa[k]).abs() <= 2.0) {
                    na_tampa += 1;
                }
            }
        }
    }
    assert!(na_tampa > 0, "a tampa do esmaecido não saiu misturada");
}

#[test]
fn m_raio_x_a_forca_do_que_esta_atras_nao_muda() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    // Quatro quadros na mesma câmera: parede esmaecida ou comum, com o móvel atrás (primeiro na cena, id 1) ou com um
    // objeto fantasma fora da tela no lugar dele (id 1 também). A parede é o id 2 nos quatro.
    let movel = || {
        caixa_grade(
            [-300.0, 150.0, -350.0],
            [600.0, 300.0, 700.0],
            1,
            1,
            AZUL,
            0.0,
        )
    };
    let fantasma = || caixa_grade([100_000.0, 0.0, 0.0], [1.0, 1.0, 1.0], 1, 1, AZUL, 0.0);
    let parede = || {
        caixa_grade(
            [-300.0, -150.0, -350.0],
            [600.0, 300.0, 700.0],
            7,
            5,
            VERMELHO,
            0.0,
        )
    };
    let (com_esm, _) = cena_com(vec![(movel(), false, false), (parede(), true, false)]);
    let (sem_esm, _) = cena_com(vec![(fantasma(), false, false), (parede(), true, false)]);
    let (com_comum, _) = cena_com(vec![(movel(), false, false), (parede(), false, false)]);
    let (sem_comum, _) = cena_com(vec![(fantasma(), false, false), (parede(), false, false)]);
    let cam = camera_com([0.0, -2000.0, 0.0], false, 1500.0);
    let (id_ee, c_ee) = quadro(&mut r, &com_esm, &cam, ModoVista::RaioX, &[]);
    let (id_es, c_es) = quadro(&mut r, &sem_esm, &cam, ModoVista::RaioX, &[]);
    let (id_cc, c_cc) = quadro(&mut r, &com_comum, &cam, ModoVista::RaioX, &[]);
    let (id_cs, c_cs) = quadro(&mut r, &sem_comum, &cam, ModoVista::RaioX, &[]);
    let (mut conferidos, mut com_movel_atras) = (0usize, 0usize);
    for y in 0..ALTURA {
        for x in 0..LARGURA {
            if id_ee.id_em(x, y) != 2 {
                continue;
            }
            for id in [&id_es, &id_cc, &id_cs] {
                assert_eq!(id.id_em(x, y), 2, "a parede não é o id 2 em ({x}, {y})");
            }
            // Pula a linha de comum (em qualquer dos dois quadros da parede comum).
            if cor_em(&c_cc, x, y) == LINHA || cor_em(&c_cs, x, y) == LINHA {
                continue;
            }
            for k in 0..3 {
                let d_esm = i32::from(cor_em(&c_ee, x, y)[k]) - i32::from(cor_em(&c_es, x, y)[k]);
                let d_comum = i32::from(cor_em(&c_cc, x, y)[k]) - i32::from(cor_em(&c_cs, x, y)[k]);
                assert!(
                    (d_esm - d_comum).abs() <= 2,
                    "em ({x}, {y}) canal {k}: diferença do esmaecido {d_esm} contra a do comum {d_comum}"
                );
            }
            conferidos += 1;
            let atras = (0..3).any(|k| {
                (i32::from(cor_em(&c_cc, x, y)[k]) - i32::from(cor_em(&c_cs, x, y)[k])).abs() >= 10
            });
            if atras {
                com_movel_atras += 1;
            }
        }
    }
    eprintln!("RAIO_X: conferidos={conferidos} com_movel_atras={com_movel_atras}");
    assert!(conferidos >= 200, "poucos pixels conferidos: {conferidos}");
    assert!(
        com_movel_atras >= 200,
        "o móvel de trás quase não apareceu: {com_movel_atras}"
    );
}

#[test]
fn m_so_arestas_as_linhas_do_esmaecido_saem_misturadas() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let (solo, _) = cena_com(vec![(
        caixa_grade(
            [-300.0, -150.0, -350.0],
            [600.0, 300.0, 700.0],
            7,
            5,
            VERMELHO,
            0.0,
        ),
        true,
        false,
    )]);
    let cam = camera_com([0.0, -2000.0, 0.0], false, 1500.0);
    let (_, cor_s) = quadro(&mut r, &solo, &cam, ModoVista::SoArestas, &[]);
    let cheias = (0..ALTURA)
        .flat_map(|y| (0..LARGURA).map(move |x| (x, y)))
        .filter(|&(x, y)| cor_em(&cor_s, x, y) == LINHA)
        .count();
    let misturadas = (0..ALTURA)
        .flat_map(|y| (0..LARGURA).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let c = cor_em(&cor_s, x, y);
            (0..3).all(|k| (f64::from(c[k]) - [147.0, 148.0, 154.0][k]).abs() <= 2.0)
        })
        .count();
    assert_eq!(cheias, 0, "só arestas: linha com a cor cheia");
    assert!(misturadas > 0, "só arestas: nenhuma linha misturada");
}

#[test]
fn n_vertice_atras_do_olho_so_a_comum_aparece() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    let (cena, ids) = cena_com(vec![
        (
            caixa_grade(
                [-500.0, -5000.0, -1350.0],
                [1500.0, 10_000.0, 2700.0],
                1,
                1,
                AZUL,
                0.0,
            ),
            false,
            false,
        ),
        (
            caixa_grade(
                [-500.0, -5000.0, -1350.0],
                [1500.0, 10_000.0, 2700.0],
                7,
                5,
                VERMELHO,
                0.0,
            ),
            true,
            false,
        ),
    ]);
    // Olho dentro da sala: a parede vai de x = -500 (atrás do olho) a x = 1000 (na frente).
    let cam = CameraVista {
        olho: [0.0, 0.0, 0.0],
        alvo: [1000.0, 0.0, 0.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: PERTO,
        longe: 60_000.0,
    };
    let (id, _) = quadro(&mut r, &cena, &cam, ModoVista::SombreadoComArestas, &[]);
    let do_esmaecido = (0..ALTURA)
        .flat_map(|y| (0..LARGURA).map(move |x| (x, y)))
        .filter(|&(x, y)| id.id_em(x, y) == ids[1])
        .count();
    let da_comum = (0..ALTURA)
        .flat_map(|y| (0..LARGURA).map(move |x| (x, y)))
        .filter(|&(x, y)| id.id_em(x, y) == ids[0])
        .count();
    assert_eq!(do_esmaecido, 0, "o esmaecido apareceu atrás do olho");
    assert!(da_comum > 0, "a comum não apareceu");
}

#[test]
fn f2_pecas_do_teto_mantem_o_campo() {
    let mut c = CenaVista::vazia();
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "peca_esm".into(),
        caixa_grade(
            [-300.0, -150.0, -350.0],
            [600.0, 300.0, 700.0],
            1,
            1,
            VERMELHO,
            0.0,
        ),
    );
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "comum".into(),
        caixa_grade(
            [-300.0, 150.0, -350.0],
            [600.0, 300.0, 700.0],
            1,
            1,
            AZUL,
            0.0,
        ),
    );
    c.objetos[0].esmaecido = true;
    c.objetos[0].pecas = std::sync::Arc::from(vec![
        PecaDoObjeto {
            nome: "a".into(),
            no: 0,
            triangulos: 0..6,
        },
        PecaDoObjeto {
            nome: "b".into(),
            no: 1,
            triangulos: 6..12,
        },
    ]);
    let cena = Arc::new(c);
    let (teto, _) = ajustar_ao_teto_de_triangulos(Arc::clone(&cena), 6);
    assert_eq!(teto.objetos.len(), 2);
    for o in &teto.objetos {
        assert_eq!(
            o.esmaecido,
            o.nome == "peca_esm",
            "o teto de triângulos perdeu o campo em {}",
            o.nome
        );
    }
}

#[test]
fn o1_raio_x_mostra_a_linha_do_esmaecido_atras_do_comum() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador::novo(&device, &queue);
    // Móvel comum na frente da parede 7x5. No Raio X a linha da parede tem de aparecer através do móvel, misturada.
    let movel = || {
        caixa_grade(
            [-400.0, -1275.0, -400.0],
            [800.0, 600.0, 800.0],
            1,
            1,
            AZUL,
            0.0,
        )
    };
    let parede = || {
        caixa_grade(
            [-300.0, -150.0, -350.0],
            [600.0, 300.0, 700.0],
            7,
            5,
            VERMELHO,
            0.0,
        )
    };
    let (com_esm, _) = cena_com(vec![(movel(), false, false), (parede(), true, false)]);
    let (com_comum, _) = cena_com(vec![(movel(), false, false), (parede(), false, false)]);
    let (solo, _) = cena_com(vec![(movel(), false, false)]);
    let cam = camera_com([0.0, -4000.0, 0.0], false, 2500.0);
    let (_, c_esm) = quadro(&mut r, &com_esm, &cam, ModoVista::RaioX, &[]);
    let (_, c_comum) = quadro(&mut r, &com_comum, &cam, ModoVista::RaioX, &[]);
    let (_, c_solo) = quadro(&mut r, &solo, &cam, ModoVista::RaioX, &[]);
    // 0,45 x a linha (38, 38, 46) + 0,55 x fundo (236, 238, 242).
    let mistura = [147.0, 148.0, 154.0];
    let mut conferidos = 0usize;
    for y in 0..ALTURA {
        for x in 0..LARGURA {
            // Linha da parede comum que não é linha do móvel sozinho.
            if cor_em(&c_comum, x, y) == LINHA && cor_em(&c_solo, x, y) != LINHA {
                let c = cor_em(&c_esm, x, y);
                for k in 0..3 {
                    assert!(
                        (f64::from(c[k]) - mistura[k]).abs() <= 2.0,
                        "linha da parede esmaecida não aparece misturada no Raio X em ({x}, {y}): {c:?}"
                    );
                }
                conferidos += 1;
            }
        }
    }
    eprintln!("O1: conferidos={conferidos}");
    assert!(
        conferidos >= 200,
        "poucos pixels de linha da parede conferidos: {conferidos}"
    );
}
