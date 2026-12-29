//! A cota feita à mão no desenho livre da planta (sem vista) sai com o estilo `AX-COTA-LIVRE`: a
//! mesma letra e as mesmas setas das cotas automáticas. Na escala padrão 1:50, 2,5 mm de papel são
//! 125 mm do modelo.

mod comum_vistas;

use cad2d::GanchosCotas;
use cad2d::comandos::desenho::{PontoDaCota, cota_linear};
use cad2d::comandos::{Comando, Contexto, MemoriaDosComandos, aplicar};
use cad2d::vistas::{
    ESTILO_DE_COTA, ESTILO_DE_COTA_LIVRE, Escopo, ParametrosVista, gerar_planta,
    preparar_desenho_da_vista,
};
use comum_vistas::{ambiente, sala};
use modelo::{Cota, Documento2D, Entidade2D, EstiloCota, Forma2D, Ponto2D, Projeto};

fn cotar(
    doc: &mut Documento2D,
    ctx: &Contexto<'_>,
    a: (f64, f64),
    b: (f64, f64),
    estilo: &str,
) -> cad2d::edicao::ResultadoEdicao {
    cota_linear(
        doc,
        PontoDaCota::solto(Ponto2D::novo(a.0, a.1)),
        PontoDaCota::solto(Ponto2D::novo(b.0, b.1)),
        Ponto2D::novo(0.0, -600.0),
        0.0,
        estilo,
        ctx,
    )
}

/// A última cota do modelo (a que acabou de ser criada).
fn ultima_cota(doc: &Documento2D) -> &Cota {
    doc.modelo
        .iter()
        .rev()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .expect("uma cota")
}

/// A altura do texto do bloco da última cota, em mm do modelo.
fn altura_do_texto(doc: &Documento2D) -> f64 {
    altura_da_cota(doc, ultima_cota(doc))
}

/// A altura do texto do bloco da cota `c`, em mm do modelo.
fn altura_da_cota(doc: &Documento2D, c: &Cota) -> f64 {
    let bloco = doc.bloco(&c.nome_bloco).expect("bloco da cota");
    bloco
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.altura),
            Forma2D::TextoMultilinha(t) => Some(t.altura),
            _ => None,
        })
        .expect("texto da cota")
}

fn estilos_livres(doc: &Documento2D) -> usize {
    doc.estilos_cota
        .iter()
        .filter(|e| e.nome == ESTILO_DE_COTA_LIVRE)
        .count()
}

#[test]
fn cota_a_mao_na_planta_sai_com_a_letra_das_automaticas() {
    // Exemplo: DLI de (0,0) a (4000,0). Estilo AX-COTA-LIVRE, DIMSCALE 50, DIMDEC 0 e texto de
    // 2,5 mm x 50 = 125 mm do modelo.
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    let r = cotar(
        &mut doc,
        &Contexto::novo(&g).no_desenho_livre(),
        (0.0, 0.0),
        (4000.0, 0.0),
        "Standard",
    );
    assert!(r.mudou);
    assert_eq!(ultima_cota(&doc).estilo, ESTILO_DE_COTA_LIVRE);
    let estilo = doc.estilo_cota(ESTILO_DE_COTA_LIVRE).expect("o estilo");
    assert!((estilo.numero(40, 1.0) - 50.0).abs() < 1e-9, "DIMSCALE");
    assert!((estilo.numero(271, 9.0) - 0.0).abs() < 1e-9, "DIMDEC");
    assert!((altura_do_texto(&doc) - 125.0).abs() < 1e-9);
    assert!(doc.estilo_cota(ESTILO_DE_COTA).is_none());
}

#[test]
fn segunda_cota_nao_duplica_o_estilo() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    let ctx = Contexto::novo(&g).no_desenho_livre();
    assert!(cotar(&mut doc, &ctx, (0.0, 0.0), (4000.0, 0.0), "Standard").mudou);
    assert!(cotar(&mut doc, &ctx, (0.0, 0.0), (0.0, 3000.0), "Standard").mudou);
    assert_eq!(estilos_livres(&doc), 1);
}

