//! A esquadria em 3D (PR 8): malha fechada, tudo dentro do vão e da espessura, lado da dobradiça e
//! nº de folhas iguais aos da planta, nenhum achado do exame, e medidas hostis sem pânico.

use modelo::{DetalheDaEsquadria, LadoPorta, SentidoAbertura, TipoAbertura, TipoDeFolha};
use objetos::esquadria::{
    EntradaDaEsquadria, ErroDeEsquadria, Esquadria, PecaDaEsquadria, cena_da_esquadria, esquadria,
};
use std::collections::HashMap;

type P3 = [f64; 3];

const TIPOS_DE_FOLHA: [TipoDeFolha; 7] = [
    TipoDeFolha::Giro,
    TipoDeFolha::Correr,
    TipoDeFolha::MaximAr,
    TipoDeFolha::Basculante,
    TipoDeFolha::Pivotante,
    TipoDeFolha::Fixa,
    TipoDeFolha::Sanfonada,
];

fn detalhe(folha: TipoDeFolha, folhas: u8) -> DetalheDaEsquadria {
    DetalheDaEsquadria {
        folha,
        folhas,
        material: None,
        acabamento: String::new(),
        codigo: None,
    }
}

fn sentido(dobradica: LadoPorta, abre_para_referencia: bool) -> SentidoAbertura {
    SentidoAbertura {
        dobradica,
        abre_para_referencia,
    }
}

fn gerar(
    tipo: TipoAbertura,
    det: Option<&DetalheDaEsquadria>,
    largura: f64,
    altura: f64,
    espessura: f64,
    sentido: Option<SentidoAbertura>,
    referencia_positiva: bool,
) -> Esquadria {
    esquadria(&EntradaDaEsquadria {
        tipo,
        detalhe: det,
        largura,
        altura,
        espessura,
        sentido,
        referencia_positiva,
    })
    .expect("medidas válidas")
}

/// Chave de um vértice: a posição arredondada a 1 nm, para que vértices iguais das peças batam.
fn chave(p: P3) -> [i64; 3] {
    [
        (p[0] * 1e6).round() as i64,
        (p[1] * 1e6).round() as i64,
        (p[2] * 1e6).round() as i64,
    ]
}

/// Uma peça é malha fechada: cada aresta (pelos vértices soldados) é de exatamente dois triângulos.
fn fechada(peca: &PecaDaEsquadria) -> bool {
    let mut contagem: HashMap<([i64; 3], [i64; 3]), u32> = HashMap::new();
    for t in &peca.triangulos {
        for k in 0..3 {
            let (a, b) = (chave(t[k]), chave(t[(k + 1) % 3]));
            let aresta = if a < b { (a, b) } else { (b, a) };
            *contagem.entry(aresta).or_insert(0) += 1;
        }
    }
    contagem.values().all(|&n| n == 2)
}

/// Os pontos da peça estão dentro da caixa `[0, l] x [0, e] x [0, h]` (com uma tolerância de 1 µm).
fn dentro_do_vao(peca: &PecaDaEsquadria, l: f64, e: f64, h: f64) -> bool {
    let tol = 1e-6;
    peca.triangulos.iter().flatten().all(|p| {
        p.iter().all(|v| v.is_finite())
            && p[0] >= -tol
            && p[0] <= l + tol
            && (p[1] >= -tol && p[1] <= e + tol)
            && p[2] >= -tol
            && p[2] <= h + tol
    })
}

/// Peças do mesmo nome e papel, com o centro médio de cada uma (x, y, z).
fn centros_de(e: &Esquadria, nome: &str) -> Vec<P3> {
    e.pecas
        .iter()
        .filter(|p| p.nome == nome)
        .flat_map(|p| p.triangulos.iter())
        .map(|t| {
            let mut c = [0.0; 3];
            for v in t {
                for k in 0..3 {
                    c[k] += v[k] / 3.0;
                }
            }
            c
        })
        .collect()
}

/// Quantas caixas de um nome: cada caixa tem 12 triângulos (seis faces, cada uma em dois).
fn caixas(e: &Esquadria, nome: &str) -> usize {
    e.pecas
        .iter()
        .filter(|p| p.nome == nome)
        .map(|p| p.triangulos.len())
        .sum::<usize>()
        / 12
}

