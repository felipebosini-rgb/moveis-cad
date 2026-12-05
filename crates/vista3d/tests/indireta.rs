//! Testes da luz indireta (fase B, PR B1): a BVH e o caminho de luz de referência da CPU. Não usam
//! GPU. A cozinha de teste e a caixa de Cornell são as cenas de conferência física.

use std::sync::atomic::{AtomicU32, Ordering};

use modelo::{Id, Transformacao};
use vista3d::exemplos::{
    APARENCIA_BRANCA, apartamento_com, camera_da_cozinha, camera_do_cornell, cornell_com,
    cornell_de_teste, cozinha_de_teste, opcoes_da_cozinha, opcoes_do_cornell,
};
use vista3d::realista::QualidadeRealista;
use vista3d::realista::indireta::acumulador::{Acumulador, acumular, gravar_png};
use vista3d::realista::indireta::{
    BvhPlana, ContextoDoCaminho, FontesDeLuz, OpcoesBvh, OpcoesCaminho, QualidadeBvh, TabelaDoCeu,
    montar,
};
use vista3d::{Aparencia, CameraVista, CenaVista, MalhaMundo, Projecao, ReferenciaObjeto};

/// Gerador congruencial fixo (os testes não dependem de sorte).
struct Lcg(u64);

impl Lcg {
    fn proximo(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.proximo()
    }
}

fn opcoes_bvh() -> OpcoesBvh {
    OpcoesBvh {
        tolerancia_de_nivel_mm: None,
        ..OpcoesBvh::default()
    }
}

/// Raios aleatórios dentro da caixa da BVH: BVH contra força bruta.
fn conferir_contra_forca_bruta(bvh: &BvhPlana, raios: usize, semente: u64) -> usize {
    let mut r = Lcg(semente);
    let (mn, mx) = (bvh.caixa.min, bvh.caixa.max);
    let mut acertos = 0;
    for _ in 0..raios {
        let o = bvh.para_a_bvh([
            r.entre(mn[0], mx[0]),
            r.entre(mn[1], mx[1]),
            r.entre(mn[2], mx[2]),
        ]);
        let d = {
            let v = [
                r.entre(-1.0, 1.0) as f32,
                r.entre(-1.0, 1.0) as f32,
                r.entre(-1.0, 1.0) as f32,
            ];
            let c = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
            [v[0] / c, v[1] / c, v[2] / c]
        };
        let t_max = if r.proximo() < 0.5 {
            1e30
        } else {
            r.entre(50.0, 3000.0) as f32
        };
        let a = bvh.interseccao(o, d, t_max);
        let b = bvh.forca_bruta(o, d, t_max);
        match (a, b) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                acertos += 1;
                assert!(
                    (a.t - b.t).abs() <= 1e-4 * b.t.max(1.0),
                    "BVH {a:?} contra força bruta {b:?}"
                );
            }
            (a, b) => panic!("BVH {a:?} contra força bruta {b:?}"),
        }
        assert_eq!(bvh.ocluido(o, d, t_max), b.is_some());
    }
    acertos
}

#[test]
fn bvh_da_cozinha_confere_com_a_forca_bruta() {
    let cena = cozinha_de_teste();
    for qualidade in [QualidadeBvh::Rapida, QualidadeBvh::Media] {
        let bvh = montar(
            &cena,
            None,
            &OpcoesBvh {
                qualidade,
                ..opcoes_bvh()
            },
        )
        .expect("monta");
        bvh.validar().expect("estrutura");
        // O vidro do forno (12 triângulos) fica de fora.
        assert_eq!(bvh.estatisticas.triangulos_de_vidro, 12);
        assert_eq!(
            bvh.estatisticas.triangulos + 12,
            cena.objetos
                .iter()
                .map(|o| o.malha.triangulos.len())
                .sum::<usize>()
        );
        let acertos = conferir_contra_forca_bruta(&bvh, 3000, 11);
        assert!(
            acertos > 1500,
            "{acertos}: boa parte dos raios de dentro da cozinha acerta"
        );
    }
}