#[test]
fn documento_com_ax_cota_a_1_25_fica_intacto() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    preparar_desenho_da_vista(&mut doc, 25);
    let vista = Contexto::novo(&g).na_escala_da_vista(25);
    assert!(cotar(&mut doc, &vista, (0.0, 0.0), (4000.0, 0.0), "Standard").mudou);
    let estilo_antes = doc.estilo_cota(ESTILO_DE_COTA).cloned();
    let cotas_antes: Vec<Entidade2D> = doc
        .modelo
        .iter()
        .filter(|e| matches!(&e.forma, Forma2D::Cota(c) if c.estilo == ESTILO_DE_COTA))
        .cloned()
        .collect();
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g).no_desenho_livre(),
            (0.0, 0.0),
            (0.0, 3000.0),
            "Standard"
        )
        .mudou
    );
    assert_eq!(doc.estilo_cota(ESTILO_DE_COTA).cloned(), estilo_antes);
    let cotas_depois: Vec<Entidade2D> = doc
        .modelo
        .iter()
        .filter(|e| matches!(&e.forma, Forma2D::Cota(c) if c.estilo == ESTILO_DE_COTA))
        .cloned()
        .collect();
    assert_eq!(cotas_depois, cotas_antes);
    assert_eq!(estilos_livres(&doc), 1);
}

#[test]
fn estilo_livre_ja_existente_com_dimscale_100_e_respeitado() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    let mut estilo = EstiloCota::padrao(ESTILO_DE_COTA_LIVRE);
    estilo.definir(40, "100");
    doc.estilos_cota.push(estilo);
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g).no_desenho_livre(),
            (0.0, 0.0),
            (4000.0, 0.0),
            "Standard"
        )
        .mudou
    );
    assert_eq!(estilos_livres(&doc), 1);
    let e = doc.estilo_cota(ESTILO_DE_COTA_LIVRE).expect("o estilo");
    assert!((e.numero(40, 1.0) - 100.0).abs() < 1e-9);
    assert_eq!(ultima_cota(&doc).estilo, ESTILO_DE_COTA_LIVRE);
}

#[test]
fn recusa_deixa_o_documento_igual_e_sem_estilo() {
    // Dois pontos iguais: recusa. O estilo que seria criado não pode ficar no documento.
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    let antes = doc.clone();
    let r = cotar(
        &mut doc,
        &Contexto::novo(&g).no_desenho_livre(),
        (5.0, 5.0),
        (5.0, 5.0),
        "Standard",
    );
    assert!(!r.mudou);
    assert!(doc == antes, "o documento não pode mudar");
    assert_eq!(estilos_livres(&doc), 0);
}

#[test]
fn estilo_nomeado_de_proposito_e_respeitado() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    doc.estilos_cota.push(EstiloCota::padrao("MEU"));
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g).no_desenho_livre(),
            (0.0, 0.0),
            (4000.0, 0.0),
            "MEU"
        )
        .mudou
    );
    assert_eq!(ultima_cota(&doc).estilo, "MEU");
    assert_eq!(estilos_livres(&doc), 0);
}

#[test]
fn desenho_em_metros_nao_ganha_o_estilo_novo() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    doc.unidade = 6;
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g).no_desenho_livre(),
            (0.0, 0.0),
            (4000.0, 0.0),
            "Standard"
        )
        .mudou
    );
    assert_eq!(ultima_cota(&doc).estilo, "Standard");
    assert_eq!(estilos_livres(&doc), 0);
}

#[test]
fn cota_standard_antiga_nao_muda_quando_entra_uma_nova() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g),
            (0.0, 0.0),
            (4000.0, 0.0),
            "Standard"
        )
        .mudou
    );
    let antiga = doc.modelo[0].clone();
    let bloco_antigo = doc
        .bloco(&ultima_cota(&doc).nome_bloco)
        .expect("bloco")
        .clone();
    assert!((altura_do_texto(&doc) - 2.5).abs() < 1e-9);
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g).no_desenho_livre(),
            (0.0, 0.0),
            (0.0, 3000.0),
            "Standard"
        )
        .mudou
    );
    assert_eq!(doc.modelo[0], antiga);
    assert_eq!(
        doc.bloco(&antiga_nome(&antiga)).expect("bloco"),
        &bloco_antigo
    );
}

fn antiga_nome(e: &Entidade2D) -> String {
    match &e.forma {
        Forma2D::Cota(c) => c.nome_bloco.clone(),
        _ => panic!("cota"),
    }
}

#[test]
fn cota_na_vista_continua_no_ax_cota() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g).na_escala_da_vista(50),
            (0.0, 0.0),
            (4000.0, 0.0),
            "Standard"
        )
        .mudou
    );
    assert_eq!(ultima_cota(&doc).estilo, ESTILO_DE_COTA);
    assert_eq!(estilos_livres(&doc), 0);
}

