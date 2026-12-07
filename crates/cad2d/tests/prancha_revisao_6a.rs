//! Correções da revisão do PR 6A que não são do cache: corte de comprimento zero (M1), campo ESCALA
//! do carimbo (M2), carimbo de bloco maior que a área útil (M3). Portado das sondas S04a, S04b
//! e S02 da revisão.

mod comum_prancha;
mod comum_vistas;

use cad2d::exibicao::FormaPrimitiva;
use cad2d::prancha::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Bloco, Desenho2D, Entidade2D, EscopoDaVista, Folha, Forma2D, FormatoDaPrancha, Id, LadoDoOlhar,
    LadoReferencia, ModeloDoCarimbo, Orientacao, Polilinha, PontoPlanta, Prancha, Projeto,
    Propriedades, SerieDePapel, TipoDaVista,
};

fn montar(p: &Projeto, pr: Id<Prancha>) -> ExibicaoDaPrancha {
    montar_prancha(
        p,
        pr,
        versao(1),
        &mut CacheDeVistas::novo(),
        &OpcoesDaPrancha::default(),
    )
    .unwrap()
}

// ---- M1: corte de comprimento zero --------------------------------------------------------

#[test]
fn corte_de_comprimento_zero_e_vista_indisponivel_e_esconde_as_anotacoes() {
    let mut p = Projeto::novo("Corte nulo");
    let amb = ambiente(&mut p, "Sala", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let ponto = PontoPlanta {
        x: 1000.0,
        y: 1000.0,
    };
    let v = vista_nova(
        &mut p,
        "Corte nulo",
        50,
        TipoDaVista::Corte {
            escopo: EscopoDaVista::Nivel { nivel: None },
            de: ponto,
            ate: ponto,
            olhar: LadoDoOlhar::ParaEsquerda,
        },
    );
    // Uma anotação do usuário na vista.
    p.transacao("anotar", |tx| {
        let d = tx.garantir_desenho_da_vista(v)?;
        tx.alterar(d, |x: &mut Desenho2D| {
            x.documento.modelo.push(Entidade2D {
                id: Id::novo(),
                comuns: Propriedades {
                    camada: "ANOTACAO".into(),
                    ..Default::default()
                },
                forma: Forma2D::Linha(modelo::Linha {
                    inicio: modelo::Vetor3D::novo(0.0, 0.0, 0.0),
                    fim: modelo::Vetor3D::novo(3000.0, 0.0, 0.0),
                }),
            })
        })
    })
    .unwrap();
    // O dado continua aceito (o arquivo com esse corte abre): a vista é que não gera.
    assert!(p.validar().is_ok());
    let g = gerar_vista(&p, v, Default::default(), &Default::default());
    assert!(
        matches!(g.estado, EstadoDaVista::Indisponivel(_)),
        "{:?}",
        g.estado
    );
    assert!(g.exibicao.primitivas.is_empty());
    assert!(
        gerar_documentos_da_vista(&p, v, Default::default())
            .livre
            .is_none()
    );

    let (pr, d) = criar_prancha(&mut p, "P", 1);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(2, Some(v), (210.0, 150.0), (380.0, 250.0), (1500.0, 0.0)),
    );
    let r = montar(&p, pr);
    assert_eq!(r.janelas[0].situacao, SituacaoDaJanela::Indisponivel);
    assert!(
        r.avisos
            .iter()
            .any(|a| a.codigo == CodigoDoAvisoDaPrancha::VistaIndisponivel),
        "{:?}",
        r.avisos
    );
    let anotacao = r
        .exibicao
        .primitivas
        .iter()
        .filter(|q| &*q.camada == "ANOTACAO")
        .count();
    assert_eq!(anotacao, 0, "as anotações não ficam soltas no ar");
}

// ---- M2: o campo ESCALA só conta o que a prancha mostra ----------------------------------

