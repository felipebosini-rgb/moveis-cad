//! Testes de unidade da conta do nó de três ou mais paredes (`no_de_paredes`): o exemplo nas
//! seis ordens, a cruz, o degrau, o lado de referência, os ângulos, a falha, a parede curta, o
//! L, o T e a continuação, a porta no miolo, o vazio e o sorteio. Os números vêm do contrato J1.

use modelo::{
    Ambiente, Fase, Id, IdQualquer, LadoReferencia, Objeto, Parede, PontoPlanta, Projeto,
};

use super::geo::{
    Pedaco, Poligono, TOL, area_com_sinal, area_dos_lacos_de_fora, contorno_da_uniao, cruz, dist,
};
use super::parede::{ParedeGeo, juntar_com, paredes_sem_juncao, pecas_da_parede};
use super::{AvisoDaVista, CodigoDeAviso, LimitesDaVista};

type Eixo = ((f64, f64), (f64, f64), f64, LadoReferencia);

fn inserir<T: Objeto>(p: &mut Projeto, v: T) -> Id<T> {
    p.transacao("inserir", |tx| Ok(tx.inserir(v)))
        .expect("inserir")
        .0
}

/// Um projeto com uma parede por eixo, inseridas na ordem `ordem` (os índices de `eixos`).
fn projeto(eixos: &[Eixo], ordem: &[usize]) -> Projeto {
    let mut p = Projeto::novo("t");
    let amb = inserir(
        &mut p,
        Ambiente {
            nome: "A".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 0,
        },
    );
    for &i in ordem {
        let (de, ate, e, lado) = eixos[i];
        inserir(
            &mut p,
            Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(de.0, de.1),
                fim: PontoPlanta::novo(ate.0, ate.1),
                espessura: e,
                altura: 2700.0,
                lado_referencia: lado,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            },
        );
    }
    p
}

/// As paredes com a junção de antes (`usar_nos = false`) ou com a conta de nó, e os avisos.
fn juntadas(p: &Projeto, usar_nos: bool) -> (Vec<ParedeGeo>, Vec<AvisoDaVista>) {
    let mut avisos = Vec::new();
    let mut v = paredes_sem_juncao(p, None, None, &LimitesDaVista::default(), &mut avisos);
    juntar_com(&mut v, &mut avisos, usar_nos);
    (v, avisos)
}

fn n_miolos(v: &[ParedeGeo]) -> usize {
    v.iter().flat_map(|g| g.miolo).flatten().count()
}

fn miolos(v: &[ParedeGeo]) -> Vec<(f64, f64)> {
    v.iter()
        .flat_map(|g| g.miolo)
        .flatten()
        .map(|m| m.ponto)
        .collect()
}

fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
    dist(a, b) <= 1e-6
}

fn pecas_de(v: &[ParedeGeo]) -> Vec<Vec<(f64, f64)>> {
    v.iter().flat_map(|g| pecas_da_parede(g, &[])).collect()
}

/// A soma das áreas das peças (cada uma com área positiva).
fn soma_das_pecas(v: &[ParedeGeo]) -> f64 {
    pecas_de(v).iter().map(|p| area_com_sinal(p).abs()).sum()
}

/// A área da união das peças, pelo contorno (sem laço de dentro).
fn area_da_uniao(v: &[ParedeGeo]) -> f64 {
    let polis: Vec<Poligono> = pecas_de(v).into_iter().filter_map(Poligono::novo).collect();
    let mut trabalho = u64::MAX;
    let (pedacos, _) = contorno_da_uniao(&polis, &mut trabalho, 2000.0);
    let (area, abertos) = area_dos_lacos_de_fora(&pedacos);
    assert_eq!(abertos, 0, "laço que não fecha");
    area
}

/// As duas áreas da união: a de fora (laços de fora) e a líquida (`0,5 * soma de cruz` de todos os
/// pedaços do contorno, que desconta o buraco). As duas têm de ser iguais à soma das peças.
fn areas_da_uniao(v: &[ParedeGeo]) -> (f64, f64) {
    let polis: Vec<Poligono> = pecas_de(v).into_iter().filter_map(Poligono::novo).collect();
    let mut trabalho = u64::MAX;
    let (pedacos, _) = contorno_da_uniao(&polis, &mut trabalho, 2000.0);
    let (fora, abertos) = area_dos_lacos_de_fora(&pedacos);
    assert_eq!(abertos, 0, "laço que não fecha");
    let liquida = 0.5 * pedacos.iter().map(|p| cruz(p.a, p.b)).sum::<f64>();
    (fora, liquida)
}

/// Confere as duas áreas da união contra a soma das áreas das peças.
fn afirma_areas(v: &[ParedeGeo], tolerancia: f64) {
    let soma = soma_das_pecas(v);
    let (fora, liquida) = areas_da_uniao(v);
    assert!((soma - fora).abs() <= tolerancia, "soma {soma} fora {fora}");
    assert!(
        (soma - liquida).abs() <= tolerancia,
        "soma {soma} líquida {liquida}"
    );
}

/// Os cantos das faces nas pontas com miolo, sem repetir.
fn encontros(v: &[ParedeGeo]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for g in v {
        for (fim, miolo) in g.miolo.iter().enumerate() {
            if miolo.is_none() {
                continue;
            }
            let s = if fim == 1 { g.s_fim } else { g.s_ini };
            for (k, &sk) in s.iter().enumerate() {
                let q = g.ponto(sk, g.f[k]);
                if !out.iter().any(|&o| perto(o, q)) {
                    out.push(q);
                }
            }
        }
    }
    out
}

