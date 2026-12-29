//! As cotas do corte (A2): a largura de cada parede inteira, o vão livre entre elas e o total de
//! fora a fora. A linha de corte não entra (ela só sobra). Os números são contas à mão, nos
//! comentários. Os helpers de cota são os de `vistas_cotas.rs`.

mod comum_vistas;

use std::collections::BTreeMap;

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, Vista, gerar_corte};
use comum_vistas::*;
use modelo::{
    Ambiente, Cota, Entidade2D, Forma2D, Id, LadoPorta, LadoReferencia, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoCota,
};

/// As medidas das cotas horizontais (as da largura, do vão e do total), ordenadas, em mm inteiros.
fn horizontais(v: &Vista) -> Vec<i64> {
    let mut m: Vec<i64> = cotas(v)
        .iter()
        .filter(|(_, c)| c.rotacao.abs() < 1e-9)
        .map(|(_, c)| c.medida.round() as i64)
        .collect();
    m.sort_unstable();
    m
}

fn corte(p: &Projeto, escopo: Escopo, de: (f64, f64), ate: (f64, f64), olhar: Olhar) -> Vista {
    gerar_corte(
        p,
        escopo,
        PontoPlanta::novo(de.0, de.1),
        PontoPlanta::novo(ate.0, ate.1),
        olhar,
        &ParametrosVista::default(),
    )
}

/// A sala de 4000 x 3000 com paredes de 150 no eixo; `ps[3]` é a da esquerda, (0,3000)->(0,0).
fn sala_de_corte() -> (Projeto, Id<Ambiente>, [Id<Parede>; 4]) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let ps = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    (p, amb, ps)
}

/// As cotas horizontais do exemplo: 150, 3850, 150 e o total 4150 (corte em y = 1500).
const EXEMPLO: [i64; 4] = [150, 150, 3850, 4150];

#[test]
fn exemplo_nos_dois_sentidos_de_olhar_e_com_a_linha_invertida() {
    let (p, amb, _) = sala_de_corte();
    for olhar in [Olhar::ParaEsquerda, Olhar::ParaDireita] {
        for (de, ate) in [
            ((-500.0, 1500.0), (4500.0, 1500.0)),
            ((4500.0, 1500.0), (-500.0, 1500.0)),
        ] {
            let v = corte(&p, Escopo::Ambiente(amb), de, ate, olhar);
            assert!(v.avisos.is_empty(), "{:?}", v.avisos);
            assert_eq!(
                horizontais(&v),
                EXEMPLO.to_vec(),
                "{olhar:?} {de:?} {ate:?}"
            );
            sem_sobreposicao(&v);
        }
    }
}

#[test]
fn a_sobra_da_linha_nao_muda_as_cotas() {
    // A linha de -300 a 4300 sobra 200 de cada lado da sala, e a de -500 a 4500 sobra 500: as
    // mesmas cotas nas duas, porque só a parede cortada conta.
    let (p, amb, _) = sala_de_corte();
    for (de, ate) in [
        ((-300.0, 1500.0), (4300.0, 1500.0)),
        ((-500.0, 1500.0), (4500.0, 1500.0)),
    ] {
        let v = corte(&p, Escopo::Ambiente(amb), de, ate, Olhar::ParaEsquerda);
        assert_eq!(horizontais(&v), EXEMPLO.to_vec(), "{de:?} {ate:?}");
    }
}

#[test]
fn corte_por_janela_porta_ou_vao_livre_da_as_mesmas_cotas() {
    // A parede da esquerda tem a abertura em s de 1000 a 1900; o corte em y = 1500 (s = 1500) a
    // atravessa. A parede conta inteira: 150, sem descontar o vão.
    let casos = [
        (
            TipoAbertura::Porta,
            Some(sentido(LadoPorta::Esquerda, true)),
        ),
        (TipoAbertura::Janela, None),
        (TipoAbertura::Vao, None),
    ];
    for (tipo, sent) in casos {
        let (mut p, amb, ps) = sala_de_corte();
        abertura(&mut p, ps[3], tipo, 1000.0, 900.0, sent.flatten());
        let v = corte(
            &p,
            Escopo::Ambiente(amb),
            (-500.0, 1500.0),
            (4500.0, 1500.0),
            Olhar::ParaEsquerda,
        );
        assert_eq!(horizontais(&v), EXEMPLO.to_vec(), "{tipo:?}");
        sem_sobreposicao(&v);
    }
}

