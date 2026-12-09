//! Testes da luz indireta (fase B, PR B1): a BVH e o caminho de luz de referência da CPU. Não usam
//! GPU. A cozinha de teste e a caixa de Cornell são as cenas de conferência física.

use std::sync::atomic::{AtomicU32, Ordering};

use modelo::{Id, Transformacao};
use vista3d::exemplos::{
    APARENCIA_BRANCA, apartamento_com, camera_da_cozinha, camera_do_cornell, cornell_com,
    cornell_de_teste, cozinha_de_teste, luzes_da_cozinha, opcoes_da_cozinha,
    opcoes_da_cozinha_noite, opcoes_do_cornell,
};
use vista3d::realista::indireta::acumulador::{Acumulador, acumular, gravar_png};
use vista3d::realista::indireta::{
    BvhPlana, ContextoDoCaminho, FontesDeLuz, OpcoesBvh, OpcoesCaminho, QualidadeBvh, SolPlano,
    TabelaDoCeu, montar,
};
use vista3d::realista::{Luz, OpcoesRealista, QualidadeRealista};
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
        // O vidro do forno (12 triângulos) está na BVH, marcado (B3b).
        assert_eq!(bvh.estatisticas.triangulos_de_vidro, 12);
        assert_eq!(
            bvh.estatisticas.triangulos,
            cena.objetos
                .iter()
                .map(|o| o.malha.triangulos.len())
                .sum::<usize>()
        );
        assert_eq!(
            (0..bvh.triangulos.len() as u32)
                .filter(|&k| bvh.e_vidro(k))
                .count(),
            12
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
    // (0,85 antes do B3b; com o difuso a `1 − F(n·v)` o reflexo neutro do especular pesa um pouco
    // mais e a tinta da vizinha diluiu: 0,862 medido. Continua longe do 1,0 de "sem tinta".)
    assert!(
        r_g(verde) < 0.9 * r_g(b2),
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
    // Com o lobo especular (F0 = 0,04) e o difuso a `1 − F(n·v)` (B3b: conservação de energia) cada
    // rebatimento soma no máximo 1, e nenhum pixel pode ser NaN ou infinito.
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
    // Com ρ = 1 e só difuso daria 3 · L_e = 300. Antes do B3b o especular somava um pouco mais
    // (295 a 345, média de ~320); com o difuso a `1 − F(n·v)` o albedo direcional é ≤ 1 e a soma de
    // três rebatimentos nunca passa de 3 · L_e (273,8 medido: o GGX de rugosidade 0,6 perde um pouco
    // de energia por espalhamento múltiplo).
    assert!(media > 250.0 && media < 305.0, "média {media}");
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
    // parede baixa. Radiância total = o céu que o ponto vê direto (`ceu_visivel`) + indireta.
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
                ..OpcoesCaminho::default()
            },
        );
        for (i, (p, n)) in pontos.iter().enumerate() {
            let a = ctx.amostrar_ponto(*p, *n, *n, [1.0; 3], 1.0, 0.0, 4000);
            let total = a.ceu_visivel[1] + a.indireta[1];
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

// ---------------------------------------------------------------------------------------------
// O1: raios hostis (paralelos a eixo, com a origem nos planos das caixas)
// ---------------------------------------------------------------------------------------------

/// O cômodo fechado da revisão, com uma caixa dentro (todas as bordas alinhadas aos eixos).
fn comodo_com_caixa() -> CenaVista {
    let mut cena = comodo_fechado(Aparencia::opaca("b", [200; 3], 0.9, 0.0));
    let id = 1;
    let malha = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(500.0, 500.0, 0.0),
        500.0,
        500.0,
        500.0,
        [255; 4],
    )
    .com_aparencia(id);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "caixa".into(),
        malha,
    );
    cena
}

/// Um acerto que a **geometria exata** não confirma: o raio passa fora do triângulo (baricêntricas
/// recalculadas em `f64`) ou o `t` exato fica depois do `t_max`. O Möller-Trumbore em `f32` erra
/// perto das arestas e dos vértices (o `u` e o `v` em `f32` erram na 5ª casa), então a força bruta
/// pode "acertar" um raio que passa uns micrômetros fora do triângulo, e a BVH, cuja caixa é
/// geometria exata e inflada, está certa em descartá-lo. Classificar pelo `u, v` em `f32` do próprio
/// acerto repetiria o erro que se quer descontar.
fn na_folga(
    bvh: &BvhPlana,
    a: &vista3d::realista::indireta::Acerto,
    o: [f32; 3],
    d: [f32; 3],
    t_max: f32,
) -> bool {
    let v = |x: [f32; 3]| x.map(f64::from);
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cruz = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let ponto = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let tri = &bvh.triangulos[a.triangulo as usize];
    let (v0, e1, e2) = (v(tri.v0), v(tri.e1), v(tri.e2));
    let (o, d) = (v(o), v(d));
    let p = cruz(d, e2);
    let det = ponto(e1, p);
    if det == 0.0 {
        return true;
    }
    let s = sub(o, v0);
    let u = ponto(s, p) / det;
    let q = cruz(s, e1);
    let w = ponto(d, q) / det;
    let t = ponto(e2, q) / det;
    if u < 0.0 || w < 0.0 || u + w > 1.0 {
        return true;
    }
    // Dentro do triângulo, mas com o `t` exato logo depois do `t_max`: o `t` em `f32` do
    // Möller-Trumbore erra para menos, e o erro cresce com `1 / cos` do ângulo entre o raio e a
    // normal (raio rasante), de modo que um `t_max` colado no acerto (1 ulp depois) cai do outro
    // lado do `t` exato. Só se tolera até ~16 épsilons de `f32` por `1 / cos`.
    let n = cruz(e1, e2);
    let cos = (ponto(d, n) / ponto(n, n).sqrt()).abs() / ponto(d, d).sqrt();
    let t_max = f64::from(t_max);
    t > t_max && t - t_max <= 1e-6 * t / cos.max(1e-9)
}

/// Compara a BVH com a força bruta num raio (e no raio de sombra). `true` se há acerto.
fn comparar(bvh: &BvhPlana, o: [f32; 3], d: [f32; 3], t_max: f32, ruins: &mut Vec<String>) -> bool {
    let a = bvh.interseccao(o, d, t_max);
    let b = bvh.forca_bruta(o, d, t_max);
    let ok = match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            (a.t - b.t).abs() <= 1e-5 * b.t.max(1.0)
                // Os dois acertam triângulos diferentes porque um deles é falso em `f64`.
                || na_folga(bvh, &a, o, d, t_max)
                || na_folga(bvh, &b, o, d, t_max)
        }
        // Só um dos dois acerta, e a geometria exata não confirma: não é defeito.
        (None, Some(b)) => na_folga(bvh, &b, o, d, t_max),
        (Some(a), None) => na_folga(bvh, &a, o, d, t_max),
    };
    let oclusao_ok = match (bvh.ocluido(o, d, t_max), b) {
        (oc, Some(b)) => oc || na_folga(bvh, &b, o, d, t_max),
        (oc, None) => !oc,
    };
    if !ok || !oclusao_ok {
        ruins.push(format!(
            "o={o:?} d={d:?} t_max={t_max} bvh={a:?} força bruta={b:?}"
        ));
    }
    b.is_some()
}

#[test]
fn raios_hostis_a_bvh_confere_com_a_forca_bruta() {
    // Os raios que a revisão do PR 39 mostrou que a travessia errava: origem **exatamente** num
    // plano de caixa de nó (as coordenadas dos vértices) com a direção alinhada a um eixo (com
    // ±0), raios mirando vértices e arestas, origem em vértice, e `t_max` grande, igual ao
    // acerto, 1 ulp acima do acerto. Antes da correção (caixas conservadoras) havia centenas de
    // divergências por cena e configuração; agora tem de ser 0.
    let cenas = [
        ("cozinha", cozinha_de_teste()),
        ("cornell", cornell_de_teste()),
        ("cômodo", comodo_com_caixa()),
    ];
    let eixos: [[f32; 3]; 12] = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
        [1.0, -0.0, -0.0],
        [-0.0, -1.0, 0.0],
        [-0.0, -0.0, -1.0],
        [1e-20, 0.0, 1.0],
        [-1e-38, 1.0, -1e-30],
        [0.707_106_77, 0.707_106_77, 0.0],
    ];
    for (nome, cena) in cenas {
        for (qualidade, folha) in [
            (QualidadeBvh::Rapida, 1),
            (QualidadeBvh::Media, 4),
            (QualidadeBvh::Lenta, 8),
        ] {
            let bvh = montar(
                &cena,
                None,
                &OpcoesBvh {
                    qualidade,
                    triangulos_por_folha: folha,
                    tolerancia_de_nivel_mm: None,
                    profundidade_maxima: None,
                },
            )
            .expect("monta");
            let vertices: Vec<[f32; 3]> = (0..bvh.triangulos.len() as u32)
                .flat_map(|i| bvh.vertices(i))
                .collect();
            let (mn, mx) = (bvh.para_a_bvh(bvh.caixa.min), bvh.para_a_bvh(bvh.caixa.max));
            let mut r = Lcg(42);
            let dentro = |r: &mut Lcg| -> [f32; 3] {
                std::array::from_fn(|e| r.entre(f64::from(mn[e]), f64::from(mx[e])) as f32)
            };
            let sorteio_de = |r: &mut Lcg, n: usize| ((r.proximo() * n as f64) as usize).min(n - 1);
            let mut ruins = Vec::new();
            let mut acertos = 0usize;
            for _ in 0..20_000 {
                let tipo = sorteio_de(&mut r, 5);
                let mut o = dentro(&mut r);
                let d: [f32; 3];
                match tipo {
                    // Mira exatamente num vértice (arestas e cantos).
                    0 => {
                        let v = vertices[sorteio_de(&mut r, vertices.len())];
                        let w = [v[0] - o[0], v[1] - o[1], v[2] - o[2]];
                        let c = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
                        if c < 1e-3 {
                            continue;
                        }
                        d = [w[0] / c, w[1] / c, w[2] / c];
                    }
                    // Origem num plano de caixa (coordenada de vértice), direção alinhada a eixo;
                    // o tipo 2 põe a origem em dois planos (numa aresta).
                    1 | 2 => {
                        let p = vertices[sorteio_de(&mut r, vertices.len())];
                        let e = sorteio_de(&mut r, 3);
                        o[e] = p[e];
                        if tipo == 2 {
                            let e2 = (e + 1 + sorteio_de(&mut r, 2)) % 3;
                            o[e2] = p[e2];
                        }
                        d = eixos[sorteio_de(&mut r, eixos.len())];
                    }
                    // Origem num vértice, direção qualquer.
                    3 => {
                        o = vertices[sorteio_de(&mut r, vertices.len())];
                        let v = [
                            r.entre(-1.0, 1.0) as f32,
                            r.entre(-1.0, 1.0) as f32,
                            r.entre(-1.0, 1.0) as f32,
                        ];
                        let c = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
                        d = [v[0] / c, v[1] / c, v[2] / c];
                    }
                    // Direção alinhada a eixo, origem qualquer.
                    _ => d = eixos[sorteio_de(&mut r, eixos.len())],
                }
                let acertou = comparar(&bvh, o, d, 1e30, &mut ruins);
                if acertou && let Some(b) = bvh.forca_bruta(o, d, 1e30) {
                    acertos += 1;
                    // `t_max` exatamente no acerto (não conta), 1 ulp depois (conta) e 1e-5 depois.
                    comparar(&bvh, o, d, b.t, &mut ruins);
                    comparar(&bvh, o, d, b.t.next_up(), &mut ruins);
                    comparar(&bvh, o, d, b.t * (1.0 + 1e-5), &mut ruins);
                }
            }
            assert!(
                ruins.is_empty(),
                "{nome} {qualidade:?}/{folha}: {} divergências reais em 20000 raios, por exemplo\n{}",
                ruins.len(),
                ruins.iter().take(3).cloned().collect::<Vec<_>>().join("\n")
            );
            assert!(
                acertos > 2000,
                "{nome} {qualidade:?}/{folha}: {acertos} acertos"
            );
        }
    }
}

#[test]
fn o_comodo_fechado_nao_vaza_nem_pelas_emendas() {
    // Raios de dentro mirando vértices (arestas e cantos): nenhum escapa, e a BVH concorda com a
    // força bruta nos que escapam (se escapar algum por uma folga, escapa nos dois).
    let cena = comodo_com_caixa();
    for folha in [1, 4, 8] {
        let bvh = montar(
            &cena,
            None,
            &OpcoesBvh {
                triangulos_por_folha: folha,
                ..opcoes_bvh()
            },
        )
        .expect("monta");
        let vertices: Vec<[f32; 3]> = (0..bvh.triangulos.len() as u32)
            .flat_map(|i| bvh.vertices(i))
            .collect();
        let mut r = Lcg(7);
        let (mut escapes, mut escapes_da_forca_bruta) = (0, 0);
        for k in 0..20_000usize {
            let p = bvh.para_a_bvh([
                r.entre(1.0, 1999.0),
                r.entre(1.0, 1999.0),
                r.entre(1.0, 1999.0),
            ]);
            let v = vertices[(k * 7919) % vertices.len()];
            let w = [v[0] - p[0], v[1] - p[1], v[2] - p[2]];
            let c = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
            let d = [w[0] / c, w[1] / c, w[2] / c];
            escapes += usize::from(bvh.interseccao(p, d, 1e30).is_none());
            escapes_da_forca_bruta += usize::from(bvh.forca_bruta(p, d, 1e30).is_none());
        }
        assert_eq!(escapes, escapes_da_forca_bruta, "folha {folha}");
    }
}