fn valor_escala(r: &ExibicaoDaPrancha) -> Vec<String> {
    r.exibicao
        .primitivas
        .iter()
        .filter_map(|q| match &q.forma {
            FormaPrimitiva::Texto(t) if t.texto == "Indicadas" || t.texto.starts_with("1:") => {
                Some(t.texto.clone())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn escala_do_carimbo_nao_conta_janela_desligada_nem_outra_folha() {
    let mut p = Projeto::novo("Escala");
    let amb = ambiente(&mut p, "Sala", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = TipoDaVista::Planta {
        escopo: EscopoDaVista::Nivel { nivel: None },
    };
    let v50 = vista_nova(&mut p, "Planta 1:50", 50, planta);
    let v20 = vista_nova(&mut p, "Planta 1:20", 20, planta);
    let (pr, d) = criar_prancha(&mut p, "P", 1);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(2, Some(v50), (150.0, 150.0), (200.0, 200.0), (2500.0, 0.0)),
    );
    // Janela desligada (estado 0) com a vista 1:20: não é mostrada, não conta.
    let mut desligada = janela_de_vista(3, Some(v20), (350.0, 200.0), (80.0, 80.0), (0.0, 0.0));
    if let Forma2D::Janela(j) = &mut desligada.forma {
        j.estado = 0;
    }
    pr_na_folha(&mut p, d, desligada);
    let r = montar(&p, pr);
    assert_eq!(valor_escala(&r), vec!["1:50".to_owned()]);

    // Ligada, a segunda escala conta.
    p.transacao("ligar", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| {
            for e in &mut x.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma {
                    j.estado = 1;
                }
            }
        })
    })
    .unwrap();
    assert_eq!(valor_escala(&montar(&p, pr)), vec!["Indicadas".to_owned()]);

    // Outra folha do mesmo desenho (um DXF com vários layouts), com 1:20: a prancha mostra só a
    // folha aberta, e o carimbo também.
    let (pr2, d2) = criar_prancha(&mut p, "Q", 2);
    pr_na_folha(
        &mut p,
        d2,
        janela_de_vista(2, Some(v50), (150.0, 150.0), (200.0, 200.0), (2500.0, 0.0)),
    );
    p.transacao("folha 2", |tx| {
        tx.alterar(d2, |x: &mut Desenho2D| {
            let mut f = Folha::nova("Layout2");
            f.ordem = 1;
            f.entidades.push(janela_de_vista(
                2,
                Some(v20),
                (100.0, 100.0),
                (80.0, 80.0),
                (0.0, 0.0),
            ));
            x.documento.folhas.push(f);
        })
    })
    .unwrap();
    let r = montar(&p, pr2);
    assert_eq!(r.janelas.len(), 1);
    assert_eq!(valor_escala(&r), vec!["1:50".to_owned()]);
    // Abrindo a outra folha, vale a escala dela.
    p.transacao("abrir a folha 2", |tx| {
        tx.alterar(d2, |x: &mut Desenho2D| x.documento.folha_ativa = Some(1))
    })
    .unwrap();
    assert_eq!(valor_escala(&montar(&p, pr2)), vec!["1:20".to_owned()]);
}

// ---- M3: carimbo de bloco maior que a área útil ------------------------------------------

fn prancha_a4_com_bloco(largura: f64, altura: f64) -> (Projeto, Id<Prancha>) {
    let mut p = Projeto::novo("Bloco");
    let pr = p
        .transacao("prancha", |tx| {
            let mut pr = Prancha::nova(
                "A4",
                1,
                FormatoDaPrancha::Normalizado {
                    serie: SerieDePapel::A4,
                    orientacao: Orientacao::Retrato,
                },
            );
            pr.carimbo.modelo = ModeloDoCarimbo::Bloco {
                nome: "CARIMBO-EMPRESA".into(),
            };
            tx.criar_prancha(pr)
        })
        .unwrap()
        .0;
    let d = p.vista().desenho_da_prancha(pr).unwrap().0;
    let mut bloco = Bloco::novo("CARIMBO-EMPRESA");
    let mut pl = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for (x, y) in [(0.0, 0.0), (largura, 0.0), (largura, altura), (0.0, altura)] {
        pl.acrescentar(x, y, 0.0);
    }
    bloco.entidades.push(Entidade2D {
        id: Id::novo(),
        comuns: Propriedades::default(),
        forma: Forma2D::Polilinha(pl),
    });
    p.transacao("bloco", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| x.documento.blocos.push(bloco))
    })
    .unwrap();
    (p, pr)
}

#[test]
fn carimbo_de_bloco_maior_que_a_area_util_avisa_que_nao_cabe() {
    let (p, pr) = prancha_a4_com_bloco(400.0, 350.0);
    let r = montar(&p, pr);
    let aviso = r
        .avisos
        .iter()
        .find(|a| a.codigo == CodigoDoAvisoDaPrancha::CarimboNaoCabe)
        .unwrap_or_else(|| panic!("sem aviso: {:?}", r.avisos));
    assert!(
        aviso.mensagem.contains("CARIMBO-EMPRESA"),
        "{}",
        aviso.mensagem
    );
}

#[test]
fn carimbo_de_bloco_que_cabe_nao_avisa() {
    let (p, pr) = prancha_a4_com_bloco(120.0, 40.0);
    let r = montar(&p, pr);
    assert!(
        r.avisos
            .iter()
            .all(|a| a.codigo != CodigoDoAvisoDaPrancha::CarimboNaoCabe),
        "{:?}",
        r.avisos
    );
}
