//! Lugar do móvel: a posição, a rotação e o lado da face, só na geometria. Números escritos à
//! mão; nada calculado com a fórmula do código.
//!
//! A sala é a de `comum` (x 0..4000, y 0..3000, paredes de 150) girada em torno da origem. A
//! parede de baixo vai no sentido e no lado de referência do caso. O corredor (y −1350..−150) é
//! o de `crates/croqui/tests/elevacao.rs`.

mod comum;

use cad2d::vistas::{Olhar, ParametrosVista, gerar_elevacao};
use chapas::IdsAleatorios;
use comum::cantos_no_mundo;
use croqui::elevacao::{Face, face, face_no_toque};
use croqui_movel::{Retangulo, TipoDeMovel, criar_movel};
use modelo::{
    Ambiente, Comodo, Fase, Id, LadoReferencia, Movel, Nivel, Parede, PontoPlanta, Projeto,
};

#[derive(Clone, Copy, Debug)]
enum Sentido {
    OesteLeste,
    LesteOeste,
}

const SEIS_CASOS: [(Sentido, LadoReferencia); 6] = [
    (Sentido::OesteLeste, LadoReferencia::Centro),
    (Sentido::OesteLeste, LadoReferencia::Esquerdo),
    (Sentido::OesteLeste, LadoReferencia::Direito),
    (Sentido::LesteOeste, LadoReferencia::Centro),
    (Sentido::LesteOeste, LadoReferencia::Esquerdo),
    (Sentido::LesteOeste, LadoReferencia::Direito),
];

/// Gira `(x, y)` em `graus` em torno da origem.
fn girar(x: f64, y: f64, graus: f64) -> (f64, f64) {
    let (s, c) = graus.to_radians().sin_cos();
    (x * c - y * s, x * s + y * c)
}

fn pt(x: f64, y: f64, graus: f64) -> PontoPlanta {
    let (a, b) = girar(x, y, graus);
    PontoPlanta::novo(a, b)
}

/// Onde fica o eixo da parede de baixo para a face de dentro ficar em y = 0.
fn eixo(sentido: Sentido, lado: LadoReferencia) -> f64 {
    match (sentido, lado) {
        (_, LadoReferencia::Centro) => -75.0,
        (Sentido::OesteLeste, LadoReferencia::Esquerdo) => 0.0,
        (Sentido::OesteLeste, LadoReferencia::Direito) => -150.0,
        (Sentido::LesteOeste, LadoReferencia::Esquerdo) => -150.0,
        (Sentido::LesteOeste, LadoReferencia::Direito) => 0.0,
    }
}

struct Planta {
    projeto: Projeto,
    nivel: Id<Nivel>,
    /// As paredes, na ordem dada.
    paredes: Vec<Id<Parede>>,
}

/// Um nível (elevação 0, pé-direito 2700), um ambiente com as paredes dadas `(início, fim, lado,
/// espessura)` e um cômodo por contorno detectado.
fn planta(paredes: &[(PontoPlanta, PontoPlanta, LadoReferencia, f64)]) -> Planta {
    let mut projeto = Projeto::novo("teste");
    let nivel = Id::novo();
    let ambiente = Id::novo();
    let mut ids = Vec::new();
    projeto
        .transacao("montar", |tx| {
            tx.inserir_com_id(
                nivel,
                Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                },
            )?;
            tx.inserir_com_id(
                ambiente,
                Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                },
            )?;
            for (a, b, lado, espessura) in paredes {
                ids.push(tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: *a,
                    fim: *b,
                    espessura: *espessura,
                    altura: 2700.0,
                    lado_referencia: *lado,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                }));
            }
            Ok(())
        })
        .expect("transação de teste");
    let contornos = projeto.detectar_contornos_de_ambiente(ambiente);
    projeto
        .transacao("cômodos", |tx| {
            for c in contornos.iter() {
                tx.inserir(Comodo {
                    nome: "Cômodo".into(),
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: c.clone(),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: vec![],
                });
            }
            Ok(())
        })
        .expect("cômodos de teste");
    Planta {
        projeto,
        nivel,
        paredes: ids,
    }
}