#[test]
fn tres_paredes_com_uma_interna_no_meio() {
    // A interna tem 100 e eixo em x = 2000: vai de 1950 a 2050. Vãos: 75 a 1950 = 1875 e
    // 2050 a 3925 = 1875. Total 4150.
    let (mut p, amb, _) = sala_de_corte();
    parede(
        &mut p,
        amb,
        (2000.0, 0.0),
        (2000.0, 3000.0),
        100.0,
        LadoReferencia::Centro,
    );
    let v = corte(
        &p,
        Escopo::Ambiente(amb),
        (-500.0, 1500.0),
        (4500.0, 1500.0),
        Olhar::ParaEsquerda,
    );
    assert_eq!(horizontais(&v), vec![100, 150, 150, 1875, 1875, 4150]);
    sem_sobreposicao(&v);
}

#[test]
fn uma_parede_so_tem_a_largura_e_nenhuma_nao_tem_cota() {
    // Uma parede só, de 150: a largura e nenhum total (o total pede duas faixas ou mais).
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (0.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let v = corte(
        &p,
        Escopo::Ambiente(amb),
        (-500.0, 1500.0),
        (4500.0, 1500.0),
        Olhar::ParaEsquerda,
    );
    assert_eq!(horizontais(&v), vec![150]);
    // Nenhuma parede cortada: a parede em y = 0 não passa pelo corte em y = 1500.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let v = corte(
        &p,
        Escopo::Ambiente(amb),
        (-500.0, 1500.0),
        (4500.0, 1500.0),
        Olhar::ParaEsquerda,
    );
    assert!(horizontais(&v).is_empty(), "{:?}", horizontais(&v));
}

#[test]
fn corte_ao_longo_de_no_de_tres_paredes_tem_uma_faixa_so() {
    // O nó do J1 em (4000,0): W1 de 0 a 4000, W2 de 4000 a 8000 e W3 descendo de (4000,0) a
    // (4000,-3000). O corte em y = -25 passa pelo miolo do nó. As peças de W1 (0 a 4000), W3
    // (3925 a 4075) e W2 (4000 a 8000) se unem em uma faixa de 8000, sem buraco e sem total.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let c = LadoReferencia::Centro;
    parede(&mut p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (4000.0, 0.0), (8000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (4000.0, 0.0), (4000.0, -3000.0), 150.0, c);
    let v = corte(
        &p,
        Escopo::Ambiente(amb),
        (-500.0, -25.0),
        (8500.0, -25.0),
        Olhar::ParaEsquerda,
    );
    assert_eq!(horizontais(&v), vec![8000]);
    sem_sobreposicao(&v);
}

#[test]
fn corte_do_predio_com_dois_niveis_de_paredes_alinhadas_nao_repete() {
    // Térreo (cota 0) e 1º pavimento (cota 3000), cada um com a sala de 4000 x 3000. Os cortes dos
    // dois níveis caem nas mesmas faixas: uma só vez cada cota.
    let mut p = Projeto::novo("t");
    let terreo = nivel(&mut p, "Térreo", 0.0);
    let pavimento = nivel(&mut p, "1º pavimento", 3000.0);
    let a = ambiente(&mut p, "A", Some(terreo));
    let b = ambiente(&mut p, "B", Some(pavimento));
    sala(&mut p, a, 4000.0, 3000.0, 150.0);
    sala(&mut p, b, 4000.0, 3000.0, 150.0);
    let v = corte(
        &p,
        Escopo::Predio,
        (-500.0, 1500.0),
        (4500.0, 1500.0),
        Olhar::ParaEsquerda,
    );
    assert_eq!(horizontais(&v), EXEMPLO.to_vec());
    sem_sobreposicao(&v);
}

/// As cotas horizontais por fileira: a altura da linha de cota (y, arredondado a mm) e as medidas
/// dela, ordenadas. A fileira 0 é a mais perto do desenho.
fn linhas_de_cota(v: &Vista) -> Vec<(i64, Vec<i64>)> {
    let mut mapa: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for (_, c) in cotas(v) {
        if c.rotacao.abs() < 1e-9 {
            mapa.entry(c.ponto_definicao.y.round() as i64)
                .or_default()
                .push(c.medida.round() as i64);
        }
    }
    mapa.into_iter()
        .map(|(y, mut m)| {
            m.sort_unstable();
            (y, m)
        })
        .collect()
}

/// Um corte do prédio ao longo de y = 1500, de x = -500 a 8500, olhando para a esquerda.
fn corte_predio(p: &Projeto) -> Vista {
    corte(
        p,
        Escopo::Predio,
        (-500.0, 1500.0),
        (8500.0, 1500.0),
        Olhar::ParaEsquerda,
    )
}

fn cotas(v: &Vista) -> Vec<(&Entidade2D, &Cota)> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some((e, c)),
            _ => None,
        })
        .collect()
}