#[test]
fn ida_e_volta_em_dxf_preserva_estilo_dimscale_e_altura() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g).no_desenho_livre(),
            (0.0, 0.0),
            (4000.0, 0.0),
            "Standard"
        )
        .mudou
    );
    let caminho = std::env::temp_dir().join(format!("cota-livre-{}.dxf", std::process::id()));
    cad2d::dxf::gravar_dxf_arquivo_com(&doc, &caminho, cad2d::dxf::Sobrescrever::Sim, &g)
        .expect("gravar o DXF");
    let lido = cad2d::dxf::ler_dxf_de_arquivo(&caminho);
    let _ = std::fs::remove_file(&caminho);
    let lido = lido.expect("ler o DXF").documento;
    assert_eq!(ultima_cota(&lido).estilo, ESTILO_DE_COTA_LIVRE);
    let e = lido.estilo_cota(ESTILO_DE_COTA_LIVRE).expect("o estilo");
    assert!((e.numero(40, 1.0) - 50.0).abs() < 1e-9, "DIMSCALE");
    assert!((altura_do_texto(&lido) - 125.0).abs() < 1e-6, "altura");
}

#[test]
fn cota_livre_tem_a_letra_e_o_dimscale_da_cota_automatica() {
    // Cota automática: `gerar_planta` com os parâmetros padrão, numa sala de 4000 x 3000. A cota à mão
    // no desenho livre tem de ter a mesma altura de texto e o mesmo DIMSCALE.
    let mut p = Projeto::novo("cota");
    let amb = ambiente(&mut p, "A", None);
    sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    let v = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let auto = v
        .documento
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .expect("uma cota automática");
    assert_eq!(auto.estilo, ESTILO_DE_COTA);
    let altura_auto = altura_da_cota(&v.documento, auto);
    let dimscale_auto = v
        .documento
        .estilo_cota(ESTILO_DE_COTA)
        .expect("o estilo da automática")
        .numero(40, 1.0);

    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    assert!(
        cotar(
            &mut doc,
            &Contexto::novo(&g).no_desenho_livre(),
            (0.0, 0.0),
            (4000.0, 0.0),
            "Standard"
        )
        .mudou
    );
    let livre = ultima_cota(&doc);
    assert_eq!(livre.estilo, ESTILO_DE_COTA_LIVRE);
    let altura_livre = altura_da_cota(&doc, livre);
    let dimscale_livre = doc
        .estilo_cota(ESTILO_DE_COTA_LIVRE)
        .expect("o estilo da livre")
        .numero(40, 1.0);
    assert!(
        (altura_livre - altura_auto).abs() < 1e-9,
        "altura livre {altura_livre} e automática {altura_auto}"
    );
    assert!(
        (dimscale_livre - dimscale_auto).abs() < 1e-9,
        "DIMSCALE livre {dimscale_livre} e automática {dimscale_auto}"
    );
}

#[test]
fn copiar_e_explodir_uma_cota_livre_mantem_a_letra_de_125() {
    // Item 3 da revisão: a cópia sai com o estilo e a letra de 125; a explosão mantém o texto de 125.
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    let ctx = Contexto::novo(&g).no_desenho_livre();
    assert!(cotar(&mut doc, &ctx, (0.0, 0.0), (4000.0, 0.0), "Standard").mudou);
    let original = doc.modelo.last().expect("a cota").id;
    let mut memoria = MemoriaDosComandos::default();
    let copiar = Comando::Copiar {
        ids: vec![original],
        base: Ponto2D::novo(0.0, 0.0),
        destinos: vec![Ponto2D::novo(0.0, 1000.0)],
    };
    assert!(aplicar(&copiar, &mut doc, &ctx, &mut memoria).mudou);
    let copia = doc.modelo.last().expect("a cópia").id;
    let c = doc
        .modelo
        .iter()
        .rev()
        .find(|e| e.id == copia)
        .and_then(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c.clone()),
            _ => None,
        })
        .expect("a cópia é uma cota");
    assert_eq!(c.estilo, ESTILO_DE_COTA_LIVRE);
    assert!(
        (altura_da_cota(&doc, &c) - 125.0).abs() < 1e-9,
        "letra da cópia"
    );
    let explodir = Comando::Explodir { ids: vec![copia] };
    assert!(aplicar(&explodir, &mut doc, &ctx, &mut memoria).mudou);
    let textos: Vec<f64> = doc
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.altura),
            Forma2D::TextoMultilinha(t) => Some(t.altura),
            _ => None,
        })
        .collect();
    assert!(
        textos.iter().any(|a| (a - 125.0).abs() < 1e-9),
        "texto explodido com 125: {textos:?}"
    );
}
