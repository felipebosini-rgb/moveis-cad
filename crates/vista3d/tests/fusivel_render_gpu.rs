//! Testes GPU (lavapipe) do fusível do render (Q7):
//!
//! 1. Contadores por objeto (`invalidas_por_objeto`): objeto decorativo forçando NaN/infinito é
//!    identificado no seu próprio slot, enquanto chapas não recebem falsas acusações; soma do
//!    vetor == contagem antiga em cenas limpas (zero) e com defeito.
//! 2. Brilho anômalo (> 1e9, 10× teto 1e8) contado no objeto causador.
//! 3. Imagem refeita sem o suspeito (`montar_sem_objetos` + `sem_objetos_ids`) igual à da cena
//!    construída sem o objeto (dentro da tolerância de ruído) e com zero amostras inválidas.
//! 4. Leitura assíncrona a cada 16 passadas funciona sem travar e devolve soma idêntica.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, OnceLock};

use modelo::Id;
use vista3d::abertura::{DispositivoAberto, abrir_dispositivo};
use vista3d::exemplos::{camera_do_cornell, cornell_de_teste, opcoes_do_cornell};
use vista3d::realista::indireta::acumulador::{Acumulador, acumular};
use vista3d::realista::indireta::gpu::{
    AcumuladorGpu, BvhNaGpu, CaminhoGpu, ConfigGpu, FontesNaGpu, LeituraDoAcumulador,
    LimitesDeEnvio, Primario,
};
use vista3d::realista::indireta::{
    ContextoDoCaminho, FontesDeLuz, OpcoesBvh, OpcoesCaminho, PASSADAS_ENTRE_LEITURAS_FUSIVEL,
    montar, montar_sem_objetos,
};
use vista3d::wgpu as wgpu_;
use vista3d::{Aparencia, CameraVista, CenaVista, MalhaMundo, QualidadeRealista, ReferenciaObjeto};

struct Contexto {
    aberto: DispositivoAberto,
    caminho: Option<CaminhoGpu>,
}

fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

fn contexto_unico() -> &'static Option<Contexto> {
    static C: OnceLock<Option<Contexto>> = OnceLock::new();
    C.get_or_init(|| {
        let instancia =
            wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
        let aberto = abrir_dispositivo(instancia, wgpu_::PowerPreference::LowPower).ok()?;
        let caminho = if aberto.decisao.indireta_disponivel() {
            CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila).ok()
        } else {
            None
        };
        Some(Contexto { aberto, caminho })
    })
}

fn travar() -> MutexGuard<'static, ()> {
    static TRAVA: Mutex<()> = Mutex::new(());
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

macro_rules! precisa_de_compute {
    () => {{
        let guarda = travar();
        let Some(ctx) = contexto_unico().as_ref() else {
            if exigir_gpu() {
                panic!("sem adaptador GPU (AXIORDOS_EXIGIR_GPU=1)");
            }
            eprintln!("pulado: sem adaptador GPU");
            return;
        };
        let Some(caminho) = ctx.caminho.as_ref() else {
            if exigir_gpu() {
                panic!("sem compute GPU (AXIORDOS_EXIGIR_GPU=1)");
            }
            eprintln!("pulado: sem compute");
            return;
        };
        (guarda, &ctx.aberto, caminho)
    }};
}

const L: u32 = 48;
const A: u32 = 48;

fn opcoes_bvh() -> OpcoesBvh {
    OpcoesBvh {
        tolerancia_de_nivel_mm: None,
        ..OpcoesBvh::default()
    }
}

/// Adiciona um cubo decorativo no centro do Cornell com a emissão fornecida (usada para forçar
/// NaN/infinito ou brilho anômalo no shader de teste).
fn malha_caixa(min: [f64; 3], max: [f64; 3], cor: [u8; 4], id_ap: u32) -> MalhaMundo {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let posicoes = vec![
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
    ];
    let triangulos = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    let n = triangulos.len();
    MalhaMundo {
        posicoes,
        triangulos,
        cores: vec![cor; n],
        aparencias: vec![id_ap; n],
        ..MalhaMundo::default()
    }
}