fn linha_da_cota(c: &Cota) -> ((i64, i64, i64), (f64, f64)) {
    let (dx, dy) = match c.tipo {
        TipoCota::Linear if c.rotacao.abs() < 1e-9 => (1.0, 0.0),
        TipoCota::Linear => (0.0, 1.0),
        _ => {
            let (x, y) = (c.ponto14.x - c.ponto13.x, c.ponto14.y - c.ponto13.y);
            let n = x.hypot(y);
            (x / n, y / n)
        }
    };
    // Normaliza o sentido da direção.
    let (dx, dy) = if dx < -1e-12 || (dx.abs() <= 1e-12 && dy < 0.0) {
        (-dx, -dy)
    } else {
        (dx, dy)
    };
    let desloc = c.ponto_definicao.x * -dy + c.ponto_definicao.y * dx;
    let (t1, t2) = (
        c.ponto13.x * dx + c.ponto13.y * dy,
        c.ponto14.x * dx + c.ponto14.y * dy,
    );
    (
        (
            (dx * 1e6).round() as i64,
            (dy * 1e6).round() as i64,
            (desloc * 1e3).round() as i64,
        ),
        (t1.min(t2), t1.max(t2)),
    )
}

fn sem_sobreposicao(v: &Vista) {
    let mut por_reta: BTreeMap<(i64, i64, i64), Vec<(f64, f64)>> = BTreeMap::new();
    for (_, c) in cotas(v) {
        let (k, i) = linha_da_cota(c);
        por_reta.entry(k).or_default().push(i);
    }
    for (k, mut v) in por_reta {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        for par in v.windows(2) {
            assert!(
                par[1].0 >= par[0].1 - 1e-6,
                "cotas sobrepostas na reta {k:?}: {par:?}"
            );
        }
    }
}