#[test]
fn bvh_da_cozinha_acerta_o_que_a_camera_ve() {
    // Os raios da câmera: a BVH e a força bruta concordam em todos os pixels de uma grade.
    let cena = cozinha_de_teste();
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let camera = camera_da_cozinha();
    let g = vista3d::realista::indireta::GeradorDeRaios::novo(&camera, 64, 36, bvh.origem)
        .expect("inversa");
    let mut acertos = 0;
    for y in 0..36 {
        for x in 0..64 {
            let (o, d) = g
                .raio(f64::from(x) + 0.5, f64::from(y) + 0.5)
                .expect("raio");
            let a = bvh.interseccao(o, d, 1e30);
            let b = bvh.forca_bruta(o, d, 1e30);
            assert_eq!(a.is_some(), b.is_some(), "pixel {x},{y}");
            if let (Some(a), Some(b)) = (a, b) {
                acertos += 1;
                assert!((a.t - b.t).abs() <= 1e-4 * b.t.max(1.0));
            }
        }
    }
    assert_eq!(
        acertos,
        64 * 36,
        "a câmera da cozinha só vê o ambiente fechado"
    );
}

#[test]
fn bvh_do_apartamento_pequeno_confere_e_usa_niveis_de_detalhe() {
    use vista3d::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
    let cena = apartamento_com(12 * 3000);
    let completa = montar(&cena, None, &opcoes_bvh()).expect("monta");
    completa.validar().expect("estrutura");
    let acertos = conferir_contra_forca_bruta(&completa, 1500, 3);
    assert!(acertos > 500, "{acertos}");
    // Com níveis de detalhe das decorações: menos triângulos, mesma caixa aproximada.
    let config = ConfigNiveis {
        triangulos_minimos: 2000,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let niveis = NiveisDaCena::gerar(&cena, &CacheDeNiveis::novo(), &config);
    assert!(
        niveis.objetos_com_niveis() > 0,
        "a cena de teste gera níveis"
    );
    let grossa = montar(
        &cena,
        Some(&niveis),
        &OpcoesBvh {
            tolerancia_de_nivel_mm: Some(1e9),
            ..OpcoesBvh::default()
        },
    )
    .expect("monta");
    grossa.validar().expect("estrutura");
    assert!(grossa.estatisticas.objetos_em_nivel > 0);
    assert!(
        grossa.estatisticas.triangulos < completa.estatisticas.triangulos,
        "{} contra {}",
        grossa.estatisticas.triangulos,
        completa.estatisticas.triangulos
    );
    // Tolerância zero: nenhum nível serve, vale a malha completa.
    let fina = montar(
        &cena,
        Some(&niveis),
        &OpcoesBvh {
            tolerancia_de_nivel_mm: Some(0.0),
            ..OpcoesBvh::default()
        },
    )
    .expect("monta");
    assert_eq!(
        fina.estatisticas.triangulos,
        completa.estatisticas.triangulos
    );
    assert_eq!(fina.estatisticas.objetos_em_nivel, 0);
}

/// O contexto da cozinha de teste (às 10 h, como a cena de conferência física).
fn cozinha_pronta(cena: &CenaVista, hora: f64) -> (BvhPlana, FontesDeLuz) {
    let bvh = montar(cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(
        &opcoes_da_cozinha(hora, QualidadeRealista::navegacao()),
        bvh.origem,
        128,
    );
    (bvh, fontes)
}

fn contexto<'a>(
    bvh: &'a BvhPlana,
    fontes: &'a FontesDeLuz,
    camera: &CameraVista,
    largura: u32,
    altura: u32,
    opcoes: OpcoesCaminho,
) -> ContextoDoCaminho<'a> {
    ContextoDoCaminho::novo(bvh, fontes, camera, largura, altura, opcoes).expect("câmera")
}