fn cena_sem_achado(e: &Esquadria) -> bool {
    let cena = cena_da_esquadria(e);
    let regras = inspecao::RegrasDeInspecao::padrao();
    inspecao::inspecionar(&cena, &regras).achados.is_empty()
}

#[test]
fn vao_sem_folha_nao_tem_malha() {
    let e = gerar(TipoAbertura::Vao, None, 800.0, 2100.0, 150.0, None, true);
    assert!(e.pecas.is_empty(), "o vão não tem esquadria");
}

#[test]
fn medida_recusada_com_mensagem_e_nunca_panico() {
    let ent = |l, h, ep| EntradaDaEsquadria {
        tipo: TipoAbertura::Porta,
        detalhe: None,
        largura: l,
        altura: h,
        espessura: ep,
        sentido: None,
        referencia_positiva: true,
    };
    assert!(matches!(
        esquadria(&ent(f64::NAN, 2100.0, 150.0)),
        Err(ErroDeEsquadria::NaoFinito { campo: "largura" })
    ));
    assert!(matches!(
        esquadria(&ent(800.0, f64::INFINITY, 150.0)),
        Err(ErroDeEsquadria::NaoFinito { campo: "altura" })
    ));
    assert!(matches!(
        esquadria(&ent(800.0, 2100.0, 0.0)),
        Err(ErroDeEsquadria::NaoPositivo { campo: "espessura" })
    ));
    assert!(matches!(
        esquadria(&ent(1e12, 2100.0, 150.0)),
        Err(ErroDeEsquadria::Absurda { campo: "largura" })
    ));
    let mensagem = esquadria(&ent(f64::NAN, 2100.0, 150.0))
        .unwrap_err()
        .to_string();
    assert!(
        mensagem.contains("largura"),
        "a mensagem diz o campo: {mensagem}"
    );
}

#[test]
fn todos_os_tipos_sao_malha_fechada_dentro_do_vao_e_sem_achado() {
    // Medidas normais, extremas (folha quase sem espaço) e parede fina.
    let medidas = [
        (800.0, 2100.0, 150.0),
        (2400.0, 2100.0, 150.0),
        (1200.0, 1200.0, 150.0),
        (300.0, 300.0, 150.0),
        (40.0, 60.0, 150.0),
        (800.0, 2100.0, 20.0),
        (1.0, 1.0, 150.0),
        (1.0, 2600.0, 20.0),
    ];
    for tipo in [TipoAbertura::Porta, TipoAbertura::Janela] {
        for folha in TIPOS_DE_FOLHA {
            for folhas in [1u8, 2, 3, 8] {
                for &(l, h, ep) in &medidas {
                    for sent in [None, Some(sentido(LadoPorta::Direita, false))] {
                        let det = detalhe(folha, folhas);
                        let e = gerar(tipo, Some(&det), l, h, ep, sent, true);
                        let rotulo = format!("{tipo:?} {folha:?} x{folhas} {l}x{h}x{ep}");
                        for p in &e.pecas {
                            assert!(
                                fechada(p),
                                "{rotulo}: a peça {} não é malha fechada",
                                p.nome
                            );
                            assert!(
                                dentro_do_vao(p, l, ep, h),
                                "{rotulo}: a peça {} sai do vão",
                                p.nome
                            );
                        }
                        assert!(cena_sem_achado(&e), "{rotulo}: o exame acusou achado");
                    }
                }
            }
        }
    }
}

#[test]
fn sem_detalhe_porta_e_giro_de_uma_folha_janela_e_correr_de_duas() {
    let porta = gerar(TipoAbertura::Porta, None, 800.0, 2100.0, 150.0, None, true);
    assert_eq!(caixas(&porta, "Folha"), 1, "porta sem detalhe: uma folha");
    assert!(
        !centros_de(&porta, "Dobradiça").is_empty(),
        "a porta de giro tem dobradiça"
    );
    let janela = gerar(
        TipoAbertura::Janela,
        None,
        1200.0,
        1200.0,
        150.0,
        None,
        true,
    );
    assert_eq!(
        caixas(&janela, "Caixilho"),
        8,
        "janela sem detalhe: duas folhas de caixilho, quatro perfis cada"
    );
}

