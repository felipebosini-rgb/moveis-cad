//! T1, PR 5b, seção 1: o modo `SoAmbienteSemComodo` escreve o nome só dos ambientes que não têm
//! cômodo no nível, e a tela do croqui nomeia cada cômodo (nome e área) por conta própria. Também:
//! `ponto_da_etiqueta` cai dentro do contorno num L.

use cad2d::vistas::{Escopo, EtiquetasDeComodo, ParametrosVista, gerar_planta, ponto_da_etiqueta};
use modelo::{
    Ambiente, Comodo, Documento2D, Fase, Forma2D, Id, LadoReferencia, Nivel, Parede, PontoPlanta,
    Projeto,
};

/// Parede do retângulo `(x0, y0)`-`(x1, y1)` (quatro trechos), do ambiente dado.
fn paredes_do_retangulo(
    tx: &mut modelo::Tx<'_>,
    amb: Id<Ambiente>,
    (x0, y0): (f64, f64),
    (x1, y1): (f64, f64),
) {
    let cantos = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    for i in 0..4 {
        let (a, b) = (cantos[i], cantos[(i + 1) % 4]);
        tx.inserir(Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(a.0, a.1),
            fim: PontoPlanta::novo(b.0, b.1),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
    }
}

fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect()
}

/// Um nível com:
/// - "Setor Social" (ambiente) dividido em "Sala" e "Estar" (dois cômodos, com divisória);
/// - "Varanda" (ambiente) sem cômodo nenhum.
fn projeto_dividido_e_varanda() -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("T1 etiquetas do croqui");
    p.transacao("setor social e varanda", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let social = tx.inserir(Ambiente {
            nome: "Setor Social".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: vec![],
            codigo: 1,
        });
        let varanda = tx.inserir(Ambiente {
            nome: "Varanda".into(),
            pe_direito: 2800.0,
            ordem: 1,
            nivel: Some(nivel),
            etiquetas: vec![],
            codigo: 2,
        });
        paredes_do_retangulo(tx, social, (0.0, 0.0), (8000.0, 4000.0));
        tx.inserir(Parede {
            ambiente: social,
            nivel: None,
            inicio: PontoPlanta::novo(4000.0, 0.0),
            fim: PontoPlanta::novo(4000.0, 4000.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        paredes_do_retangulo(tx, varanda, (10000.0, 0.0), (13000.0, 2000.0));
        for (nome, contorno) in [
            ("Sala", retangulo(0.0, 0.0, 4000.0, 4000.0)),
            ("Estar", retangulo(4000.0, 0.0, 8000.0, 4000.0)),
        ] {
            tx.inserir(Comodo {
                nome: nome.into(),
                nivel,
                ambiente: Some(social),
                contorno,
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
        }
        Ok(())
    })
    .expect("montar o setor social e a varanda");
    let nivel = p.niveis().iter().next().map(|(id, _)| id).expect("nível");
    (p, nivel)
}

/// Os valores de todos os textos do documento.
fn valores(doc: &Documento2D) -> Vec<String> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

fn vezes(textos: &[String], alvo: &str) -> usize {
    textos.iter().filter(|t| t.as_str() == alvo).count()
}

#[test]
fn so_ambiente_sem_comodo_nao_escreve_o_nome_do_ambiente_dividido() {
    let (p, nivel) = projeto_dividido_e_varanda();
    let doc = gerar_planta(
        &p,
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista {
            etiquetas: EtiquetasDeComodo::SoAmbienteSemComodo,
            ..ParametrosVista::default()
        },
    )
    .documento;
    let textos = valores(&doc);
    // O ambiente dividido não ganha nome na planta: os dois cômodos são nomeados pela tela.
    assert_eq!(vezes(&textos, "Setor Social"), 0, "{textos:?}");
    assert_eq!(vezes(&textos, "Sala"), 0, "{textos:?}");
    assert_eq!(vezes(&textos, "Estar"), 0, "{textos:?}");
}

#[test]
fn so_ambiente_sem_comodo_escreve_o_nome_do_ambiente_sem_comodo_uma_vez() {
    let (p, nivel) = projeto_dividido_e_varanda();
    let doc = gerar_planta(
        &p,
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista {
            etiquetas: EtiquetasDeComodo::SoAmbienteSemComodo,
            ..ParametrosVista::default()
        },
    )
    .documento;
    let textos = valores(&doc);
    assert_eq!(vezes(&textos, "Varanda"), 1, "{textos:?}");
    // Nada de área nem de nível na planta desse modo.
    assert!(
        !textos.iter().any(|t| t.contains("m²")),
        "área só na tela: {textos:?}"
    );
}

#[test]
fn modo_ambiente_continua_escrevendo_o_nome_do_ambiente_dividido_uma_vez() {
    // Prova de que o modo comum (tela do desktop e marcenaria) não mudou: o nome do ambiente
    // dividido sai uma vez, no maior cômodo, como antes.
    let (p, nivel) = projeto_dividido_e_varanda();
    let doc = gerar_planta(
        &p,
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista {
            etiquetas: EtiquetasDeComodo::Ambiente,
            ..ParametrosVista::default()
        },
    )
    .documento;
    let textos = valores(&doc);
    assert_eq!(vezes(&textos, "Setor Social"), 1, "{textos:?}");
    assert_eq!(vezes(&textos, "Varanda"), 1, "{textos:?}");
    assert_eq!(vezes(&textos, "Sala"), 0, "{textos:?}");
}

#[test]
fn modo_caderno_continua_escrevendo_os_nomes_dos_comodos() {
    let (p, nivel) = projeto_dividido_e_varanda();
    let doc = gerar_planta(
        &p,
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista {
            etiquetas: EtiquetasDeComodo::Caderno,
            ..ParametrosVista::default()
        },
    )
    .documento;
    let textos = valores(&doc);
    assert_eq!(vezes(&textos, "Sala"), 1, "{textos:?}");
    assert_eq!(vezes(&textos, "Estar"), 1, "{textos:?}");
    assert_eq!(vezes(&textos, "Setor Social"), 0, "{textos:?}");
}

#[test]
fn ponto_da_etiqueta_cai_dentro_do_l() {
    // L de 10 m com braços de 2 m: o centro de área cai fora, e o ponto da etiqueta tem de cair dentro.
    let contorno: Vec<PontoPlanta> = [
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 2_000.0),
        (2_000.0, 2_000.0),
        (2_000.0, 10_000.0),
        (0.0, 10_000.0),
    ]
    .iter()
    .map(|&(x, y)| PontoPlanta::novo(x, y))
    .collect();
    let (x, y) = ponto_da_etiqueta(&contorno, 3.5 * 50.0);
    assert!(
        modelo::ponto_no_poligono(PontoPlanta::novo(x, y), &contorno),
        "ponto ({x}, {y}) fora do L"
    );
}