#[test]
fn predio_desalinhado_tem_uma_cadeia_por_andar() {
    // Contorno de 8000 (eixos em x = 0 e x = 8000), paredes de 150. Térreo (cota 0) com a divisória
    // em x = 4500; 1º pavimento (cota 3000) com a divisória em x = 4000.
    // Cortes em y = 1500 (faixas de 150 no eixo, na divisória de 150):
    //   1º pavimento: -75 a 75, 3925 a 4075, 7925 a 8075. Vãos 3850 e 3850. Largura 150.
    //   Térreo: -75 a 75, 4425 a 4575, 7925 a 8075. Vãos 4350 e 3350. Largura 150.
    // Total: de -75 a 8075 = 8150. O topo é a parede mais alta: o 1º pavimento vai do piso 3000 até
    // 3000 + 2700 = 5700. A fileira 0 fica 350 (recuo) acima: 5700 + 350 = 6050; a 1 é 6050 + 350
    // (passo) = 6400; a total, na fileira 2, é 5700 + 700 + 350 = 6750. A primeira fileira fica
    // acima da parede mais alta, não acima do piso dela.
    let mut p = Projeto::novo("t");
    let terreo = nivel(&mut p, "Térreo", 0.0);
    let pavimento = nivel(&mut p, "1º pavimento", 3000.0);
    let t = ambiente(&mut p, "T", Some(terreo));
    let s = ambiente(&mut p, "S", Some(pavimento));
    sala(&mut p, t, 8000.0, 3000.0, 150.0);
    parede(
        &mut p,
        t,
        (4500.0, 0.0),
        (4500.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    sala(&mut p, s, 8000.0, 3000.0, 150.0);
    parede(
        &mut p,
        s,
        (4000.0, 0.0),
        (4000.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let v = corte_predio(&p);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert_eq!(
        linhas_de_cota(&v),
        vec![
            (6050, vec![150, 150, 150, 3850, 3850]),
            (6400, vec![150, 150, 150, 3350, 4350]),
            (6750, vec![8150]),
        ]
    );
    sem_sobreposicao(&v);
}

#[test]
fn parede_alta_do_andar_de_cima_leva_o_topo_e_a_primeira_fileira() {
    // O prédio desalinhado, mas a divisória do 1º pavimento (cortada pela linha) tem 3500 de altura,
    // e o nível tem pé-direito 2700. O topo é a parede mais alta na cota dela: 3000 + 3500 = 6500. A
    // primeira fileira fica 350 (recuo) acima: 6500 + 350 = 6850. (Se o topo fosse só `g.altura`, sem
    // a cota do piso, daria 3500 e a fileira 6050, pelo nível de 2700 + 3000.)
    let mut p = Projeto::novo("t");
    let terreo = nivel(&mut p, "Térreo", 0.0);
    let pavimento = nivel(&mut p, "1º pavimento", 3000.0);
    let t = ambiente(&mut p, "T", Some(terreo));
    let s = ambiente(&mut p, "S", Some(pavimento));
    sala(&mut p, t, 8000.0, 3000.0, 150.0);
    parede(
        &mut p,
        t,
        (4500.0, 0.0),
        (4500.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    sala(&mut p, s, 8000.0, 3000.0, 150.0);
    let divisoria = parede(
        &mut p,
        s,
        (4000.0, 0.0),
        (4000.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    alterar_parede(&mut p, divisoria, |w| w.altura = 3500.0);
    let v = corte_predio(&p);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let linhas = linhas_de_cota(&v);
    assert_eq!(linhas[0], (6850, vec![150, 150, 150, 3850, 3850]));
    sem_sobreposicao(&v);
}

#[test]
fn tres_andares_dois_iguais_e_um_diferente_dao_duas_cadeias() {
    // Térreo e 1º pavimento iguais (a sala de 4000); o 2º com a divisória em x = 2000 (vãos de
    // 1850: 75 a 1925 e 2075 a 3925). Duas cadeias: a do 2º na fileira 0 e a dos iguais na 1. A total
    // de -75 a 4075 = 4150 na fileira 2. Topo: 6000 + 2700 = 8700; as fileiras em 9050, 9400 e 9750.
    let mut p = Projeto::novo("t");
    let a = nivel(&mut p, "Térreo", 0.0);
    let b = nivel(&mut p, "1º pavimento", 3000.0);
    let c = nivel(&mut p, "2º pavimento", 6000.0);
    let amb_a = ambiente(&mut p, "A", Some(a));
    let amb_b = ambiente(&mut p, "B", Some(b));
    let amb_c = ambiente(&mut p, "C", Some(c));
    sala(&mut p, amb_a, 4000.0, 3000.0, 150.0);
    sala(&mut p, amb_b, 4000.0, 3000.0, 150.0);
    sala(&mut p, amb_c, 4000.0, 3000.0, 150.0);
    parede(
        &mut p,
        amb_c,
        (2000.0, 0.0),
        (2000.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let v = corte_predio(&p);
    assert_eq!(
        linhas_de_cota(&v),
        vec![
            (9050, vec![150, 150, 150, 1850, 1850]),
            (9400, vec![150, 150, 3850]),
            (9750, vec![4150]),
        ]
    );
    sem_sobreposicao(&v);
}

#[test]
fn andar_com_uma_parede_e_outro_com_duas_dao_duas_cadeias_e_a_total() {
    // Térreo: uma parede só em x = 0 (faixa de 150). 1º pavimento: paredes em x = 0 e x = 4000
    // (faixas de 150, vão de 3850). Cadeias: a do pavimento (fileira 0) e a do térreo (fileira 1);
    // total de -75 a 4075 = 4150 na fileira 2. Topo: 3000 + 2700 = 5700; fileiras em 6050, 6400 e 6750.
    let mut p = Projeto::novo("t");
    let a = nivel(&mut p, "Térreo", 0.0);
    let b = nivel(&mut p, "1º pavimento", 3000.0);
    let amb_a = ambiente(&mut p, "A", Some(a));
    let amb_b = ambiente(&mut p, "B", Some(b));
    parede(
        &mut p,
        amb_a,
        (0.0, 0.0),
        (0.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    parede(
        &mut p,
        amb_b,
        (0.0, 0.0),
        (0.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    parede(
        &mut p,
        amb_b,
        (4000.0, 0.0),
        (4000.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let v = corte_predio(&p);
    assert_eq!(
        linhas_de_cota(&v),
        vec![
            (6050, vec![150, 150, 3850]),
            (6400, vec![150]),
            (6750, vec![4150]),
        ]
    );
    sem_sobreposicao(&v);
}

#[test]
fn linha_de_corte_sobre_a_face_de_uma_parede_nao_da_panico() {
    // A linha em y = 75 é a face de dentro do sul (a parede vai de y = -75 a 75). O corte encosta
    // nela e as peças se unem: o sul (0 a 4000, na face), a W4 (-75 a 75) e a W2 (3925 a 4075) dão
    // uma faixa só, de -75 a 4075 = 4150, sem vão e sem total. Sem pânico e sem sobreposição.
    let (p, amb, _) = sala_de_corte();
    let v = corte(
        &p,
        Escopo::Ambiente(amb),
        (-500.0, 75.0),
        (4500.0, 75.0),
        Olhar::ParaEsquerda,
    );
    sem_sobreposicao(&v);
    assert_eq!(horizontais(&v), vec![4150]);
}

#[test]
fn dois_niveis_de_mesma_elevacao_sao_uma_cadeia() {
    // Dois níveis na cota 0, cada um com a sala de 4000 x 3000: o mesmo andar, uma cadeia só. A
    // total sai na fileira 1 (3050 + 350 = 3400), e a cadeia na fileira 0 (3050).
    let mut p = Projeto::novo("t");
    let n1 = nivel(&mut p, "Térreo A", 0.0);
    let n2 = nivel(&mut p, "Térreo B", 0.0);
    let a = ambiente(&mut p, "A", Some(n1));
    let b = ambiente(&mut p, "B", Some(n2));
    sala(&mut p, a, 4000.0, 3000.0, 150.0);
    sala(&mut p, b, 4000.0, 3000.0, 150.0);
    let v = corte_predio(&p);
    assert_eq!(
        linhas_de_cota(&v),
        vec![(3050, vec![150, 150, 3850]), (3400, vec![4150])]
    );
    sem_sobreposicao(&v);
}

#[test]
fn ids_das_cotas_nao_se_repetem_no_predio_com_duas_cadeias() {
    // O prédio desalinhado: duas cadeias e o total. Cada cota tem o seu id.
    let mut p = Projeto::novo("t");
    let terreo = nivel(&mut p, "Térreo", 0.0);
    let pavimento = nivel(&mut p, "1º pavimento", 3000.0);
    let t = ambiente(&mut p, "T", Some(terreo));
    let s = ambiente(&mut p, "S", Some(pavimento));
    sala(&mut p, t, 8000.0, 3000.0, 150.0);
    parede(
        &mut p,
        t,
        (4500.0, 0.0),
        (4500.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    sala(&mut p, s, 8000.0, 3000.0, 150.0);
    parede(
        &mut p,
        s,
        (4000.0, 0.0),
        (4000.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let v = corte_predio(&p);
    let ids: Vec<_> = cotas(&v).iter().map(|(e, _)| e.id.uuid()).collect();
    let unicos: std::collections::HashSet<_> = ids.iter().copied().collect();
    // Horizontais: 5 (cadeia de cima) + 5 (do térreo) + 1 (total).
    assert_eq!(
        linhas_de_cota(&v)
            .iter()
            .map(|(_, m)| m.len())
            .sum::<usize>(),
        11
    );
    assert_eq!(unicos.len(), ids.len());
}