#[test]
fn dobradica_no_lado_da_planta_nos_quatro_sentidos() {
    // Olhando do lado de referência, a dobradiça à esquerda fica no fim da parede (x = L), e a
    // folha abre para o lado de referência quando `abre_para_referencia` (o mesmo critério da planta).
    let l = 800.0;
    let det = detalhe(TipoDeFolha::Giro, 1);
    for ref_pos in [true, false] {
        for dob in [LadoPorta::Esquerda, LadoPorta::Direita] {
            for abre_ref in [true, false] {
                let e = gerar(
                    TipoAbertura::Porta,
                    Some(&det),
                    l,
                    2100.0,
                    150.0,
                    Some(sentido(dob, abre_ref)),
                    ref_pos,
                );
                // Olhando do lado de referência, a dobradiça à esquerda fica no fim da parede.
                let esquerda_no_fim = (dob == LadoPorta::Esquerda) == ref_pos;
                let xs: Vec<f64> = centros_de(&e, "Dobradiça").iter().map(|c| c[0]).collect();
                assert!(!xs.is_empty());
                for x in xs {
                    let no_fim = x > l / 2.0;
                    assert_eq!(
                        no_fim, esquerda_no_fim,
                        "dobradiça em x={x}: dob {dob:?}, ref_pos {ref_pos}"
                    );
                }
                // A saliência da dobradiça sai para o lado em que a folha abre (y = e ou y = 0).
                let abre_alto = abre_ref == ref_pos;
                for y in centros_de(&e, "Dobradiça").iter().map(|c| c[1]) {
                    assert_eq!(y > 75.0, abre_alto, "dobradiça do lado de abrir");
                }
            }
        }
    }
}

#[test]
fn porta_com_mais_de_duas_folhas_tem_duas_como_na_planta() {
    // A planta desenha no máximo duas folhas numa porta (giro em dupla, correr em dois trilhos).
    for folha in [TipoDeFolha::Giro, TipoDeFolha::Correr] {
        for folhas in [2u8, 3, 8] {
            let det = detalhe(folha, folhas);
            let e = gerar(
                TipoAbertura::Porta,
                Some(&det),
                1600.0,
                2100.0,
                150.0,
                None,
                true,
            );
            assert_eq!(
                caixas(&e, "Folha"),
                2,
                "{folha:?} com {folhas} folhas: a planta mostra duas"
            );
        }
    }
}

#[test]
fn janela_de_correr_com_quatro_folhas_usa_as_quatro() {
    let det = detalhe(TipoDeFolha::Correr, 4);
    let e = gerar(
        TipoAbertura::Janela,
        Some(&det),
        1600.0,
        1200.0,
        150.0,
        None,
        true,
    );
    assert_eq!(
        caixas(&e, "Caixilho"),
        4 * 4,
        "quatro folhas, quatro perfis cada"
    );
}

#[test]
fn fresta_de_maxim_ar_aparece_e_fica_abaixo_de_quinze_graus() {
    // O maxim-ar abre para fora (lado de referência +y, abre para a referência): a ponta de baixo da folha
    // sai da posição fechada, para +y, no máximo h·sen(15°). E sai de fato: a fresta existe.
    let (l, h, ep) = (1000.0, 1400.0, 150.0);
    let det = detalhe(TipoDeFolha::MaximAr, 1);
    let e = gerar(
        TipoAbertura::Janela,
        Some(&det),
        l,
        h,
        ep,
        Some(sentido(LadoPorta::Esquerda, true)),
        true,
    );
    let yc = ep / 2.0;
    let mut maior_desvio = f64::NEG_INFINITY;
    for p in e
        .pecas
        .iter()
        .filter(|p| p.nome == "Caixilho" || p.nome == "Vidro")
    {
        for t in &p.triangulos {
            for v in t {
                if v[2] < 100.0 {
                    maior_desvio = maior_desvio.max(v[1] - yc);
                }
            }
        }
    }
    assert!(
        maior_desvio > 1.0,
        "a fresta do maxim-ar aparece: {maior_desvio}"
    );
    assert!(
        maior_desvio <= h * 15f64.to_radians().sin() + 1e-6,
        "a fresta passa de 15 graus: {maior_desvio}"
    );
    assert!(
        maior_desvio <= ep / 2.0 + 1e-6,
        "a fresta sai da espessura: {maior_desvio}"
    );
}

