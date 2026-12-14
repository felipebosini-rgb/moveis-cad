//! Correções do PR 4 (objetos de obra e caderno) sobre os achados da revisão do PR 107.

#[allow(dead_code)]
#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{Documento2D, DonoDesenho, Forma2D, Projeto, Vetor3D};

/// Caixa `[xmin, ymin, xmax, ymax]` (mm do modelo) das linhas e polilinhas de um documento.
fn caixa_do_documento(doc: &Documento2D) -> Option<[f64; 4]> {
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut soma = |x: f64, y: f64| {
        c[0] = c[0].min(x);
        c[1] = c[1].min(y);
        c[2] = c[2].max(x);
        c[3] = c[3].max(y);
    };
    for e in &doc.modelo {
        match &e.forma {
            Forma2D::Linha(l) => {
                soma(l.inicio.x, l.inicio.y);
                soma(l.fim.x, l.fim.y);
            }
            Forma2D::Polilinha(p) => {
                for v in &p.vertices {
                    soma(v.x, v.y);
                }
            }
            _ => {}
        }
    }
    c[0].is_finite().then_some(c)
}

/// Confere que cada janela das pranchas geradas enquadra o desenho inteiro da própria vista.
fn janelas_que_nao_enquadram(
    projeto: &Projeto,
    pranchas: &[modelo::Id<modelo::Prancha>],
) -> Vec<String> {
    const TOLERANCIA: f64 = 1.0;
    let mut problemas = Vec::new();
    for &id_pr in pranchas {
        for (_, des) in projeto.desenhos().iter() {
            if des.dono != (DonoDesenho::Prancha { prancha: id_pr }) {
                continue;
            }
            for folha in &des.documento.folhas {
                for ent in &folha.entidades {
                    let Forma2D::Janela(j) = &ent.forma else {
                        continue;
                    };
                    let Some(id_v) = j.vista else { continue };
                    let def = projeto.obter(id_v).expect("vista da janela");
                    let den = f64::from(def.escala.denominador());
                    let docs = gerar_documentos_da_vista(projeto, id_v, LimitesDaVista::default());
                    let Some(bb) = caixa_do_documento(&docs.gerada) else {
                        problemas.push(format!("{}: vista vazia", def.nome));
                        continue;
                    };
                    let meia_w = j.largura * den / 2.0;
                    let meia_h = j.altura * den / 2.0;
                    let c: Vetor3D = j.centro_vista;
                    let dentro = bb[0] >= c.x - meia_w - TOLERANCIA
                        && bb[2] <= c.x + meia_w + TOLERANCIA
                        && bb[1] >= c.y - meia_h - TOLERANCIA
                        && bb[3] <= c.y + meia_h + TOLERANCIA;
                    if !dentro {
                        problemas.push(format!(
                            "{}: desenho {:?} fora da janela centrada em ({:.0}, {:.0}) com {:.0} x {:.0} mm",
                            def.nome, bb, c.x, c.y, meia_w * 2.0, meia_h * 2.0
                        ));
                    }
                }
            }
        }
    }
    problemas
}

/// A1: a janela de cada vista do caderno é centrada na própria vista, e o desenho inteiro cabe
/// nela (antes, todas as janelas miravam o centro da planta).
#[test]
fn a1_janela_de_cada_vista_enquadra_o_desenho_inteiro() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");
    let problemas = janelas_que_nao_enquadram(&casa.projeto, &res.pranchas_criadas);
    assert!(problemas.is_empty(), "{problemas:#?}");
}

/// A1: o mesmo vale para um projeto longe da origem (coordenadas de DWG): uma casa de 8 x 6 m
/// com um pavimento, toda deslocada em (+400 m, -250 m).
#[test]
fn a1_projeto_longe_da_origem_tambem_enquadra() {
    use modelo::{Ambiente, Fase, LadoReferencia, Nivel, Parede, PontoPlanta};
    let (dx, dy) = (400_000.0, -250_000.0);
    let mut projeto = Projeto::novo("longe da origem");
    projeto
        .transacao("casa longe da origem", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let cantos = [(0.0, 0.0), (8000.0, 0.0), (8000.0, 6000.0), (0.0, 6000.0)];
            for i in 0..4 {
                let (a, b) = (cantos[i], cantos[(i + 1) % 4]);
                tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0 + dx, a.1 + dy),
                    fim: PontoPlanta::novo(b.0 + dx, b.1 + dy),
                    espessura: 150.0,
                    altura: 3000.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("montar casa");
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut projeto, &plano).expect("aplicar");
    let problemas = janelas_que_nao_enquadram(&projeto, &res.pranchas_criadas);
    assert!(problemas.is_empty(), "{problemas:#?}");
}