// ---------------------------------------------------------------------------------------------
// O2: o céu em canais (físico, com oclusão) e a composição
// ---------------------------------------------------------------------------------------------

/// Um chão grande (um piso só), sem nada em volta.
fn chao_aberto() -> CenaVista {
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(Aparencia::opaca("chão", [200; 3], 0.9, 0.0));
    let malha = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-1.0e6, -1.0e6, -50.0),
        2.0e6,
        2.0e6,
        50.0,
        [255; 4],
    )
    .com_aparencia(id);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "chão".into(),
        malha,
    );
    cena
}

fn contexto_do_chao<'a>(
    bvh: &'a BvhPlana,
    fontes: &'a FontesDeLuz,
    opcoes: OpcoesCaminho,
) -> ContextoDoCaminho<'a> {
    contexto(bvh, fontes, &camera_do_cornell(), 8, 8, opcoes)
}

#[test]
fn o_ceu_sobre_o_chao_aberto_vai_so_para_o_ceu_visivel_e_e_fisico() {
    // Chão infinito sob um céu uniforme: nada para rebater, então a indireta é **exatamente** 0 e o
    // céu que o ponto vê (difuso branco, ρ = 1: peso 1 em toda amostra) é exatamente o do céu,
    // **sem** a `intensidade_ceu` (aqui 0,35: se ela entrasse, daria 350 em vez de 1000). Mata a
    // mutação "o céu do ponto visível entra na indireta" e a de multiplicar pelo fator da fase A.
    let bvh = montar(&chao_aberto(), None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([1000.0; 3]),
        intensidade_ceu: 0.35,
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto_do_chao(
        &bvh,
        &fontes,
        OpcoesCaminho {
            so_difuso: true,
            com_direta: true,
            ..OpcoesCaminho::default()
        },
    );
    let a = ctx.amostrar_ponto(
        [0.0; 3],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [1.0; 3],
        1.0,
        0.0,
        500,
    );
    assert_eq!(a.indireta, [0.0; 3], "nada para rebater");
    assert_eq!(
        a.direta, [0.0; 3],
        "nenhuma luz direta (sem sol e sem luzes)"
    );
    for c in a.ceu_visivel {
        assert!((c / 1000.0 - 1.0).abs() < 1e-4, "{:?}", a.ceu_visivel);
    }
}

#[test]
fn o_ceu_visivel_tem_oclusao_e_sem_luz_o_rebatimento_e_zero() {
    // Um piso e um telhado enormes (1 km), 600 mm um sobre o outro, sem nenhuma luz além do céu:
    // o céu que o ponto do piso vê é bloqueado (só entraria pela borda, a 500 m) e o rebatimento
    // entre as duas placas não tem de onde tirar luz. O `ceu_visivel` e a `indireta` são 0.
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(Aparencia::opaca("branco", [255; 3], 1.0, 0.0));
    let mut caixa = |mn: [f64; 3], mx: [f64; 3]| {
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
            "c".into(),
            malha,
        );
    };
    caixa([-5.0e5, -5.0e5, -50.0], [5.0e5, 5.0e5, 0.0]);
    caixa([-5.0e5, -5.0e5, 600.0], [5.0e5, 5.0e5, 650.0]);
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([1000.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto_do_chao(
        &bvh,
        &fontes,
        OpcoesCaminho {
            so_difuso: true,
            ..OpcoesCaminho::default()
        },
    );
    let a = ctx.amostrar_ponto(
        [0.0; 3],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [1.0; 3],
        1.0,
        0.0,
        2000,
    );
    assert_eq!(a.ceu_visivel, [0.0; 3], "o telhado tapa o céu");
    assert_eq!(
        a.indireta, [0.0; 3],
        "e ele (sem luz, sem céu por baixo) não rebate nada"
    );
}

#[test]
fn a_composicao_da_inspecao_e_direta_mais_ceu_visivel_mais_indireta() {
    let (bvh, fontes) = cozinha_pronta(&cozinha_de_teste(), 10.0);
    let ctx = contexto(
        &bvh,
        &fontes,
        &camera_da_cozinha(),
        24,
        14,
        OpcoesCaminho {
            com_direta: true,
            ..OpcoesCaminho::default()
        },
    );
    let mut acc = Acumulador::novo(24, 14, true);
    acumular(&ctx, &mut acc, 3, 2, &|| false);
    let (soma, d, c, i) = (
        acc.imagem_soma().expect("com direta"),
        acc.imagem_direta().expect("com direta"),
        acc.imagem_ceu_visivel(),
        acc.imagem_indireta(),
    );
    let mut algum_ceu = false;
    for k in 0..soma.len() {
        for e in 0..3 {
            assert_eq!(soma[k][e], (d[k][e] + c[k][e]) + i[k][e], "pixel {k}");
        }
        algum_ceu |= c[k][1] > 0.0;
    }
    assert!(
        algum_ceu,
        "a janela da cozinha deixa entrar céu em algum pixel"
    );
    assert_eq!(acc.amostras_invalidas(), 0, "uma cena sã não gera NaN");
}

#[test]
fn reiniciar_zera_todos_os_canais_inclusive_o_ceu_visivel() {
    // A cozinha às 10 h tem céu entrando pela janela: depois de acumular, o céu e a indireta têm
    // luz; depois de `reiniciar`, nenhum. Mata a mutação "reiniciar sem zerar o `ceu_visivel`".
    let (bvh, fontes) = cozinha_pronta(&cozinha_de_teste(), 10.0);
    let opcoes = OpcoesCaminho {
        com_direta: true,
        ..OpcoesCaminho::default()
    };
    let ctx = contexto(&bvh, &fontes, &camera_da_cozinha(), 24, 14, opcoes);
    let mut acc = Acumulador::novo(24, 14, true);
    acumular(&ctx, &mut acc, 3, 2, &|| false);
    let tem_luz = |img: &[[f32; 3]]| img.iter().any(|p| p.iter().any(|&c| c > 0.0));
    assert!(tem_luz(&acc.imagem_ceu_visivel()), "há céu visível");
    assert!(tem_luz(&acc.imagem_indireta()), "há indireta");
    acc.reiniciar();
    assert_eq!(acc.amostras(), 0);
    let zero = |img: &[[f32; 3]]| img.iter().all(|p| *p == [0.0; 3]);
    assert!(zero(&acc.imagem_ceu_visivel()), "ceu_visivel");
    assert!(zero(&acc.imagem_indireta()), "indireta");
    assert!(zero(&acc.imagem_direta().expect("com direta")), "direta");
    assert!(zero(acc.soma_indireta()), "soma bruta da indireta");
}

#[test]
fn a_emissao_do_ponto_visivel_fica_na_direta_e_nao_na_indireta() {
    // Uma placa emissiva enorme vista de cima, sob céu preto e sem luzes: a emissão do próprio
    // ponto visível é luz **direta** (a fase A já a tem em `direta_sem_ambiente`); se fosse para a
    // `indireta`, o B2 a contaria duas vezes. A indireta e o `ceu_visivel` são exatamente 0 (o
    // raio que sai da placa escapa para um céu preto). Mata a mutação "emissão na indireta".
    let mut cena = CenaVista::vazia();
    let mut a = Aparencia::opaca("placa", [200; 3], 0.9, 0.0);
    a.emissao = [1.0; 3];
    a.intensidade_emissao = 300.0;
    let id = cena.adicionar_aparencia(a);
    let malha = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-1.0e6, -1.0e6, -50.0),
        2.0e6,
        2.0e6,
        50.0,
        [255; 4],
    )
    .com_aparencia(id);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "placa".into(),
        malha,
    );
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::apagada();
    let camera = CameraVista {
        olho: [0.0, 0.0, 1000.0],
        alvo: [0.0, 0.0, 0.0],
        cima: [0.0, 1.0, 0.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 50.0,
        },
        perto: 50.0,
        longe: 10_000.0,
    };
    let ctx = contexto(
        &bvh,
        &fontes,
        &camera,
        8,
        8,
        OpcoesCaminho {
            com_direta: true,
            ..OpcoesCaminho::default()
        },
    );
    let mut acc = Acumulador::novo(8, 8, true);
    acumular(&ctx, &mut acc, 4, 1, &|| false);
    let (direta, indireta, ceu) = (
        acc.imagem_direta().expect("com direta"),
        acc.imagem_indireta(),
        acc.imagem_ceu_visivel(),
    );
    for k in 0..direta.len() {
        assert_eq!(indireta[k], [0.0; 3], "indireta do pixel {k}");
        assert_eq!(ceu[k], [0.0; 3], "ceu_visivel do pixel {k}");
        for e in 0..3 {
            assert!(
                (direta[k][e] / 300.0 - 1.0).abs() < 1e-4,
                "direta do pixel {k}: {:?}",
                direta[k]
            );
        }
    }
}

#[test]
fn amostras_nao_finitas_sao_zeradas_e_contadas() {
    // Um céu com NaN: o caminho não pode propagá-lo para a imagem, mas tem de contar.
    let bvh = montar(&chao_aberto(), None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([f32::NAN; 3]),
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto_do_chao(&bvh, &fontes, OpcoesCaminho::default());
    let a = ctx.amostrar_ponto(
        [0.0; 3],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.8; 3],
        0.5,
        0.0,
        50,
    );
    assert!(a.invalida);
    assert_eq!(a.ceu_visivel, [0.0; 3]);
    let mut acc = Acumulador::novo(8, 8, false);
    acumular(&ctx, &mut acc, 4, 1, &|| false);
    assert!(acc.amostras_invalidas() > 0, "{}", acc.amostras_invalidas());
    assert!(
        acc.imagem_ceu_visivel()
            .iter()
            .chain(&acc.imagem_indireta())
            .all(|p| p.iter().all(|c| c.is_finite()))
    );
    acc.reiniciar();
    assert_eq!(acc.amostras_invalidas(), 0);
}

// ---------------------------------------------------------------------------------------------
// O3: testes que matam as mutações que sobreviviam à revisão do PR 39
// ---------------------------------------------------------------------------------------------

/// BRDF do caminho de luz, **independente** (f64), para a referência numérica: a da fase A
/// (`difusa/π + D · V · F`) com o difuso multiplicado por `1 − F(n·v)` (a conservação de energia do
/// B3b; a fase A não a tem).
fn brdf_da_fase_a(n_l: f64, n_v: f64, n_h: f64, v_h: f64, base: f64, rug: f64, metal: f64) -> f64 {
    let rug = rug.clamp(0.045, 1.0);
    let alfa = rug * rug;
    let a2 = alfa * alfa;
    let d = {
        let x = n_h * n_h * (a2 - 1.0) + 1.0;
        a2 / (std::f64::consts::PI * x * x)
    };
    let gv = n_l * (n_v * n_v * (1.0 - a2) + a2).sqrt();
    let gl = n_v * (n_l * n_l * (1.0 - a2) + a2).sqrt();
    let vis = 0.5 / (gv + gl).max(1e-5);
    let f0 = 0.04 + (base - 0.04) * metal;
    let f = f0 + (1.0 - f0) * (1.0 - v_h).powi(5);
    let f_saida = f0 + (1.0 - f0) * (1.0 - n_v).powi(5);
    base * (1.0 - metal) * (1.0 - f_saida) / std::f64::consts::PI + d * vis * f
}

/// O albedo direcional `∫ f · cos dω` pela quadratura numérica (μ = cos θ uniforme × φ). Só serve
/// para lobos que a grade enxerga (rugosidade a partir de ~0,3).
fn albedo_numerico(theta_o: f64, base: f64, rug: f64, metal: f64) -> f64 {
    let wo = [theta_o.sin(), 0.0, theta_o.cos()];
    let (nt, nf) = (1500usize, 750usize);
    let mut soma = 0.0;
    for i in 0..nt {
        let mu = (i as f64 + 0.5) / nt as f64;
        let st = (1.0 - mu * mu).max(0.0).sqrt();
        for j in 0..nf {
            // Simetria em φ: só [0, π], vezes 2 no fim.
            let fi = (j as f64 + 0.5) / nf as f64 * std::f64::consts::PI;
            let l = [st * fi.cos(), st * fi.sin(), mu];
            let h = {
                let x = [l[0] + wo[0], l[1] + wo[1], l[2] + wo[2]];
                let c = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
                [x[0] / c, x[1] / c, x[2] / c]
            };
            let v_h = (wo[0] * h[0] + wo[1] * h[1] + wo[2] * h[2]).clamp(0.0, 1.0);
            soma += brdf_da_fase_a(
                mu,
                wo[2].max(1e-4),
                h[2].clamp(0.0, 1.0),
                v_h,
                base,
                rug,
                metal,
            ) * mu;
        }
    }
    soma * (1.0 / nt as f64) * (std::f64::consts::PI / nf as f64) * 2.0
}