fn adicionar_decoracao_emissiva(cena: &mut CenaVista, emissao: f32) -> u32 {
    let mut ap = Aparencia::opaca("Abajur defeituoso", [230, 230, 230], 0.8, 0.0);
    ap.emissao = [1.0, 1.0, 1.0];
    ap.intensidade_emissao = emissao;
    cena.aparencias.push(ap);
    let id_ap = cena.aparencias.len() as u32;

    let malha = malha_caixa(
        [1300.0, 1300.0, 700.0],
        [1700.0, 1700.0, 1100.0],
        [230, 230, 230, 255],
        id_ap,
    );

    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Abajur defeituoso".into(),
        malha,
    )
}

fn renderizar_gpu(
    caminho: &CaminhoGpu,
    aberto: &DispositivoAberto,
    bvh: &vista3d::realista::indireta::BvhPlana,
    fontes: &FontesDeLuz,
    camera: &CameraVista,
    amostras: u32,
    opcoes: OpcoesCaminho,
) -> LeituraDoAcumulador {
    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let bvh_gpu = BvhNaGpu::enviar(&aberto.dispositivo, bvh, limites).expect("enviar BVH");
    let fontes_gpu = FontesNaGpu::enviar(&aberto.dispositivo, fontes).expect("enviar fontes");
    let mut acc = AcumuladorGpu::novo_com_objetos(
        &aberto.dispositivo,
        L,
        A,
        bvh_gpu.maior_id_objeto,
        limites,
    )
    .expect("acumulador");
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes,
        demodular: false,
    };
    caminho
        .acumular(
            &bvh_gpu,
            &fontes_gpu,
            &mut acc,
            &cfg,
            &Primario::Camera(camera),
            amostras,
        )
        .expect("acumular");
    acc.ler(&aberto.dispositivo, &aberto.fila).expect("ler")
}