fn afirma_pontos(achados: &[(f64, f64)], esperados: &[(f64, f64)]) {
    assert_eq!(achados.len(), esperados.len(), "{achados:?}");
    for e in esperados {
        assert!(
            achados.iter().any(|&a| perto(a, *e)),
            "falta {e:?} em {achados:?}"
        );
    }
}

/// Os `s` de cada parede são os mesmos (as duas junções).
fn mesmos_s(a: &[ParedeGeo], b: &[ParedeGeo]) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        for k in 0..2 {
            assert!(
                (x.s_ini[k] - y.s_ini[k]).abs() <= 1e-9,
                "{:?} {:?}",
                x.s_ini,
                y.s_ini
            );
            assert!(
                (x.s_fim[k] - y.s_fim[k]).abs() <= 1e-9,
                "{:?} {:?}",
                x.s_fim,
                y.s_fim
            );
        }
    }
}

fn conta_agudas(avisos: &[AvisoDaVista]) -> usize {
    avisos
        .iter()
        .filter(|a| matches!(a.codigo, CodigoDeAviso::JuncaoAguda))
        .count()
}

/// A parede que vai de `inicio` a `fim` (a posição, sem a ordem dos `Id`).
fn achar(v: &[ParedeGeo], inicio: (f64, f64), fim: (f64, f64)) -> &ParedeGeo {
    v.iter()
        .find(|g| perto(g.inicio, inicio) && perto(g.ponto(g.comprimento, 0.0), fim))
        .expect("parede")
}

fn invertido(e: Eixo) -> Eixo {
    (e.1, e.0, e.2, e.3)
}

/// O exemplo: W1 (0,0)-(4000,0), W2 (4000,0)-(8000,0), P (4000,0)-(4000,-3000), paredes de 150.
fn exemplo(lado: LadoReferencia) -> [Eixo; 3] {
    [
        ((0.0, 0.0), (4000.0, 0.0), 150.0, lado),
        ((4000.0, 0.0), (8000.0, 0.0), 150.0, lado),
        ((4000.0, 0.0), (4000.0, -3000.0), 150.0, lado),
    ]
}

/// Paredes a partir da origem, cada uma de 3000 mm no ângulo dado (graus).
fn raios(graus: [f64; 3], espessuras: [f64; 3], lado: LadoReferencia) -> Vec<Eixo> {
    graus
        .iter()
        .zip(espessuras)
        .map(|(&g, e)| {
            let r = g.to_radians();
            ((0.0, 0.0), (3000.0 * r.cos(), 3000.0 * r.sin()), e, lado)
        })
        .collect()
}

#[test]
fn exemplo_nas_seis_ordens_e_com_cada_parede_ao_contrario() {
    let ordens = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let base = exemplo(LadoReferencia::Centro);
    for ordem in ordens {
        for mascara in 0..8usize {
            let eixos: Vec<Eixo> = base
                .iter()
                .enumerate()
                .map(|(i, &e)| {
                    if ((mascara >> i) & 1) == 1 {
                        invertido(e)
                    } else {
                        e
                    }
                })
                .collect();
            let p = projeto(&eixos, &ordem);
            let (v, avisos) = juntadas(&p, true);
            assert!(avisos.is_empty(), "ordem {ordem:?}, máscara {mascara}");
            assert_eq!(n_miolos(&v), 3, "ordem {ordem:?}, máscara {mascara}");
            for m in miolos(&v) {
                assert!(perto(m, (4000.0, -25.0)), "{m:?}");
            }
            afirma_pontos(
                &encontros(&v),
                &[(4000.0, 75.0), (3925.0, -75.0), (4075.0, -75.0)],
            );
            assert!(
                (soma_das_pecas(&v) - 1_638_750.0).abs() <= 1e-6,
                "{}",
                soma_das_pecas(&v)
            );
        }
    }
}

#[test]
fn exemplo_com_os_s_da_conta() {
    let p = projeto(&exemplo(LadoReferencia::Centro), &[0, 1, 2]);
    let (v, _) = juntadas(&p, true);
    // As paredes saem na ordem dos `Id` (não da inserção): acha cada uma pela geometria.
    let w1 = achar(&v, (0.0, 0.0), (4000.0, 0.0));
    let w2 = achar(&v, (4000.0, 0.0), (8000.0, 0.0));
    let pp = achar(&v, (4000.0, 0.0), (4000.0, -3000.0));
    // W1: a norte (face 1) acaba em 4000 e a sul (face 0) em 3925. W2: a norte começa em 0 e a sul
    // em 75. P: as duas faces começam em 75.
    assert!((w1.s_fim[1] - 4000.0).abs() <= 1e-6 && (w1.s_fim[0] - 3925.0).abs() <= 1e-6);
    assert!((w2.s_ini[1] - 0.0).abs() <= 1e-6 && (w2.s_ini[0] - 75.0).abs() <= 1e-6);
    assert!((pp.s_ini[0] - 75.0).abs() <= 1e-6 && (pp.s_ini[1] - 75.0).abs() <= 1e-6);
}