#[test]
fn o_albedo_do_sorteio_misto_confere_com_a_integral_da_brdf_da_fase_a() {
    // Sob um céu uniforme de radiância 1, o `ceu_visivel` de um ponto num chão aberto é o albedo
    // direcional ∫ f · cos dω da BRDF da fase A: o sorteio misto (GGX + cosseno) tem de ser sem
    // viés, e o Fresnel de Schlick tem de estar na BRDF (sem ele o metal em ângulo rasante erra
    // vários %). A indireta é exatamente 0 (nada para rebater), com e sem sol.
    let bvh = montar(&chao_aberto(), None, &opcoes_bvh()).expect("monta");
    let sol = SolPlano {
        direcao: [0.3, 0.2, 0.932_737_9],
        lux: [50_000.0; 3],
        cos_raio: 0.999_989_2,
    };
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([1.0; 3]),
        sol: Some(sol),
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto_do_chao(&bvh, &fontes, OpcoesCaminho::default());
    let mut pior: f64 = 0.0;
    for &(theta_graus, base, rug, metal) in &[
        (0.0, 0.8, 0.3, 0.0),
        (45.0, 0.8, 0.3, 0.0),
        (75.0, 0.8, 0.3, 0.0),
        (0.0, 0.9, 0.3, 1.0),
        (45.0, 0.9, 0.3, 1.0),
        (75.0, 0.9, 0.5, 1.0),
        (60.0, 0.5, 0.6, 0.5),
        (30.0, 0.2, 1.0, 0.0),
    ] {
        let t: f64 = f64::to_radians(theta_graus);
        let wo = [t.sin() as f32, 0.0, t.cos() as f32];
        let a = ctx.amostrar_ponto(
            [0.0; 3],
            [0.0, 0.0, 1.0],
            wo,
            [base as f32; 3],
            rug as f32,
            metal as f32,
            200_000,
        );
        let esperado = albedo_numerico(t, base, rug, metal);
        let erro = (f64::from(a.ceu_visivel[1]) / esperado - 1.0).abs();
        pior = pior.max(erro);
        assert!(
            erro < 0.02,
            "θo {theta_graus}°, base {base}, rug {rug}, metal {metal}: estimado {} contra {esperado} (erro {erro})",
            a.ceu_visivel[1]
        );
        assert_eq!(a.indireta, [0.0; 3], "nada para rebater (com sol e céu)");
    }
    assert!(pior < 0.02);
}

#[test]
fn o_albedo_direcional_nunca_passa_de_1_em_nenhum_angulo_rugosidade_ou_metalico() {
    // B3b, conservação de energia: sem o `(1 − F(n·v))` no difuso, um dielétrico branco passava de 1
    // em ângulo rasante (1,0028 com base 0,8 a 75°; 1,9 a 89° com a base 1; o difuso e o reflexo
    // especular somavam mais do que a luz que chega). Sob um céu uniforme de radiância 1, o
    // `ceu_visivel` de um ponto de um chão aberto é o albedo direcional `∫ f · cos dω`. Grade de
    // ângulos × rugosidades × metálicos × bases: nunca acima de 1 (mais a tolerância do Monte Carlo).
    let bvh = montar(&chao_aberto(), None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([1.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto_do_chao(&bvh, &fontes, OpcoesCaminho::default());
    let (mut maior, mut onde) = (0.0f32, String::new());
    for theta_graus in [0.0, 30.0, 60.0, 75.0, 85.0, 89.0] {
        let t: f64 = f64::to_radians(theta_graus);
        let wo = [t.sin() as f32, 0.0, t.cos() as f32];
        for rug in [0.045, 0.15, 0.4, 0.8, 1.0] {
            for metal in [0.0, 0.25, 0.5, 1.0] {
                for base in [1.0, 0.8] {
                    let a = ctx.amostrar_ponto(
                        [0.0; 3],
                        [0.0, 0.0, 1.0],
                        wo,
                        [base; 3],
                        rug,
                        metal,
                        20_000,
                    );
                    assert_eq!(a.indireta, [0.0; 3]);
                    let albedo = a.ceu_visivel[1];
                    if albedo > maior {
                        maior = albedo;
                        onde = format!("θ {theta_graus}°, rug {rug}, metal {metal}, base {base}");
                    }
                }
            }
        }
    }
    assert!(maior <= 1.0 + 0.01, "albedo direcional {maior} em {onde}");
    // O teste não é vazio: o pior caso (dielétrico branco, perto do rasante) fica perto de 1, não
    // de 0, porque a energia que o difuso perde vai para o reflexo.
    assert!(maior > 0.95, "{maior} em {onde}");
}

#[test]
fn o_sol_num_chao_aberto_e_rho_sobre_pi_vezes_o_lux_vezes_o_cosseno() {
    let bvh = montar(&chao_aberto(), None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        sol: Some(SolPlano {
            direcao: [0.3, 0.2, 0.932_737_9],
            lux: [50_000.0; 3],
            cos_raio: 0.999_989_2,
        }),
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto_do_chao(
        &bvh,
        &fontes,
        OpcoesCaminho {
            com_direta: true,
            so_difuso: true,
            ..OpcoesCaminho::default()
        },
    );
    let a = ctx.amostrar_ponto(
        [0.0; 3],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.5; 3],
        0.9,
        0.0,
        2000,
    );
    let esperado = 0.5 / std::f32::consts::PI * 50_000.0 * 0.932_737_9;
    assert!(
        (a.direta[0] / esperado - 1.0).abs() < 1e-3,
        "{} {esperado}",
        a.direta[0]
    );
    assert_eq!(a.indireta, [0.0; 3]);
}

/// Integral (f64) da fita de LED da fase A (difuso, Lambert nos dois lados) num ponto.
fn fita_numerica(l: &[[f32; 4]; 4], p: [f32; 3], n: [f32; 3]) -> [f64; 3] {
    let [t0, t1, t2, t3] = *l;
    let comp = f64::from(t2[3]);
    let v3 = |t: [f32; 4]| [f64::from(t[0]), f64::from(t[1]), f64::from(t[2])];
    let (u, e, pos) = (v3(t3), v3(t2), v3(t0));
    let p = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
    let n = [f64::from(n[0]), f64::from(n[1]), f64::from(n[2])];
    let w = [pos[0] - p[0], pos[1] - p[1], pos[2] - p[2]];
    let s_perto = (-(w[0] * u[0] + w[1] * u[1] + w[2] * u[2])).clamp(0.0, comp);
    let q = [
        w[0] + u[0] * s_perto,
        w[1] + u[1] * s_perto,
        w[2] + u[2] * s_perto,
    ];
    let d_perto = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt().max(8.0);
    let alcance = f64::from(t1[3]) + 0.5 * comp;
    let tt = ((1.0 - d_perto / alcance.max(1.0)) / 0.2).clamp(0.0, 1.0);
    let janela = tt * tt * (3.0 - 2.0 * tt);
    let passos = 20_000;
    let mut soma = 0.0;
    for k in 0..passos {
        let s = (k as f64 + 0.5) / passos as f64 * comp;
        let d = [w[0] + u[0] * s, w[1] + u[1] * s, w[2] + u[2] * s];
        let r = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let ce = (-(e[0] * d[0] + e[1] * d[1] + e[2] * d[2]) / r).max(0.0);
        let cn = ((n[0] * d[0] + n[1] * d[1] + n[2] * d[2]) / r).max(0.0);
        soma += ce * cn / (r * r) * (comp / passos as f64);
    }
    let k = soma * 1000.0 * janela;
    [
        f64::from(t1[0]) * k,
        f64::from(t1[1]) * k,
        f64::from(t1[2]) * k,
    ]
}

/// Pontual ou spot da fase A (difuso), sem sombra: lux · cos.
fn ponto_da_fase_a(l: &[[f32; 4]; 4], p: [f32; 3], n: [f32; 3]) -> [f64; 3] {
    let [t0, t1, t2, t3] = *l;
    let w = [
        f64::from(t0[0] - p[0]),
        f64::from(t0[1] - p[1]),
        f64::from(t0[2] - p[2]),
    ];
    let dist = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
    let d = dist.max(8.0);
    let ld = [w[0] / dist, w[1] / dist, w[2] / dist];
    let n_l =
        (f64::from(n[0]) * ld[0] + f64::from(n[1]) * ld[1] + f64::from(n[2]) * ld[2]).max(0.0);
    let mut cone = 1.0;
    if (t0[3] + 0.5) as i32 == 1 {
        let c = -(ld[0] * f64::from(t2[0]) + ld[1] * f64::from(t2[1]) + ld[2] * f64::from(t2[2]));
        if c <= f64::from(t2[3]) {
            return [0.0; 3];
        }
        let t = ((c - f64::from(t2[3])) / (f64::from(t3[0]) - f64::from(t2[3])).max(1e-4))
            .clamp(0.0, 1.0);
        cone = t * t * (3.0 - 2.0 * t);
    }
    let tt = ((1.0 - d / f64::from(t1[3]).max(1.0)) / 0.2).clamp(0.0, 1.0);
    let janela = tt * tt * (3.0 - 2.0 * tt);
    let k = cone * janela / (d * d * 1e-6) * n_l;
    [
        f64::from(t1[0]) * k,
        f64::from(t1[1]) * k,
        f64::from(t1[2]) * k,
    ]
}

#[test]
fn as_luzes_da_cozinha_conferem_com_as_formulas_da_fase_a() {
    // A NEE das três luzes da cozinha (a fita de LED e dois spots; escolha proporcional à
    // contribuição e peso 1/p) estima a soma das luzes da fase A: a fita pela integral e os spots
    // pelo cone. Num tampo largo e baixo (z = 850 a 900), sem mais nada, com os pontos na face de
    // cima, para onde as luzes apontam. Mata a mutação "escolha de luz sem 1/p".
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(Aparencia::opaca("b", [200; 3], 0.9, 0.0));
    let malha = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-1.0e5, -1.0e5, 850.0),
        2.0e5,
        2.0e5,
        50.0,
        [255; 4],
    )
    .com_aparencia(id);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "tampo".into(),
        malha,
    );
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let mut opcoes = opcoes_da_cozinha(21.0, QualidadeRealista::navegacao());
    opcoes.luzes = luzes_da_cozinha();
    opcoes.sol.ligado = false;
    let mut fontes = FontesDeLuz::de_opcoes(&opcoes, bvh.origem, 32);
    fontes.ceu = TabelaDoCeu::uniforme([0.0; 3]);
    assert!(fontes.luzes.len() >= 3, "a fita e os dois spots");
    let ctx = contexto(
        &bvh,
        &fontes,
        &camera_da_cozinha(),
        8,
        8,
        OpcoesCaminho {
            com_direta: true,
            so_difuso: true,
            ..OpcoesCaminho::default()
        },
    );
    let rho = 0.6f64;
    let mut conferidos = 0;
    for (x, y) in [
        (1000.0, 2700.0),
        (1700.0, 3000.0),
        (2500.0, 3200.0),
        (3200.0, 2800.0),
        (3900.0, 3000.0),
    ] {
        let pm = [x, y, 900.0];
        let normal = [0.0f32, 0.0, 1.0];
        let p = bvh.para_a_bvh(pm);
        let mut esperado = [0.0f64; 3];
        for l in &fontes.luzes {
            let c = if (l[0][3] + 0.5) as i32 == 2 {
                fita_numerica(l, p, normal)
            } else {
                ponto_da_fase_a(l, p, normal)
            };
            for k in 0..3 {
                esperado[k] += c[k] * rho / std::f64::consts::PI;
            }
        }
        assert!(esperado[1] > 1.0, "({x}, {y}): fora do alcance das luzes");
        conferidos += 1;
        let a = ctx.amostrar_ponto(pm, normal, normal, [rho as f32; 3], 0.9, 0.0, 60_000);
        let erro = (f64::from(a.direta[1]) / esperado[1] - 1.0).abs();
        assert!(
            erro < 0.03,
            "({x}, {y}): CPU {} contra a fase A {} (erro {erro})",
            a.direta[1],
            esperado[1]
        );
    }
    assert_eq!(conferidos, 5);
}

/// Um piso grande com um bloco de 600 x 600 mm a 1 m de altura.
fn piso_com_bloco() -> CenaVista {
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(Aparencia::opaca("branco", [220; 3], 0.9, 0.0));
    for (mn, mx) in [
        ([-1.0e5, -1.0e5, -50.0], [1.0e5, 1.0e5, 0.0]),
        ([-300.0, -300.0, 1000.0], [300.0, 300.0, 1100.0]),
    ] {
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
            "c".into(),
            malha,
        );
    }
    cena
}