#[test]
fn vetor_por_objeto_soma_igual_em_cena_limpa_e_identifica_decoracao_com_nan() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let opcoes_r = opcoes_do_cornell(QualidadeRealista::default());
    let camera = camera_do_cornell();

    // 1. Cena limpa: zero amostras inválidas, soma do vetor == 0 e tocadas > 0.
    let cena_limpa = cornell_de_teste();
    let bvh_limpa = montar(&cena_limpa, None, &opcoes_bvh()).expect("monta limpa");
    let fontes_limpa = FontesDeLuz::de_opcoes(&opcoes_r, bvh_limpa.origem, 256);
    let leitura_limpa = renderizar_gpu(
        caminho,
        aberto,
        &bvh_limpa,
        &fontes_limpa,
        &camera,
        8,
        OpcoesCaminho::default(),
    );
    let soma_limpa: u32 = leitura_limpa
        .contadores_por_objeto
        .iter()
        .map(|c| c.invalidas)
        .sum();
    assert_eq!(leitura_limpa.invalidas, 0);
    assert_eq!(leitura_limpa.total_invalidas(), 0);
    assert_eq!(soma_limpa, 0);
    assert!(
        leitura_limpa
            .contadores_por_objeto
            .iter()
            .any(|c| c.tocadas > 0),
        "deve registrar amostras que tocaram os objetos da cena"
    );

    // 2. Cena com objeto decorativo forçando NaN/infinito:
    //    - soma do vetor == leitura.invalidas == contagem antiga da CPU (dentro de 10%).
    //    - o objeto decorativo defeituoso concentra as amostras inválidas (>= 64).
    let mut cena_nan = cornell_de_teste();
    let id_decoracao = adicionar_decoracao_emissiva(&mut cena_nan, f32::INFINITY);
    let bvh_nan = montar(&cena_nan, None, &opcoes_bvh()).expect("monta nan");
    let fontes_nan = FontesDeLuz::de_opcoes(&opcoes_r, bvh_nan.origem, 256);

    const N: u32 = 16;
    let ctx_cpu = ContextoDoCaminho::novo(
        &bvh_nan,
        &fontes_nan,
        &camera,
        L,
        A,
        OpcoesCaminho::default(),
    )
    .expect("ctx cpu");
    let mut acc_cpu = Acumulador::novo(L, A, false);
    acumular(&ctx_cpu, &mut acc_cpu, N, 0, &|| false);
    let da_cpu = acc_cpu.amostras_invalidas();

    let leitura_nan = renderizar_gpu(
        caminho,
        aberto,
        &bvh_nan,
        &fontes_nan,
        &camera,
        N,
        OpcoesCaminho::default(),
    );
    let soma_nan: u32 = leitura_nan
        .contadores_por_objeto
        .iter()
        .map(|c| c.invalidas)
        .sum();
    assert_eq!(soma_nan, leitura_nan.invalidas);
    assert_eq!(soma_nan, leitura_nan.total_invalidas());
    assert!(
        leitura_nan.invalidas >= 64,
        "esperado >= 64 inválidas, obteve {}",
        leitura_nan.invalidas
    );
    let (g, c) = (f64::from(leitura_nan.invalidas), da_cpu as f64);
    assert!(
        (g - c).abs() <= 0.1 * c.max(1.0),
        "soma do vetor GPU ({g}) deve bater com contagem antiga CPU ({c})"
    );

    let cont_decor = leitura_nan.contadores_por_objeto[id_decoracao as usize];
    assert!(
        cont_decor.invalidas >= 64,
        "objeto decorativo defeituoso (id {id_decoracao}) deveria concentrar as inválidas: {cont_decor:?}"
    );
    assert!(
        cont_decor.tocadas > 0,
        "objeto decorativo defeituoso deveria registrar amostras tocadas"
    );
    // Outros objetos (chapas/paredes) não devem ser culpados pelo NaN do bloco.
    for (id, cont) in leitura_nan.contadores_por_objeto.iter().enumerate() {
        if id != 0 && id as u32 != id_decoracao {
            assert_eq!(
                cont.invalidas, 0,
                "objeto sadio {id} não deveria ter amostras inválidas: {cont:?}"
            );
        }
    }
}

#[test]
fn brilho_anomalo_acima_de_1e9_e_contado_no_objeto_causador() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let opcoes_r = opcoes_do_cornell(QualidadeRealista::default());
    let camera = camera_do_cornell();

    let mut cena = cornell_de_teste();
    // 5e9 > 1e9 (10× o teto padrão 1e8), cortado no 2º rebatimento.
    let id_decoracao = adicionar_decoracao_emissiva(&mut cena, 5.0e9);
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&opcoes_r, bvh.origem, 256);

    let leitura = renderizar_gpu(
        caminho,
        aberto,
        &bvh,
        &fontes,
        &camera,
        16,
        OpcoesCaminho::default(),
    );
    assert_eq!(
        leitura.invalidas, 0,
        "brilho anômalo finito cortado pelo teto não vira NaN"
    );
    let cont_decor = leitura.contadores_por_objeto[id_decoracao as usize];
    assert!(
        cont_decor.brilho_anomalo >= 64,
        "esperado >= 64 ocorrências de brilho anômalo no bloco (id {id_decoracao}), obteve {cont_decor:?}"
    );
}