#[test]
fn a_imagem_nao_depende_do_numero_de_threads_nem_de_repetir() {
    let (bvh, fontes) = cozinha_pronta(&cozinha_de_teste(), 15.5);
    let opcoes = OpcoesCaminho {
        com_direta: true,
        ..OpcoesCaminho::default()
    };
    let ctx = contexto(&bvh, &fontes, &camera_da_cozinha(), 48, 27, opcoes);
    let rodar = |fios: usize| {
        let mut a = Acumulador::novo(48, 27, true);
        let n = acumular(&ctx, &mut a, 6, fios, &|| false);
        assert_eq!(n, 6);
        assert_eq!(a.amostras(), 6);
        a
    };
    let um = rodar(1);
    let quatro = rodar(4);
    let sete = rodar(7);
    assert_eq!(um, quatro, "1 e 4 threads");
    assert_eq!(um, sete, "1 e 7 threads");
    assert_eq!(um, rodar(1), "repetido");
    assert!(
        um.soma_indireta().iter().any(|p| p[0] > 0.0),
        "a imagem não é vazia"
    );
    // Continuar dá o mesmo que fazer tudo de uma vez.
    let mut em_duas = Acumulador::novo(48, 27, true);
    acumular(&ctx, &mut em_duas, 2, 3, &|| false);
    acumular(&ctx, &mut em_duas, 4, 2, &|| false);
    assert_eq!(em_duas, um, "2 + 4 amostras contra 6 de uma vez");
}

#[test]
fn cancelar_no_meio_deixa_o_acumulador_consistente() {
    let (bvh, fontes) = cozinha_pronta(&cozinha_de_teste(), 15.5);
    let ctx = contexto(
        &bvh,
        &fontes,
        &camera_da_cozinha(),
        32,
        18,
        OpcoesCaminho::default(),
    );
    // Para depois de um número de conferências: algumas faixas da terceira passada já foram
    // calculadas, mas a passada incompleta é descartada.
    let conferencias = AtomicU32::new(0);
    let mut a = Acumulador::novo(32, 18, false);
    let feitas = acumular(&ctx, &mut a, 10, 1, &|| {
        conferencias.fetch_add(1, Ordering::SeqCst) >= 12
    });
    assert!(feitas < 10, "{feitas}");
    assert_eq!(a.amostras(), feitas);
    // O que ficou é exatamente o de ter pedido `feitas` amostras sem cancelar.
    let mut b = Acumulador::novo(32, 18, false);
    acumular(&ctx, &mut b, feitas, 1, &|| false);
    assert_eq!(a, b);
    // E dá para continuar depois.
    acumular(&ctx, &mut a, 2, 2, &|| false);
    let mut c = Acumulador::novo(32, 18, false);
    acumular(&ctx, &mut c, feitas + 2, 3, &|| false);
    assert_eq!(a, c);
    // Cancelado antes de começar: nada entra.
    let mut d = Acumulador::novo(32, 18, false);
    assert_eq!(acumular(&ctx, &mut d, 5, 4, &|| true), 0);
    assert_eq!(d.amostras(), 0);
}

fn rmse(a: &[[f32; 3]], b: &[[f32; 3]]) -> f64 {
    let soma: f64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| (0..3).map(|c| f64::from(x[c] - y[c]).powi(2)).sum::<f64>())
        .sum();
    (soma / (a.len() * 3) as f64).sqrt()
}

