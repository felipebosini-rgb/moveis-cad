//! A cota feita à mão numa vista usa o estilo da vista na escala dela (pendência herdada da
//! etapa 4/5: antes saía sempre no `Standard`, texto de 2,5 mm do modelo).

mod comum_prancha;
mod comum_vistas;

use cad2d::GanchosCotas;
use cad2d::comandos::Contexto;
use cad2d::comandos::desenho::{PontoDaCota, cota_alinhada, cota_linear};
use cad2d::exibicao::FormaPrimitiva;
use cad2d::prancha::*;
use cad2d::vistas::{ESTILO_DE_COTA, desenho_da_vista_preparado};
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Desenho2D, Documento2D, EscalaDaVista, EscopoDaVista, Forma2D, LadoReferencia, Ponto2D,
    TipoDaVista,
};

fn cotar(
    doc: &mut Documento2D,
    ctx: &Contexto<'_>,
    estilo: &str,
) -> cad2d::edicao::ResultadoEdicao {
    cota_linear(
        doc,
        PontoDaCota::solto(Ponto2D::novo(0.0, 0.0)),
        PontoDaCota::solto(Ponto2D::novo(5000.0, 0.0)),
        Ponto2D::novo(0.0, -600.0),
        0.0,
        estilo,
        ctx,
    )
}