#[test]
fn imagem_refeita_sem_suspeito_e_igual_a_cena_sem_o_objeto() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let opcoes_r = opcoes_do_cornell(QualidadeRealista::default());
    let camera = camera_do_cornell();

    // Cena de referência: nunca teve o objeto defeituoso.
    let cena_sem = cornell_de_teste();
    let bvh_sem = montar(&cena_sem, None, &opcoes_bvh()).expect("monta sem");
    let fontes_sem = FontesDeLuz::de_opcoes(&opcoes_r, bvh_sem.origem, 256);
    let img_sem = renderizar_gpu(
        caminho,
        aberto,
        &bvh_sem,
        &fontes_sem,
        &camera,
        16,
        OpcoesCaminho::default(),
    );

    // Cena com o objeto defeituoso, mas excluído da BVH via `montar_sem_objetos`.
    let mut cena_com = cornell_de_teste();
    let id_decoracao = adicionar_decoracao_emissiva(&mut cena_com, f32::INFINITY);
    let excluidos = BTreeSet::from([id_decoracao]);
    let bvh_excluido =
        montar_sem_objetos(&cena_com, None, &opcoes_bvh(), &excluidos).expect("monta excluido");
    let fontes_excluido = FontesDeLuz::de_opcoes(&opcoes_r, bvh_excluido.origem, 256);
    let img_excluido = renderizar_gpu(
        caminho,
        aberto,
        &bvh_excluido,
        &fontes_excluido,
        &camera,
        16,
        OpcoesCaminho::default(),
    );

    assert_eq!(img_excluido.invalidas, 0);
    assert_eq!(img_sem.invalidas, 0);

    let m_sem = img_sem.media_indireta();
    let m_exc = img_excluido.media_indireta();
    assert_eq!(m_sem.len(), m_exc.len());
    let mut max_diff = 0.0f32;
    for (a, b) in m_sem.iter().zip(&m_exc) {
        assert!(a.is_finite() && b.is_finite());
        max_diff = max_diff.max((a - b).abs());
    }
    assert!(
        max_diff < 1e-3,
        "imagem sem o suspeito deveria bater com a cena sem o objeto (max_diff = {max_diff})"
    );
}

#[test]
fn leitura_assincrona_a_cada_16_passadas_devolve_contadores_sem_travar() {
    let (_g, aberto, caminho) = precisa_de_compute!();
    let opcoes_r = opcoes_do_cornell(QualidadeRealista::default());
    let camera = camera_do_cornell();

    let mut cena = cornell_de_teste();
    let id_decoracao = adicionar_decoracao_emissiva(&mut cena, f32::INFINITY);
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(&opcoes_r, bvh.origem, 256);

    let limites = LimitesDeEnvio::do_dispositivo(&aberto.dispositivo);
    let bvh_gpu = BvhNaGpu::enviar(&aberto.dispositivo, &bvh, limites).expect("enviar BVH");
    let fontes_gpu = FontesNaGpu::enviar(&aberto.dispositivo, &fontes).expect("enviar fontes");
    let mut acc = AcumuladorGpu::novo_com_objetos(
        &aberto.dispositivo,
        L,
        A,
        bvh_gpu.maior_id_objeto,
        limites,
    )
    .expect("acumulador");
    let cfg = ConfigGpu {
        largura: L,
        altura: A,
        opcoes: OpcoesCaminho::default(),
        demodular: false,
    };

    // Antes de 16 passadas não dispara leitura.
    caminho
        .acumular(
            &bvh_gpu,
            &fontes_gpu,
            &mut acc,
            &cfg,
            &Primario::Camera(&camera),
            PASSADAS_ENTRE_LEITURAS_FUSIVEL - 1,
        )
        .expect("acumular 15");
    acc.disparar_leitura_assincrona_se_hora(&aberto.dispositivo, &aberto.fila);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    assert!(acc.coletar_leitura_assincrona().is_none());

    // Ao completar 16 passadas, dispara e coleta a leitura assíncrona.
    caminho
        .acumular(
            &bvh_gpu,
            &fontes_gpu,
            &mut acc,
            &cfg,
            &Primario::Camera(&camera),
            1,
        )
        .expect("acumular +1");
    acc.disparar_leitura_assincrona_se_hora(&aberto.dispositivo, &aberto.fila);
    let _ = aberto
        .dispositivo
        .poll(wgpu_::PollType::wait_indefinitely());
    let leitura = acc
        .coletar_leitura_assincrona()
        .expect("deve coletar leitura após 16 passadas");
    assert_eq!(leitura.amostras, PASSADAS_ENTRE_LEITURAS_FUSIVEL);
    assert_eq!(acc.total_invalidas(), leitura.total_invalidas);
    assert!(leitura.contadores[id_decoracao as usize].invalidas >= 64);
}