#[test]
fn o_erro_cai_ao_subir_as_amostras() {
    let cena = cornell_de_teste();
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::de_opcoes(
        &opcoes_do_cornell(QualidadeRealista::navegacao()),
        bvh.origem,
        64,
    );
    let (l, a) = (24u32, 14u32);
    let ctx = contexto(
        &bvh,
        &fontes,
        &camera_do_cornell(),
        l,
        a,
        OpcoesCaminho::default(),
    );
    // A referência: muitas amostras, numa faixa de índices que as outras imagens não usam.
    let mut referencia = Acumulador::novo(l, a, false).a_partir_da_amostra(100_000);
    acumular(&ctx, &mut referencia, 1024, 0, &|| false);
    let ref_img = referencia.imagem_indireta();
    let mut erros = Vec::new();
    let mut ruidos = Vec::new();
    for n in [4u32, 16, 64] {
        let mut x = Acumulador::novo(l, a, false);
        acumular(&ctx, &mut x, n, 0, &|| false);
        erros.push(rmse(&x.imagem_indireta(), &ref_img));
        // A variância entre metades independentes: RMS(A − B) / √2 é o erro padrão da média de n.
        let mut y = Acumulador::novo(l, a, false).a_partir_da_amostra(1_000);
        acumular(&ctx, &mut y, n, 0, &|| false);
        ruidos.push(rmse(&x.imagem_indireta(), &y.imagem_indireta()) / std::f64::consts::SQRT_2);
    }
    for w in erros.windows(2) {
        assert!(
            w[1] < 0.75 * w[0],
            "o RMSE não cai ao subir as amostras: {erros:?}"
        );
    }
    for w in ruidos.windows(2) {
        assert!(
            w[1] < 0.75 * w[0],
            "o ruído não cai ao subir as amostras: {ruidos:?}"
        );
    }
    // Quatro vezes as amostras, a metade do ruído (± 25 %).
    let razao = ruidos[0] / ruidos[1];
    assert!(
        (1.5..2.6).contains(&razao),
        "4x as amostras deveria dar ~2x menos ruído: {ruidos:?}"
    );
    // O erro de 64 amostras contra a referência é consistente com o ruído medido entre metades.
    assert!(erros[2] < 3.0 * ruidos[2], "{erros:?} {ruidos:?}");
}

/// Razão entre dois canais da radiância indireta num ponto.
fn indireta_em(ctx: &ContextoDoCaminho<'_>, p: [f64; 3], n: [f32; 3], amostras: u32) -> [f32; 3] {
    ctx.amostrar_ponto(p, n, n, [0.8; 3], 0.9, 0.0, amostras)
        .indireta
}

#[test]
fn cornell_a_parede_branca_pega_a_tinta_da_vizinha_colorida() {
    let camera = camera_do_cornell();
    let opcoes = opcoes_do_cornell(QualidadeRealista::navegacao());
    let medir = |cena: &CenaVista| {
        let bvh = montar(cena, None, &opcoes_bvh()).expect("monta");
        let fontes = FontesDeLuz::de_opcoes(&opcoes, bvh.origem, 64);
        let ctx = contexto(&bvh, &fontes, &camera, 8, 8, OpcoesCaminho::default());
        // A parede do fundo (branca), perto da vermelha (x = 150) e perto da verde (x = 1850).
        let perto_do_vermelho =
            indireta_em(&ctx, [150.0, 1999.0, 1000.0], [0.0, -1.0, 0.0], 30_000);
        let perto_do_verde = indireta_em(&ctx, [1850.0, 1999.0, 1000.0], [0.0, -1.0, 0.0], 30_000);
        (perto_do_vermelho, perto_do_verde)
    };
    let (vermelho, verde) = medir(&cornell_de_teste());
    // Controle: com as duas paredes brancas. A lâmpada é de 4000 K (quente), então a razão R/G do
    // branco não é 1: a tinta se mede contra o controle, ponto a ponto.
    let (b1, b2) = medir(&cornell_com(APARENCIA_BRANCA, APARENCIA_BRANCA));
    let r_g = |c: [f32; 3]| c[0] / c[1];
    assert!(
        (r_g(b1) / r_g(b2) - 1.0).abs() < 0.03,
        "o controle é simétrico: {} contra {}",
        r_g(b1),
        r_g(b2)
    );
    // Perto da parede vermelha a branca fica mais avermelhada; perto da verde, mais esverdeada.
    assert!(
        r_g(vermelho) > 1.2 * r_g(b1),
        "perto do vermelho R/G = {}, controle {}",
        r_g(vermelho),
        r_g(b1)
    );
    assert!(
        r_g(verde) < 0.85 * r_g(b2),
        "perto do verde R/G = {}, controle {}",
        r_g(verde),
        r_g(b2)
    );
    // A luz que a vermelha manda é vermelha: o vermelho sobe e o verde cai em relação ao controle.
    // (O vermelho também cai um pouco, porque o vermelho da parede (0,58) reflete menos que o
    // branco (0,83); o verde e o azul caem muito mais.)
    assert!(
        vermelho[1] < 0.6 * b1[1] && vermelho[2] < 0.6 * b1[2],
        "{vermelho:?} contra {b1:?}"
    );
    assert!(
        verde[0] < 0.6 * b2[0] && verde[2] < 0.6 * b2[2],
        "{verde:?} contra {b2:?}"
    );
}