/// A sala de `comum` com a parede de baixo do `caso`, girada `graus`. Com `corredor`, o corredor
/// embaixo (y −1350..−150). A parede de baixo é a última da lista.
fn sala_com_caso(sentido: Sentido, lado: LadoReferencia, graus: f64, corredor: bool) -> Planta {
    let g = |x: f64, y: f64| pt(x, y, graus);
    let c = LadoReferencia::Centro;
    let e = eixo(sentido, lado);
    // As paredes dos lados chegam ao eixo da de baixo: sem isso a sala não fecha (o eixo em −150
    // ficaria 75 mm longe delas) e a parede vira solta.
    let base_y = if corredor { -1425.0 } else { e };
    let mut paredes = vec![
        (g(-75.0, base_y), g(-75.0, 3075.0), c, 150.0),
        (g(4075.0, base_y), g(4075.0, 3075.0), c, 150.0),
        (g(-75.0, 3075.0), g(4075.0, 3075.0), c, 150.0),
    ];
    if corredor {
        paredes.push((g(-75.0, -1425.0), g(4075.0, -1425.0), c, 150.0));
    }
    let (a, b) = match sentido {
        Sentido::OesteLeste => (g(-75.0, e), g(4075.0, e)),
        Sentido::LesteOeste => (g(4075.0, e), g(-75.0, e)),
    };
    paredes.push((a, b, lado, 150.0));
    planta(&paredes)
}

/// Cria o Balcão de x 500..1300 e z 40..870 na face que o toque acha em `parede`.
fn balcao_no_toque(p: &mut Planta, parede: Id<Parede>, toque: PontoPlanta) -> (Id<Movel>, Face) {
    let r = Retangulo {
        x0: 500.0,
        x1: 1300.0,
        z0: 40.0,
        z1: 870.0,
    };
    criar_no_toque(p, parede, toque, TipoDeMovel::Base, r)
}

fn criar_no_toque(
    p: &mut Planta,
    parede: Id<Parede>,
    toque: PontoPlanta,
    tipo: TipoDeMovel,
    r: Retangulo,
) -> (Id<Movel>, Face) {
    let alvo = face_no_toque(&p.projeto, p.nivel, parede, toque).expect("o toque acha uma face");
    let f = face(&p.projeto, p.nivel, &alvo).expect("a face existe");
    let (criado, _) =
        criar_movel(&mut p.projeto, &f, tipo, &r, &mut IdsAleatorios).expect("o móvel é criado");
    (criado.movel, f)
}

fn confere(a: f64, b: f64, onde: &str) {
    assert!((a - b).abs() < 0.01, "{onde}: {a} em vez de {b}");
}

#[test]
fn balcao_encosta_na_face_de_dentro_nos_doze_casos() {
    // Todos os casos são conferidos antes de falhar, para o relatório mostrar os que não batem.
    let mut falhas = Vec::new();
    for (sentido, lado) in SEIS_CASOS {
        for graus in [0.0, 30.0] {
            let mut p = sala_com_caso(sentido, lado, graus, false);
            let comum = p.paredes[3];
            let (mid, _) = balcao_no_toque(&mut p, comum, pt(2000.0, 50.0, graus));
            let onde = format!("{sentido:?} {lado:?} giro {graus}");

            // translacao = (3500, 560) girado.
            let esperado = girar(3500.0, 560.0, graus);
            let t = p.projeto.obter(mid).expect("móvel").posicao.translacao;
            if (t[0] - esperado.0).abs() >= 0.01 || (t[1] - esperado.1).abs() >= 0.01 {
                falhas.push(format!("{onde}: translacao {:?}, esperado {esperado:?}", t));
            }

            // Encostado: a face de dentro é a reta que passa pela origem com a normal
            // girar((0, 1)), para dentro da sala. A menor distância das chapas a ela é 0.
            let (s, c) = graus.to_radians().sin_cos();
            let dmin = cantos_no_mundo(&p.projeto, mid)
                .iter()
                .map(|q| q[0] * -s + q[1] * c)
                .fold(f64::INFINITY, f64::min);
            if dmin.abs() >= 0.01 {
                falhas.push(format!("{onde}: menor distância à face {dmin}"));
            }
        }
    }
    assert!(
        falhas.is_empty(),
        "casos que não batem:\n{}",
        falhas.join("\n")
    );
}