#[test]
fn cruz_em_quatro_ordens_tem_miolo_no_centro_e_uniao_certa() {
    let c = LadoReferencia::Centro;
    let eixos: [Eixo; 4] = [
        ((0.0, 0.0), (4000.0, 0.0), 150.0, c),
        ((4000.0, 0.0), (8000.0, 0.0), 150.0, c),
        ((4000.0, 0.0), (4000.0, -3000.0), 150.0, c),
        ((4000.0, 0.0), (4000.0, 3000.0), 150.0, c),
    ];
    for ordem in [[0, 1, 2, 3], [3, 2, 1, 0], [2, 0, 3, 1], [1, 3, 0, 2]] {
        let p = projeto(&eixos, &ordem);
        let (v, avisos) = juntadas(&p, true);
        assert!(avisos.is_empty(), "ordem {ordem:?}");
        assert_eq!(n_miolos(&v), 4, "ordem {ordem:?}");
        for m in miolos(&v) {
            assert!(perto(m, (4000.0, 0.0)), "{m:?}");
        }
        assert!((soma_das_pecas(&v) - 2_077_500.0).abs() <= 1e-6);
        assert!((area_da_uniao(&v) - 2_077_500.0).abs() <= 1e-3);
    }
}

#[test]
fn degrau_entre_paredes_de_espessuras_diferentes_soma_a_uniao_sem_aviso() {
    let c = LadoReferencia::Centro;
    let eixos: [Eixo; 3] = [
        ((0.0, 0.0), (4000.0, 0.0), 150.0, c),
        ((4000.0, 0.0), (8000.0, 0.0), 300.0, c),
        ((4000.0, 0.0), (4000.0, -3000.0), 150.0, c),
    ];
    for ordem in [[0, 1, 2], [2, 1, 0]] {
        let p = projeto(&eixos, &ordem);
        let (v, avisos) = juntadas(&p, true);
        assert!(avisos.is_empty(), "ordem {ordem:?}");
        afirma_areas(&v, 1e-3);
        // O degrau tem dono: um triângulo a mais, na ponta de canto mais longe do nó (a de W2).
        let com_degrau = v
            .iter()
            .flat_map(|g| g.miolo)
            .flatten()
            .filter(|m| m.degrau.is_some())
            .count();
        assert_eq!(com_degrau, 1, "{ordem:?}");
    }
}

#[test]
fn lado_de_referencia_todo_esquerdo_todo_direito_e_misto_soma_a_uniao_sem_aviso() {
    let e = LadoReferencia::Esquerdo;
    let d = LadoReferencia::Direito;
    let c = LadoReferencia::Centro;
    let casos: [[LadoReferencia; 3]; 3] = [[e, e, e], [d, d, d], [e, c, d]];
    for lados in casos {
        let mut eixos = exemplo(c);
        for (eixo, lado) in eixos.iter_mut().zip(lados) {
            eixo.3 = lado;
        }
        let p = projeto(&eixos, &[0, 1, 2]);
        let (v, avisos) = juntadas(&p, true);
        let textos: Vec<&str> = avisos.iter().map(|a| a.mensagem.as_str()).collect();
        assert!(avisos.is_empty(), "{lados:?}: {textos:?}");
        afirma_areas(&v, 1e-3);
        if lados == [e, c, d] {
            // O triângulo do degrau tem de estar nas peças. Um nó que o perde deixa um recorte que
            // as duas áreas não veem (ele toca o contorno de fora), então confere-se o triângulo.
            let (miolo, [a, b]) = v
                .iter()
                .flat_map(|g| g.miolo)
                .flatten()
                .find_map(|m| m.degrau.map(|d| (m.ponto, d)))
                .expect("degrau no caso misto");
            let tem = pecas_de(&v).iter().any(|p| {
                p.len() == 3
                    && [miolo, a, b]
                        .iter()
                        .all(|q| p.iter().any(|x| perto(*x, *q)))
            });
            assert!(tem, "o triângulo do degrau não está nas peças");
        }
    }
}

#[test]
fn angulos_de_tres_paredes_somam_a_uniao() {
    let espessuras = [100.0, 150.0, 200.0];
    for graus in [[0.0, 120.0, 240.0], [0.0, 45.0, 90.0]] {
        let eixos = raios(graus, espessuras, LadoReferencia::Centro);
        let p = projeto(&eixos, &[0, 1, 2]);
        let (v, _) = juntadas(&p, true);
        assert_eq!(n_miolos(&v), 3, "{graus:?}");
        afirma_areas(&v, 1e-3 * 3.0);
    }
}

#[test]
fn angulo_agudo_demais_falha_o_no_e_volta_ao_de_antes_com_um_aviso() {
    let eixos = raios([0.0, 1.0, 180.0], [150.0; 3], LadoReferencia::Centro);
    let p = projeto(&eixos, &[0, 1, 2]);
    let (bom, av_bom) = juntadas(&p, true);
    let (antes, av_antes) = juntadas(&p, false);
    assert_eq!(n_miolos(&bom), 0);
    mesmos_s(&bom, &antes);
    assert_eq!(conta_agudas(&av_bom), conta_agudas(&av_antes) + 1);
    assert_eq!(av_bom.len(), av_antes.len() + 1);
}

#[test]
fn parede_curta_demais_volta_ao_de_antes_com_aviso() {
    let c = LadoReferencia::Centro;
    let mut eixos = exemplo(c);
    eixos[2] = ((4000.0, 0.0), (4000.0, -60.0), 150.0, c);
    let p = projeto(&eixos, &[0, 1, 2]);
    let (v, av) = juntadas(&p, true);
    let (antes, av_antes) = juntadas(&p, false);
    assert_eq!(n_miolos(&v), 0);
    mesmos_s(&v, &antes);
    assert_eq!(av.len(), av_antes.len() + 1);
    assert!(
        av.iter()
            .any(|a| a.mensagem.starts_with("Encontro de três"))
    );
}

