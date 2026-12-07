//! Cada modelo de regra num caso simples calculado à mão.

mod comum;

use chapas::geometria::{Aabb, ChapaNoEspaco};
use chapas::motor::orientacoes as ori;
use chapas::regras::{self, ErroRegra, comprimento_nominal};
use comum::mm;
use modelo::{
    Face, Medida, OrigemUsinagem, Papel, RegraCorredicaTelescopica, RegraFuracao, Tampo,
    TipoFerragem, Usinagem,
};

fn caixa(x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Aabb {
    Aabb::de_faixas((mm(x.0), mm(x.1)), (mm(y.0), mm(y.1)), (mm(z.0), mm(z.1)))
}

fn furo(face: Face, x: f64, y: f64, d: f64, p: f64, passante: bool) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(x),
        y: mm(y),
        diametro: mm(d),
        profundidade: mm(p),
        passante,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

fn calc(
    regra: &RegraFuracao,
    pecas: &[ChapaNoEspaco],
    posicao: f64,
    afastamento: Option<f64>,
    faixa: Option<(f64, f64)>,
) -> Vec<(usize, Usinagem)> {
    regras::calcular(
        regra,
        pecas,
        mm(posicao),
        afastamento.map(mm),
        faixa.map(|(a, b)| (mm(a), mm(b))),
        OrigemUsinagem::Manual,
    )
    .expect("regra")
    .usinagens
}

/// Lateral esquerda 18 × 400 × 600 em pé e base de 500 × 400 × 18 encostada nela, no chão.
fn em_l() -> [ChapaNoEspaco; 2] {
    [
        ChapaNoEspaco::em_caixa(
            &caixa((0.0, 18.0), (0.0, 400.0), (0.0, 600.0)),
            ori::LATERAL_ESQUERDA,
        ),
        ChapaNoEspaco::em_caixa(
            &caixa((18.0, 518.0), (0.0, 400.0), (0.0, 18.0)),
            ori::DEITADA,
        ),
    ]
}

#[test]
fn minifix() {
    // Pino na face principal da lateral (vira para +X), no meio da espessura da base: z = 9,
    // que no sistema da lateral (x de cima para baixo) é 600 − 9 = 591; y = 50 da frente.
    // Haste na borda L1 da base (x da face = y local = 50; y da face = 9). Tambor na face
    // de cima da base (para o centro da lateral), a 34 da borda: x = 34, y = 50; 13,5 de
    // profundidade em chapa de 18.
    let u = calc(&RegraFuracao::minifix(), &em_l(), 50.0, None, None);
    assert_eq!(
        u,
        vec![
            (0, furo(Face::Principal, 591.0, 50.0, 5.0, 11.0, false)),
            (1, furo(Face::L1, 50.0, 9.0, 8.0, 34.0, false)),
            (1, furo(Face::Principal, 34.0, 50.0, 15.0, 13.5, false)),
        ]
    );
    // Afastamento trocado à mão: o tambor vai a 40 da borda.
    let u = calc(&RegraFuracao::minifix(), &em_l(), 50.0, Some(40.0), None);
    assert_eq!(
        u[2],
        (1, furo(Face::Principal, 40.0, 50.0, 15.0, 13.5, false))
    );
}

#[test]
fn minifix_recusa_espessura_sem_tambor() {
    let [a, _] = em_l();
    let fina = ChapaNoEspaco::em_caixa(
        &caixa((18.0, 518.0), (0.0, 400.0), (0.0, 12.0)),
        ori::DEITADA,
    );
    let e = regras::calcular(
        &RegraFuracao::minifix(),
        &[a, fina],
        mm(50.0),
        None,
        None,
        OrigemUsinagem::Manual,
    );
    assert_eq!(
        e.unwrap_err(),
        ErroRegra::EspessuraNaoServe {
            espessura: mm(12.0)
        }
    );
}

#[test]
fn cavilha_e_parafuso() {
    let u = calc(&RegraFuracao::cavilha(), &em_l(), 82.0, None, None);
    assert_eq!(
        u,
        vec![
            (0, furo(Face::Principal, 591.0, 82.0, 8.0, 11.0, false)),
            (1, furo(Face::L1, 82.0, 9.0, 8.0, 20.0, false)),
        ]
    );
    let u = calc(
        &RegraFuracao::parafuso_montagem(),
        &em_l(),
        50.0,
        None,
        None,
    );
    assert_eq!(
        u,
        vec![
            (
                0,
                escareado(furo(Face::Principal, 591.0, 50.0, 7.0, 18.0, true))
            ),
            (1, furo(Face::L1, 50.0, 9.0, 5.0, 40.0, false)),
        ]
    );
    // Sem escareado na regra, o passante também sai sem a marca.
    let regra = match RegraFuracao::parafuso_montagem() {
        RegraFuracao::ParafusoMontagem(mut r) => {
            r.escareado = false;
            RegraFuracao::ParafusoMontagem(r)
        }
        outra => outra,
    };
    let u = calc(&regra, &em_l(), 50.0, None, None);
    assert_eq!(
        u,
        vec![
            (0, furo(Face::Principal, 591.0, 50.0, 7.0, 18.0, true)),
            (1, furo(Face::L1, 50.0, 9.0, 5.0, 40.0, false)),
        ]
    );
}

/// O mesmo furo, marcado como escareado.
fn escareado(mut u: Usinagem) -> Usinagem {
    if let Usinagem::Furo { escareado, .. } = &mut u {
        *escareado = true;
    }
    u
}

#[test]
fn juncao_sem_contato_e_ordem_trocada() {
    let [a, b] = em_l();
    let longe = ChapaNoEspaco::em_caixa(
        &caixa((20.0, 520.0), (0.0, 400.0), (0.0, 18.0)),
        ori::DEITADA,
    );
    let r = RegraFuracao::minifix();
    let e = |p: &[ChapaNoEspaco]| {
        regras::calcular(&r, p, mm(50.0), None, None, OrigemUsinagem::Manual).unwrap_err()
    };
    assert_eq!(e(&[a, longe]), ErroRegra::SemContato);
    assert_eq!(e(&[b, a]), ErroRegra::PapeisTrocados);
    assert_eq!(
        e(&[a]),
        ErroRegra::QuantidadeDeChapas {
            esperada: 2,
            recebida: 1
        }
    );
}

#[test]
fn dobradica_de_caneco() {
    // Porta de sobreposição total na frente da lateral (y de −18 a 0), 1,5 de folga.
    let lateral = ChapaNoEspaco::em_caixa(
        &caixa((0.0, 18.0), (0.0, 400.0), (0.0, 700.0)),
        ori::LATERAL_ESQUERDA,
    );
    let porta = ChapaNoEspaco::em_caixa(
        &caixa((1.5, 398.5), (-18.0, 0.0), (1.5, 698.5)),
        ori::FRENTE,
    );
    // Caneco na face interna da porta: 100 da ponta de baixo, 22,5 da borda das dobradiças.
    // Calço na face interna da lateral, a 37 da frente, ±16 da altura do caneco (z = 85,5 e
    // 117,5, que no sistema da lateral são 700 − z).
    let u = calc(
        &RegraFuracao::dobradica_caneco(),
        &[lateral, porta],
        100.0,
        None,
        None,
    );
    assert_eq!(
        u,
        vec![
            (1, furo(Face::Principal, 100.0, 22.5, 35.0, 12.5, false)),
            (0, furo(Face::Principal, 614.5, 37.0, 5.0, 12.0, false)),
            (0, furo(Face::Principal, 582.5, 37.0, 5.0, 12.0, false)),
        ]
    );
    // Porta embutida (rente à frente, de y = 0 a 18): a linha do calço recua a espessura.
    let embutida = ChapaNoEspaco::em_caixa(
        &caixa((19.5, 398.5), (0.0, 18.0), (1.5, 698.5)),
        ori::FRENTE,
    );
    let u = calc(
        &RegraFuracao::dobradica_caneco(),
        &[lateral, embutida],
        100.0,
        None,
        None,
    );
    assert_eq!(
        u[1],
        (0, furo(Face::Principal, 614.5, 55.0, 5.0, 12.0, false))
    );
    assert_eq!(
        u[0],
        (1, furo(Face::Principal, 100.0, 22.5, 35.0, 12.5, false))
    );
}

#[test]
fn corredica_telescopica() {
    let r = RegraCorredicaTelescopica::default();
    assert_eq!(comprimento_nominal(&r, mm(535.8)), Some(mm(500.0)));
    assert_eq!(comprimento_nominal(&r, mm(300.0)), Some(mm(250.0)));
    assert_eq!(comprimento_nominal(&r, mm(259.9)), None);
    assert_eq!(comprimento_nominal(&r, mm(900.0)), Some(mm(600.0)));
    // Lateral da caixa e lateral da gaveta (450 de comprimento) a 12,7 de distância.
    let lateral = ChapaNoEspaco::em_caixa(
        &caixa((0.0, 15.0), (0.0, 500.0), (0.0, 600.0)),
        ori::LATERAL_ESQUERDA,
    );
    let gaveta = ChapaNoEspaco::em_caixa(
        &caixa((27.7, 42.7), (0.0, 450.0), (100.0, 200.0)),
        ori::LATERAL_GAVETA_ESQUERDA,
    );
    // Furos a 37, 165 e 293 da frente (o próximo, 421, passaria de 450 − 37), na altura
    // 100 + 22,5 = 122,5 (na lateral: 600 − 122,5 = 477,5).
    let u = calc(
        &RegraFuracao::corredica_telescopica(),
        &[lateral, gaveta],
        37.0,
        None,
        None,
    );
    let mut esperado = Vec::new();
    for y in [37.0, 165.0, 293.0] {
        esperado.push((0, furo(Face::Principal, 477.5, y, 5.0, 12.0, false)));
        esperado.push((1, furo(Face::Verso, y, 22.5, 5.0, 12.0, false)));
    }
    assert_eq!(u, esperado);
}

#[test]
fn suporte_de_prateleira() {
    let lateral = ChapaNoEspaco::em_caixa(
        &caixa((0.0, 15.0), (0.0, 500.0), (0.0, 800.0)),
        ori::LATERAL_ESQUERDA,
    );
    let prat = ChapaNoEspaco::em_caixa(
        &caixa((16.0, 500.0), (20.0, 480.0), (400.0, 415.0)),
        ori::DEITADA,
    );
    // Pino 3 abaixo da prateleira (z = 397), 3 furos acima e 3 abaixo no passo 32: z = 301
    // a 493; na lateral x = 800 − z.
    let u = calc(
        &RegraFuracao::suporte_prateleira(),
        &[lateral, prat],
        37.0,
        None,
        None,
    );
    let xs: Vec<f64> = [301.0, 333.0, 365.0, 397.0, 429.0, 461.0, 493.0]
        .iter()
        .map(|z| 800.0 - z)
        .collect();
    let esperado: Vec<_> = xs
        .iter()
        .map(|x| (0, furo(Face::Principal, *x, 37.0, 5.0, 10.0, false)))
        .collect();
    assert_eq!(u, esperado);
    // Com a faixa do vão (380 a 450) só cabem 397 e 429.
    let u = calc(
        &RegraFuracao::suporte_prateleira(),
        &[lateral, prat],
        37.0,
        None,
        Some((380.0, 450.0)),
    );
    assert_eq!(u.len(), 2);
}

#[test]
fn puxador() {
    // Porta 717 × 397 (comprimento na vertical): puxador de 128 na vertical.
    let porta = ChapaNoEspaco::em_caixa(
        &caixa((1.5, 398.5), (-18.0, 0.0), (101.5, 818.5)),
        ori::FRENTE,
    );
    let u = calc(&RegraFuracao::puxador(), &[porta], 603.0, Some(347.0), None);
    assert_eq!(
        u,
        vec![
            (0, furo(Face::Principal, 539.0, 347.0, 5.0, 18.0, true)),
            (0, furo(Face::Principal, 667.0, 347.0, 5.0, 18.0, true)),
        ]
    );
    // Frente de gaveta 140 × 419,5: o lado maior é a largura; sem afastamento, no meio.
    let gaveta = ChapaNoEspaco::em_caixa(
        &caixa((1.5, 421.0), (-18.0, 0.0), (678.5, 818.5)),
        ori::FRENTE,
    );
    let u = calc(&RegraFuracao::puxador(), &[gaveta], 209.8, None, None);
    assert_eq!(
        u,
        vec![
            (0, furo(Face::Principal, 70.0, 145.8, 5.0, 18.0, true)),
            (0, furo(Face::Principal, 70.0, 273.8, 5.0, 18.0, true)),
        ]
    );
}

/// Desvio de colisão no motor: um suporte de prateleira que cairia em cima do furo do calço
/// da dobradiça desliza 32 mm ao longo da profundidade.
#[test]
fn desvio_de_colisao() {
    use comum::*;
    use modelo::Base;
    // Caixa de 448 de altura no chão: vão de 15 a 433; a prateleira fica com a face de baixo
    // em 216,5, o pino em 213,5 e o furo mais baixo em 117,5, onde está o calço da dobradiça
    // de baixo (porta de 1,5 a 446,5: 101,5 ± 16).
    let mut r = chapas::pontos_de_partida::aereo(&materiais_partida(), &ferragens_partida());
    r.trechos[0].caixa.altura = mm(448.0);
    r.trechos[0].caixa.base = Base::Chao;
    let g = gerar_simples(&r, &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    let suporte_frente = |lado: Papel| {
        g.ferragens
            .iter()
            .find(|f| {
                let k = f.ferragem.chave().unwrap();
                k.indice == 0 && k.tipo == TipoFerragem::Suporte && k.chapas.primeira.papel == lado
            })
            .unwrap()
            .ferragem
            .posicao
    };
    assert_eq!(suporte_frente(Papel::LateralEsquerda), mm(69.0));
    assert_eq!(suporte_frente(Papel::LateralDireita), mm(69.0));
    // Sem a dobradiça, fica em 37.
    let mut sem = r.clone();
    sem.trechos[0].frentes[0].dobradica = None;
    let g2 = gerar_simples(&sem, &[]);
    let pos: Vec<Medida> = g2
        .ferragens
        .iter()
        .filter(|f| f.ferragem.chave().unwrap().indice == 0)
        .filter(|f| f.ferragem.chave().unwrap().tipo == TipoFerragem::Suporte)
        .map(|f| f.ferragem.posicao)
        .collect();
    assert_eq!(pos, vec![mm(37.0), mm(37.0)]);
}

/// Junção curta (ver `motor::arranjo`): a travessa frontal de 80 mm leva o par minifix +
/// cavilha centralizado; na traseira o rasgo do fundo tira o lugar da cavilha do par e fica
/// só o minifix no meio; o encontro da divisória com a travessa traseira (até o rasgo do
/// fundo) também só leva o minifix. Nenhuma pendência.
#[test]
fn juncao_curta_leva_so_o_que_cabe() {
    let g = comum::gerar_simples(&comum::exemplo_especificacao(), &[]);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    let juncao = |recebe: Papel, chega: Papel| -> Vec<(TipoFerragem, Medida)> {
        let mut v: Vec<(TipoFerragem, Medida)> = g
            .ferragens
            .iter()
            .filter_map(|f| {
                let k = f.ferragem.chave()?;
                let segunda = k.chapas.segunda.as_ref()?;
                (k.chapas.primeira.papel == recebe && segunda.papel == chega)
                    .then_some((k.tipo, f.ferragem.posicao))
            })
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        juncao(Papel::LateralEsquerda, Papel::TravessaFrontal),
        vec![
            (TipoFerragem::Minifix, mm(24.0)),
            (TipoFerragem::Cavilha, mm(56.0))
        ]
    );
    assert_eq!(
        juncao(Papel::LateralEsquerda, Papel::TravessaTraseira),
        vec![(TipoFerragem::Minifix, mm(40.0))]
    );
    let divisoria = juncao(Papel::TravessaTraseira, Papel::Divisoria);
    assert_eq!(divisoria.len(), 1, "{divisoria:?}");
    assert_eq!(divisoria[0].0, TipoFerragem::Minifix);
}

/// Junção curta demais para qualquer ferragem longe das pontas: pendência e nenhuma
/// ferragem nela.
#[test]
fn juncao_curta_demais_vira_pendencia() {
    use chapas::CodigoPendencia;
    let mut r = comum::exemplo_especificacao();
    r.trechos[0].caixa.tampo = Tampo::Travessas { largura: mm(30.0) };
    let g = comum::gerar_simples(&r, &[]);
    let p: Vec<_> = g
        .pendencias
        .iter()
        .filter(|p| p.codigo == CodigoPendencia::JuncaoCurta)
        .collect();
    assert!(!p.is_empty(), "{:?}", g.pendencias);
    assert!(
        g.pendencias
            .iter()
            .all(|p| p.codigo == CodigoPendencia::JuncaoCurta)
    );
    let e_travessa =
        |k: &modelo::Chave| matches!(k.papel, Papel::TravessaFrontal | Papel::TravessaTraseira);
    assert!(g.ferragens.iter().all(|f| {
        let k = f.ferragem.chave().unwrap();
        !e_travessa(&k.chapas.primeira) && !k.chapas.segunda.as_ref().is_some_and(e_travessa)
    }));
}
