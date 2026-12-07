//! Tempo do PDF da prancha A0 com a planta de 500 paredes e 5 000 móveis (meta da etapa 6B:
//! 2 s em release). A prancha é montada antes (a montagem tem o próprio teste, `prancha_tempo.rs`);
//! aqui se mede só `gerar_pdf`. Rode em release, com os números:
//!
//! `cargo test -p cad2d --release --test saida_pdf_tempo -- --ignored --nocapture`

mod comum_pdf;
mod comum_prancha;
mod comum_vistas;

use std::time::Instant;

use cad2d::penas::{NOME_ABNT, resolver_tabela};
use cad2d::prancha::*;
use cad2d::saida::pdf::*;
use comum_pdf::Documento;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{EscopoDaVista, FormatoDaPrancha, Orientacao, Prancha, SerieDePapel, TipoDaVista};

fn montar_a0(salas: usize, moveis: usize, escala: u32) -> ExibicaoDaPrancha {
    let (mut p, _) = projeto_grande(salas, moveis);
    let planta = vista_nova(
        &mut p,
        "Planta geral",
        escala,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let (pr, d) = p
        .transacao("prancha A0", |tx| {
            let id = tx.criar_prancha(Prancha::nova(
                "Planta geral",
                1,
                FormatoDaPrancha::Normalizado {
                    serie: SerieDePapel::A0,
                    orientacao: Orientacao::Paisagem,
                },
            ))?;
            let d = tx.garantir_desenho_da_prancha(id)?;
            Ok((id, d))
        })
        .unwrap()
        .0;
    let colunas = salas.min(25) as f64;
    let linhas = salas.div_ceil(25) as f64;
    let centro = (colunas * 6000.0 / 2.0, linhas * 6000.0 / 2.0);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(2, Some(planta), (600.0, 420.0), (1150.0, 780.0), centro),
    );
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            3,
            Some(planta),
            (200.0, 120.0),
            (300.0, 150.0),
            (3000.0, 1500.0),
        ),
    );
    let mut cache = CacheDeVistas::novo();
    montar_prancha(&p, pr, versao(1), &mut cache, &OpcoesDaPrancha::default()).unwrap()
}

fn medir(salas: usize, moveis: usize, escala: u32) -> (std::time::Duration, usize, usize) {
    let r = montar_a0(salas, moveis, escala);
    let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let pagina = PaginaDoPdf {
        prancha: &r,
        tabela: &tabela,
    };
    let t0 = Instant::now();
    let s = gerar_pdf(&[pagina], &OpcoesDoPdf::default()).unwrap();
    let tempo = t0.elapsed();
    // A mesma prancha, os mesmos bytes (também na prancha grande).
    assert_eq!(
        gerar_pdf(&[pagina], &OpcoesDoPdf::default()).unwrap().bytes,
        s.bytes,
        "o PDF da mesma entrada tem de ter os mesmos bytes"
    );
    let t1 = Instant::now();
    let sem = gerar_pdf(
        &[pagina],
        &OpcoesDoPdf {
            comprimir: false,
            ..OpcoesDoPdf::default()
        },
    )
    .unwrap();
    let sem_compressao = t1.elapsed();
    eprintln!(
        "PDF A0, {salas} salas ({} paredes) e {} móveis, 1:{escala}: {tempo:?} com compressão \
         ({sem_compressao:?} sem), {} primitivas, {} bytes ({} sem compressão), {} avisos",
        salas * 4,
        salas * moveis,
        r.exibicao.primitivas.len(),
        s.bytes.len(),
        sem.bytes.len(),
        s.avisos.len()
    );
    (tempo, r.exibicao.primitivas.len(), s.bytes.len())
}

/// A versão pequena roda sempre (também em debug): o PDF sai, é lido e tem o tamanho da A0.
#[test]
fn pdf_da_prancha_a0_pequena() {
    let r = montar_a0(10, 8, 100);
    let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let s = gerar_pdf(
        &[PaginaDoPdf {
            prancha: &r,
            tabela: &tabela,
        }],
        &OpcoesDoPdf::default(),
    )
    .unwrap();
    assert!(s.avisos.is_empty(), "{:?}", s.avisos);
    let d = Documento::ler(&s.bytes);
    assert!((d.paginas[0].largura_mm - 1189.0).abs() < 0.001);
    assert!((d.paginas[0].altura_mm - 841.0).abs() < 0.001);
    assert!(!d.paginas[0].desenhos.is_empty());
}

/// A meta da etapa: 500 paredes e 5 000 móveis, A0, em até 2 s (release).
#[test]
#[ignore = "lento em debug; rode em release com --ignored --nocapture"]
fn pdf_da_prancha_a0_com_500_paredes_e_5000_moveis() {
    let (tempo, n, bytes) = medir(125, 40, 200);
    assert!(n > 10_000 && bytes > 100_000);
    // Teto folgado só para pegar explosão de custo (a meta, 2 s, é lida do relatório).
    assert!(tempo.as_secs() < 20, "{tempo:?}");
}

#[test]
#[ignore = "diagnóstico"]
fn composicao_da_prancha_a0() {
    use cad2d::exibicao::FormaPrimitiva as F;
    let r = montar_a0(125, 40, 200);
    let (mut seg, mut arco, mut pol, mut pts, mut tex, mut letras) = (0, 0, 0, 0, 0, 0);
    for p in &r.exibicao.primitivas {
        match &p.forma {
            F::Segmento { .. } => seg += 1,
            F::Arco { .. } => arco += 1,
            F::Poligono { pontos, .. } => {
                pol += 1;
                pts += pontos.len();
            }
            F::Texto(t) => {
                tex += 1;
                letras += t.texto.chars().count();
            }
        }
    }
    eprintln!(
        "segmentos {seg}, arcos {arco}, polígonos {pol} ({pts} pontos), textos {tex} ({letras} letras)"
    );
}
