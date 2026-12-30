//! A ligação de uma cota feita à mão ao objeto do projeto pelo ponto capturado na planta:
//! canto, ponta de outra parede (2ª busca), parede inclinada, móvel girado, limite de 1,0 mm,
//! empate, e os casos que não ligam.

mod comum_vistas;

use cad2d::vistas::{desenho_livre_religado, ligacao_do_ponto_na_planta};
use comum_vistas::*;
use modelo::{
    Ambiente, Id, IdQualquer, LadoReferencia, LigacaoObjeto, Parede, Ponto2D, Projeto,
    ReferenciaObjeto, TipoAbertura,
};

fn ponto(x: f64, y: f64) -> Ponto2D {
    Ponto2D { x, y }
}

fn ligacao(objeto: IdQualquer, referencia: ReferenciaObjeto) -> LigacaoObjeto {
    LigacaoObjeto {
        objeto,
        referencia,
        vista: 0,
    }
}

/// Sala de 4000 x 3000 com paredes de 150 no eixo; W1 é a parede sul (0,0)-(4000,0).
fn sala_com_w1() -> (Projeto, Id<Ambiente>, [Id<Parede>; 4]) {
    let mut p = Projeto::novo("ligar cota");
    let amb = ambiente(&mut p, "A", None);
    let ps = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    (p, amb, ps)
}

#[test]
fn canto_interno_captura_na_parede_e_liga_na_face_do_inicio() {
    let (p, _, ps) = sala_com_w1();
    // Canto interno (75, 75) da sala: a face 1 de W1 (lado da normal à esquerda, +Y), no início.
    let l = ligacao_do_ponto_na_planta(&p, ps[0].uuid(), ponto(75.0, 75.0))
        .expect("o canto interno liga");
    assert_eq!(
        l,
        ligacao(
            IdQualquer::de(ps[0]),
            ReferenciaObjeto::Parede {
                fim: false,
                face: 1,
                topo: false
            }
        )
    );
}