#[test]
fn um_bloco_entre_a_luz_e_o_ponto_zera_a_direta_do_sol_e_da_lampada() {
    // O ponto sob o bloco não recebe nem o sol (a pino) nem a lâmpada (acima do bloco): a direta
    // é **exatamente** 0; fora da sombra é > 0 (controle). Mata as mutações "sol sem raio de
    // sombra" e "luzes artificiais sem raio de sombra".
    let bvh = montar(&piso_com_bloco(), None, &opcoes_bvh()).expect("monta");
    let origem = bvh.origem;
    let sol = SolPlano {
        direcao: [0.0, 0.0, 1.0],
        lux: [80_000.0; 3],
        cos_raio: 0.999_989_2,
    };
    let lampada = OpcoesRealista {
        luzes: vec![Luz::pontual([0.0, 0.0, 2000.0], 20_000.0, 3000.0)],
        ..OpcoesRealista::default()
    };
    let mut so_a_lampada = FontesDeLuz::de_opcoes(&lampada, origem, 32);
    so_a_lampada.ceu = TabelaDoCeu::uniforme([0.0; 3]);
    so_a_lampada.sol = None;
    let so_o_sol = FontesDeLuz {
        sol: Some(sol),
        ..FontesDeLuz::apagada()
    };
    for (nome, fontes) in [("a lâmpada", &so_a_lampada), ("o sol", &so_o_sol)] {
        let ctx = contexto_do_chao(
            &bvh,
            fontes,
            OpcoesCaminho {
                com_direta: true,
                so_difuso: true,
                ..OpcoesCaminho::default()
            },
        );
        let n = [0.0f32, 0.0, 1.0];
        let a = ctx.amostrar_ponto([0.0; 3], n, n, [0.8; 3], 0.9, 0.0, 2000);
        assert_eq!(a.direta, [0.0; 3], "sob o bloco, {nome} não pode iluminar");
        let c = ctx.amostrar_ponto([900.0, 0.0, 0.0], n, n, [0.8; 3], 0.9, 0.0, 2000);
        assert!(
            c.direta[1] > 1.0,
            "fora da sombra {nome} ilumina: {:?}",
            c.direta
        );
    }
}