#[test]
fn porta_no_comeco_da_parede_nao_apaga_a_fatia_do_miolo() {
    let p = projeto(&exemplo(LadoReferencia::Centro), &[0, 1, 2]);
    let (v, _) = juntadas(&p, true);
    let parede_p = v
        .iter()
        .find(|g| perto(g.ponto(g.comprimento, 0.0), (4000.0, -3000.0)))
        .expect("parede P");
    let miolo = parede_p.miolo[0]
        .expect("miolo da ponta inicial de P")
        .ponto;
    let pecas = pecas_da_parede(parede_p, &[(0.0, 800.0)]);
    assert!(
        pecas
            .iter()
            .any(|peca| peca.iter().any(|&q| perto(q, miolo))),
        "{pecas:?}"
    );
}

/// Quantos laços fechados tem o contorno: pedaços que se tocam pelas pontas formam um laço.
fn lacos(pedacos: &[Pedaco]) -> usize {
    fn raiz(pai: &mut [usize], mut i: usize) -> usize {
        while pai[i] != i {
            pai[i] = pai[pai[i]];
            i = pai[i];
        }
        i
    }
    let n = pedacos.len();
    let mut pai: Vec<usize> = (0..n).collect();
    for i in 0..n {
        for j in (i + 1)..n {
            let liga = [pedacos[i].a, pedacos[i].b].iter().any(|&x| {
                [pedacos[j].a, pedacos[j].b]
                    .iter()
                    .any(|&y| dist(x, y) <= TOL)
            });
            if liga {
                let (ri, rj) = (raiz(&mut pai, i), raiz(&mut pai, j));
                pai[ri] = rj;
            }
        }
    }
    (0..n).filter(|&i| raiz(&mut pai, i) == i).count()
}

fn contorno_de(v: &[ParedeGeo]) -> Vec<Pedaco> {
    let polis: Vec<Poligono> = pecas_de(v).into_iter().filter_map(Poligono::novo).collect();
    let mut trabalho = u64::MAX;
    contorno_da_uniao(&polis, &mut trabalho, 2000.0).0
}

#[test]
fn vazio_dentro_do_no_nao_vira_furo() {
    let p = projeto(&exemplo(LadoReferencia::Centro), &[0, 1, 2]);
    let (v, _) = juntadas(&p, true);
    assert_eq!(lacos(&contorno_de(&v)), 1);
    let c = LadoReferencia::Centro;
    let eixos = [
        ((0.0, 0.0), (4000.0, 0.0), 150.0, c),
        ((4000.0, 0.0), (8000.0, 0.0), 150.0, c),
        ((4000.0, 0.0), (4000.0, -3000.0), 150.0, c),
        ((4000.0, 0.0), (4000.0, 3000.0), 150.0, c),
    ];
    let p = projeto(&eixos, &[0, 1, 2, 3]);
    let (v, _) = juntadas(&p, true);
    assert_eq!(lacos(&contorno_de(&v)), 1);
}

/// Gerador pseudoaleatório de semente fixa (xorshift64): o sorteio é o mesmo em toda rodada.
struct Gerador(u64);

impl Gerador {
    fn prox(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn real(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * ((self.prox() >> 11) as f64 / (1u64 << 53) as f64)
    }
}

/// `k` ângulos (graus) de 0 a 360, duas a duas separadas por 25 graus ou mais (com a volta).
fn angulos_separados(g: &mut Gerador, k: usize) -> Vec<f64> {
    angulos_com_folga(g, k, 25.0)
}

/// `k` ângulos sorteados, com `folga` graus ou mais entre vizinhas (incluindo a volta).
fn angulos_com_folga(g: &mut Gerador, k: usize, folga: f64) -> Vec<f64> {
    loop {
        let mut a: Vec<f64> = (0..k).map(|_| g.real(0.0, 360.0)).collect();
        a.sort_by(f64::total_cmp);
        let ok = (0..k).all(|i| {
            let prox = if i + 1 < k { a[i + 1] } else { a[0] + 360.0 };
            prox - a[i] >= folga
        });
        if ok {
            return a;
        }
    }
}

/// Um grupo do sorteio: `n` nós a partir da origem, com `angulos_fixos` (0, 90, 180 e 270 graus) ou
/// angulos sorteados (3 a 5 paredes, 25 graus ou mais entre si), lados `Centro` ou sorteados, e
/// espessuras de `e_min` a `e_max`. Cada nó que fecha confere as duas áreas da união. Devolve quantos
/// nós não fecharam a conta.
fn sorteio(
    semente: u64,
    n: usize,
    angulos_fixos: bool,
    lados_misturados: bool,
    e_min: f64,
    e_max: f64,
) -> usize {
    let mut g = Gerador(semente);
    let mut falhas = 0usize;
    for _ in 0..n {
        let angulos: Vec<f64> = if angulos_fixos {
            vec![0.0, 90.0, 180.0, 270.0]
        } else {
            let k = 3 + (g.prox() % 3) as usize;
            angulos_separados(&mut g, k)
        };
        let k = angulos.len();
        let eixos: Vec<Eixo> = angulos
            .iter()
            .map(|&a| {
                let e = g.real(e_min, e_max);
                let lado = if lados_misturados {
                    match g.prox() % 3 {
                        0 => LadoReferencia::Centro,
                        1 => LadoReferencia::Esquerdo,
                        _ => LadoReferencia::Direito,
                    }
                } else {
                    LadoReferencia::Centro
                };
                let r = a.to_radians();
                ((0.0, 0.0), (3000.0 * r.cos(), 3000.0 * r.sin()), e, lado)
            })
            .collect();
        let ordem: Vec<usize> = (0..k).collect();
        let p = projeto(&eixos, &ordem);
        let (v, _) = juntadas(&p, true);
        if n_miolos(&v) != k {
            falhas += 1;
            continue;
        }
        afirma_areas(&v, 1e-3 * k as f64);
    }
    falhas
}

#[test]
fn sorteio_grupo_a_angulos_retos_centro_nenhum_no_falha() {
    let falhas = sorteio(0x9E37_79B9_7F4A_7C15, 300, true, false, 50.0, 300.0);
    eprintln!("sorteio (a): {falhas} de 300 nós não fecharam a conta");
    assert_eq!(falhas, 0);
}

#[test]
fn sorteio_grupo_b_angulos_livres_centro_ate_8_por_cento() {
    let falhas = sorteio(0x2545_F491_4F6C_DD1D, 300, false, false, 50.0, 300.0);
    eprintln!("sorteio (b): {falhas} de 300 nós não fecharam a conta");
    assert!(falhas <= 24, "{falhas} de 300");
}

#[test]
fn sorteio_grupo_c_angulos_retos_lados_misturados_ate_30_por_cento() {
    let falhas = sorteio(0x1234_5678_9ABC_DEF0, 300, true, true, 100.0, 200.0);
    eprintln!("sorteio (c): {falhas} de 300 nós não fecharam a conta");
    assert!(falhas <= 90, "{falhas} de 300");
}

/// Como `projeto`, mas as paredes em `demolir` (índices de `eixos`) têm a fase Demolir.
fn projeto_com_fases(eixos: &[Eixo], ordem: &[usize], demolir: &[usize]) -> Projeto {
    let mut p = Projeto::novo("t");
    let amb = inserir(
        &mut p,
        Ambiente {
            nome: "A".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 0,
        },
    );
    for &i in ordem {
        let (de, ate, e, lado) = eixos[i];
        let fase = if demolir.contains(&i) {
            Fase::Demolir
        } else {
            Fase::Existente
        };
        inserir(
            &mut p,
            Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(de.0, de.1),
                fim: PontoPlanta::novo(ate.0, ate.1),
                espessura: e,
                altura: 2700.0,
                lado_referencia: lado,
                fase,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            },
        );
    }
    p
}