#[test]
fn medida_hostil_vira_peca_simples_dentro_do_vao() {
    // 8 folhas em 300 mm de vão, parede de 20 mm, vão de 1 mm: nenhum pânico, tudo dentro.
    for folha in TIPOS_DE_FOLHA {
        let det = detalhe(folha, 8);
        for &(l, h, ep) in &[(300.0, 2100.0, 20.0), (1.0, 1.0, 20.0), (0.5, 900.0, 150.0)] {
            let e = gerar(TipoAbertura::Porta, Some(&det), l, h, ep, None, true);
            for p in &e.pecas {
                assert!(fechada(p), "{folha:?} {l}x{h}x{ep}: {} aberta", p.nome);
                assert!(
                    dentro_do_vao(p, l, ep, h),
                    "{folha:?} {l}x{h}x{ep}: {} para fora do vão",
                    p.nome
                );
            }
        }
    }
}

#[test]
fn cem_medidas_aleatorias_nao_pedem_nada_do_pacote_de_fora() {
    // Varre medidas de 1 mm a 3 m e paredes de 5 a 300 mm: a malha nunca sai do vão nem perde a forma.
    let mut semente: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut proximo = move || {
        semente ^= semente << 13;
        semente ^= semente >> 7;
        semente ^= semente << 17;
        (semente % 10_000) as f64 / 10_000.0
    };
    for _ in 0..100 {
        let l = 1.0 + proximo() * 3000.0;
        let h = 1.0 + proximo() * 3000.0;
        let ep = 5.0 + proximo() * 295.0;
        let folha = TIPOS_DE_FOLHA[(proximo() * 7.0) as usize % 7];
        let folhas = 1 + (proximo() * 8.0) as u8 % 8;
        let det = detalhe(folha, folhas.min(8));
        let tipo = if proximo() < 0.5 {
            TipoAbertura::Porta
        } else {
            TipoAbertura::Janela
        };
        let e = gerar(tipo, Some(&det), l, h, ep, None, true);
        for p in &e.pecas {
            assert!(fechada(p), "{folha:?} {l}x{h}x{ep}: {} aberta", p.nome);
            assert!(
                dentro_do_vao(p, l, ep, h),
                "{folha:?} {tipo:?} {l}x{h}x{ep} folhas {folhas}: {} sai do vão",
                p.nome
            );
        }
    }
}

/// O x médio de cada caixa de `nome` (cada caixa é 12 triângulos seguidos da mesma peça).
fn xs_de(e: &Esquadria, nome: &str) -> Vec<f64> {
    e.pecas
        .iter()
        .filter(|p| p.nome == nome)
        .flat_map(|p| p.triangulos.chunks(12))
        .map(|caixa| {
            let soma: f64 = caixa.iter().flatten().map(|v| v[0]).sum();
            soma / (caixa.len() * 3) as f64
        })
        .collect()
}

/// Os valores distintos (a 1 µm), em ordem.
fn unicos(mut xs: Vec<f64>) -> Vec<f64> {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    xs
}

/// Espessura (y) de uma peça: do menor ao maior y de seus pontos.
fn espessura_da_peca(e: &Esquadria, nome: &str) -> f64 {
    let ys: Vec<f64> = e
        .pecas
        .iter()
        .filter(|p| p.nome == nome)
        .flat_map(|p| p.triangulos.iter().flatten())
        .map(|v| v[1])
        .collect();
    let max = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let min = ys.iter().cloned().fold(f64::INFINITY, f64::min);
    max - min
}