#[test]
fn cozinha_o_canto_sob_o_armario_e_mais_escuro_que_a_parede_aberta() {
    let (bvh, fontes) = cozinha_pronta(&cozinha_de_teste(), 10.0);
    let ctx = contexto(
        &bvh,
        &fontes,
        &camera_da_cozinha(),
        8,
        8,
        OpcoesCaminho::default(),
    );
    // O azulejo logo abaixo dos armários aéreos (a 50 mm da parte de baixo) e uma parede aberta, a da
    // direita, na mesma altura, no meio da cozinha. Mesmo material (cor 0,8, rugosidade 0,9) nos dois.
    let sob_o_armario = indireta_em(&ctx, [2000.0, 3388.0, 1400.0], [0.0, -1.0, 0.0], 20_000);
    let aberta = indireta_em(&ctx, [4199.0, 1200.0, 1400.0], [-1.0, 0.0, 0.0], 20_000);
    let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    assert!(
        lum(sob_o_armario) < 0.85 * lum(aberta),
        "sob o armário {:.1}, parede aberta {:.1} cd/m²",
        lum(sob_o_armario),
        lum(aberta)
    );
    assert!(
        lum(sob_o_armario) > 0.1 * lum(aberta),
        "escuro, mas não preto"
    );
}

#[test]
fn cozinha_a_parede_ao_lado_do_painel_de_carvalho_pega_a_cor_dele() {
    let ponto = [4199.0, 3100.0, 1000.0];
    let normal = [-1.0, 0.0, 0.0];
    let medir = |cena: &CenaVista| {
        let (bvh, fontes) = cozinha_pronta(cena, 10.0);
        let ctx = contexto(
            &bvh,
            &fontes,
            &camera_da_cozinha(),
            8,
            8,
            OpcoesCaminho::default(),
        );
        indireta_em(&ctx, ponto, normal, 30_000)
    };
    let real = cozinha_de_teste();
    let com_carvalho = medir(&real);
    // Controle: o mesmo carvalho trocado por um cinza da mesma luminância.
    let mut cinza = real.clone();
    let lum_srgb = |c: [u8; 4]| {
        let l = |v: u8| {
            let x = f64::from(v) / 255.0;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
    };
    let mut trocou = 0;
    for a in &mut cinza.aparencias {
        if a.nome == "Carvalho" {
            let y = lum_srgb(a.cor_base);
            let v = (if y <= 0.003_130_8 {
                y * 12.92
            } else {
                1.055 * y.powf(1.0 / 2.4) - 0.055
            } * 255.0)
                .round() as u8;
            a.cor_base = [v, v, v, 255];
            a.textura_cor = None;
            trocou += 1;
        }
    }
    assert_eq!(trocou, 1);
    let com_cinza = medir(&cinza);
    // A razão vermelho/azul sobe com o carvalho (laranja) em relação ao cinza.
    let rb = |c: [f32; 3]| c[0] / c[2];
    assert!(
        rb(com_carvalho) > 1.15 * rb(com_cinza),
        "R/B com carvalho {:.3}, com cinza {:.3}",
        rb(com_carvalho),
        rb(com_cinza)
    );
    // E o que muda é a cor, não o brilho de forma absurda.
    let y = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    assert!((y(com_carvalho) / y(com_cinza) - 1.0).abs() < 0.25);
}

/// Um cômodo fechado (caixa de 2 m de lado, paredes de 20 mm por fora) todo de uma aparência só.
fn comodo_fechado(aparencia: Aparencia) -> CenaVista {
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(aparencia);
    let l = 2000.0;
    let e = 20.0;
    let paredes: [([f64; 3], [f64; 3]); 6] = [
        ([-e, -e, -e], [l + e, l + e, 0.0]),
        ([-e, -e, l], [l + e, l + e, l + e]),
        ([-e, -e, -e], [l + e, 0.0, l + e]),
        ([-e, l, -e], [l + e, l + e, l + e]),
        ([-e, 0.0, 0.0], [0.0, l, l]),
        ([l, 0.0, 0.0], [l + e, l, l]),
    ];
    for (i, (mn, mx)) in paredes.iter().enumerate() {
        let malha = MalhaMundo::caixa_orientada(
            &Transformacao::translacao(mn[0], mn[1], mn[2]),
            mx[0] - mn[0],
            mx[1] - mn[1],
            mx[2] - mn[2],
            [255; 4],
        )
        .com_aparencia(id);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("parede {i}"),
            malha,
        );
    }
    cena
}

