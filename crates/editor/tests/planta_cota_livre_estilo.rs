//! A cota feita à mão na aba Planta sai com o estilo `AX-COTA-LIVRE`: a mesma letra das cotas
//! automáticas (2,5 mm de papel na escala 1:50 = 125 mm do modelo).

mod planta_comum;

use modelo::{Desenho2D, Id};

use modelo::{Documento2D, DonoDesenho, Forma2D, OrigemDesenho, Projeto};
use planta_comum::*;

fn desenho_livre(projeto: &Projeto) -> &Documento2D {
    let (_, d) = projeto
        .desenhos()
        .iter()
        .find(|(_, d)| matches!(d.dono, DonoDesenho::Projeto) && d.origem == OrigemDesenho::Livre)
        .expect("o desenho livre");
    &d.documento
}

/// O estilo e a altura do texto da última cota do desenho livre.
fn estilo_e_altura(doc: &Documento2D) -> (String, f64) {
    let c = doc
        .modelo
        .iter()
        .rev()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .expect("uma cota");
    let bloco = doc.bloco(&c.nome_bloco).expect("bloco da cota");
    let altura = bloco
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.altura),
            Forma2D::TextoMultilinha(t) => Some(t.altura),
            _ => None,
        })
        .expect("texto da cota");
    (c.estilo.clone(), altura)
}

#[test]
fn dli_na_planta_sai_com_a_letra_das_automaticas() {
    // Exemplo: DLI de (0,0) a (4000,0), linha em (0,-600).
    let mut b = Banca::nova();
    b.digitar("DLI");
    b.clicar(p(0.0, 0.0));
    b.clicar(p(4000.0, 0.0));
    b.clicar(p(0.0, -600.0));
    let (estilo, altura) = estilo_e_altura(desenho_livre(&b.projeto));
    assert_eq!(estilo, "AX-COTA-LIVRE");
    assert!((altura - 125.0).abs() < 1e-9, "altura {altura}");
    let estilo_gravado = desenho_livre(&b.projeto)
        .estilo_cota("AX-COTA-LIVRE")
        .expect("o estilo");
    assert!((estilo_gravado.numero(40, 1.0) - 50.0).abs() < 1e-9);
}

#[test]
fn segunda_cota_na_planta_nao_duplica_o_estilo() {
    let mut b = Banca::nova();
    b.digitar("DLI");
    b.clicar(p(0.0, 0.0));
    b.clicar(p(4000.0, 0.0));
    b.clicar(p(0.0, -600.0));
    b.digitar("DLI");
    b.clicar(p(0.0, 0.0));
    b.clicar(p(0.0, 3000.0));
    b.clicar(p(-600.0, 0.0));
    let doc = desenho_livre(&b.projeto);
    let n = doc
        .estilos_cota
        .iter()
        .filter(|e| e.nome == "AX-COTA-LIVRE")
        .count();
    assert_eq!(n, 1);
}

/// Uma vista de corte (origem `VistaDeCorte`) na escala `1:denominador`, com o `AX-COTA` dela, escolhida
/// no seletor da planta.
fn escolher_corte(b: &mut Banca, denominador: u32) -> Id<Desenho2D> {
    let mut doc = Documento2D::novo();
    cad2d::vistas::preparar_desenho_da_vista(&mut doc, denominador);
    let corte = b
        .projeto
        .transacao("corte", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Corte AA".into(),
                documento: doc,
                origem: OrigemDesenho::VistaDeCorte,
            }))
        })
        .expect("o corte")
        .0;
    b.com(|pl, _m| pl.escolher_desenho(Some(corte)));
    corte
}

fn dli(b: &mut Banca) {
    b.digitar("DLI");
    b.clicar(p(0.0, 0.0));
    b.clicar(p(4000.0, 0.0));
    b.clicar(p(0.0, -600.0));
}

#[test]
fn dli_na_vista_de_corte_a_1_25_sai_com_o_ax_cota_da_escala_dela() {
    // Item 1 da revisão: a vista de corte tem o AX-COTA na escala dela. Letra de 2,5 mm x 25 = 62,5 mm.
    let mut b = Banca::nova();
    let corte = escolher_corte(&mut b, 25);
    dli(&mut b);
    let d = &b
        .projeto
        .desenhos()
        .obter(corte)
        .expect("o corte")
        .documento;
    let (estilo, altura) = estilo_e_altura(d);
    assert_eq!(estilo, "AX-COTA");
    assert!((altura - 62.5).abs() < 1e-9, "altura {altura}");
    assert!(d.estilo_cota("AX-COTA-LIVRE").is_none());
    // A escala da vista de corte não muda: unidade em mm e $LTSCALE 25 continuam.
    assert_eq!(d.unidade, 4);
    assert!((d.escala_tipos_linha - 25.0).abs() < 1e-9);
}

#[test]
fn dli_na_vista_de_corte_a_1_100_sai_com_letra_250() {
    // Item 1 da revisão: 2,5 mm x 100 = 250 mm.
    let mut b = Banca::nova();
    let corte = escolher_corte(&mut b, 100);
    dli(&mut b);
    let d = &b
        .projeto
        .desenhos()
        .obter(corte)
        .expect("o corte")
        .documento;
    let (estilo, altura) = estilo_e_altura(d);
    assert_eq!(estilo, "AX-COTA");
    assert!((altura - 250.0).abs() < 1e-9, "altura {altura}");
    assert!(d.estilo_cota("AX-COTA-LIVRE").is_none());
}
