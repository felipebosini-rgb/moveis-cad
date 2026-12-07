//! Correções da revisão do PR 6D (carimbo da empresa): o carimbo com dezenas de blocos aninhados com
//! atributo volta ao reabrir (M3) e o nome fora do Windows-1252 também. Cada teste falhava antes.

use cad2d::dxf::gravar_dxf;
use editor::prancha::carimbo_empresa::{CarimboDaEmpresa, importar_do_dxf};
use modelo::{
    Bloco, DefinicaoAtributo, Documento2D, Entidade2D, Forma2D, Insercao, Linha, Texto, Vetor3D,
};

fn linha(x0: f64, y0: f64, x1: f64, y1: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x0, y0, 0.0),
        fim: Vetor3D::novo(x1, y1, 0.0),
    }))
}

fn attdef(etiqueta: &str, y: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::DefinicaoAtributo(DefinicaoAtributo {
        texto: Texto {
            posicao: Vetor3D::novo(5.0, y, 0.0),
            ponto_alinhamento: Vetor3D::novo(5.0, y, 0.0),
            altura: 3.5,
            valor: "?".into(),
            ..Texto::default()
        },
        etiqueta: etiqueta.to_owned(),
        opcoes: 0,
        pergunta: etiqueta.to_owned(),
    }))
}

fn ida_e_volta(
    doc: &Documento2D,
    arquivo: &str,
    escolher: impl Fn(&str) -> bool,
) -> Result<String, String> {
    let bytes = gravar_dxf(doc).unwrap().bytes;
    let imp = importar_do_dxf(&bytes, Some(arquivo))?;
    let nomes: Vec<String> = imp.candidatos.iter().map(|c| c.nome.clone()).collect();
    let c = imp
        .candidatos
        .iter()
        .find(|c| escolher(&c.nome))
        .ok_or(format!("candidato não achado em {nomes:?}"))?;
    let empresa =
        CarimboDaEmpresa::novo(&c.pacote, &c.destinos_sugeridos()).map_err(|e| e.to_string())?;
    let arq = empresa.para_gravar().map_err(|e| e.to_string())?;
    let lido = CarimboDaEmpresa::ler(&arq.json, &arq.dxf).map_err(|e| e.to_string())?;
    Ok(lido.nome().to_owned())
}

/// WBLOCK cujo arquivo tem nome fora do Windows-1252: o bloco ganha esse nome; o carimbo da empresa
/// gravado precisa ser lido de volta no próximo início do programa.
#[test]
fn nome_do_bloco_fora_do_1252_volta() {
    let mut doc = Documento2D::novo();
    doc.unidade = 4;
    doc.modelo = vec![
        linha(0.0, 0.0, 175.0, 0.0),
        linha(0.0, 0.0, 0.0, 50.0),
        attdef("PROJETO", 20.0),
    ];
    let r = ida_e_volta(&doc, "Carimbo ✓ 事务所.dxf", |_| true);
    assert!(r.is_ok(), "o carimbo da empresa não volta: {r:?}");
}

/// Carimbo com 60 células, cada uma um bloco aninhado com um ATTDEF (o principal também tem um):
/// guardado como carimbo da empresa, precisa voltar.
#[test]
fn carimbo_com_muitos_blocos_aninhados_com_atributo_volta() {
    let mut doc = Documento2D::novo();
    doc.unidade = 4;
    let mut principal = Bloco::novo("CARIMBO-GRANDE");
    principal.entidades.push(linha(0.0, 0.0, 175.0, 0.0));
    principal.entidades.push(attdef("PROJETO", 40.0));
    for k in 0..60 {
        let mut c = Bloco::novo(format!("CELULA{k:02}"));
        c.entidades.push(linha(0.0, 0.0, 10.0, 0.0));
        c.entidades.push(attdef(&format!("C{k}"), 2.0));
        doc.blocos.push(c);
        principal
            .entidades
            .push(Entidade2D::nova(Forma2D::Insercao(Insercao {
                nome_bloco: format!("CELULA{k:02}"),
                posicao: Vetor3D::novo(f64::from(k) * 2.0, 5.0, 0.0),
                ..Insercao::default()
            })));
    }
    doc.blocos.push(principal);
    let r = ida_e_volta(&doc, "c.dxf", |n| n == "CARIMBO-GRANDE");
    assert!(r.is_ok(), "o carimbo da empresa não volta: {r:?}");
}

// ---------------------------------------------------------------------------------------
// O3: "um arquivo por prancha" com uma prancha fora de mm
// ---------------------------------------------------------------------------------------

use editor::planta::Mundo;
use editor::prancha::operacoes;
use editor::prancha::saida::{ComoSai, OrigemDoAviso, PedidoDeExportacao, Quais, gerar_dxfs};
use modelo::{Desenho2D, FormatoDaPrancha, Historico, Id, Prancha, Projeto};

fn projeto_com_duas_pranchas_e_a_segunda_em_polegadas() -> (Projeto, Vec<Id<Prancha>>) {
    let mut projeto = Projeto::novo("Casa");
    let mut historico = Historico::default();
    let mut ids = Vec::new();
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        for k in 1..=2 {
            ids.push(
                operacoes::criar_prancha(
                    &mut m,
                    &format!("Prancha {k}"),
                    FormatoDaPrancha::A3_PAISAGEM,
                )
                .unwrap(),
            );
        }
    }
    let desenho = projeto.vista().desenho_da_prancha(ids[1]).unwrap().0;
    projeto
        .transacao("polegadas", |tx| {
            tx.alterar(desenho, |d: &mut Desenho2D| d.documento.unidade = 1)
        })
        .unwrap();
    (projeto, ids)
}

#[test]
fn um_por_prancha_pula_com_aviso_a_prancha_fora_de_mm_e_exporta_as_outras() {
    let (projeto, ids) = projeto_com_duas_pranchas_e_a_segunda_em_polegadas();
    let pedido = PedidoDeExportacao {
        quais: Quais::Todas,
        como: ComoSai::UmPorPrancha,
        hoje: "2026-12-07".into(),
    };
    let s = gerar_dxfs(&projeto, &pedido).expect("uma prancha ruim não derruba as outras");
    assert_eq!(s.arquivos.len(), 1);
    assert_eq!(s.arquivos[0].pranchas, [ids[0]]);
    assert!(
        s.avisos.iter().any(|a| a.prancha == Some(ids[1])
            && a.origem == OrigemDoAviso::Dxf
            && a.mensagem.contains("Prancha 2")),
        "{:?}",
        s.avisos
    );
    // Todas fora de mm: aí sim não há o que exportar, e a recusa diz por quê.
    let so_a_ruim = PedidoDeExportacao {
        quais: Quais::Marcadas(vec![ids[1]]),
        ..pedido
    };
    let e = gerar_dxfs(&projeto, &so_a_ruim).unwrap_err();
    assert!(e.contains("milímetros"), "{e}");
}
