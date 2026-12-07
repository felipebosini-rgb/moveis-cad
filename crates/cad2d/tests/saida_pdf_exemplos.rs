//! Gera PDFs de exemplo para olhar no leitor (não é teste de verdade: `#[ignore]`). Escreve em
//! `$CAD2D_PDF_EXEMPLOS` (padrão `/tmp/6b-exemplos`):
//!
//! `cargo test -p cad2d --test saida_pdf_exemplos -- --ignored`

mod comum_prancha;
mod comum_vistas;

use cad2d::penas::{NOME_ABNT, NOME_CORES_DO_DESENHO, resolver_tabela};
use cad2d::prancha::*;
use cad2d::saida::pdf::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    DirecaoCardeal, EscopoDaVista, FormatoDaPrancha, LadoReferencia, Orientacao, Prancha, Projeto,
    SerieDePapel, TipoDaVista,
};

#[test]
#[ignore = "gera arquivos de exemplo; rode com --ignored"]
fn gerar_exemplos() {
    let pasta = std::env::var("CAD2D_PDF_EXEMPLOS").unwrap_or_else(|_| "/tmp/6b-exemplos".into());
    std::fs::create_dir_all(&pasta).unwrap();

    let mut p = Projeto::novo("Casa dos testes");
    let amb = ambiente(&mut p, "Sala", None);
    let a = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (0.0, 3500.0),
        150.0,
        LadoReferencia::Centro,
    );
    parede(
        &mut p,
        amb,
        (0.0, 3500.0),
        (5000.0, 3500.0),
        150.0,
        LadoReferencia::Centro,
    );
    parede(
        &mut p,
        amb,
        (5000.0, 0.0),
        (5000.0, 3500.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta baixa",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let elevacao = vista_nova(
        &mut p,
        "Elevação parede sul",
        25,
        TipoDaVista::Elevacao {
            parede: a,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    let (a3, d3) = criar_prancha(&mut p, "Planta e elevação", 1);
    pr_na_folha(
        &mut p,
        d3,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1750.0),
        ),
    );
    pr_na_folha(
        &mut p,
        d3,
        janela_de_vista(
            3,
            Some(elevacao),
            (290.0, 175.0),
            (240.0, 130.0),
            (2500.0, 1350.0),
        ),
    );
    // Uma segunda prancha, A4 retrato, só com a planta.
    let (a4, d4) = p
        .transacao("prancha A4", |tx| {
            let id = tx.criar_prancha(Prancha::nova(
                "Planta (A4)",
                2,
                FormatoDaPrancha::Normalizado {
                    serie: SerieDePapel::A4,
                    orientacao: Orientacao::Retrato,
                },
            ))?;
            let d = tx.garantir_desenho_da_prancha(id)?;
            Ok((id, d))
        })
        .unwrap()
        .0;
    pr_na_folha(
        &mut p,
        d4,
        janela_de_vista(
            2,
            Some(planta),
            (105.0, 150.0),
            (180.0, 220.0),
            (2500.0, 1750.0),
        ),
    );

    let mut cache = CacheDeVistas::novo();
    let opcoes = OpcoesDaPrancha {
        hoje: "2026-12-07".into(),
        ..OpcoesDaPrancha::default()
    };
    let r3 = montar_prancha(&p, a3, versao(1), &mut cache, &opcoes).unwrap();
    let r4 = montar_prancha(&p, a4, versao(1), &mut cache, &opcoes).unwrap();
    let abnt = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let cores = resolver_tabela(Some(NOME_CORES_DO_DESENHO), &[]).tabela;
    let metadados = MetadadosDoPdf {
        titulo: Some("Planta e elevação (exemplo)".into()),
        autor: Some("Axiordos".into()),
        ..MetadadosDoPdf::default()
    };
    let opcoes_pdf = OpcoesDoPdf {
        metadados,
        ..OpcoesDoPdf::default()
    };
    let escrever = |nome: &str, paginas: &[PaginaDoPdf<'_>]| {
        let s = gerar_pdf(paginas, &opcoes_pdf).unwrap();
        eprintln!("{nome}: {} bytes, avisos {:?}", s.bytes.len(), s.avisos);
        std::fs::write(format!("{pasta}/{nome}"), s.bytes).unwrap();
    };
    escrever(
        "a3-planta-1x50-elevacao-1x25-abnt.pdf",
        &[PaginaDoPdf {
            prancha: &r3,
            tabela: &abnt,
        }],
    );
    escrever(
        "a3-planta-1x50-elevacao-1x25-cores.pdf",
        &[PaginaDoPdf {
            prancha: &r3,
            tabela: &cores,
        }],
    );
    escrever(
        "duas-paginas-a3-e-a4.pdf",
        &[
            PaginaDoPdf {
                prancha: &r3,
                tabela: &abnt,
            },
            PaginaDoPdf {
                prancha: &r4,
                tabela: &abnt,
            },
        ],
    );
}