fn camera_do_comodo() -> CameraVista {
    CameraVista {
        olho: [1000.0, 100.0, 1000.0],
        alvo: [1000.0, 2000.0, 1000.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 70.0,
        },
        perto: 50.0,
        longe: 10_000.0,
    }
}

/// Todas as paredes emitem `emissao` cd/m² e refletem `albedo` (difuso): o "forno".
fn forno(albedo: u8, emissao: f32) -> CenaVista {
    let mut a = Aparencia::opaca("forno", [albedo; 3], 1.0, 0.0);
    a.emissao = [1.0; 3];
    a.intensidade_emissao = emissao;
    comodo_fechado(a)
}

#[test]
fn forno_branco_a_energia_converge_para_a_serie_geometrica_dos_rebatimentos() {
    // Cômodo fechado em que toda superfície emite L_e e reflete ρ (só difuso): a luz indireta
    // com K rebatimentos é L_e · (ρ + ρ² + … + ρᴷ), exatamente.
    let le = 100.0f32;
    for (albedo, rebatimentos) in [(255u8, 3u32), (255, 6), (188, 3), (188, 5)] {
        let rho = {
            let x = f64::from(albedo) / 255.0;
            (((x + 0.055) / 1.055).powf(2.4)) as f32
        };
        let esperado: f32 = (1..=rebatimentos).map(|k| rho.powi(k as i32)).sum::<f32>() * le;
        let cena = forno(albedo, le);
        let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
        let fontes = FontesDeLuz::apagada();
        let ctx = contexto(
            &bvh,
            &fontes,
            &camera_do_comodo(),
            8,
            8,
            OpcoesCaminho {
                rebatimentos,
                so_difuso: true,
                ..OpcoesCaminho::default()
            },
        );
        for (p, n) in [
            ([1000.0, 1999.0, 1000.0], [0.0, -1.0, 0.0]),
            ([300.0, 700.0, 0.5], [0.0, 0.0, 1.0]),
            ([1999.0, 400.0, 1900.0], [-1.0, 0.0, 0.0]),
        ] {
            let m = indireta_em_forno(&ctx, p, n, rho, if albedo == 255 { 200 } else { 60_000 });
            for c in m {
                assert!(
                    (c / esperado - 1.0).abs() < if albedo == 255 { 1e-4 } else { 0.01 },
                    "ρ = {rho}, K = {rebatimentos}: obtido {m:?}, esperado {esperado}"
                );
            }
        }
    }
}