#[test]
fn do_corredor_a_mesma_parede_da_no_outro_lado() {
    let mut p = sala_com_caso(Sentido::OesteLeste, LadoReferencia::Centro, 0.0, true);
    let comum = p.paredes[4];
    let (mid, _) = balcao_no_toque(&mut p, comum, pt(2000.0, -100.0, 0.0));
    let m = p.projeto.obter(mid).expect("móvel");
    confere(m.posicao.translacao[0], 500.0, "x do corredor");
    confere(m.posicao.translacao[1], -710.0, "y do corredor");
    confere(m.posicao.translacao[2], 0.0, "z do corredor");
    assert_eq!(
        m.posicao.rotacao,
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    );
}

#[test]
fn parede_solta_visto_de_um_lado_e_do_outro() {
    // Parede solta de (0,0) a (3000,0), espessura 150. Visto do lado de y positivo, o móvel fica
    // em y >= 75 (Centro) ou y >= 0 (Esquerdo). Visto do lado de y negativo (Direito), y <= 0.
    for (lado, toque_y, de_cima, extremo) in [
        (LadoReferencia::Centro, 50.0, true, 75.0),
        (LadoReferencia::Esquerdo, 50.0, true, 0.0),
        (LadoReferencia::Direito, -50.0, false, 0.0),
    ] {
        let mut p = planta(&[(
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(3000.0, 0.0),
            lado,
            150.0,
        )]);
        let parede = p.paredes[0];
        let (mid, _) = balcao_no_toque(&mut p, parede, PontoPlanta::novo(1500.0, toque_y));
        let cantos = cantos_no_mundo(&p.projeto, mid);
        let onde = format!("{lado:?}");
        if de_cima {
            let ymin = cantos.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
            confere(ymin, extremo, &onde);
        } else {
            let ymax = cantos
                .iter()
                .map(|q| q[1])
                .fold(f64::NEG_INFINITY, f64::max);
            confere(ymax, extremo, &onde);
        }
    }
}

#[test]
fn duas_paredes_em_linha_o_retangulo_encosta_na_que_cobre_mais() {
    // Baixo feito de duas paredes: A de (−75,−75) a (2000,−75) e B de (2000,−75) a (4075,−75).
    // Vista de dentro, A cobre x 2000..4000 e B cobre x 0..2000. O retângulo 1700..2500 cobre
    // 500 mm de A e 300 de B: encosta em A.
    let c = LadoReferencia::Centro;
    let p_a = (
        PontoPlanta::novo(-75.0, -75.0),
        PontoPlanta::novo(2000.0, -75.0),
        c,
        150.0,
    );
    let p_b = (
        PontoPlanta::novo(2000.0, -75.0),
        PontoPlanta::novo(4075.0, -75.0),
        c,
        150.0,
    );
    let mut p = planta(&[
        p_a,
        p_b,
        (
            PontoPlanta::novo(4075.0, -75.0),
            PontoPlanta::novo(4075.0, 3075.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(4075.0, 3075.0),
            PontoPlanta::novo(-75.0, 3075.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(-75.0, 3075.0),
            PontoPlanta::novo(-75.0, -75.0),
            c,
            150.0,
        ),
    ]);
    let a = p.paredes[0];
    let r = Retangulo {
        x0: 1700.0,
        x1: 2500.0,
        z0: 40.0,
        z1: 870.0,
    };
    let (mid, _) = criar_no_toque(
        &mut p,
        a,
        PontoPlanta::novo(1000.0, 50.0),
        TipoDeMovel::Base,
        r,
    );
    assert_eq!(p.projeto.obter(mid).expect("móvel").encostado_em, Some(a));
}

#[test]
fn elevacao_do_cad2d_conta_o_movel_da_parede() {
    let mut p = sala_com_caso(Sentido::OesteLeste, LadoReferencia::Centro, 0.0, false);
    let comum = p.paredes[3];
    let (_, f) = balcao_no_toque(&mut p, comum, pt(2000.0, 50.0, 0.0));
    // Olhar pela direção da parede na face (ver a doc de `ParedeDaFace`).
    let pw = f
        .paredes
        .iter()
        .find(|w| w.parede == comum)
        .expect("a parede está na face");
    let olhar = if pw.crescente {
        Olhar::ParaEsquerda
    } else {
        Olhar::ParaDireita
    };
    let v = gerar_elevacao(&p.projeto, comum, olhar, &ParametrosVista::default());
    assert_eq!(v.moveis, 1);
}