/// Os 6 ordens das três paredes do exemplo.
const SEIS_ORDENS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

#[test]
fn pontas_que_nao_coincidem_no_mesmo_no_fecham_com_as_faces_no_ponto_do_no() {
    let c = LadoReferencia::Centro;
    for d in [0.5, -0.5] {
        let eixos: [Eixo; 3] = [
            ((0.0, 0.0), (4000.0 + d, 0.0), 150.0, c),
            ((4000.0, 0.0), (8000.0, 0.0), 150.0, c),
            ((4000.0, 0.0), (4000.0, -3000.0), 150.0, c),
        ];
        for ordem in SEIS_ORDENS {
            let p = projeto(&eixos, &ordem);
            let (v, avisos) = juntadas(&p, true);
            assert!(avisos.is_empty(), "d {d}, ordem {ordem:?}");
            assert_eq!(n_miolos(&v), 3, "d {d}, ordem {ordem:?}");
            afirma_areas(&v, 150.0);
            // A face norte de W1 acaba onde começa a de W2 (o mesmo x do nó).
            let w1 = achar(&v, (0.0, 0.0), (4000.0 + d, 0.0));
            let w2 = achar(&v, (4000.0, 0.0), (8000.0, 0.0));
            let x1 = w1.ponto(w1.s_fim[1], w1.f[1]).0;
            let x2 = w2.ponto(w2.s_ini[1], w2.f[1]).0;
            assert!((x1 - x2).abs() <= 1e-6, "d {d}, ordem {ordem:?}: {x1} {x2}");
        }
    }
}

#[test]
fn quase_em_linha_com_espessuras_diferentes_nao_leva_o_encontro_para_longe() {
    let c = LadoReferencia::Centro;
    for graus in [-1.0_f64, -3.0] {
        let r = graus.to_radians();
        let eixos: [Eixo; 3] = [
            ((-4000.0, 0.0), (0.0, 0.0), 150.0, c),
            ((0.0, 0.0), (4000.0 * r.cos(), 4000.0 * r.sin()), 200.0, c),
            ((0.0, 0.0), (0.0, -3000.0), 150.0, c),
        ];
        let p = projeto(&eixos, &[0, 1, 2]);
        let (v, avisos) = juntadas(&p, true);
        assert!(avisos.is_empty(), "{graus}: {:?}", avisos.len());
        let w1 = achar(&v, (-4000.0, 0.0), (0.0, 0.0));
        assert!(
            (4000.0 - w1.s_fim[1]).abs() < 1.0,
            "{graus}: face norte acaba em {}",
            w1.s_fim[1]
        );
        afirma_areas(&v, 1.0);
    }
    // Com W2 de 150 a -1 grau o encontro é de verdade, perto do nó: sem aviso, soma = união.
    let r = (-1.0_f64).to_radians();
    let eixos: [Eixo; 3] = [
        ((-4000.0, 0.0), (0.0, 0.0), 150.0, c),
        ((0.0, 0.0), (4000.0 * r.cos(), 4000.0 * r.sin()), 150.0, c),
        ((0.0, 0.0), (0.0, -3000.0), 150.0, c),
    ];
    let p = projeto(&eixos, &[0, 1, 2]);
    let (v, avisos) = juntadas(&p, true);
    assert!(avisos.is_empty());
    afirma_areas(&v, 1.0);
}