fn indireta_em_forno(
    ctx: &ContextoDoCaminho<'_>,
    p: [f64; 3],
    n: [f32; 3],
    albedo: f32,
    amostras: u32,
) -> [f32; 3] {
    // O albedo do próprio ponto entra como primeiro fator: L = a · L_e · (1 + ρ + … + ρᴷ⁻¹).
    ctx.amostrar_ponto(p, n, n, [albedo; 3], 1.0, 0.0, amostras)
        .indireta
}

#[test]
fn forno_branco_com_a_brdf_completa_a_energia_nao_explode() {
    // Com o lobo especular da fase A (F0 = 0,04, que a fase A não tira do difuso) cada rebatimento
    // soma um pouco mais de 1: o limite é ρ_efetivo ≤ 1,1, e nenhum pixel pode ser NaN ou infinito.
    let le = 100.0f32;
    let cena = forno(255, le);
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::apagada();
    let ctx = contexto(
        &bvh,
        &fontes,
        &camera_do_comodo(),
        32,
        18,
        OpcoesCaminho::default(),
    );
    let mut acc = Acumulador::novo(32, 18, false);
    acumular(&ctx, &mut acc, 16, 0, &|| false);
    let img = acc.imagem_indireta();
    let mut soma = 0.0f64;
    for p in &img {
        for &c in p {
            assert!(c.is_finite() && c >= 0.0, "{p:?}");
            soma += f64::from(c);
        }
    }
    let media = soma / (img.len() * 3) as f64;
    // Com ρ = 1 e só difuso daria 3 · L_e = 300; com o especular, um pouco mais, nunca o dobro.
    assert!(media > 295.0 && media < 345.0, "média {media}");
    let maior = img.iter().flatten().copied().fold(0.0f32, f32::max);
    assert!(maior < 600.0, "o maior pixel: {maior}");
}

/// Um piso branco grande, um cubo branco e uma parede baixa, ao ar livre (só o céu).
fn objetos_ao_ar_livre() -> CenaVista {
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(Aparencia::opaca("branco", [255, 255, 255], 1.0, 0.0));
    let mut caixa = |nome: &str, mn: [f64; 3], mx: [f64; 3]| {
        let malha = MalhaMundo::caixa_orientada(
            &Transformacao::translacao(mn[0], mn[1], mn[2]),
            mx[0] - mn[0],
            mx[1] - mn[1],
            mx[2] - mn[2],
            [255; 4],
        )
        .com_aparencia(id);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.to_string(),
            malha,
        );
    };
    caixa(
        "piso",
        [-20_000.0, -20_000.0, -50.0],
        [20_000.0, 20_000.0, 0.0],
    );
    caixa("cubo", [400.0, 600.0, 0.0], [900.0, 1100.0, 500.0]);
    caixa("parede", [-300.0, 900.0, 0.0], [300.0, 1000.0, 800.0]);
    cena
}