/// A altura do texto do desenho da primeira cota (no bloco `*D`), em mm do modelo.
fn altura_do_texto_da_cota(doc: &Documento2D) -> f64 {
    let Some(Forma2D::Cota(c)) = doc
        .modelo
        .iter()
        .map(|e| &e.forma)
        .find(|f| matches!(f, Forma2D::Cota(_)))
    else {
        panic!("sem cota");
    };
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

#[test]
fn sem_vista_a_cota_continua_no_standard_de_2_5_mm() {
    let g = GanchosCotas::novo();
    let mut doc = Documento2D::novo();
    let r = cotar(&mut doc, &Contexto::novo(&g), "Standard");
    assert!(r.mudou);
    let Some(Forma2D::Cota(c)) = doc.modelo.last().map(|e| &e.forma) else {
        panic!()
    };
    assert_eq!(c.estilo, "Standard");
    assert!((altura_do_texto_da_cota(&doc) - 2.5).abs() < 1e-9);
    assert!(doc.estilo_cota(ESTILO_DE_COTA).is_none());
}

#[test]
fn na_vista_a_cota_usa_o_estilo_da_vista_na_escala_dela() {
    let g = GanchosCotas::novo();
    for denominador in [1u32, 10, 25, 50, 100, 500] {
        let mut doc = Documento2D::novo();
        let ctx = Contexto::novo(&g).na_escala_da_vista(denominador);
        // O pedido do editor é "Standard": na vista vira o estilo da vista.
        let r = cotar(&mut doc, &ctx, "Standard");
        assert!(r.mudou, "{:?}", r.recusa);
        let Some(Forma2D::Cota(c)) = doc.modelo.last().map(|e| &e.forma) else {
            panic!()
        };
        assert_eq!(c.estilo, ESTILO_DE_COTA);
        let estilo = doc.estilo_cota(ESTILO_DE_COTA).unwrap();
        assert_eq!(estilo.numero(40, 1.0), f64::from(denominador));
        assert!(desenho_da_vista_preparado(&doc, denominador));
        // 2,5 mm de papel em mm do modelo.
        let h = altura_do_texto_da_cota(&doc);
        assert!(
            (h - 2.5 * f64::from(denominador)).abs() < 1e-9,
            "1:{denominador}: texto de {h} mm do modelo"
        );
        // A cota alinhada também.
        let r = cota_alinhada(
            &mut doc,
            PontoDaCota::solto(Ponto2D::novo(0.0, 0.0)),
            PontoDaCota::solto(Ponto2D::novo(3000.0, 4000.0)),
            Ponto2D::novo(-300.0, 0.0),
            "",
            &ctx,
        );
        assert!(r.mudou, "{:?}", r.recusa);
    }
}

#[test]
fn estilo_pedido_de_proposito_e_respeitado_e_recusa_nao_deixa_rastro() {
    let g = GanchosCotas::novo();
    let ctx = Contexto::novo(&g).na_escala_da_vista(50);
    let mut doc = Documento2D::novo();
    let mut meu = modelo::EstiloCota::padrao("MEU");
    meu.definir(40, "7");
    doc.estilos_cota.push(meu);
    assert!(cotar(&mut doc, &ctx, "MEU").mudou);
    let Some(Forma2D::Cota(c)) = doc.modelo.last().map(|e| &e.forma) else {
        panic!()
    };
    assert_eq!(c.estilo, "MEU");
    // Estilo que não existe: recusa, e o documento volta como estava (o preparo da vista
    // também não fica).
    let mut doc = Documento2D::novo();
    let antes = doc.clone();
    let r = cotar(&mut doc, &ctx, "NAO_EXISTE");
    assert!(!r.mudou);
    assert_eq!(doc, antes);
    // Pontos iguais: idem.
    let r = cota_linear(
        &mut doc,
        PontoDaCota::solto(Ponto2D::novo(1.0, 1.0)),
        PontoDaCota::solto(Ponto2D::novo(1.0, 1.0)),
        Ponto2D::novo(0.0, 0.0),
        0.0,
        "Standard",
        &ctx,
    );
    assert!(!r.mudou);
    assert_eq!(doc, antes);
}

/// "STANDARD" (maiúsculas) é o mesmo `Standard`: na vista vira o estilo da vista, na escala dela
/// (O3 da revisão do PR 6A). Antes só o "Standard" exato era trocado, e o `estilo_cota` achava o
/// Standard sem diferenciar maiúsculas: texto de 0,05 mm de papel a 1:50.
#[test]
fn standard_com_outras_maiusculas_tambem_vira_o_estilo_da_vista() {
    let g = GanchosCotas::novo();
    let ctx = Contexto::novo(&g).na_escala_da_vista(50);
    for nome in ["Standard", "STANDARD", "standard"] {
        let mut doc = Documento2D::novo();
        assert!(cotar(&mut doc, &ctx, nome).mudou, "{nome}");
        let Some(Forma2D::Cota(c)) = doc.modelo.last().map(|e| &e.forma) else {
            panic!()
        };
        assert_eq!(c.estilo, ESTILO_DE_COTA, "{nome}");
        assert!(
            (altura_do_texto_da_cota(&doc) - 2.5 * 50.0).abs() < 1e-6,
            "{nome}: {}",
            altura_do_texto_da_cota(&doc)
        );
    }
}

/// No papel: o texto de toda cota (automática ou à mão) mede 2,5 mm, qualquer que seja a escala
/// da vista, e a escala nova da vista refaz a cota à mão que foi gravada na escala velha.
#[test]
fn no_papel_o_texto_da_cota_mede_2_5_mm_e_acompanha_a_mudanca_de_escala_da_vista() {
    let mut p = modelo::Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    // A cota à mão, desenhada em 1:50.
    let g = GanchosCotas::novo();
    let mut livre = Documento2D::novo();
    let ctx = Contexto::novo(&g).na_escala_da_vista(50);
    assert!(cotar(&mut livre, &ctx, "Standard").mudou);
    p.transacao("desenho", |tx| {
        let d = tx.garantir_desenho_da_vista(planta)?;
        tx.alterar(d, |x: &mut Desenho2D| x.documento = livre)
    })
    .unwrap();
    let (pr, d) = criar_prancha(&mut p, "P", 1);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1500.0),
        ),
    );
    let alturas = |p: &modelo::Projeto, n: u64| -> Vec<f64> {
        let r = montar_prancha(
            p,
            pr,
            versao(n),
            &mut CacheDeVistas::novo(),
            &OpcoesDaPrancha {
                moldura_e_carimbo: false,
                ..OpcoesDaPrancha::default()
            },
        )
        .unwrap();
        r.exibicao
            .primitivas
            .iter()
            .filter_map(|q| match &q.forma {
                FormaPrimitiva::Texto(t) if t.texto.chars().all(|c| c.is_ascii_digit()) => {
                    Some(t.altura)
                }
                _ => None,
            })
            .collect()
    };
    let a = alturas(&p, 1);
    assert!(a.len() >= 3, "as cotas automáticas e a à mão: {a:?}");
    for h in &a {
        assert!((h - 2.5).abs() < 0.01, "1:50, texto de {h} mm de papel");
    }
    // A vista passa para 1:100: a cota gravada em 1:50 é lida na escala nova.
    p.transacao("escala", |tx| {
        tx.alterar(planta, |v: &mut modelo::DefinicaoDeVista| {
            v.escala = EscalaDaVista::nova(100).unwrap();
        })
    })
    .unwrap();
    let b = alturas(&p, 2);
    assert_eq!(a.len(), b.len());
    for h in &b {
        assert!((h - 2.5).abs() < 0.01, "1:100, texto de {h} mm de papel");
    }
}