/// A área da projeção com a regra antiga: as paredes sem junção, depois `juntar_com(false)`.
fn area_com_regra_antiga(p: &Projeto) -> f64 {
    let mut avisos = Vec::new();
    let mut v = paredes_sem_juncao(p, None, None, &LimitesDaVista::default(), &mut avisos);
    juntar_com(&mut v, &mut avisos, false);
    let polis: Vec<Poligono> = v
        .iter()
        .filter(|g| g.fase != Fase::Demolir)
        .flat_map(|g| pecas_da_parede(g, &[]))
        .filter_map(Poligono::novo)
        .collect();
    let mut trabalho = u64::MAX;
    let (pedacos, _) = contorno_da_uniao(&polis, &mut trabalho, 2000.0);
    area_dos_lacos_de_fora(&pedacos).0
}

#[test]
fn area_da_projecao_usa_a_regra_antiga_com_parede_demolir() {
    let c = LadoReferencia::Centro;
    let eixos: [Eixo; 3] = [
        ((0.0, 0.0), (4000.0, 0.0), 150.0, c),
        ((4000.0, 0.0), (4000.0, 3000.0), 150.0, c),
        ((4000.0, 0.0), (8000.0, 0.0), 150.0, c),
    ];
    for ordem in [[0, 1, 2], [2, 1, 0]] {
        let p = projeto_com_fases(&eixos, &ordem, &[2]);
        let area =
            super::planta::area_da_projecao_das_paredes(&p, None, &LimitesDaVista::default())
                .ok()
                .flatten()
                .expect("área da projeção");
        let antiga = area_com_regra_antiga(&p);
        assert!(
            (area - antiga).abs() <= 1e-3,
            "ordem {ordem:?}: {area} {antiga}"
        );
    }
}

#[test]
fn l_com_numeros_fixos() {
    let c = LadoReferencia::Centro;
    let p = projeto(
        &[
            ((0.0, 0.0), (4000.0, 0.0), 150.0, c),
            ((4000.0, 0.0), (4000.0, 3000.0), 150.0, c),
        ],
        &[0, 1],
    );
    let (v, avisos) = juntadas(&p, true);
    assert!(avisos.is_empty());
    let a = achar(&v, (0.0, 0.0), (4000.0, 0.0));
    let b = achar(&v, (4000.0, 0.0), (4000.0, 3000.0));
    assert_eq!(a.s_fim, [4075.0, 3925.0]);
    assert_eq!(b.s_ini, [-75.0, 75.0]);
    assert_eq!(n_miolos(&v), 0);
}

#[test]
fn t_com_numeros_fixos() {
    let c = LadoReferencia::Centro;
    let p = projeto(
        &[
            ((0.0, 0.0), (4000.0, 0.0), 150.0, c),
            ((2000.0, 0.0), (2000.0, 3000.0), 150.0, c),
        ],
        &[0, 1],
    );
    let (v, avisos) = juntadas(&p, true);
    assert!(avisos.is_empty());
    let a = achar(&v, (0.0, 0.0), (4000.0, 0.0));
    let b = achar(&v, (2000.0, 0.0), (2000.0, 3000.0));
    assert_eq!(b.s_ini, [75.0, 75.0]);
    assert_eq!(a.s_ini, [0.0, 0.0]);
    assert_eq!(a.s_fim, [4000.0, 4000.0]);
    assert_eq!(n_miolos(&v), 0);
}

#[test]
fn continuacao_com_numeros_fixos() {
    let c = LadoReferencia::Centro;
    let p = projeto(
        &[
            ((0.0, 0.0), (4000.0, 0.0), 150.0, c),
            ((4000.0, 0.0), (8000.0, 0.0), 150.0, c),
        ],
        &[0, 1],
    );
    let (v, avisos) = juntadas(&p, true);
    assert!(avisos.is_empty());
    for g in &v {
        assert_eq!(g.s_ini, [0.0, 0.0]);
        assert_eq!(g.s_fim, [4000.0, 4000.0]);
    }
    assert_eq!(n_miolos(&v), 0);
}

/// O caso do sorteio do grupo b (semente 0x2545_F491_4F6C_DD1D, 5 paredes), com as espessuras dele.
/// Duas paredes (18,67 e 198,05 graus) quase em linha. Resultado esperado: o nó FECHA, com os 5
/// miolos, sem aviso, e soma = união (1 mm²). Se um dia não fechar, o aviso sai e a geometria é a
/// da regra antiga; este teste então falha, e a mudança precisa de decisão.
#[test]
fn caso_do_sorteio_quase_em_linha_fecha_com_soma_igual_a_uniao() {
    let c = LadoReferencia::Centro;
    let angulos: [f64; 5] = [
        18.67122790271116,
        47.21473769347003,
        86.24693705351704,
        166.30130692399493,
        198.05331954693472,
    ];
    let espessuras: [f64; 5] = [
        166.0231503317066,
        229.65157658713835,
        69.88938840518342,
        182.73236033418308,
        235.37583921501513,
    ];
    let eixos: Vec<Eixo> = angulos
        .iter()
        .zip(espessuras)
        .map(|(&a, e)| {
            let r = a.to_radians();
            ((0.0, 0.0), (3000.0 * r.cos(), 3000.0 * r.sin()), e, c)
        })
        .collect();
    let ordem: Vec<usize> = (0..5).collect();
    let p = projeto(&eixos, &ordem);
    let (v, avisos) = juntadas(&p, true);
    assert!(avisos.is_empty(), "{:?}", avisos.len());
    assert_eq!(n_miolos(&v), 5);
    afirma_areas(&v, 1.0);
}