#[test]
fn macaneta_fica_no_lado_livre_da_folha_nos_quatro_sentidos() {
    // B1 (revisão): a dobradiça fica de um lado da folha e a maçaneta do outro (o lado livre). Vale
    // para o giro de uma folha e para a pivotante, nos quatro sentidos.
    let l = 800.0;
    for (folha, pino) in [
        (TipoDeFolha::Giro, "Dobradiça"),
        (TipoDeFolha::Pivotante, "Pino"),
    ] {
        let det = detalhe(folha, 1);
        for ref_pos in [true, false] {
            for dob in [LadoPorta::Esquerda, LadoPorta::Direita] {
                for abre_ref in [true, false] {
                    let e = gerar(
                        TipoAbertura::Porta,
                        Some(&det),
                        l,
                        2100.0,
                        150.0,
                        Some(sentido(dob, abre_ref)),
                        ref_pos,
                    );
                    let dobradicas = xs_de(&e, pino);
                    let macanetas = xs_de(&e, "Maçaneta");
                    assert!(!dobradicas.is_empty() && !macanetas.is_empty());
                    for &x in &dobradicas {
                        for &m in &macanetas {
                            assert!(
                                (x - l / 2.0) * (m - l / 2.0) < 0.0,
                                "{folha:?} dob {dob:?} ref {ref_pos} abre {abre_ref}: \
                                 {pino} em x={x} e maçaneta em x={m} do mesmo lado"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn porta_de_duas_folhas_tem_macanetas_no_meio_e_dobradicas_nos_batentes() {
    // B1 (revisão): na porta dupla, as maçanetas ficam perto do meio (cada uma no lado livre da
    // sua folha) e as dobradiças nos batentes de fora.
    let l = 1600.0;
    let det = detalhe(TipoDeFolha::Giro, 2);
    let e = gerar(
        TipoAbertura::Porta,
        Some(&det),
        l,
        2100.0,
        150.0,
        None,
        true,
    );
    // Um x por peça (as caixas da mesma peça têm o mesmo x): uma dobradiça e uma maçaneta por folha.
    let mut dobr = xs_de(&e, "Dobradiça");
    let mut mac = xs_de(&e, "Maçaneta");
    dobr = unicos(dobr);
    mac = unicos(mac);
    assert_eq!(dobr.len(), 2, "uma linha de dobradiças por folha: {dobr:?}");
    assert_eq!(mac.len(), 2, "uma linha de maçanetas por folha: {mac:?}");
    let meio = l / 2.0;
    assert!(
        mac.iter().all(|m| (m - meio).abs() < l / 4.0),
        "maçanetas perto do meio: {mac:?}"
    );
    // Folha da esquerda: dobradiça no batente da esquerda, maçaneta à direita dela (perto do meio).
    assert!(
        dobr[0] < mac[0] && mac[0] < meio,
        "folha da esquerda: {dobr:?} {mac:?}"
    );
    assert!(
        meio < mac[1] && mac[1] < dobr[1],
        "folha da direita: {dobr:?} {mac:?}"
    );
}

#[test]
fn folha_de_porta_nao_engrossa_com_a_parede() {
    // I4 (revisão): a folha tem no máximo 40 mm e cabe na parede (metade da espessura, menos 1 mm).
    for ep in [100.0, 200.0, 250.0, 300.0, 400.0, 3000.0] {
        let det = detalhe(TipoDeFolha::Giro, 1);
        let e = gerar(
            TipoAbertura::Porta,
            Some(&det),
            800.0,
            2100.0,
            ep,
            None,
            true,
        );
        let t = espessura_da_peca(&e, "Folha");
        assert!(
            t <= 40.0 + 1e-6,
            "parede de {ep} mm: folha de {t} mm passa de 40"
        );
        assert!(
            t <= ep / 2.0 - 1.0 + 1e-6,
            "parede de {ep} mm: folha de {t} mm não cabe"
        );
        assert!(
            dentro_do_vao(&e.pecas[0], 800.0, ep, 2100.0),
            "parede de {ep} mm: a folha sai do vão"
        );
    }
}

#[test]
fn todos_os_tipos_cabem_em_paredes_de_100_a_400_e_3_metros() {
    // I4 (revisão): com a folha que engrossava, o maxim-ar saía do vão em parede grossa.
    for ep in [100.0, 200.0, 250.0, 300.0, 400.0, 3000.0] {
        for folha in TIPOS_DE_FOLHA {
            for &(tipo, l, h) in &[
                (TipoAbertura::Porta, 800.0, 2100.0),
                (TipoAbertura::Janela, 1000.0, 40.0),
                (TipoAbertura::Janela, 1200.0, 1200.0),
            ] {
                let det = detalhe(folha, 2);
                let e = gerar(tipo, Some(&det), l, h, ep, None, true);
                for p in &e.pecas {
                    assert!(fechada(p), "{folha:?} {ep} mm: {} aberta", p.nome);
                    assert!(
                        dentro_do_vao(p, l, ep, h),
                        "{folha:?} {tipo:?} {l}x{h} em parede de {ep} mm: {} sai do vão",
                        p.nome
                    );
                }
            }
        }
    }
}

#[test]
fn janela_basculante_tem_caixilho_e_vidro_em_cada_lamina() {
    // I3 (revisão): a basculante de janela tem vidro e caixilho em cada lâmina (antes saía um painel
    // opaco).
    let det = detalhe(TipoDeFolha::Basculante, 1);
    let e = gerar(
        TipoAbertura::Janela,
        Some(&det),
        1200.0,
        1200.0,
        150.0,
        None,
        true,
    );
    let lâminas = caixas(&e, "Vidro");
    assert!(
        lâminas >= 2,
        "a basculante tem mais de uma lâmina: {lâminas}"
    );
    assert_eq!(
        caixas(&e, "Caixilho"),
        4 * lâminas,
        "quatro perfis por lâmina"
    );
}

#[test]
fn fresta_de_basculante_fica_na_parede_em_vao_baixo_e_alto() {
    // I3 (revisão): cada lâmina abre no próprio eixo, com a fresta cabendo na espessura da parede, em
    // vão baixo e em vão alto.
    for h in [1200.0, 2400.0] {
        let det = detalhe(TipoDeFolha::Basculante, 1);
        let e = gerar(
            TipoAbertura::Janela,
            Some(&det),
            1200.0,
            h,
            150.0,
            None,
            true,
        );
        let yc = 75.0;
        let maior = e
            .pecas
            .iter()
            .flat_map(|p| p.triangulos.iter().flatten())
            .map(|v| (v[1] - yc).abs())
            .fold(0.0_f64, f64::max);
        assert!(maior > 1.0, "h={h}: as lâminas não abrem ({maior})");
        assert!(
            maior <= 75.0 + 1e-6,
            "h={h}: a lâmina sai da parede ({maior})"
        );
    }
}

/// Os triângulos de todas as peças de um nome, na ordem em que a montagem os põe.
fn triangulos_de(e: &Esquadria, nome: &str) -> Vec<[P3; 3]> {
    e.pecas
        .iter()
        .filter(|p| p.nome == nome)
        .flat_map(|p| p.triangulos.iter().copied())
        .collect()
}

/// Os triângulos de uma lâmina: o vidro e os quatro caixilhos.
type Lamina = (Vec<[P3; 3]>, Vec<[P3; 3]>);

/// As lâminas de uma basculante: o vidro e os quatro caixilhos de cada uma. A montagem põe, por lâmina,
/// uma caixa de vidro (12 triângulos) e quatro de caixilho (48 triângulos).
fn laminas_da_basculante(e: &Esquadria) -> Vec<Lamina> {
    let vidro = triangulos_de(e, "Vidro");
    let caixilho = triangulos_de(e, "Caixilho");
    assert!(!vidro.is_empty(), "a basculante tem vidro");
    assert_eq!(vidro.len() % 12, 0, "uma caixa de vidro por lâmina");
    assert_eq!(
        caixilho.len(),
        4 * vidro.len(),
        "quatro caixilhos por lâmina"
    );
    (0..vidro.len() / 12)
        .map(|k| {
            (
                vidro[12 * k..12 * k + 12].to_vec(),
                caixilho[48 * k..48 * k + 48].to_vec(),
            )
        })
        .collect()
}

/// O centro de uma caixa: o meio entre o mínimo e o máximo dos vértices em cada eixo. Girar a caixa em
/// torno do próprio centro não o move, então este centro é o eixo de giro.
fn centro_da_caixa(tris: &[[P3; 3]]) -> P3 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in tris.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0)
}

/// A normal de um triângulo, normalizada.
fn normal(t: &[P3; 3]) -> P3 {
    let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let m = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    [n[0] / m, n[1] / m, n[2] / m]
}

/// A inclinação da lâmina, em graus: o ângulo da face de frente (a de normal mais perto de `y`) com o
/// plano da parede. A fresta é esse ângulo.
fn inclinacao_em_graus(vidro: &[[P3; 3]]) -> f64 {
    let n = vidro
        .iter()
        .map(normal)
        .max_by(|a, b| a[1].abs().total_cmp(&b[1].abs()))
        .expect("a lâmina tem triângulos");
    n[2].abs().atan2(n[1].abs()).to_degrees()
}

/// Para que lado vai a metade de cima da lâmina: a média de `y - yc` dos vértices acima do centro.
/// Positivo é `+y`, negativo é `-y`.
fn metade_de_cima_para(vidro: &[[P3; 3]], yc: f64) -> f64 {
    let cz = centro_da_caixa(vidro)[2];
    let ys: Vec<f64> = vidro
        .iter()
        .flatten()
        .filter(|p| p[2] > cz)
        .map(|p| p[1] - yc)
        .collect();
    ys.iter().sum::<f64>() / ys.len() as f64
}

/// A extensão de uma peça ao longo do eixo `u` (unitário): do vértice mais baixo ao mais alto.
fn extensao_em(tris: &[[P3; 3]], u: P3) -> f64 {
    let (lo, hi) = tris
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            let d = p[0] * u[0] + p[1] * u[1] + p[2] * u[2];
            (lo.min(d), hi.max(d))
        });
    hi - lo
}

#[test]
fn basculante_cada_lamina_gira_no_proprio_eixo_no_meio_da_parede() {
    // I3 (revisão 2): cada lâmina gira no próprio eixo horizontal, no meio dela. Com um eixo só no meio
    // do vão, as lâminas de cima e de baixo saem do meio da parede.
    for h in [1200.0, 2400.0] {
        let det = detalhe(TipoDeFolha::Basculante, 1);
        let e = gerar(
            TipoAbertura::Janela,
            Some(&det),
            1200.0,
            h,
            150.0,
            None,
            true,
        );
        let laminas = laminas_da_basculante(&e);
        assert!(laminas.len() >= 2, "h={h}: uma lâmina só");
        for (k, (vidro, _)) in laminas.iter().enumerate() {
            let y = centro_da_caixa(vidro)[1];
            assert!(
                (y - 75.0).abs() < 1e-6,
                "h={h}: a lâmina {k} está fora do meio da parede: y={y}"
            );
        }
    }
}

#[test]
fn basculante_fresta_de_dez_graus_nao_depende_da_altura_do_vao() {
    // I3 (revisão 2): a fresta é a máxima (10 graus) em vão baixo e em vão alto. Medida pela inclinação
    // da face de frente do vidro, não pela altura do vão.
    for h in [1200.0, 2400.0] {
        let det = detalhe(TipoDeFolha::Basculante, 1);
        let e = gerar(
            TipoAbertura::Janela,
            Some(&det),
            1200.0,
            h,
            150.0,
            None,
            true,
        );
        for (k, (vidro, _)) in laminas_da_basculante(&e).iter().enumerate() {
            let graus = inclinacao_em_graus(vidro);
            assert!(
                (graus - 10.0).abs() < 1e-6,
                "h={h}, lâmina {k}: fresta de {graus} graus, o esperado é 10"
            );
        }
    }
}

#[test]
fn basculante_topo_da_lamina_vai_para_o_lado_de_abrir() {
    // I3 (revisão 2): a metade de cima de cada lâmina vai para o lado de abrir, nos dois sentidos.
    for (abre_para_referencia, lado) in [(true, 1.0), (false, -1.0)] {
        let det = detalhe(TipoDeFolha::Basculante, 1);
        let e = gerar(
            TipoAbertura::Janela,
            Some(&det),
            1200.0,
            1200.0,
            150.0,
            Some(sentido(LadoPorta::Esquerda, abre_para_referencia)),
            true,
        );
        for (k, (vidro, _)) in laminas_da_basculante(&e).iter().enumerate() {
            let x = metade_de_cima_para(vidro, 75.0);
            assert!(
                x * lado > 0.0,
                "abre_para_referencia={abre_para_referencia}, lâmina {k}: o topo foi para o lado errado ({x})"
            );
        }
    }
}

#[test]
fn basculante_vidro_ocupa_ao_menos_70_por_cento_da_altura_da_lamina() {
    // I3 (revisão 2): perfil fino. Em medida comum, o vidro tem ao menos 70% da altura da lâmina (com
    // caixilho de 40 mm, antes, ficava perto da metade).
    for (largura, h) in [(1200.0, 1200.0), (1200.0, 2400.0), (600.0, 900.0)] {
        let det = detalhe(TipoDeFolha::Basculante, 1);
        let e = gerar(
            TipoAbertura::Janela,
            Some(&det),
            largura,
            h,
            150.0,
            None,
            true,
        );
        for (k, (vidro, caixilho)) in laminas_da_basculante(&e).iter().enumerate() {
            // A direção da altura da lâmina é a normal da face de cima, que é a de normal mais perto de z.
            let u = vidro
                .iter()
                .map(normal)
                .max_by(|a, b| a[2].abs().total_cmp(&b[2].abs()))
                .expect("a lâmina tem triângulos");
            let vidro_h = extensao_em(vidro, u);
            let lamina_h = extensao_em(caixilho, u);
            assert!(
                vidro_h >= 0.70 * lamina_h,
                "{largura}x{h}, lâmina {k}: vidro de {vidro_h} mm numa lâmina de {lamina_h} mm"
            );
        }
    }
}

#[test]
fn sanfonada_de_janela_tem_caixilho_e_vidro_por_painel() {
    // I3 (revisão): a sanfonada de janela usa a folha de janela em cada painel (caixilho e vidro).
    let det = detalhe(TipoDeFolha::Sanfonada, 3);
    let e = gerar(
        TipoAbertura::Janela,
        Some(&det),
        1200.0,
        1200.0,
        150.0,
        None,
        true,
    );
    assert_eq!(caixas(&e, "Vidro"), 3, "um vidro por painel");
    assert_eq!(caixas(&e, "Caixilho"), 12, "quatro perfis por painel");
    assert_eq!(caixas(&e, "Painel"), 0, "o painel opaco fica só na porta");
}

#[test]
fn sanfonada_de_porta_segue_opaca() {
    // I3 (revisão): a porta sanfonada segue com painéis opacos.
    let det = detalhe(TipoDeFolha::Sanfonada, 3);
    let e = gerar(
        TipoAbertura::Porta,
        Some(&det),
        1200.0,
        2100.0,
        150.0,
        None,
        true,
    );
    assert_eq!(caixas(&e, "Painel"), 3);
    assert_eq!(caixas(&e, "Vidro"), 0);
}

#[test]
fn fixa_com_tres_folhas_tem_tres_vidros_e_dois_montantes() {
    // M7 (revisão): a fixa com N folhas ganha montantes entre os vidros, como o quadro pede.
    let det = detalhe(TipoDeFolha::Fixa, 3);
    let e = gerar(
        TipoAbertura::Janela,
        Some(&det),
        1500.0,
        1200.0,
        150.0,
        None,
        true,
    );
    assert_eq!(caixas(&e, "Vidro"), 3, "três vidros");
    assert_eq!(caixas(&e, "Montante"), 2, "dois montantes entre eles");
    for p in &e.pecas {
        assert!(fechada(p) && dentro_do_vao(p, 1500.0, 150.0, 1200.0));
    }
}

#[test]
fn medidas_extremas_nao_tiram_peca_do_vao() {
    // M2 (revisão): varredura hostil. Pino de pivotante em folha baixa e embutido da maçaneta em parede
    // fina não passam da folha nem da parede.
    let valores = [0.5, 1.0, 5.0, 8.0, 9.0, 12.0, 30.0, 300.0, 2400.0];
    let espessuras = [0.5, 1.0, 2.0, 5.0, 20.0, 150.0];
    for tipo in [TipoAbertura::Porta, TipoAbertura::Janela] {
        for folha in TIPOS_DE_FOLHA {
            for &l in &valores {
                for &h in &valores {
                    for &ep in &espessuras {
                        let det = detalhe(folha, 2);
                        let e = gerar(tipo, Some(&det), l, h, ep, None, true);
                        for p in &e.pecas {
                            assert!(
                                fechada(p),
                                "{tipo:?} {folha:?} {l}x{h}x{ep}: {} aberta",
                                p.nome
                            );
                            assert!(
                                dentro_do_vao(p, l, ep, h),
                                "{tipo:?} {folha:?} {l}x{h}x{ep}: {} para fora do vão",
                                p.nome
                            );
                        }
                    }
                }
            }
        }
    }
}
