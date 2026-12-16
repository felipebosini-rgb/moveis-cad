//! S7 da 2ª revisão do PR 144: o aviso "sem o nome do escritório" só sai quando alguma prancha usa o carimbo de
//! arquitetura, o único que leva o logotipo.

use std::path::Path;

use cad2d::prancha::{CacheDeVistas, IdentidadeDoProjeto, VersaoDoModelo};
use editor::planta::Mundo;
use editor::prancha::operacoes;
use editor::prancha::saida::{
    ComoSai, LogotipoDoEscritorio, PedidoDeExportacao, Quais, gerar_pdfs,
};
use modelo::{FormatoDaPrancha, Historico, ModeloDoCarimbo, Prancha, Projeto};

const AVISO: &str = "sem o nome do escritório";

/// Um projeto com uma prancha do caderno: com o carimbo de arquitetura, ou com o padrão.
fn projeto_com_prancha(arquitetura: bool) -> Projeto {
    let mut projeto = Projeto::novo("S7");
    let mut historico = Historico::default();
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        let id = operacoes::criar_prancha(&mut m, "Caderno", FormatoDaPrancha::A3_PAISAGEM)
            .expect("prancha");
        if arquitetura {
            m.transacao("carimbo de arquitetura", |tx| {
                tx.alterar(id, |p: &mut Prancha| {
                    p.carimbo.modelo = ModeloDoCarimbo::Bloco {
                        nome: "AX-CARIMBO-ARQ".to_owned(),
                    }
                })
            })
            .expect("carimbo");
        }
    }
    projeto
}

/// Os avisos da exportação de PDF com logotipo configurado e o nome do escritório em branco.
fn avisos_com_escritorio_em_branco(projeto: &Projeto) -> Vec<String> {
    let mut cache = CacheDeVistas::novo();
    let pedido = PedidoDeExportacao {
        quais: Quais::Todas,
        como: ComoSai::UmPdf,
        hoje: "2026-12-16".to_owned(),
    };
    let logotipo = LogotipoDoEscritorio {
        caminho: Path::new("/caminho/que/nao/existe/logo.png"),
        escritorio: "   ",
    };
    let saida = gerar_pdfs(
        projeto,
        VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(1), 1),
        &mut cache,
        &[],
        &pedido,
        Some(logotipo),
    )
    .expect("pdf");
    saida.avisos.into_iter().map(|a| a.mensagem).collect()
}

#[test]
fn s7_sem_carimbo_de_arquitetura_nao_avisa_do_escritorio() {
    let avisos = avisos_com_escritorio_em_branco(&projeto_com_prancha(false));
    assert!(
        !avisos.iter().any(|a| a.contains(AVISO)),
        "prancha sem carimbo de arquitetura não deve avisar do logotipo: {avisos:?}"
    );
}

#[test]
fn s7_com_carimbo_de_arquitetura_avisa_do_escritorio() {
    let avisos = avisos_com_escritorio_em_branco(&projeto_com_prancha(true));
    assert!(
        avisos.iter().any(|a| a.contains(AVISO)),
        "prancha com carimbo de arquitetura deve avisar: {avisos:?}"
    );
}