/// Confere um nó bom: sem aviso, um miolo por ponta, e soma das peças = área da união (1 mm²).
fn afirma_no_bom(eixos: &[Eixo], ordem: &[usize], contexto: &str) {
    let p = projeto(eixos, ordem);
    let (v, avisos) = juntadas(&p, true);
    assert!(
        avisos.is_empty(),
        "{contexto}, ordem {ordem:?}: avisos {}",
        avisos.len()
    );
    assert_eq!(
        n_miolos(&v),
        eixos.len(),
        "{contexto}, ordem {ordem:?}: o nó não fechou"
    );
    afirma_areas(&v, 1.0);
}

#[test]
fn tres_paredes_a_0_120_e_240_graus_fecham_com_lado_esquerdo_e_direito() {
    for lado in [LadoReferencia::Esquerdo, LadoReferencia::Direito] {
        let eixos: Vec<Eixo> = [0.0_f64, 120.0, 240.0]
            .iter()
            .map(|&a| {
                let r = a.to_radians();
                (
                    (0.0, 0.0),
                    (3000.0 * r.cos(), 3000.0 * r.sin()),
                    150.0,
                    lado,
                )
            })
            .collect();
        for ordem in SEIS_ORDENS {
            afirma_no_bom(&eixos, &ordem, &format!("{lado:?}"));
        }
    }
}

#[test]
fn p_a_menos_90_graus_no_no_de_duas_em_linha_fecha_a_90_01_e_a_89_99() {
    let c = LadoReferencia::Esquerdo;
    for graus in [-90.01_f64, -89.99] {
        let r = graus.to_radians();
        let eixos: [Eixo; 3] = [
            ((0.0, 0.0), (4000.0, 0.0), 150.0, c),
            ((4000.0, 0.0), (8000.0, 0.0), 150.0, c),
            (
                (4000.0, 0.0),
                (4000.0 + 3000.0 * r.cos(), 3000.0 * r.sin()),
                150.0,
                c,
            ),
        ];
        for ordem in SEIS_ORDENS {
            afirma_no_bom(&eixos, &ordem, &format!("{graus} graus"));
        }
    }
}

#[test]
fn t_de_tres_pontas_girado_30_graus_fecha_com_lados_iguais_e_misturados() {
    // O T do contrato J1: W1 e W2 em linha e P a 90 graus, de 150. Girado 30 graus em torno do nó.
    let centro = (2000.0, 0.0);
    let gira = |q: (f64, f64)| {
        let r = 30.0_f64.to_radians();
        let (x, y) = (q.0 - centro.0, q.1 - centro.1);
        (
            centro.0 + x * r.cos() - y * r.sin(),
            centro.1 + x * r.sin() + y * r.cos(),
        )
    };
    let base: [((f64, f64), (f64, f64)); 3] = [
        ((0.0, 0.0), (2000.0, 0.0)),
        ((2000.0, 0.0), (4000.0, 0.0)),
        ((2000.0, 0.0), (2000.0, 3000.0)),
    ];
    let combinacoes = [
        [LadoReferencia::Esquerdo; 3],
        [LadoReferencia::Direito; 3],
        [
            LadoReferencia::Esquerdo,
            LadoReferencia::Direito,
            LadoReferencia::Centro,
        ],
    ];
    for lados in combinacoes {
        let eixos: Vec<Eixo> = base
            .iter()
            .zip(lados)
            .map(|(&(de, ate), lado)| (gira(de), gira(ate), 150.0, lado))
            .collect();
        for ordem in SEIS_ORDENS {
            afirma_no_bom(&eixos, &ordem, &format!("{lados:?}"));
        }
    }
}

#[test]
fn quase_em_linha_para_o_outro_lado_com_1_e_3_graus_fecha_o_no() {
    let c = LadoReferencia::Centro;
    for graus in [1.0_f64, 3.0] {
        let r = graus.to_radians();
        let eixos: [Eixo; 3] = [
            ((-4000.0, 0.0), (0.0, 0.0), 150.0, c),
            ((0.0, 0.0), (4000.0 * r.cos(), 4000.0 * r.sin()), 200.0, c),
            ((0.0, 0.0), (0.0, -3000.0), 150.0, c),
        ];
        for ordem in SEIS_ORDENS {
            afirma_no_bom(&eixos, &ordem, &format!("{graus} graus"));
        }
    }
}

/// O sorteio do grupo d: `n` nós de 3 a 5 paredes, ângulos com 20 graus ou mais entre vizinhas,
/// espessuras de 100, 150 ou 200 e lados sorteados. Devolve quantos nós não fecharam a conta; cada
/// nó que fecha confere as áreas (1 mm² de tolerância).
fn sorteio_d(semente: u64, n: usize) -> usize {
    let mut g = Gerador(semente);
    let mut falhas = 0usize;
    for _ in 0..n {
        let k = 3 + (g.prox() % 3) as usize;
        let angulos = angulos_com_folga(&mut g, k, 20.0);
        let eixos: Vec<Eixo> = angulos
            .iter()
            .map(|&a| {
                let e = [100.0, 150.0, 200.0][(g.prox() % 3) as usize];
                let lado = match g.prox() % 3 {
                    0 => LadoReferencia::Centro,
                    1 => LadoReferencia::Esquerdo,
                    _ => LadoReferencia::Direito,
                };
                let r = a.to_radians();
                ((0.0, 0.0), (3000.0 * r.cos(), 3000.0 * r.sin()), e, lado)
            })
            .collect();
        let ordem: Vec<usize> = (0..k).collect();
        let p = projeto(&eixos, &ordem);
        let (v, _) = juntadas(&p, true);
        if n_miolos(&v) != k {
            falhas += 1;
            continue;
        }
        afirma_areas(&v, 1.0);
    }
    falhas
}

