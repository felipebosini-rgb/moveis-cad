//! Testes da 2ª revisão do PR 142 (D7): S1 a S9 e R10/R13 (ver revisao-pr142-segunda.md).
#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar, pendencias, pode_exportar_pdf_final};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{
    Abertura, Ambiente, Fase, Forma2D, Id, LadoReferencia, Nivel, Parede, PontoPlanta, Prancha,
    Projeto, TipoAbertura,
};

fn textos(doc: &modelo::Documento2D) -> Vec<String> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

fn prancha(p: &Projeto, nome: &str) -> Id<Prancha> {
    p.pranchas()
        .iter()
        .find(|(_, x)| x.nome == nome)
        .map(|(id, _)| id)
        .expect("prancha")
}

fn editar(p: &mut Projeto, id: Id<Prancha>) {
    p.transacao("editar", |tx| cad2d::caderno::marcar_editada_na_transacao(tx, id))
        .expect("editar");
}

fn textos_da_vista(p: &Projeto, vista: Id<modelo::DefinicaoDeVista>) -> Vec<String> {
    textos(&gerar_documentos_da_vista(p, vista, LimitesDaVista::default()).gerada)
}

fn vista_de(p: &Projeto, nome: &str) -> Id<modelo::DefinicaoDeVista> {
    p.vistas()
        .iter()
        .find(|(_, d)| d.nome == nome)
        .map(|(id, _)| id)
        .expect("vista")
}

/// S1: editar a prancha do caderno (planta ou planta de piso) não muda as etiquetas de cômodo dela,
/// nem logo depois da edição nem depois de regenerar o caderno (a prancha editada fica).
#[test]
fn s1_prancha_editada_mantem_etiquetas_do_caderno() {
    for nome in ["Planta - Térreo", "Planta de piso - Térreo"] {
        let mut casa = casa_d7::montar_casa_d7();
        let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
        aplicar(&mut casa.projeto, &plano).expect("aplicar");
        let vista = vista_de(&casa.projeto, nome);
        let antes = textos_da_vista(&casa.projeto, vista);
        let id = prancha(&casa.projeto, nome);
        editar(&mut casa.projeto, id);
        let depois = textos_da_vista(&casa.projeto, vista);
        let plano2 = gerar(&casa.projeto, &OpcoesDoCaderno::default());
        aplicar(&mut casa.projeto, &plano2).expect("aplicar 2");
        let regen = textos_da_vista(&casa.projeto, vista);
        assert_eq!(depois, antes, "{nome}: a edição trocou as etiquetas de cômodo");
        assert_eq!(regen, antes, "{nome}: a regeneração trocou as etiquetas da prancha editada");
    }
}

fn parede(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Parede {
    Parede {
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
    }
}

fn projeto_de(trechos: &[((f64, f64), (f64, f64))], janela: bool) -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("Teste");
    let (n, _) = p
        .transacao("paredes", |tx| {
            let n = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Casa".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(n),
                etiquetas: vec![],
                codigo: 1,
            });
            let mut ids = Vec::new();
            for (a, b) in trechos {
                ids.push(tx.inserir(parede(amb, *a, *b)));
            }
            if janela {
                tx.inserir(Abertura {
                    parede: ids[0],
                    tipo: TipoAbertura::Janela,
                    posicao: 1000.0,
                    largura: 1200.0,
                    altura: 1200.0,
                    peitoril: 1000.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(n)
        })
        .expect("projeto");
    (p, n)
}

/// S2: a vista que não cabe (prancha marcada NAO_CABE) continua pendência depois de a pessoa editar
/// a prancha: o PDF final segue recusado.
#[test]
fn s2_editar_prancha_que_nao_cabe_nao_libera_pdf_final() {
    let (mut p, _) = projeto_de(&[((0.0, 0.0), (600_000.0, 0.0))], false);
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    aplicar(&mut p, &plano).expect("aplicar");
    assert!(pode_exportar_pdf_final(&p).is_err(), "antes: recusa");
    let marcadas: Vec<Id<Prancha>> = p
        .pranchas()
        .iter()
        .filter(|(_, x)| x.carimbo.campos.contains_key(cad2d::caderno::CAMPO_NAO_CABE))
        .map(|(id, _)| id)
        .collect();
    assert!(!marcadas.is_empty(), "há pranchas marcadas como não cabe");
    for id in &marcadas {
        editar(&mut p, *id);
    }
    assert!(
        pode_exportar_pdf_final(&p).is_err(),
        "a prancha editada com vista cortada liberou o PDF final: {:?}",
        pendencias(&p)
    );
}
