//! O símbolo do eletrodoméstico gerado por código (PR 6, M6) sai no PDF da prancha: a planta da
//! prancha leva a camada `AX-ELETRO` do objeto. Sem eletrodoméstico, a camada não existe no PDF.
//! Lê o PDF com o extrator de teste (`comum_pdf`), como o aceite do PDF.

mod comum_pdf;
mod comum_prancha;
mod comum_vistas;

use cad2d::penas::{NOME_ABNT, resolver_tabela};
use cad2d::prancha::*;
use cad2d::saida::pdf::*;
use comum_pdf::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    AcabamentoDoObjeto, Ambiente, EscopoDaVista, Id, ObjetoMalha, ObjetoParametrico,
    PortasDaGeladeira, Prancha, Projeto, Recurso, TipoDaVista, TipoParametrico, Transformacao,
};

/// Uma prancha A3 com a planta baixa 1:50 do ambiente (a janela cobre o cômodo inteiro).
fn prancha_com_planta(p: &mut Projeto) -> ExibicaoDaPrancha {
    let planta = vista_nova(
        p,
        "Planta baixa",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let (prancha, desenho): (Id<Prancha>, _) = criar_prancha(p, "Planta", 1);
    pr_na_folha(
        p,
        desenho,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1500.0),
        ),
    );
    let mut cache = CacheDeVistas::novo();
    montar_prancha(
        p,
        prancha,
        versao(1),
        &mut cache,
        &OpcoesDaPrancha::default(),
    )
    .expect("montar a prancha")
}

fn pdf_da(r: &ExibicaoDaPrancha) -> Documento {
    let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let s = gerar_pdf(
        &[PaginaDoPdf {
            prancha: r,
            tabela: &tabela,
        }],
        &OpcoesDoPdf::default(),
    )
    .expect("gerar o PDF");
    Documento::ler(&s.bytes)
}

fn geladeira_no_projeto(p: &mut Projeto, amb: Id<Ambiente>) {
    let rec = p
        .transacao("recurso", |tx| {
            Ok(tx.inserir(Recurso {
                hash: "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd".into(),
                extensao: "glb".into(),
                nome_original: "geladeira.glb".into(),
            }))
        })
        .unwrap()
        .0;
    p.transacao("geladeira", |tx| {
        Ok(tx.inserir(ObjetoMalha {
            credito: None,
            parametrico: Some(ObjetoParametrico {
                tipo: TipoParametrico::Geladeira {
                    portas: PortasDaGeladeira::Duplex,
                },
                medida_mm: [600.0, 650.0, 1850.0],
                folga_mm: [0.0; 3],
                acabamento: AcabamentoDoObjeto::Inox,
            }),
            ambiente: amb,
            recurso: rec,
            nome: "Geladeira".into(),
            posicao: Transformacao::translacao(1000.0, 500.0, 0.0),
            dicas: None,
            etiquetas: vec![],
            partes_ocultas: vec![],
            mm_por_unidade: None,
            impressoes_das_partes: vec![],
            quarentena: None,
            partes_em_quarentena: vec![],
            impressoes_das_partes_em_quarentena: vec![],
            liberado_pela_pessoa: false,
            recurso_original: None,
            arquivo_original: None,
            laudo: None,
        }))
    })
    .unwrap();
}

#[test]
fn simbolo_do_eletro_sai_no_pdf_da_planta_na_camada_do_eletro() {
    let (mut p, amb) = projeto_grande(1, 0);
    geladeira_no_projeto(&mut p, amb);
    let r = prancha_com_planta(&mut p);
    let d = pdf_da(&r);
    assert!(
        d.ocgs.iter().any(|c| c == "AX-ELETRO"),
        "a camada do eletro no PDF: {:?}",
        d.ocgs
    );
    let no_eletro = d.paginas[0]
        .desenhos
        .iter()
        .filter(|x| x.camada.as_deref() == Some("AX-ELETRO"))
        .count();
    assert!(no_eletro > 0, "o símbolo da geladeira é desenhado no PDF");
}

#[test]
fn sem_eletro_nao_ha_camada_do_eletro_no_pdf() {
    let (mut p, _amb) = projeto_grande(1, 0);
    let r = prancha_com_planta(&mut p);
    let d = pdf_da(&r);
    assert!(
        !d.ocgs.iter().any(|c| c.starts_with("AX-ELETRO")),
        "sem eletrodoméstico, nenhuma camada AX-ELETRO: {:?}",
        d.ocgs
    );
}