#[test]
fn sorteio_grupo_d_angulos_de_20_graus_espessuras_100_150_200_lados_misturados() {
    let falhas = sorteio_d(0xD1D0_2026_1228_0001, 300);
    eprintln!("sorteio (d): {falhas} de 300 nós não fecharam a conta");
    // Achado: 31 de 300 (10,3%), na regra de 15 graus. Teto = 31 + 2 pontos percentuais (6 nós).
    assert!(falhas <= 37, "{falhas} de 300");
}

/// Uma parede de `de` a `ate` no ambiente `amb`, 150 mm, `Centro`, inserida no projeto.
fn parede_em(p: &mut Projeto, amb: Id<Ambiente>, de: (f64, f64), ate: (f64, f64)) -> Id<Parede> {
    inserir(
        p,
        Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(de.0, de.1),
            fim: PontoPlanta::novo(ate.0, ate.1),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        },
    )
}

/// Os avisos da montagem e da junção, com código, objeto e texto exatos, na ordem da conta: a
/// parede de comprimento zero sai primeiro (é da montagem); depois as duas pontas agudas (A e B,
/// no mesmo ponto), em ordem de `Id`; depois a parede curta (C), que a junção põe por último.
/// Os Ids são sorteados (UUID v4), então a expectativa ordena as agudas pelo `Id`.
#[test]
fn avisos_da_juncao_saem_com_codigo_objeto_texto_e_ordem() {
    let mut p = Projeto::novo("t");
    let amb = inserir(
        &mut p,
        Ambiente {
            nome: "A".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 0,
        },
    );
    // C vem primeiro na inserção, mas o `Id` é sorteado: o teste não depende dele.
    let c = parede_em(&mut p, amb, (10000.0, 0.0), (10050.0, 0.0));
    let _d = parede_em(&mut p, amb, (10050.0, 0.0), (10050.0, 3000.0));
    let z = parede_em(&mut p, amb, (30000.0, 0.0), (30000.0, 1000.0));
    let a = parede_em(&mut p, amb, (0.0, 0.0), (4000.0, 0.0));
    let b = parede_em(&mut p, amb, (0.0, 0.0), (4000.0, 100.0));
    // A parede Z entra com 1000 mm e vira de comprimento zero como num arquivo antigo.
    let p = com_parede_de_comprimento_zero(&p, (30000.0, 0.0));

    let (_, avisos) = juntadas(&p, true);

    let agudo = "Junção de ângulo agudo demais (ou paralela): a ponta da parede ficou sem ajuste.";
    let curta = "Parede curta demais para a junção: a ponta ficou sem ajuste.";
    let mut agudas = [a, b];
    agudas.sort();
    let esperado: Vec<(CodigoDeAviso, Option<IdQualquer>, String)> = vec![
        (
            CodigoDeAviso::ParedeSemCorpo,
            Some(IdQualquer::de(z)),
            "Parede tem comprimento zero; ficou de fora da vista.".to_owned(),
        ),
        (
            CodigoDeAviso::JuncaoAguda,
            Some(IdQualquer::de(agudas[0])),
            agudo.to_owned(),
        ),
        (
            CodigoDeAviso::JuncaoAguda,
            Some(IdQualquer::de(agudas[1])),
            agudo.to_owned(),
        ),
        (
            CodigoDeAviso::JuncaoAguda,
            Some(IdQualquer::de(c)),
            curta.to_owned(),
        ),
    ];
    let obtidos: Vec<(CodigoDeAviso, Option<IdQualquer>, String)> = avisos
        .iter()
        .map(|x| (x.codigo, x.objeto, x.mensagem.clone()))
        .collect();
    assert_eq!(obtidos, esperado);
}

/// O projeto como um arquivo antigo, com a parede que começa em `inicio` de comprimento zero (a
/// ponta final igual à inicial). A transação do usuário não deixa isso (R2 de `modelo`), mas abrir
/// arquivo aceita. Troca a ponta no JSON, como o teste de comprimento zero da planta.
fn com_parede_de_comprimento_zero(p: &Projeto, inicio: (f64, f64)) -> Projeto {
    let mut json = serde_json::to_value(p).expect("serializa");
    assert!(
        zerar_a_ponta_final(&mut json, inicio),
        "a parede não está no JSON"
    );
    serde_json::from_value(json).expect("o arquivo antigo abre")
}

fn zerar_a_ponta_final(v: &mut serde_json::Value, inicio: (f64, f64)) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            let comeca_ali = m.get("inicio").is_some_and(|i| {
                i.get("x").and_then(|x| x.as_f64()) == Some(inicio.0)
                    && i.get("y").and_then(|y| y.as_f64()) == Some(inicio.1)
            });
            if m.contains_key("lado_referencia") && m.contains_key("espessura") && comeca_ali {
                let ponta = m["inicio"].clone();
                m.insert("fim".into(), ponta);
                return true;
            }
            m.values_mut().any(|x| zerar_a_ponta_final(x, inicio))
        }
        serde_json::Value::Array(a) => a.iter_mut().any(|x| zerar_a_ponta_final(x, inicio)),
        _ => false,
    }
}