#[test]
fn forno_branco_do_ceu_a_radiancia_nunca_passa_da_do_ceu_e_chega_perto() {
    // Sob um céu uniforme de radiância L_s, uma superfície branca difusa (ρ = 1) cercada de outras
    // iguais devolve, com infinitos rebatimentos, exatamente L_s. Com K rebatimentos é L_s vezes a
    // fração dos caminhos que escapam em K + 1 raios: nunca mais que L_s.
    let ceu = 1000.0f32;
    let cena = objetos_ao_ar_livre();
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([ceu; 3]),
        ..FontesDeLuz::apagada()
    };
    // Pontos de um piso branco (ρ = 1): aberto, ao pé do cubo e no vão estreito entre o cubo e a
    // parede baixa. Radiância total = direta (o céu visto do ponto) + indireta.
    let pontos: [([f64; 3], [f32; 3]); 4] = [
        ([-5000.0, -5000.0, 0.0], [0.0, 0.0, 1.0]),
        ([650.0, 850.0, 500.0], [0.0, 0.0, 1.0]),
        ([650.0, 450.0, 0.0], [0.0, 0.0, 1.0]),
        ([350.0, 950.0, 0.0], [0.0, 0.0, 1.0]),
    ];
    let mut anterior = [0.0f32; 4];
    for rebatimentos in [1u32, 3, 8] {
        let ctx = contexto(
            &bvh,
            &fontes,
            &camera_do_comodo(),
            8,
            8,
            OpcoesCaminho {
                rebatimentos,
                so_difuso: true,
                com_direta: true,
                ..OpcoesCaminho::default()
            },
        );
        for (i, (p, n)) in pontos.iter().enumerate() {
            let a = ctx.amostrar_ponto(*p, *n, *n, [1.0; 3], 1.0, 0.0, 4000);
            let total = a.direta[1] + a.indireta[1];
            assert!(
                total <= ceu * 1.0005,
                "ponto {i}, K = {rebatimentos}: {total} passa de {ceu}"
            );
            assert!(
                total >= anterior[i] - 0.002 * ceu,
                "ponto {i}: mais rebatimentos não podem escurecer ({total} < {})",
                anterior[i]
            );
            anterior[i] = total;
            if i == 0 {
                // O ponto aberto vê o céu inteiro: a radiância é exatamente a do céu.
                assert!((total / ceu - 1.0).abs() < 1e-3, "ponto aberto: {total}");
            }
        }
        if rebatimentos == 8 {
            // Ao pé do cubo (meio céu, meio cubo branco) quase tudo escapa em poucos rebatimentos;
            // no vão estreito sobra um pouco de escuro, mas bem menos que com um rebatimento.
            assert!(anterior[1] > 0.99 * ceu, "topo do cubo: {}", anterior[1]);
            assert!(anterior[2] > 0.985 * ceu, "pé do cubo: {}", anterior[2]);
            assert!(anterior[3] > 0.55 * ceu, "vão: {}", anterior[3]);
        }
        if rebatimentos == 1 {
            assert!(
                anterior[3] < 0.9 * ceu,
                "o vão com um rebatimento é escuro: {}",
                anterior[3]
            );
        }
    }
}

/// Grava os PNG da cozinha e da caixa de Cornell (direta + indireta da CPU, só indireta) em
/// `$PASTA_PNG` (padrão: `target/indireta-png`). Para olhar:
/// `cargo test -p vista3d --features exemplos --test indireta -- --ignored gravar_os_png`.
#[test]
#[ignore = "grava arquivos; serve para olhar o resultado"]
fn gravar_os_png() {
    let pasta = std::env::var_os("PASTA_PNG")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("../../target/indireta-png"));
    std::fs::create_dir_all(&pasta).expect("pasta");
    let (l, a) = (320u32, 180u32);
    let cenas = [
        (
            "cozinha",
            cozinha_de_teste(),
            camera_da_cozinha(),
            opcoes_da_cozinha(10.0, QualidadeRealista::navegacao()),
        ),
        (
            "cornell",
            cornell_de_teste(),
            camera_do_cornell(),
            opcoes_do_cornell(QualidadeRealista::navegacao()),
        ),
    ];
    for (nome, cena, camera, opcoes) in cenas {
        let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
        let fontes = FontesDeLuz::de_opcoes(&opcoes, bvh.origem, 128);
        let ctx = contexto(
            &bvh,
            &fontes,
            &camera,
            l,
            a,
            OpcoesCaminho {
                com_direta: true,
                ..OpcoesCaminho::default()
            },
        );
        let mut acc = Acumulador::novo(l, a, true);
        acumular(&ctx, &mut acc, 64, 0, &|| false);
        let ev = opcoes.exposicao_ev;
        let soma = acc.imagem_soma().expect("com direta");
        for (sufixo, img) in [("soma", soma), ("indireta", acc.imagem_indireta())] {
            let arquivo = pasta.join(format!("{nome}-{sufixo}.png"));
            gravar_png(&arquivo, l, a, &img, ev).expect("grava");
            assert!(arquivo.metadata().expect("existe").len() > 500);
        }
    }
}