#[test]
fn ponta_de_outra_parede_liga_pela_segunda_busca() {
    // W_A termina em x = 4000 e W_B está longe, em x = 4500: o ponto (4000, 75) é a ponta da face
    // 1 de W_A, que não é a parede capturada. Só a 2ª busca a encontra.
    let mut p = Projeto::novo("T");
    let amb = ambiente(&mut p, "A", None);
    let w_a = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let w_b = parede(
        &mut p,
        amb,
        (4500.0, 0.0),
        (4500.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let l = ligacao_do_ponto_na_planta(&p, w_b.uuid(), ponto(4000.0, 75.0))
        .expect("a ponta de W_A liga pela 2ª busca");
    assert_eq!(
        l,
        ligacao(
            IdQualquer::de(w_a),
            ReferenciaObjeto::Parede {
                fim: true,
                face: 1,
                topo: false
            }
        )
    );
}

#[test]
fn parede_inclinada_trinta_graus_liga_na_face_do_inicio() {
    let mut p = Projeto::novo("inclinada");
    let amb = ambiente(&mut p, "A", None);
    // Direção de 30 graus; a normal à esquerda é (-0,5; 0,866...). A face 1 no início fica a 75 mm
    // do eixo nessa normal: (-37,5; 64,9519).
    let w = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (
            3000.0 * 30f64.to_radians().cos(),
            3000.0 * 30f64.to_radians().sin(),
        ),
        150.0,
        LadoReferencia::Centro,
    );
    let quina = (-37.5, 75.0 * 30f64.to_radians().cos());
    let l = ligacao_do_ponto_na_planta(&p, w.uuid(), ponto(quina.0, quina.1))
        .expect("a quina da inclinada liga");
    assert_eq!(
        l,
        ligacao(
            IdQualquer::de(w),
            ReferenciaObjeto::Parede {
                fim: false,
                face: 1,
                topo: false
            }
        )
    );
}

#[test]
fn limite_de_um_milimetro_acha_no_limite_e_nao_passa_dele() {
    let mut p = Projeto::novo("limite");
    let amb = ambiente(&mut p, "A", None);
    let w_a = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let w_b = parede(
        &mut p,
        amb,
        (4500.0, 0.0),
        (4500.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    // 1,0 mm exato acha (inclusive); 1,01 mm não acha.
    assert!(ligacao_do_ponto_na_planta(&p, w_b.uuid(), ponto(4001.0, 75.0)).is_some());
    assert_eq!(
        ligacao_do_ponto_na_planta(&p, w_b.uuid(), ponto(4001.01, 75.0)),
        None
    );
    let _ = w_a;
}

#[test]
fn empate_entre_parede_e_abertura_no_mesmo_ponto_vale_a_parede() {
    // A abertura começa no início da parede (posição 0): a borda dela e o eixo do início da parede
    // caem no mesmo ponto. A ordem fixa põe as referências de parede antes das de abertura.
    let mut p = Projeto::novo("empate");
    let amb = ambiente(&mut p, "A", None);
    let w = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let _ab = abertura(&mut p, w, TipoAbertura::Porta, 0.0, 900.0, None);
    let l = ligacao_do_ponto_na_planta(&p, w.uuid(), ponto(0.0, 0.0)).expect("o início liga");
    assert_eq!(
        l,
        ligacao(
            IdQualquer::de(w),
            ReferenciaObjeto::Parede {
                fim: false,
                face: 2,
                topo: false
            }
        )
    );
}

#[test]
fn movel_girado_noventa_graus_liga_nos_quatro_cantos() {
    let mut p = Projeto::novo("movel");
    let amb = ambiente(&mut p, "A", None);
    // Caixa local do `movel` de teste: X de 0 a 600, Y de -18 (a porta, na frente) a 400, Z de 0 a
    // 700. Ela é girada 90 graus em Z e levada para (1000, 1000): o canto local (x, y) vai para
    // (1000 - y, 1000 + x).
    let r = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    let m = movel(
        &mut p,
        amb,
        "M",
        rot(r, [1000.0, 1000.0, 0.0]),
        (600.0, 400.0, 700.0),
    );
    let casos = [
        // (x_max, y_max) -> ponto esperado do canto girado
        ((false, false), (1018.0, 1000.0)),
        ((true, false), (1018.0, 1600.0)),
        ((false, true), (600.0, 1000.0)),
        ((true, true), (600.0, 1600.0)),
    ];
    for ((x_max, y_max), (x, y)) in casos {
        let l = ligacao_do_ponto_na_planta(&p, m.uuid(), ponto(x, y))
            .unwrap_or_else(|| panic!("o canto ({x}, {y}) liga"));
        assert_eq!(
            l,
            ligacao(
                IdQualquer::de(m),
                ReferenciaObjeto::Movel {
                    x_max,
                    y_max,
                    z_max: false
                }
            ),
            "canto ({x}, {y})"
        );
    }
}

#[test]
fn comodo_nao_liga_e_ponto_invalido_nao_liga() {
    let (p, amb, ps) = sala_com_w1();
    assert_eq!(
        ligacao_do_ponto_na_planta(&p, amb.uuid(), ponto(75.0, 75.0)),
        None,
        "uuid de cômodo"
    );
    assert_eq!(
        ligacao_do_ponto_na_planta(&p, ps[0].uuid(), ponto(f64::NAN, 75.0)),
        None,
        "ponto não finito"
    );
}

#[test]
fn desenho_livre_sem_cota_ligada_nao_religa() {
    let (p, _, _) = sala_com_w1();
    let doc = modelo::Documento2D::novo();
    assert!(desenho_livre_religado(&p, &doc).is_none());
}

#[test]
fn desenho_livre_em_metros_nao_religa() {
    let (p, _, _) = sala_com_w1();
    let mut doc = modelo::Documento2D::novo();
    doc.unidade = 6; // metros
    assert!(desenho_livre_religado(&p, &doc).is_none());
}

#[test]
fn laje_capturada_no_canto_acha_a_parede_do_mesmo_nivel() {
    // Item 5 da revisão: a captura pela laje (que não é alvo de ligação) faz a 2ª busca do nível dela.
    let mut p = Projeto::novo("laje");
    let niv = nivel(&mut p, "Térreo", 0.0);
    let amb = ambiente(&mut p, "A", Some(niv));
    let w1 = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let w2 = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (0.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let laje = inserir(
        &mut p,
        modelo::Laje {
            nome: "Laje".into(),
            nivel: niv,
            ambiente: Some(amb),
            material: None,
            contorno: vec![
                modelo::PontoPlanta::novo(75.0, 75.0),
                modelo::PontoPlanta::novo(3925.0, 75.0),
                modelo::PontoPlanta::novo(3925.0, 2925.0),
                modelo::PontoPlanta::novo(75.0, 2925.0),
            ],
            aberturas: vec![],
            elevacao_topo: 2700.0,
            espessura: 150.0,
            fase: modelo::Fase::Existente,
            etiquetas: vec![],
        },
    );
    let l = ligacao_do_ponto_na_planta(&p, laje.uuid(), ponto(75.0, 75.0))
        .expect("a laje no canto acha a parede");
    // Empate no canto: W1 e W2 passam por (75,75) à mesma distância. Vence a de menor Id, a primeira na
    // ordem fixa das paredes do nível (a de W2 tem a face 0, a de W1 a face 1).
    let (esperada, face) = if w1 < w2 { (w1, 1) } else { (w2, 0) };
    assert_eq!(
        l,
        ligacao(
            IdQualquer::de(esperada),
            ReferenciaObjeto::Parede {
                fim: false,
                face,
                topo: false
            }
        )
    );
}

#[test]
fn parede_sem_nivel_conta_como_do_nivel_mais_baixo_na_segunda_busca() {
    // Um nível só (Térreo). W_B é de ambiente sem nível: conta como do nível mais baixo, como W_A (de
    // ambiente no Térreo). Capturando W_B, o ponto (4000, 75) é a ponta da face 1 de W_A: a 2ª busca
    // a acha. Com a regra antiga (sem nível não casa com o Térreo), nada achava.
    let mut p = Projeto::novo("T");
    let terreo = nivel(&mut p, "Térreo", 0.0);
    let amb_sem_nivel = ambiente(&mut p, "A", None);
    let amb_terreo = ambiente(&mut p, "B", Some(terreo));
    let w_a = parede(
        &mut p,
        amb_terreo,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let w_b = parede(
        &mut p,
        amb_sem_nivel,
        (4500.0, 0.0),
        (4500.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let l = ligacao_do_ponto_na_planta(&p, w_b.uuid(), ponto(4000.0, 75.0))
        .expect("W_A liga pela 2ª busca, pelo nível mais baixo de W_B");
    assert_eq!(
        l,
        ligacao(
            IdQualquer::de(w_a),
            ReferenciaObjeto::Parede {
                fim: true,
                face: 1,
                topo: false
            }
        )
    );
}