#[test]
fn o_sol_de_fora_nao_entra_num_comodo_fechado() {
    // Cômodo fechado, sol e céu fortes lá fora: dentro não chega nada (direta e indireta 0, céu
    // visível 0), nem pelos pontos de rebatimento (cada um tem o seu raio de sombra). Como controle,
    // o mesmo sol num piso aberto ilumina.
    let cena = comodo_fechado(Aparencia::opaca("b", [220; 3], 0.9, 0.0));
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        sol: Some(SolPlano {
            direcao: [0.3, 0.2, 0.932_737_9],
            lux: [100_000.0; 3],
            cos_raio: 0.999_989_2,
        }),
        ceu: TabelaDoCeu::uniforme([1000.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto(
        &bvh,
        &fontes,
        &camera_do_comodo(),
        8,
        8,
        OpcoesCaminho {
            com_direta: true,
            ..OpcoesCaminho::default()
        },
    );
    for (p, n) in [
        ([1000.0, 1000.0, 1.0], [0.0f32, 0.0, 1.0]),
        ([300.0, 700.0, 1999.0], [0.0, 0.0, -1.0]),
        ([1.0, 900.0, 800.0], [1.0, 0.0, 0.0]),
        ([1999.0, 400.0, 1500.0], [-1.0, 0.0, 0.0]),
    ] {
        let a = ctx.amostrar_ponto(p, n, n, [0.8; 3], 0.5, 0.0, 3000);
        assert_eq!(a.direta, [0.0; 3], "{p:?}");
        assert_eq!(a.indireta, [0.0; 3], "{p:?}");
        assert_eq!(a.ceu_visivel, [0.0; 3], "{p:?}");
    }
    let chao = montar(&chao_aberto(), None, &opcoes_bvh()).expect("monta");
    let ctx = contexto_do_chao(
        &chao,
        &fontes,
        OpcoesCaminho {
            com_direta: true,
            ..OpcoesCaminho::default()
        },
    );
    let n = [0.0f32, 0.0, 1.0];
    assert!(
        ctx.amostrar_ponto([0.0; 3], n, n, [0.8; 3], 0.5, 0.0, 500)
            .direta[1]
            > 1.0
    );
}

/// A mesma cena com o enrolamento de todos os triângulos invertido (a normal pela regra da mão
/// direita aponta para o outro lado).
fn com_o_enrolamento_invertido(mut cena: CenaVista) -> CenaVista {
    for o in &mut cena.objetos {
        for t in &mut o.malha.triangulos {
            t.swap(1, 2);
        }
    }
    cena
}

#[test]
fn a_imagem_nao_depende_do_enrolamento_dos_triangulos() {
    // A normal da face vira para quem chega, qualquer que seja o enrolamento. Se não virasse, uma
    // das duas cenas (a original ou a invertida) ficaria com as normais para dentro das paredes e
    // a imagem sairia diferente. Mata a mutação "a normal não vira para o lado de quem chega".
    let rodar = |cena: &CenaVista| {
        let bvh = montar(cena, None, &opcoes_bvh()).expect("monta");
        let fontes = FontesDeLuz::de_opcoes(
            &opcoes_do_cornell(QualidadeRealista::navegacao()),
            bvh.origem,
            64,
        );
        let ctx = contexto(
            &bvh,
            &fontes,
            &camera_do_cornell(),
            24,
            14,
            OpcoesCaminho {
                com_direta: true,
                ..OpcoesCaminho::default()
            },
        );
        let mut acc = Acumulador::novo(24, 14, true);
        acumular(&ctx, &mut acc, 16, 0, &|| false);
        acc.imagem_soma().expect("com direta")
    };
    let a = rodar(&cornell_de_teste());
    let b = rodar(&com_o_enrolamento_invertido(cornell_de_teste()));
    let media =
        a.iter().map(|p| f64::from(p[0] + p[1] + p[2])).sum::<f64>() / (3.0 * a.len() as f64);
    assert!(media > 1.0, "a imagem tem luz: {media}");
    let diferenca = rmse(&a, &b);
    assert!(
        diferenca < 0.02 * media,
        "enrolamento invertido muda a imagem: RMSE {diferenca} contra média {media}"
    );
}

/// Grava os PNG da cozinha e da caixa de Cornell (a soma da CPU, só a indireta e só o
/// `ceu_visivel`) em `$PASTA_PNG` (padrão: `target/indireta-png`). Para olhar:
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
        for (sufixo, img) in [
            ("soma", soma),
            ("indireta", acc.imagem_indireta()),
            ("ceu-visivel", acc.imagem_ceu_visivel()),
        ] {
            let arquivo = pasta.join(format!("{nome}-{sufixo}.png"));
            gravar_png(&arquivo, l, a, &img, ev).expect("grava");
            assert!(arquivo.metadata().expect("existe").len() > 500);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// B3b: o teto de brilho (k >= 2)
// ---------------------------------------------------------------------------------------------

/// O forno (cômodo fechado todo branco, `rho` = 1, que emite `emissao` por canal) visto de um ponto
/// da parede do fundo: `K` rebatimentos somam, **sem roleta** (o peso vale 1), `Σ_k L_e`.
fn forno_de_cor(emissao: [f32; 3]) -> CenaVista {
    let mut a = Aparencia::opaca("forno", [255; 3], 1.0, 0.0);
    a.emissao = emissao;
    a.intensidade_emissao = 1.0;
    comodo_fechado(a)
}

fn indireta_no_forno(cena: &CenaVista, opcoes: OpcoesCaminho) -> [f32; 3] {
    let bvh = montar(cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz::apagada();
    let ctx = contexto(&bvh, &fontes, &camera_do_comodo(), 8, 8, opcoes);
    indireta_em_forno(&ctx, [1000.0, 1999.0, 1000.0], [0.0, -1.0, 0.0], 1.0, 64)
}

#[test]
fn o_teto_de_brilho_limita_so_a_luz_de_dois_ou_mais_rebatimentos() {
    // B3b. Três rebatimentos no forno branco: o raio 1 traz 100 cd/m², o 2 traz 100 e o 3 traz 100
    // (`rho = 1`: o peso é 1 e a roleta não sorteia nada). Sem teto, 300. Com teto 50 a partir do
    // raio 2: 100 + 50 + 50. Com o teto desde o raio 1: 50 + 50 + 50. Um teto acima de tudo não muda
    // nada. Sem a mudança (sem teto) o resultado é sempre 300.
    let cena = forno_de_cor([100.0; 3]);
    let com = |teto: Option<f32>, a_partir_de: u32| {
        indireta_no_forno(
            &cena,
            OpcoesCaminho {
                rebatimentos: 3,
                so_difuso: true,
                teto_de_brilho: teto,
                teto_a_partir_do_rebatimento: a_partir_de,
                ..OpcoesCaminho::default()
            },
        )
    };
    let confere = |obtido: [f32; 3], esperado: f32, quando: &str| {
        for c in obtido {
            assert!(
                (c / esperado - 1.0).abs() < 1e-4,
                "{quando}: obtido {obtido:?}, esperado {esperado}"
            );
        }
    };
    confere(com(None, 2), 300.0, "sem teto");
    confere(com(Some(1.0e9), 2), 300.0, "teto acima de tudo");
    confere(com(Some(50.0), 2), 200.0, "teto 50 a partir do raio 2");
    confere(com(Some(50.0), 1), 150.0, "teto 50 desde o raio 1");
    confere(com(Some(50.0), 3), 250.0, "teto 50 só no raio 3");
}

#[test]
fn o_teto_de_brilho_escala_a_cor_sem_mudar_o_matiz() {
    // A emissão (100, 50, 25) tem luminância 58,8. Com o teto 50 a partir do raio 2, os raios 2 e 3
    // viram luminância 50 com a mesma proporção 4 : 2 : 1; o raio 1 passa intacto.
    let cena = forno_de_cor([100.0, 50.0, 25.0]);
    let m = indireta_no_forno(
        &cena,
        OpcoesCaminho {
            rebatimentos: 3,
            so_difuso: true,
            teto_de_brilho: Some(50.0),
            ..OpcoesCaminho::default()
        },
    );
    let lum = 0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2];
    let l1 = 0.2126 * 100.0 + 0.7152 * 50.0 + 0.0722 * 25.0;
    assert!(
        (lum / (l1 + 2.0 * 50.0) - 1.0).abs() < 1e-4,
        "luminância {lum}, esperada {}",
        l1 + 100.0
    );
    assert!(
        (m[0] / m[1] - 2.0).abs() < 1e-4 && (m[1] / m[2] - 2.0).abs() < 1e-4,
        "{m:?}"
    );
}

#[test]
fn o_padrao_do_teto_de_brilho_e_o_medido() {
    let o = OpcoesCaminho::default();
    assert_eq!(
        o.teto_de_brilho,
        Some(vista3d::realista::indireta::caminho::TETO_DE_BRILHO_PADRAO)
    );
    assert_eq!(o.teto_a_partir_do_rebatimento, 2);
    assert_eq!(
        vista3d::realista::indireta::caminho::TETO_DE_BRILHO_PADRAO,
        1.0e8
    );
}

#[test]
fn o_teto_padrao_domina_os_vagalumes_do_metal_liso_sem_tocar_na_cozinha() {
    // B3b, a medida da especificação em pequeno: no metal liso com sol, o sol refletido por um GGX
    // quase espelho faz amostras de 10⁸ a 10⁹ cd/m² a partir do raio 2; o teto padrão (10⁸) as
    // corta. Na cozinha (sol e três luzes, 10 h) o teto padrão não muda **um único** pixel.
    let (cena, fontes, camera) = metal_liso_com_sol(0.05);
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let sem = OpcoesCaminho {
        teto_de_brilho: None,
        ..OpcoesCaminho::default()
    };
    let com = OpcoesCaminho::default();
    // Três vagalumes de verdade (achados varrendo as amostras; os sorteios são determinísticos):
    // pixel (x, y), amostra i. Sem teto valem 5,1·10⁸, 9,7·10⁸ e 2,4·10⁸ cd/m² de luminância; com o
    // teto padrão (10⁸ a partir do raio 2) sobra o teto mais a parte do raio 1, que ele não toca.
    let lum = |c: [f32; 3]| f64::from(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]);
    let ctx_sem = contexto(&bvh, &fontes, &camera, 32, 18, sem);
    let ctx_com = contexto(&bvh, &fontes, &camera, 32, 18, com);
    for (x, y, i, minimo_sem) in [
        (9, 8, 1898, 4.0e8),
        (6, 8, 9746, 8.0e8),
        (15, 7, 17103, 2.0e8),
    ] {
        let s = lum(ctx_sem.amostra(x, y, i).indireta);
        let c = lum(ctx_com.amostra(x, y, i).indireta);
        assert!(
            s > minimo_sem,
            "sem teto o vagalume ({x}, {y}, {i}) passa de {minimo_sem:e}: {s:e}"
        );
        assert!(
            c < 1.2e8 && c > 0.99e8,
            "com o teto padrão o vagalume ({x}, {y}, {i}) fica no teto (10⁸) mais o raio 1: {c:e}"
        );
    }

    let (bvh_k, fontes_k) = cozinha_pronta(&cozinha_de_teste(), 10.0);
    let dif = |o: OpcoesCaminho| {
        let ctx = contexto(&bvh_k, &fontes_k, &camera_da_cozinha(), 32, 18, o);
        let mut acc = Acumulador::novo(32, 18, false);
        acumular(&ctx, &mut acc, 8, 0, &|| false);
        acc.imagem_indireta()
    };
    assert_eq!(dif(sem), dif(com), "o teto padrão não toca na cozinha");
}

/// Metal liso com sol: um piso claro ao ar livre, um painel espelhado de pé (rugosidade 0,05, metal 1)
/// e uma parede clara ao fundo, sob o sol. O sol refletido pelo GGX quase espelho vira "vagalumes".
fn metal_liso_com_sol(rugosidade_do_metal: f32) -> (CenaVista, FontesDeLuz, CameraVista) {
    let mut cena = CenaVista::vazia();
    let piso = cena.adicionar_aparencia(Aparencia::opaca("piso", [200; 3], 0.9, 0.0));
    let parede = cena.adicionar_aparencia(Aparencia::opaca("parede", [210; 3], 0.9, 0.0));
    let espelho = cena.adicionar_aparencia(Aparencia::opaca(
        "espelho",
        [235; 3],
        rugosidade_do_metal,
        1.0,
    ));
    let blocos = [
        ([0.0, 0.0, -50.0], [6000.0, 6000.0, 50.0], piso),
        ([0.0, 5950.0, 0.0], [6000.0, 50.0, 2500.0], parede),
        ([0.0, 0.0, 0.0], [30.0, 6000.0, 2500.0], espelho),
    ];
    for (i, (o, d, id)) in blocos.iter().enumerate() {
        let malha = MalhaMundo::caixa_orientada(
            &Transformacao::translacao(o[0], o[1], o[2]),
            d[0],
            d[1],
            d[2],
            [255; 4],
        )
        .com_aparencia(*id);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("bloco {i}"),
            malha,
        );
    }
    let n = (0.36f32 + 0.09 + 0.5476).sqrt();
    let fontes = FontesDeLuz {
        sol: Some(SolPlano {
            direcao: [0.6 / n, -0.3 / n, 0.74 / n],
            lux: [80_000.0; 3],
            cos_raio: 0.999_989_2,
        }),
        ceu: TabelaDoCeu::uniforme([3000.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let camera = CameraVista {
        olho: [4500.0, 500.0, 1800.0],
        alvo: [1500.0, 3000.0, 300.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 50.0,
        longe: 30_000.0,
    };
    (cena, fontes, camera)
}

/// Média da luminância da indireta de `amostras` amostras por pixel (a partir da amostra `primeira`)
/// de uma imagem `l x a`, para cada contexto de `ctxs`. Os contextos veem **os mesmos sorteios**
/// (a amostra `i` do pixel é a mesma em todos): a diferença entre dois deles é exatamente o que a
/// opção que os separa tira ou põe, sem o ruído da amostragem (medida **pareada**).
fn medias_pareadas_da_indireta(
    ctxs: &[ContextoDoCaminho<'_>],
    l: u32,
    a: u32,
    primeira: u32,
    amostras: u32,
) -> Vec<f64> {
    let lum = |c: [f32; 3]| f64::from(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]);
    let mut soma = vec![0.0f64; ctxs.len()];
    for y in 0..a {
        for x in 0..l {
            for i in primeira..primeira + amostras {
                for (k, ctx) in ctxs.iter().enumerate() {
                    soma[k] += lum(ctx.amostra(x, y, i).indireta);
                }
            }
        }
    }
    let n = f64::from(l * a * amostras);
    soma.into_iter().map(|s| s / n).collect()
}

/// Média e erro padrão (desvio ÷ √n) de uma lista de medidas independentes.
fn media_e_erro_padrao(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    let dp = (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - 1.0)).sqrt();
    (m, dp / n.sqrt())
}

#[test]
#[ignore = "mede o teto de brilho (B3b) e imprime a tabela da especificação (use --release)"]
fn medir_o_teto_de_brilho() {
    // Método PAREADO (revisão do PR 67): os sorteios são determinísticos, então a mesma amostra roda
    // com e sem teto e a diferença é exatamente a energia que o teto tira. `CONJUNTOS` conjuntos
    // independentes de `AMOSTRAS` amostras por pixel (a revisão: 512 conjuntos de 32).
    let conjuntos: u32 = std::env::var("CONJUNTOS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(512);
    let amostras: u32 = std::env::var("AMOSTRAS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(32);
    let (l, a) = (64u32, 36u32);
    // (nome, teto, a partir de que raio): o primeiro é a referência sem teto.
    let configuracoes: [(&str, Option<f32>, u32); 5] = [
        ("nenhum", None, 2),
        ("1e8 (padrão)", Some(1.0e8), 2),
        ("1e7", Some(1.0e7), 2),
        ("1e6", Some(1.0e6), 2),
        ("1e6 desde o raio 1", Some(1.0e6), 1),
    ];
    let (cozinha, fontes_k) = cozinha_pronta(&cozinha_de_teste(), 10.0);
    let mut cenas: Vec<(String, BvhPlana, FontesDeLuz, CameraVista, u32)> = vec![(
        "cozinha às 10 h".into(),
        cozinha,
        fontes_k,
        camera_da_cozinha(),
        conjuntos.min(16),
    )];
    for rugosidade in [0.05f32, 0.08, 0.25] {
        let (cena, fontes, camera) = metal_liso_com_sol(rugosidade);
        let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
        cenas.push((
            format!("metal (rug. {rugosidade}) + sol"),
            bvh,
            fontes,
            camera,
            conjuntos,
        ));
    }
    for (nome, bvh, fontes, camera, n_conjuntos) in &cenas {
        // por conjunto: a média de cada configuração (4 fios; o conjunto `c` usa as amostras
        // `c * 1_000_000 ..`)
        let resultados: Vec<Vec<f64>> = std::thread::scope(|s| {
            let fios: Vec<_> = (0..4u32)
                .map(|t| {
                    s.spawn(move || {
                        let ctxs: Vec<_> = configuracoes
                            .iter()
                            .map(|&(_, teto, a_partir_de)| {
                                contexto(
                                    bvh,
                                    fontes,
                                    camera,
                                    l,
                                    a,
                                    OpcoesCaminho {
                                        teto_de_brilho: teto,
                                        teto_a_partir_do_rebatimento: a_partir_de,
                                        ..OpcoesCaminho::default()
                                    },
                                )
                            })
                            .collect();
                        (t..*n_conjuntos)
                            .step_by(4)
                            .map(|c| {
                                medias_pareadas_da_indireta(&ctxs, l, a, c * 1_000_000, amostras)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            fios.into_iter().flat_map(|f| f.join().unwrap()).collect()
        });
        println!(
            "--- {nome}: {} conjuntos de {amostras} amostras por pixel, {l} x {a}",
            resultados.len()
        );
        let sem: Vec<f64> = resultados.iter().map(|r| r[0]).collect();
        let (media_sem, _) = media_e_erro_padrao(&sem);
        for (k, (nome_do_teto, _, _)) in configuracoes.iter().enumerate() {
            let v: Vec<f64> = resultados.iter().map(|r| r[k]).collect();
            let (m, ep) = media_e_erro_padrao(&v);
            let mut ord = v.clone();
            ord.sort_by(|x, y| x.partial_cmp(y).unwrap());
            let perda: Vec<f64> = resultados.iter().map(|r| r[0] - r[k]).collect();
            let (p, ep_p) = media_e_erro_padrao(&perda);
            println!(
                "teto {nome_do_teto:>18}: média {m:>8.1} ± {ep:>6.1}  conjuntos de {:>8.1} a {:>9.1}  perda pareada {p:>7.1} ± {ep_p:>5.1} = {:>5.1} % ± {:>4.1} %",
                ord[0],
                ord[ord.len() - 1],
                100.0 * p / media_sem,
                100.0 * ep_p / media_sem,
            );
        }
    }
}

#[test]
fn a_geometrica_de_costas_para_o_observador_e_virada_para_ele_como_na_gpu() {
    // Revisão do PR 67, m5: o `caminho_gbuffer` da GPU vira a geométrica para o lado de quem olha
    // (`if (dot(ng, wo) < 0) ng = -ng`); a CPU de referência (o oráculo dos testes) confiava que ela
    // já viesse virada. Um ponto do piso visto de cima com a geométrica `-z` e o relevo para
    // qualquer lado dá, amostra a amostra, o **mesmo** resultado que com a geométrica `+z`.
    let cena = planos_com_vidraca(None, 0.0, Some(1000.0));
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([0.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto_do_chao(&bvh, &fontes, so_difuso_sem_roleta(1));
    let observador = normalizar3([0.9, 0.0, 0.3]);
    let relevo = normalizar3([0.94, 0.0, -0.34]);
    let mut luz = 0.0f64;
    for i in 0..2000 {
        let virada = ctx.amostra_do_ponto_com_relevo(
            [0.0; 3],
            [0.0, 0.0, 1.0],
            relevo,
            observador,
            [1.0; 3],
            0.9,
            0.0,
            i,
        );
        let de_costas = ctx.amostra_do_ponto_com_relevo(
            [0.0; 3],
            [0.0, 0.0, -1.0],
            relevo,
            observador,
            [1.0; 3],
            0.9,
            0.0,
            i,
        );
        assert_eq!(virada, de_costas, "amostra {i}");
        luz += f64::from(virada.indireta[1]);
        // O ponto sem relevo: a normal de costas dá o mesmo que a de frente.
        let a = ctx.amostra_do_ponto([0.0; 3], [0.0, 0.0, 1.0], observador, [1.0; 3], 0.9, 0.0, i);
        let b = ctx.amostra_do_ponto(
            [0.0; 3],
            [0.0, 0.0, -1.0],
            observador,
            [1.0; 3],
            0.9,
            0.0,
            i,
        );
        assert_eq!(a, b, "amostra {i} sem relevo");
    }
    assert!(luz / 2000.0 > 100.0, "o teste vê luz: {}", luz / 2000.0);
}

/// Uma parede vertical fina (o plano `x = x`, de `y` em ±10⁵ e `z` de 0 a 10⁵: dois triângulos).
fn parede_fina_em_x(x: f64, aparencia: vista3d::IdAparencia) -> MalhaMundo {
    let l = 1.0e5;
    MalhaMundo::de_sopa_com_aparencia([
        ([[x, -l, 0.0], [x, l, 0.0], [x, l, l]], [255; 4], aparencia),
        ([[x, -l, 0.0], [x, l, l], [x, -l, l]], [255; 4], aparencia),
    ])
}

#[test]
fn a_origem_do_rebatimento_sai_pela_normal_geometrica_e_nao_escorre_pela_de_sombreamento() {
    // Revisão do PR 67, W5/C1 (a origem do rebatimento por `p + n_sombreamento · viés`, com o lado
    // ainda decidido pela geométrica). Em ângulo rasante a normal de sombreamento (o relevo) fica
    // quase **no plano** (`n · ng = 0,005`): a origem por ela anda `viés` (4 mm nesta cena) **ao longo
    // da superfície**, e um raio que nasce do outro lado de uma parede a 2 mm do ponto atravessa o
    // que o ponto não vê. O piso é fino (z = 0), o teto emite 1000 cd/m² (z = 4000) e há uma parede
    // fina em `x = viés / 2`, do lado para onde o relevo aponta. O lóbulo de cosseno em volta de
    // `n = (1, 0, 0,005)` vai quase todo para +x: a parede o tapa e o ponto vê ~0; pela origem
    // escorregada (x = +4 mm, já depois da parede) veria ~500. Sem a parede (mesma cena) vê `1000 · g`.
    let (relevo, geometrica) = (normalizar3([1.0, 0.0, 0.005]), [0.0f32, 0.0, 1.0]);
    let observador = normalizar3([0.9, 0.0, 0.3]);
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([0.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let sem_parede = montar(
        &planos_com_vidraca(None, 0.0, Some(1000.0)),
        None,
        &opcoes_bvh(),
    )
    .expect("monta");
    let vies = f64::from(sem_parede.vies_mm);
    assert!(vies > 1.0, "o viés desta cena é de milímetros: {vies}");
    let mut com = planos_com_vidraca(None, 0.0, Some(1000.0));
    let parede = com.adicionar_aparencia(Aparencia::opaca("parede", [255; 3], 1.0, 0.0));
    com.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "parede".into(),
        parede_fina_em_x(vies / 2.0, parede),
    );
    let com_parede = montar(&com, None, &opcoes_bvh()).expect("monta");
    assert_eq!(com_parede.vies_mm, sem_parede.vies_mm);
    let n = 30_000;
    let luz = |bvh: &BvhPlana| -> f64 {
        let ctx = contexto_do_chao(bvh, &fontes, so_difuso_sem_roleta(1));
        (0..n)
            .map(|i| {
                let a = ctx.amostra_do_ponto_com_relevo(
                    [0.0; 3], geometrica, relevo, observador, [1.0; 3], 0.9, 0.0, i,
                );
                f64::from(a.indireta[1])
            })
            .sum::<f64>()
            / f64::from(n)
    };
    let (livre, tapada) = (luz(&sem_parede), luz(&com_parede));
    let esperado = 1000.0 * fracao_do_lobulo_acima_do_horizonte(relevo);
    eprintln!("rasante: sem parede {livre:.1} (esperado {esperado:.1}), com parede {tapada:.1}");
    assert!(
        (livre / esperado - 1.0).abs() < 0.04,
        "sem a parede a luz é {livre}, esperado {esperado}"
    );
    assert!(
        tapada < 0.03 * livre,
        "a parede a 2 mm tapa o lóbulo: {tapada} contra {livre} sem ela (a origem escorregou?)"
    );
}

// ---------------------------------------------------------------------------------------------
// B3b: o vidro com luz indireta
// ---------------------------------------------------------------------------------------------

/// O que um vidro de transparência `t` deixa passar, na média sobre a direção sorteada por cosseno:
/// `t · (1 − 2 ∫ F(μ) μ dμ)` com o Fresnel de Schlick de `F0 = 0,04`:
/// `1 − (0,04 + 0,96 · 2 · B(2, 6)) = 1 − 0,04 − 0,96 / 21 = 0,914286`.
const FRACAO_MEDIA_DO_VIDRO: f64 = 1.0 - 0.04 - 0.96 / 21.0;

/// Um plano horizontal enorme em `z` (duas triângulos, voltados para cima).
fn plano_em(z: f64, aparencia: vista3d::IdAparencia) -> MalhaMundo {
    let l = 1.0e6;
    MalhaMundo::de_sopa_com_aparencia([
        ([[-l, -l, z], [l, -l, z], [l, l, z]], [255; 4], aparencia),
        ([[-l, -l, z], [l, l, z], [-l, l, z]], [255; 4], aparencia),
    ])
}

/// Uma cena de planos infinitos: o piso (z = 0, branco), o teto opcional (z = 4000, branco) e a
/// vidraça opcional (z = 2000, transparência `t`, branca). `emissao_do_piso` e `emissao_do_teto`
/// em cd/m².
fn planos_com_vidraca(
    t: Option<f32>,
    emissao_do_piso: f32,
    teto_com_emissao: Option<f32>,
) -> CenaVista {
    let mut cena = CenaVista::vazia();
    let mut piso = Aparencia::opaca("piso", [255; 3], 1.0, 0.0);
    piso.emissao = [1.0; 3];
    piso.intensidade_emissao = emissao_do_piso;
    let piso = cena.adicionar_aparencia(piso);
    let mut objetos = vec![("piso", plano_em(0.0, piso))];
    if let Some(le) = teto_com_emissao {
        let mut a = Aparencia::opaca("teto", [255; 3], 1.0, 0.0);
        a.emissao = [1.0; 3];
        a.intensidade_emissao = le;
        let teto = cena.adicionar_aparencia(a);
        objetos.push(("teto", plano_em(4000.0, teto)));
    }
    if let Some(t) = t {
        let mut v = Aparencia::opaca("vidro", [255; 3], 0.05, 0.0);
        v.transparencia = t;
        let v = cena.adicionar_aparencia(v);
        objetos.push(("vidro", plano_em(2000.0, v)));
    }
    for (nome, malha) in objetos {
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.into(),
            malha,
        );
    }
    cena
}

fn so_difuso_sem_roleta(rebatimentos: u32) -> OpcoesCaminho {
    OpcoesCaminho {
        rebatimentos,
        roleta_a_partir_de: 99,
        so_difuso: true,
        com_direta: true,
        ..OpcoesCaminho::default()
    }
}

#[test]
fn o_ceu_visto_por_uma_vidraca_escala_pela_transmissao_com_o_fresnel_do_angulo() {
    // B3b: uma janela (a vidraça acima do piso) sob um céu uniforme de 1000 cd/m². O piso branco
    // vê o céu **só** pela vidraça: `ceu_visivel = 1000 · t · 0,914` (a média do `1 − F` do ângulo
    // sorteado por cosseno). Antes do B3b o vidro estava fora da BVH e valia 1000.
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([1000.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let medir = |t: Option<f32>| {
        let bvh = montar(&planos_com_vidraca(t, 0.0, None), None, &opcoes_bvh()).expect("monta");
        let ctx = contexto_do_chao(&bvh, &fontes, so_difuso_sem_roleta(2));
        ctx.amostrar_ponto(
            [0.0; 3],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [1.0; 3],
            1.0,
            0.0,
            100_000,
        )
    };
    let sem = medir(None);
    assert!(
        (sem.ceu_visivel[1] - 1000.0).abs() < 1e-2,
        "{:?}",
        sem.ceu_visivel
    );
    for t in [1.0f32, 0.5, 0.2] {
        let com = medir(Some(t));
        let esperado = 1000.0 * f64::from(t) * FRACAO_MEDIA_DO_VIDRO;
        let obtido = f64::from(com.ceu_visivel[1]);
        assert!(
            (obtido / esperado - 1.0).abs() < 0.01,
            "t = {t}: {obtido} contra {esperado}"
        );
        // Sem cor: os três canais iguais.
        assert!((com.ceu_visivel[0] - com.ceu_visivel[2]).abs() < 1e-3 * com.ceu_visivel[0]);
        assert_eq!(
            com.indireta, [0.0; 3],
            "nada para rebater: o céu é o do ceu_visivel"
        );
    }
}

#[test]
fn o_vidro_transparente_so_perde_o_fresnel_e_o_raio_que_passa_duas_vezes_perde_duas() {
    // O mesmo vidro com t = 1: a luz passa **menos o Fresnel do ângulo** (0,914 na média), não 1. E
    // dois planos emissivos (piso e teto, ρ = 1) com a vidraça no meio: o raio 1 (piso → teto) cruza
    // a vidraça uma vez e o raio 2 (teto → piso) duas, então com 2 rebatimentos
    // `L = L_teto · a + L_piso · a²`, `a = t · 0,914` (os dois cossenos são independentes).
    let (le_teto, le_piso) = (100.0f32, 50.0f32);
    let fontes = FontesDeLuz::apagada();
    let medir = |t: Option<f32>| {
        let bvh = montar(
            &planos_com_vidraca(t, le_piso, Some(le_teto)),
            None,
            &opcoes_bvh(),
        )
        .expect("monta");
        let ctx = contexto_do_chao(&bvh, &fontes, so_difuso_sem_roleta(2));
        ctx.amostrar_ponto(
            [0.0; 3],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [1.0; 3],
            1.0,
            0.0,
            200_000,
        )
        .indireta[1]
    };
    // Sem vidraça: 100 + 50 exatos.
    let sem = medir(None);
    assert!((sem / 150.0 - 1.0).abs() < 1e-3, "{sem}");
    for t in [1.0f32, 0.5] {
        let a = f64::from(t) * FRACAO_MEDIA_DO_VIDRO;
        let esperado = f64::from(le_teto) * a + f64::from(le_piso) * a * a;
        let obtido = f64::from(medir(Some(t)));
        assert!(
            (obtido / esperado - 1.0).abs() < 0.01,
            "t = {t}: {obtido} contra {esperado}"
        );
    }
}

#[test]
fn o_sol_e_a_lampada_atravessam_a_vidraca_com_a_transmissao_dela() {
    // O raio de sombra que cruza a vidraça vale a transmissão (e não 0 nem 1): o sol de ângulo
    // conhecido (cosseno 0,9327 com a normal da vidraça) e uma lâmpada pontual a pino sobre o ponto.
    let sol = SolPlano {
        direcao: [0.3, 0.2, 0.932_737_9],
        lux: [50_000.0; 3],
        cos_raio: 0.999_989_2,
    };
    let sem_nada = FontesDeLuz {
        sol: Some(sol),
        ..FontesDeLuz::apagada()
    };
    let mut opcoes_lampada = opcoes_do_cornell(QualidadeRealista::navegacao());
    // (Fora da diagonal do quadrado da vidraça: sobre a aresta compartilhada os dois triângulos
    // contariam.)
    opcoes_lampada.luzes = vec![Luz::pontual([300.0, 100.0, 3000.0], 12_000.0, 4000.0)];
    let direta = |t: Option<f32>, lampada: bool, z_da_vidraca_acima: bool| {
        let mut cena = planos_com_vidraca(t, 0.0, None);
        if z_da_vidraca_acima && t.is_some() {
            // Move a vidraça de 2000 para 5000: acima da lâmpada (3000), não está no caminho dela.
            for o in &mut cena.objetos {
                if o.nome == "vidro" {
                    for p in &mut o.malha.posicoes {
                        p[2] = 5000.0;
                    }
                }
            }
        }
        let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
        let fontes = if lampada {
            let mut f = FontesDeLuz::de_opcoes(&opcoes_lampada, bvh.origem, 64);
            f.ceu = TabelaDoCeu::uniforme([0.0; 3]);
            f
        } else {
            sem_nada.clone()
        };
        let ctx = contexto_do_chao(&bvh, &fontes, so_difuso_sem_roleta(1));
        ctx.amostrar_ponto(
            [0.0; 3],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [1.0; 3],
            1.0,
            0.0,
            1000,
        )
        .direta[1]
    };
    let f = |cos: f32| 0.04 + 0.96 * (1.0 - cos).powi(5);
    // O sol.
    let sem = direta(None, false, false);
    assert!(sem > 1000.0, "o sol bate no piso: {sem}");
    for t in [1.0f32, 0.4] {
        let com = direta(Some(t), false, false);
        let esperado = t * (1.0 - f(0.932_737_9));
        assert!(
            (com / sem - esperado).abs() < 2e-3,
            "sol, t = {t}: razão {} contra {esperado}",
            com / sem
        );
    }
    // A lâmpada: incidência normal, F = 0,04.
    let sem = direta(None, true, false);
    assert!(sem > 10.0, "a lâmpada ilumina o piso: {sem}");
    for t in [1.0f32, 0.4] {
        let com = direta(Some(t), true, false);
        assert!(
            (com / sem - t * 0.96).abs() < 2e-3,
            "lâmpada, t = {t}: razão {} contra {}",
            com / sem,
            t * 0.96
        );
    }
    // A vidraça acima da lâmpada não está entre ela e o piso: a luz passa intacta.
    let atras = direta(Some(0.4), true, true);
    assert!((atras / sem - 1.0).abs() < 1e-4, "{atras} contra {sem}");
}

#[test]
fn o_raio_primario_ignora_o_vidro_e_o_limite_de_vidracas_absorve_sem_laco_infinito() {
    // O raio da câmera atravessa a vidraça sem multiplicar (a fase A a redesenha por cima): a
    // superfície vista é o piso. Vinte vidraças empilhadas (acima do limite de 16 faces): o raio de
    // rebatimento é dado como absorvido (transmissão 0, sem acerto), em tempo finito.
    use vista3d::realista::indireta::bvh::FACES_DE_VIDRO_MAXIMAS;
    let mut cena = planos_com_vidraca(Some(0.9), 0.0, None);
    let v = cena.adicionar_aparencia({
        let mut a = Aparencia::opaca("vidro 2", [255; 3], 0.05, 0.0);
        a.transparencia = 0.9;
        a
    });
    for k in 0..20 {
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("vidro {k}"),
            plano_em(100.0 + 50.0 * f64::from(k), v),
        );
    }
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let o = bvh.para_a_bvh([0.0, 0.0, 3000.0]);
    // Do alto para baixo: 21 vidraças (a de 2000 e as vinte) até o piso.
    let (a, t) = bvh.atravessar(o, [0.0, 0.0, -1.0], 1e30, true);
    assert!(a.is_none() && t == [0.0; 3], "{a:?} {t:?}");
    // A origem entre a 5ª vidraça e o piso (4 vidraças): chega ao piso com 4 transmissões.
    let o = bvh.para_a_bvh([0.0, 0.0, 275.0]);
    let (a, t) = bvh.atravessar(o, [0.0, 0.0, -1.0], 1e30, true);
    let a = a.expect("o piso");
    assert!(!bvh.e_vidro(a.triangulo));
    let m = 0.9f32 * (1.0 - 0.04);
    assert!((t[1] - m.powi(4)).abs() < 1e-5, "{t:?}");
    // O limite: exatamente `FACES_DE_VIDRO_MAXIMAS` faces ainda passam.
    let o = bvh.para_a_bvh([
        0.0,
        0.0,
        100.0 + 50.0 * (FACES_DE_VIDRO_MAXIMAS as f64 - 1.0) + 25.0,
    ]);
    let (a, _) = bvh.atravessar(o, [0.0, 0.0, -1.0], 1e30, true);
    assert!(a.is_some(), "16 faces passam");
    let o = bvh.para_a_bvh([
        0.0,
        0.0,
        100.0 + 50.0 * FACES_DE_VIDRO_MAXIMAS as f64 + 25.0,
    ]);
    let (a, t) = bvh.atravessar(o, [0.0, 0.0, -1.0], 1e30, true);
    assert!(a.is_none() && t == [0.0; 3], "a 17ª absorve");
}

#[test]
fn o_raio_primario_da_camera_atravessa_o_vidro_sem_multiplicar() {
    // A câmera (z = 3000) olha para baixo por uma vidraça de t = 0,5 (z = 2000): o ponto primário é
    // o **piso**, e a luz dele (o céu pela vidraça, 500 · 0,5 · 0,914 = 228,6) tem a transmissão
    // **uma** vez (a do raio de rebatimento), não duas: o raio primário não multiplica, a fase A
    // redesenha o vidro por cima. Se o primário parasse na vidraça, o ponto seria o próprio vidro.
    let camera = CameraVista {
        olho: [0.0, 0.0, 3000.0],
        alvo: [0.0, 0.0, 0.0],
        cima: [0.0, 1.0, 0.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 4.0,
        },
        perto: 50.0,
        longe: 20_000.0,
    };
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([500.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let bvh = montar(
        &planos_com_vidraca(Some(0.5), 0.0, None),
        None,
        &opcoes_bvh(),
    )
    .expect("monta");
    let ctx = contexto(&bvh, &fontes, &camera, 3, 3, so_difuso_sem_roleta(1));
    let n = 20_000;
    let media: f64 = (0..n)
        .map(|i| f64::from(ctx.amostra(1, 1, i).ceu_visivel[1]))
        .sum::<f64>()
        / f64::from(n);
    let esperado = 500.0 * 0.5 * FRACAO_MEDIA_DO_VIDRO;
    assert!(
        (media / esperado - 1.0).abs() < 0.02,
        "{media} contra {esperado}"
    );
}

// ---------------------------------------------------------------------------------------------
// B3b, item 5: o reservatório de luzes com visibilidade
// ---------------------------------------------------------------------------------------------

/// O piso (z de -50 a 0) e uma parede alta em x de 400 a 500, no caminho entre a origem e a luz forte
/// que fica do outro lado (x > 500).
fn piso_com_parede() -> CenaVista {
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(Aparencia::opaca("branco", [220; 3], 0.9, 0.0));
    for (mn, mx) in [
        ([-1.0e5, -1.0e5, -50.0], [1.0e5, 1.0e5, 0.0]),
        ([400.0, -4000.0, 0.0], [500.0, 4000.0, 4000.0]),
    ] {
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
            "c".into(),
            malha,
        );
    }
    cena
}

/// As fontes só com as luzes dadas (sem sol nem céu).
fn so_as_luzes(luzes: Vec<Luz>, origem: [f64; 3]) -> FontesDeLuz {
    let o = OpcoesRealista {
        luzes,
        ..OpcoesRealista::default()
    };
    let mut f = FontesDeLuz::de_opcoes(&o, origem, 64);
    f.ceu = TabelaDoCeu::uniforme([0.0; 3]);
    f.sol = None;
    f
}

/// Média e variância (do canal verde) da luz **direta** de `n` amostras num ponto de piso, com
/// `candidatos` candidatos de luz.
fn direta_do_piso(
    bvh: &BvhPlana,
    fontes: &FontesDeLuz,
    candidatos: u32,
    normal: [f32; 3],
    ponto: [f64; 3],
    n: u32,
) -> (f64, f64) {
    direta_do_piso_no_canal(bvh, fontes, candidatos, normal, ponto, n, 1)
}

/// Como [`direta_do_piso`], no canal `canal` (0 = R, 1 = G, 2 = B).
fn direta_do_piso_no_canal(
    bvh: &BvhPlana,
    fontes: &FontesDeLuz,
    candidatos: u32,
    normal: [f32; 3],
    ponto: [f64; 3],
    n: u32,
    canal: usize,
) -> (f64, f64) {
    let ctx = contexto_do_chao(
        bvh,
        fontes,
        OpcoesCaminho {
            rebatimentos: 1,
            com_direta: true,
            so_difuso: true,
            candidatos_de_luz: candidatos,
            ..OpcoesCaminho::default()
        },
    );
    let (mut soma, mut soma2) = (0.0f64, 0.0f64);
    for i in 0..n {
        let a = ctx.amostra_do_ponto(ponto, normal, normal, [0.8; 3], 0.9, 0.0, i);
        let v = f64::from(a.direta[canal]);
        soma += v;
        soma2 += v * v;
    }
    let m = soma / f64::from(n);
    (m, (soma2 / f64::from(n) - m * m).max(0.0))
}

/// A luz direta exata num ponto: a soma da de cada luz sozinha (com uma luz só a escolha é
/// determinística e a sombra de uma luz pontual também).
fn direta_exata(bvh: &BvhPlana, luzes: &[Luz], normal: [f32; 3], ponto: [f64; 3]) -> f64 {
    direta_exata_no_canal(bvh, luzes, normal, ponto, 1)
}

/// Como [`direta_exata`], no canal `canal`.
fn direta_exata_no_canal(
    bvh: &BvhPlana,
    luzes: &[Luz],
    normal: [f32; 3],
    ponto: [f64; 3],
    canal: usize,
) -> f64 {
    luzes
        .iter()
        .map(|l| {
            let f = so_as_luzes(vec![l.clone()], bvh.origem);
            direta_do_piso_no_canal(bvh, &f, 1, normal, ponto, 1, canal).0
        })
        .sum()
}

/// A cena do item 5: uma luz forte escondida atrás da parede e duas fracas à vista.
fn luzes_com_uma_escondida() -> Vec<Luz> {
    vec![
        Luz::pontual([1200.0, 0.0, 800.0], 600_000.0, 3000.0),
        Luz::pontual([-500.0, 200.0, 900.0], 8_000.0, 3000.0),
        Luz::pontual([-300.0, -400.0, 700.0], 6_000.0, 3000.0),
    ]
}

#[test]
fn a_escolha_com_visibilidade_nao_e_viesada_e_tira_o_ruido_da_luz_escondida() {
    // B3b item 5. Uma luz forte atrás da parede (a pesada da escolha, mas sem contribuição) e duas
    // fracas à vista. A média de muitas amostras tem de ser a **exata** (a soma da direta de cada
    // luz sozinha) com 1, 2 e 4 candidatos (não viés), e a variância cai com os candidatos: com um
    // só, a escolha cai na escondida quase sempre e a imagem é quase só zero com picos; com quatro
    // candidatos e a visibilidade no peso, quase sempre sobra um visível.
    let bvh = montar(&piso_com_parede(), None, &opcoes_bvh()).expect("monta");
    let luzes = luzes_com_uma_escondida();
    let fontes = so_as_luzes(luzes.clone(), bvh.origem);
    let n_normal = [0.0f32, 0.0, 1.0];
    let ponto = [0.0, 0.0, 0.0];
    let exata = direta_exata(&bvh, &luzes, n_normal, ponto);
    assert!(exata > 1.0, "a direta exata é {exata}");
    let n = 6000;
    let mut variancias = Vec::new();
    for candidatos in [1, 2, 4] {
        let (media, var) = direta_do_piso(&bvh, &fontes, candidatos, n_normal, ponto, n);
        let erro_padrao = (var / f64::from(n)).sqrt();
        eprintln!(
            "candidatos {candidatos}: média {media:.3} (exata {exata:.3}), desvio por amostra {:.3} ({:.2} da média)",
            var.sqrt(),
            var.sqrt() / exata
        );
        assert!(
            (media - exata).abs() < 4.0 * erro_padrao + 1e-3 * exata,
            "{candidatos} candidatos: média {media} contra a exata {exata} (erro padrão {erro_padrao})"
        );
        variancias.push(var);
    }
    assert!(
        variancias[2] < 0.5 * variancias[0],
        "a variância com 4 candidatos ({}) não é bem menor que com 1 ({})",
        variancias[2],
        variancias[0]
    );
    assert!(variancias[1] < variancias[0], "{variancias:?}");
}

#[test]
fn a_fita_que_cruza_o_plano_do_receptor_nao_e_viesada_com_1_2_e_4_candidatos() {
    // Revisão do PR 67, m1 (W14/C3): o cosseno do receptor da fita só no **meio** do segmento. Uma
    // fita vertical que cruza o plano do piso (z de +200 a -400 em x = -300: o meio, z = -100, fica
    // atrás do plano; a parte da frente, z de 0 a 200, ilumina o ponto) perderia a parte da frente: a
    // escolha a daria como atrás do plano (peso 0) e a média ficaria só com a luz pontual (viés para
    // baixo). A média de muitas amostras com a fita e uma luz pontual fraca tem de ser a **soma** da
    // luz direta de cada uma sozinha (a da fita por uma média de 40 000 amostras: ela sorteia um
    // ponto do segmento), com 1, 2 e 4 candidatos.
    let bvh = montar(&piso_com_parede(), None, &opcoes_bvh()).expect("monta");
    let fita = Luz::fita(
        [-300.0, 0.0, 200.0],
        [-300.0, 0.0, -400.0],
        [1.0, 0.0, 0.0],
        20_000.0,
        4000.0,
    );
    let pontual = Luz::pontual([-500.0, 200.0, 900.0], 8_000.0, 3000.0);
    let luzes = vec![fita.clone(), pontual.clone()];
    let fontes = so_as_luzes(luzes, bvh.origem);
    let normal = [0.0f32, 0.0, 1.0];
    let ponto = [0.0, 0.0, 0.0];
    let (da_fita, var_fita) = direta_do_piso(
        &bvh,
        &so_as_luzes(vec![fita], bvh.origem),
        1,
        normal,
        ponto,
        40_000,
    );
    let da_pontual = direta_exata(&bvh, &[pontual], normal, ponto);
    let exata = da_fita + da_pontual;
    eprintln!(
        "fita {da_fita:.3} (dp {:.3}), pontual {da_pontual:.3}",
        var_fita.sqrt()
    );
    assert!(
        da_fita > 0.3 * exata,
        "a fita é uma parte grande da luz: {da_fita} de {exata}"
    );
    let erro_da_exata = (var_fita / 40_000.0).sqrt();
    let n = 6000;
    for candidatos in [1, 2, 4] {
        let (media, var) = direta_do_piso(&bvh, &fontes, candidatos, normal, ponto, n);
        let erro_padrao = (var / f64::from(n)).sqrt().hypot(erro_da_exata);
        eprintln!(
            "candidatos {candidatos}: média {media:.3} (exata {exata:.3} ± {erro_padrao:.3})"
        );
        assert!(
            (media - exata).abs() < 4.0 * erro_padrao + 1e-3 * exata,
            "{candidatos} candidatos: média {media} contra a exata {exata} (erro padrão {erro_padrao})"
        );
    }
}

/// O piso (z de -50 a 0) e uma vidraça **azul** horizontal (z = 700, `x` de -1500 a -100, `y` de
/// -1000 a 1000, transparência `t`) por cima do trecho do piso que fica sob a luz forte do lado de `x < 0`.
fn piso_com_vidraca_sobre_uma_luz(t: f32) -> CenaVista {
    let mut cena = CenaVista::vazia();
    let id = cena.adicionar_aparencia(Aparencia::opaca("branco", [220; 3], 0.9, 0.0));
    // Vidro **azul**: a transmissão por canal é `t · cor`, então a luminância `τ` (que sorteia o
    // candidato) e a cor da luz que passa são diferentes.
    let mut v = Aparencia::opaca("vidro", [20, 20, 255], 0.05, 0.0);
    v.transparencia = t;
    let vidro = cena.adicionar_aparencia(v);
    let piso = MalhaMundo::caixa_orientada(
        &Transformacao::translacao(-1.0e5, -1.0e5, -50.0),
        2.0e5,
        2.0e5,
        50.0,
        [255; 4],
    )
    .com_aparencia(id);
    let vidraca = MalhaMundo::de_sopa_com_aparencia([
        (
            [
                [-1500.0, -1000.0, 700.0],
                [-100.0, -1000.0, 700.0],
                [-100.0, 1000.0, 700.0],
            ],
            [255; 4],
            vidro,
        ),
        (
            [
                [-1500.0, -1000.0, 700.0],
                [-100.0, 1000.0, 700.0],
                [-1500.0, 1000.0, 700.0],
            ],
            [255; 4],
            vidro,
        ),
    ]);
    for (nome, malha) in [("piso", piso), ("vidraça", vidraca)] {
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.into(),
            malha,
        );
    }
    cena
}

/// A luz forte sob a vidraça (a de maior `v` e menor `τ`) e uma fraca ao ar livre.
fn luzes_uma_sob_a_vidraca() -> Vec<Luz> {
    vec![
        Luz::pontual([-400.0, 0.0, 900.0], 100_000.0, 3000.0),
        Luz::pontual([500.0, 0.0, 900.0], 10_000.0, 3000.0),
    ]
}

#[test]
fn a_escolha_entre_candidatos_e_proporcional_a_transmissao_e_nao_a_primeira_visivel() {
    // Revisão do PR 67, m1 (W15: o RIS escolhe o primeiro candidato visível em vez de sortear
    // proporcional a `τ`). Na cena da luz escondida `τ` só vale 0 ou 1 e as duas escolhas dão a mesma
    // média. Com uma vidraça **colorida** (azul: a transmissão por canal difere da luminância `τ`) na
    // frente da luz forte e a outra luz ao ar livre, escolher o primeiro visível dá a cada canal uma
    // média diferente da certa (no vermelho −39 % com 2 candidatos: 129 contra 211). A média de muitas
    // amostras com 2 e 4 candidatos, canal a canal, tem de ser a soma da luz direta de cada luz
    // sozinha (uma só luz: a escolha é determinística).
    let bvh = montar(&piso_com_vidraca_sobre_uma_luz(0.9), None, &opcoes_bvh()).expect("monta");
    let luzes = luzes_uma_sob_a_vidraca();
    let fontes = so_as_luzes(luzes.clone(), bvh.origem);
    let normal = [0.0f32, 0.0, 1.0];
    let ponto = [-300.0, 0.0, 0.0];
    let n = 40_000;
    for canal in [0, 2] {
        let exata = direta_exata_no_canal(&bvh, &luzes, normal, ponto, canal);
        let sob = direta_exata_no_canal(&bvh, &luzes[..1], normal, ponto, canal);
        let livre = direta_exata_no_canal(&bvh, &luzes[1..], normal, ponto, canal);
        eprintln!(
            "canal {canal}: exata {exata:.3} (sob a vidraça {sob:.3}, ao ar livre {livre:.3})"
        );
        assert!(sob > 0.0 && livre > 0.0, "as duas luzes chegam ao ponto");
        for candidatos in [1, 2, 4] {
            let (media, var) =
                direta_do_piso_no_canal(&bvh, &fontes, candidatos, normal, ponto, n, canal);
            let erro_padrao = (var / f64::from(n)).sqrt();
            eprintln!(
                "canal {canal}, {candidatos} candidatos: média {media:.3} (exata {exata:.3}), erro padrão {erro_padrao:.3}"
            );
            assert!(
                (media - exata).abs() < 4.0 * erro_padrao + 1e-3 * exata,
                "canal {canal}, {candidatos} candidatos: média {media} contra a exata {exata} (erro padrão {erro_padrao})"
            );
        }
    }
}

#[test]
fn a_luz_atras_do_plano_do_receptor_tem_peso_zero_e_nao_gasta_a_escolha() {
    // B3b item 5, o mínimo obrigatório: o peso leva o cosseno do receptor. Parede (normal +x) com
    // uma luz forte **atrás** dela e uma fraca à frente: a escolha tem de ser sempre a da frente
    // (variância exatamente 0 da luz direta, que é a da fraca só), e o peso da de trás é 0. Sem o
    // termo geométrico a escolha caía na de trás em ~99 % das amostras (contribuição zero).
    use vista3d::realista::indireta::caminho::peso_da_luz;
    let bvh = montar(&piso_com_parede(), None, &opcoes_bvh()).expect("monta");
    // O receptor é um ponto de x = 0 a z = 600, de normal +x: uma luz forte atrás dele (x < 0) e uma
    // fraca à frente e à vista (antes da parede, que fica em x de 400 a 500).
    let luzes = vec![
        Luz::pontual([-1000.0, 0.0, 600.0], 900_000.0, 3000.0),
        Luz::pontual([300.0, 100.0, 700.0], 9_000.0, 3000.0),
    ];
    let fontes = so_as_luzes(luzes.clone(), bvh.origem);
    let normal = [1.0f32, 0.0, 0.0];
    let ponto = [0.0, 0.0, 600.0];
    let tabela = &fontes.luzes;
    let p = bvh.para_a_bvh(ponto);
    assert_eq!(
        peso_da_luz(&tabela[0], p, normal),
        0.0,
        "a luz atrás do plano pesa 0"
    );
    assert!(peso_da_luz(&tabela[1], p, normal) > 0.0);
    // O mesmo ponto virado ao contrário (normal -x): agora a de trás é a que pesa.
    assert!(peso_da_luz(&tabela[0], p, [-1.0, 0.0, 0.0]) > 0.0);
    assert_eq!(peso_da_luz(&tabela[1], p, [-1.0, 0.0, 0.0]), 0.0);
    // O que valia antes: o peso sem o cosseno do receptor, isto é, o de agora com a normal apontada
    // para a própria luz (cosseno 1). Com ele a luz de trás era a escolhida em mais de 90 % das
    // amostras, todas de contribuição zero: o que o termo geométrico tira.
    let sem_cosseno = |k: usize| {
        let para =
            |l: &[[f32; 4]; 4]| normalizar3([l[0][0] - p[0], l[0][1] - p[1], l[0][2] - p[2]]);
        peso_da_luz(&tabela[k], p, para(&tabela[k]))
    };
    let antes_de_tras = sem_cosseno(0) / (sem_cosseno(0) + sem_cosseno(1));
    eprintln!("chance da luz de trás antes: {antes_de_tras:.3}; agora 0");
    assert!(antes_de_tras > 0.9, "{antes_de_tras}");
    // O peso cresce com o cosseno do receptor: inclinar a normal para longe da luz o reduz.
    let reto = peso_da_luz(&tabela[1], p, normalizar3([1.0, 0.0, 0.0]));
    let obliquo = peso_da_luz(&tabela[1], p, normalizar3([0.2, 0.0, 1.0]));
    assert!(obliquo < reto, "{obliquo} contra {reto}");
    // Na amostragem de verdade: com um candidato, só a da frente é escolhida.
    let (media, var) = direta_do_piso(&bvh, &fontes, 1, normal, ponto, 200);
    let exata = direta_exata(&bvh, &luzes, normal, ponto);
    assert!(exata > 0.5, "a direta exata é {exata}");
    assert!(
        (media - exata).abs() < 1e-3 * exata,
        "{media} contra {exata}"
    );
    assert!(
        var < 1e-9 * exata * exata,
        "variância {var}: a escolha oscilou"
    );
}

fn normalizar3(v: [f32; 3]) -> [f32; 3] {
    let c = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / c, v[1] / c, v[2] / c]
}

/// MEDIDA (não é teste de regressão): o ruído da luz direta e o custo por amostra do reservatório com
/// 1, 2 e 4 candidatos, na cena da luz escondida e na cozinha de noite. Rode com
/// `cargo test -p vista3d --release --test indireta -- --ignored --nocapture medir_o_reservatorio`.
#[test]
#[ignore = "medida; ver a especificação (B3b)"]
fn medir_o_reservatorio_de_luzes_com_visibilidade() {
    use std::time::Instant;
    // 1. A luz escondida atrás da parede, num ponto do piso.
    let bvh = montar(&piso_com_parede(), None, &opcoes_bvh()).expect("monta");
    let fontes = so_as_luzes(luzes_com_uma_escondida(), bvh.origem);
    println!("-- luz escondida atrás da parede (ponto do piso, 200 000 amostras) --");
    let (mut base_cv2, mut base_us) = (0.0, 0.0);
    for candidatos in [1, 2, 4] {
        let t = Instant::now();
        let (m, v) = direta_do_piso(
            &bvh,
            &fontes,
            candidatos,
            [0.0, 0.0, 1.0],
            [0.0; 3],
            200_000,
        );
        let us = t.elapsed().as_secs_f64() * 1e6 / 200_000.0;
        let cv2 = v / (m * m);
        if candidatos == 1 {
            base_cv2 = cv2;
            base_us = us;
        }
        println!(
            "candidatos {candidatos}: média {m:.2}, CV {:.3}, variância relativa {:.2} do de 1 candidato, {us:.2} us/amostra, eficiência (1/(variância·tempo)) {:.2} do de 1",
            cv2.sqrt(),
            cv2 / base_cv2,
            (base_cv2 * base_us) / (cv2 * us)
        );
    }
    // 2. A cozinha de noite: o ruído da luz direta por pixel (16 x 12 pixels, 64 amostras cada).
    let cena = cozinha_de_teste();
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let o = opcoes_da_cozinha_noite(QualidadeRealista::navegacao());
    let mut fontes = FontesDeLuz::de_opcoes(&o, bvh.origem, 64);
    fontes.sol = None;
    println!("-- cozinha de noite (16 x 12 pixels x 64 amostras) --");
    let camera = camera_da_cozinha();
    let mut base = (0.0, 0.0);
    for candidatos in [1, 2, 4] {
        let ctx = ContextoDoCaminho::novo(
            &bvh,
            &fontes,
            &camera,
            16,
            12,
            OpcoesCaminho {
                com_direta: true,
                rebatimentos: 1,
                candidatos_de_luz: candidatos,
                ..OpcoesCaminho::default()
            },
        )
        .expect("câmera");
        let t = Instant::now();
        let (mut soma_cv2, mut n_pix) = (0.0f64, 0u32);
        for y in 0..12 {
            for x in 0..16 {
                let v: Vec<f64> = (0..64)
                    .map(|i| f64::from(ctx.amostra(x, y, i).direta[1]))
                    .collect();
                let m = v.iter().sum::<f64>() / 64.0;
                if m > 1e-3 {
                    let var = v.iter().map(|a| (a - m) * (a - m)).sum::<f64>() / 64.0;
                    soma_cv2 += var / (m * m);
                    n_pix += 1;
                }
            }
        }
        let us = t.elapsed().as_secs_f64() * 1e6 / (16.0 * 12.0 * 64.0);
        let cv2 = soma_cv2 / f64::from(n_pix.max(1));
        if candidatos == 1 {
            base = (cv2, us);
        }
        println!(
            "candidatos {candidatos}: CV² médio {cv2:.3} ({:.2} do de 1), {us:.1} us/amostra ({:.2} do de 1), eficiência {:.2} do de 1 ({n_pix} pixels com luz)",
            cv2 / base.0,
            us / base.1,
            (base.0 * base.1) / (cv2 * us)
        );
    }
}

// ---------------------------------------------------------------------------------------------
// B3b, item 6 (M6): o viés da origem usa a normal geométrica, não a do relevo
// ---------------------------------------------------------------------------------------------

/// A fração do lóbulo de cosseno em volta de `n` que fica acima do plano z = 0 (uma conta do teste,
/// independente do caminho de luz: Monte Carlo com um gerador próprio).
fn fracao_do_lobulo_acima_do_horizonte(n: [f32; 3]) -> f64 {
    let n = normalizar3(n);
    let ref_ = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let cruz = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = normalizar3(cruz(n, ref_));
    let b = cruz(n, t);
    let mut r = Lcg(99);
    let total = 400_000;
    let acima = (0..total)
        .filter(|_| {
            let (u1, u2) = (r.proximo() as f32, r.proximo() as f32);
            let (rr, fi) = (u1.sqrt(), std::f32::consts::TAU * u2);
            let (x, y, z) = (rr * fi.cos(), rr * fi.sin(), (1.0 - u1).sqrt());
            z * n[2] + x * t[2] + y * b[2] > 0.0
        })
        .count();
    acima as f64 / f64::from(total)
}

#[test]
fn o_vies_da_origem_usa_a_normal_geometrica_e_o_relevo_nao_poe_a_origem_abaixo_do_piso() {
    // B3b item 6 (M6). Um piso fino (dois triângulos, z = 0) e um teto que emite 1000 cd/m² (z =
    // 4000), sem céu, sol nem luzes. O ponto do G-buffer tem a normal geométrica +z e uma normal de
    // **relevo** que, em ângulo rasante, aponta para baixo do plano (o mapa de normais a inclina 110°
    // e a fase A a deixa de frente para o olho). Antes, a origem do raio era `p + n_relevo · viés`,
    // **abaixo** do piso: os raios que sobem batiam na face de baixo do piso e o teto sumia (a luz
    // vista era 0). Agora o lado e a origem vêm da normal geométrica: a normal de sombreamento é
    // virada para o lado dela e a luz vista é `1000 · g`, com `g` a fração do lóbulo de cosseno da
    // normal virada que fica acima do plano (conta à parte, por Monte Carlo independente).
    let cena = planos_com_vidraca(None, 0.0, Some(1000.0));
    let bvh = montar(&cena, None, &opcoes_bvh()).expect("monta");
    let fontes = FontesDeLuz {
        ceu: TabelaDoCeu::uniforme([0.0; 3]),
        ..FontesDeLuz::apagada()
    };
    let ctx = contexto_do_chao(&bvh, &fontes, so_difuso_sem_roleta(1));
    let geometrica = [0.0f32, 0.0, 1.0];
    let observador = normalizar3([0.9, 0.0, 0.3]);
    let n = 30_000;
    let mut medias = Vec::new();
    for (nome, relevo) in [
        (
            "relevo para baixo do plano",
            normalizar3([0.94, 0.0, -0.34]),
        ),
        (
            "relevo rasante acima do plano",
            normalizar3([0.97, 0.0, 0.2]),
        ),
    ] {
        let virada = if relevo[2] < 0.0 {
            [-relevo[0], -relevo[1], -relevo[2]]
        } else {
            relevo
        };
        let g = fracao_do_lobulo_acima_do_horizonte(virada);
        assert!((0.55..0.95).contains(&g), "{nome}: g = {g}");
        let media: f64 = (0..n)
            .map(|i| {
                let a = ctx.amostra_do_ponto_com_relevo(
                    [0.0; 3], geometrica, relevo, observador, [1.0; 3], 0.9, 0.0, i,
                );
                assert!(!a.invalida);
                f64::from(a.indireta[1])
            })
            .sum::<f64>()
            / f64::from(n);
        let esperado = 1000.0 * g;
        eprintln!("{nome}: luz do teto {media:.1} (esperado {esperado:.1})");
        assert!(
            (media / esperado - 1.0).abs() < 0.04,
            "{nome}: a luz do teto é {media}, esperado {esperado}"
        );
        medias.push(media);
    }
    // Sem relevo (as duas normais iguais) o ponto vê o teto em todo o hemisfério: 1000.
    let plano = ctx.amostra_do_ponto([0.0; 3], geometrica, observador, [1.0; 3], 0.9, 0.0, 400);
    assert!(
        (plano.indireta[1] / 1000.0 - 1.0).abs() < 1e-3,
        "{:?}",
        plano.indireta
    );
}
