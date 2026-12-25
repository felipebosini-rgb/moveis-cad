//! Apagar o móvel da parede (`apagar_movel`): o balcão some com as chapas e as ferragens dele, o
//! outro móvel da parede fica igual, o desfazer devolve o projeto igual ao de antes (e o refazer
//! apaga de novo), o móvel em L apaga e volta, a recusa (móvel de outra parede, móvel já apagado)
//! deixa o projeto como estava, e o material "a definir" fica no projeto. Números escritos à mão.
//! Sala de `comum::cena(0.0)`: a parede de baixo, com a face tocada em x 2000 e y −75.

mod comum;

use chapas::IdsAleatorios;
use comum::{Cena, balcao_em_l, cena, face_de, item, ret};
use croqui_movel::{TipoDeMovel, apagar_movel, criar_movel};
use modelo::{Chapa, FerragemAplicada, Id, Material, Movel, Projeto, RegraFuracao};

const MSG_FORA: &str = "Esse móvel não está nesta parede.";

/// Um balcão de x 500 a 1300 da face da parede de baixo.
fn balcao(c: &mut Cena) -> Id<Movel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    criado.movel
}

/// Um nicho de x 1400 a 2000 da face, na mesma parede e ao lado do balcão.
fn nicho(c: &mut Cena) -> Id<Movel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Nicho,
        &ret(1400.0, 2000.0, 1000.0, 1700.0),
        &mut IdsAleatorios,
    )
    .expect("o nicho é criado");
    criado.movel
}

/// Põe um minifix na receita do móvel e recalcula: o motor gera as ferragens dele (como em
/// `completar.rs`).
fn com_ferragens(p: &mut Projeto, m: Id<Movel>) {
    let (minifix, _) = p
        .transacao("minifix", |tx| {
            Ok(tx.inserir(item("MINIFIX", RegraFuracao::minifix())))
        })
        .expect("o minifix entra no projeto");
    p.transacao("minifix na receita", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            if let Some(r) = mv.receita.as_mut() {
                r.padrao.itens.minifix = Some(minifix);
            }
        })
    })
    .expect("o minifix vai para a receita");
    chapas::recalcular_movel(p, m, &mut IdsAleatorios).expect("o motor recalcula");
}

fn chapas_de(p: &Projeto, m: Id<Movel>) -> Vec<(Id<Chapa>, Chapa)> {
    p.chapas_do_movel(m)
        .map(|(id, ch)| (id, ch.clone()))
        .collect()
}

fn ferragens_de(p: &Projeto, m: Id<Movel>) -> Vec<(Id<FerragemAplicada>, FerragemAplicada)> {
    p.ferragens_do_movel(m)
        .map(|(id, f)| (id, f.clone()))
        .collect()
}

#[test]
fn balcao_apagado_some_com_chapas_e_ferragens_e_o_outro_fica_igual() {
    let mut c = cena(0.0);
    let b = balcao(&mut c);
    let n = nicho(&mut c);
    com_ferragens(&mut c.projeto, b);
    com_ferragens(&mut c.projeto, n);
    assert!(
        c.projeto.chapas_do_movel(b).count() > 0,
        "o balcão tem chapas"
    );
    assert!(
        c.projeto.ferragens_do_movel(b).count() > 0,
        "o balcão tem ferragens"
    );
    let nicho_antes = c.projeto.obter(n).expect("o nicho").clone();
    let chapas_do_nicho = chapas_de(&c.projeto, n);
    let ferragens_do_nicho = ferragens_de(&c.projeto, n);
    assert!(!chapas_do_nicho.is_empty(), "o nicho tem chapas");
    assert!(!ferragens_do_nicho.is_empty(), "o nicho tem ferragens");

    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    apagar_movel(&mut c.projeto, &f, b).expect("o balcão é apagado");

    assert!(c.projeto.obter(b).is_none(), "o balcão ainda existe");
    assert_eq!(c.projeto.chapas_do_movel(b).count(), 0);
    assert_eq!(c.projeto.ferragens_do_movel(b).count(), 0);
    assert!(c.projeto.obter(n) == Some(&nicho_antes), "o nicho mudou");
    assert_eq!(chapas_de(&c.projeto, n), chapas_do_nicho);
    assert_eq!(ferragens_de(&c.projeto, n), ferragens_do_nicho);
}

#[test]
fn desfazer_devolve_o_projeto_igual_e_refazer_apaga_de_novo() {
    let mut c = cena(0.0);
    let b = balcao(&mut c);
    com_ferragens(&mut c.projeto, b);
    let antes = c.projeto.clone();
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (_, registro) = apagar_movel(&mut c.projeto, &f, b).expect("o balcão é apagado");
    let depois = c.projeto.clone();
    assert!(c.projeto != antes, "o apagar não mudou o projeto");

    c.projeto
        .aplicar(&registro.inverso())
        .expect("o desfazer aplica");
    assert!(
        c.projeto == antes,
        "desfazer não devolveu o projeto de antes"
    );

    c.projeto.aplicar(&registro).expect("o refazer aplica");
    assert!(c.projeto == depois, "refazer não apagou de novo");
}

#[test]
fn movel_em_l_tambem_apaga_e_o_desfazer_volta() {
    let mut c = cena(0.0);
    let l = balcao_em_l(&mut c);
    let antes = c.projeto.clone();
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (_, registro) = apagar_movel(&mut c.projeto, &f, l).expect("o balcão em L é apagado");
    assert!(c.projeto.obter(l).is_none(), "o balcão em L ainda existe");
    assert_eq!(c.projeto.chapas_do_movel(l).count(), 0);

    c.projeto
        .aplicar(&registro.inverso())
        .expect("o desfazer aplica");
    assert!(c.projeto == antes, "desfazer não devolveu o balcão em L");
}

#[test]
fn movel_de_outra_parede_e_movel_ja_apagado_recusam_e_o_projeto_fica() {
    let mut c = cena(0.0);
    let b = balcao(&mut c);
    let antes = c.projeto.clone();

    // A face da parede de cima: o balcão está na de baixo.
    let f_cima = face_de(&c, c.cima, 2000.0, 3075.0);
    let frase = match apagar_movel(&mut c.projeto, &f_cima, b) {
        Err(frase) => frase,
        Ok(_) => panic!("o móvel de outra parede devia ser recusado"),
    };
    assert_eq!(frase, MSG_FORA);
    assert!(
        c.projeto == antes,
        "a recusa de outra parede mexeu no projeto"
    );

    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    apagar_movel(&mut c.projeto, &f, b).expect("o balcão é apagado");
    let sem_balcao = c.projeto.clone();
    let frase = match apagar_movel(&mut c.projeto, &f, b) {
        Err(frase) => frase,
        Ok(_) => panic!("um móvel já apagado devia ser recusado"),
    };
    assert_eq!(frase, MSG_FORA);
    assert!(
        c.projeto == sem_balcao,
        "a recusa do móvel apagado mexeu no projeto"
    );
}

#[test]
fn material_a_definir_continua_no_projeto() {
    let mut c = cena(0.0);
    let b = balcao(&mut c);
    let a_definir: Vec<Id<Material>> = c
        .projeto
        .materiais()
        .iter()
        .filter(|(_, m)| m.a_definir())
        .map(|(id, _)| id)
        .collect();
    assert!(
        !a_definir.is_empty(),
        "o balcão sem catálogo devia nascer com material a definir"
    );

    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    apagar_movel(&mut c.projeto, &f, b).expect("o balcão é apagado");
    for id in &a_definir {
        assert!(
            c.projeto.obter(*id).is_some(),
            "o material a definir sumiu com o móvel"
        );
    }
}
