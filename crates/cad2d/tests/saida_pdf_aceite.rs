//! Aceite do PDF (etapa 6B, parte 2), com a **prancha montada de verdade**: A3 com a planta 1:50
//! e a elevação 1:25 de uma parede de 5000 mm. Lê o PDF com o extrator de teste (`comum_pdf`) e
//! confere em mm de papel: a parede mede 100,00 mm na planta e 200,00 mm na elevação (tolerância
//! 0,05 mm), a folha é a A3 exata, a espessura e a cor de cada traço são as da pena, as camadas
//! viram OCGs e o texto busca-se pela camada invisível.

mod comum_pdf;
mod comum_prancha;
mod comum_vistas;

use std::collections::BTreeSet;

use cad2d::exibicao::FormaPrimitiva;
use cad2d::penas::{NOME_ABNT, NOME_CORES_DO_DESENHO, NOME_MONOCROMATICA, resolver_tabela};
use cad2d::prancha::*;
use cad2d::saida::pdf::*;
use comum_pdf::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{DirecaoCardeal, EscopoDaVista, Id, LadoReferencia, Prancha, Projeto, TipoDaVista};

const PLANTA: (f64, f64) = (30.0, 100.0); // canto inferior esquerdo da janela da planta
const ELEVACAO: (f64, f64) = (170.0, 110.0);

fn montar() -> (ExibicaoDaPrancha, Projeto, Id<Prancha>) {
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
        (1000.0, 3000.0),
        (4000.0, 3000.0),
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
    let (prancha, desenho) = criar_prancha(&mut p, "Planta e elevação", 1);
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1500.0),
        ),
    );
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            3,
            Some(elevacao),
            (290.0, 175.0),
            (240.0, 130.0),
            (2500.0, 1350.0),
        ),
    );
    let mut cache = CacheDeVistas::novo();
    let r = montar_prancha(
        &p,
        prancha,
        versao(1),
        &mut cache,
        &OpcoesDaPrancha::default(),
    )
    .expect("montar");
    (r, p, prancha)
}

fn caixa_do_pdf(pg: &Pagina, camada: &str, janela_min: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    let mut pontos = Vec::new();
    for d in pg.da_camada(camada) {
        let Some(j) = d.janela() else { continue };
        if (j.0 - janela_min.0).abs() > 0.01 || (j.1 - janela_min.1).abs() > 0.01 {
            continue;
        }
        pontos.extend(d.caminho.amostrar(32));
    }
    caixa_de(&pontos)
}

fn pdf_da(r: &ExibicaoDaPrancha, nome_da_tabela: &str, comprimir: bool) -> (SaidaDoPdf, Documento) {
    let tabela = resolver_tabela(Some(nome_da_tabela), &[]).tabela;
    let s = gerar_pdf(
        &[PaginaDoPdf {
            prancha: r,
            tabela: &tabela,
        }],
        &OpcoesDoPdf {
            comprimir,
            ..OpcoesDoPdf::default()
        },
    )
    .expect("gerar");
    let d = Documento::ler(&s.bytes);
    (s, d)
}

#[test]
fn parede_de_5000_mm_mede_100_mm_a_1_50_e_200_mm_a_1_25_no_pdf() {
    let (r, _p, _) = montar();
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    assert_eq!(r.papel, (420.0, 297.0));
    let (s, d) = pdf_da(&r, NOME_ABNT, true);
    assert!(s.avisos.is_empty(), "{:?}", s.avisos);
    assert_eq!(d.paginas.len(), 1);
    let pg = &d.paginas[0];

    // A folha A3 paisagem, exata.
    assert!((pg.largura_mm - 420.0).abs() < 0.001, "{}", pg.largura_mm);
    assert!((pg.altura_mm - 297.0).abs() < 0.001, "{}", pg.altura_mm);

    // As paredes.
    let planta = caixa_do_pdf(pg, "AX-PAREDE", PLANTA).expect("planta");
    let elev = caixa_do_pdf(pg, "AX-PAREDE", ELEVACAO).expect("elevação");
    let (lp, le) = (planta.2 - planta.0, elev.2 - elev.0);
    assert!((lp - 100.0).abs() < 0.05, "planta 1:50 no PDF: {lp} mm");
    assert!((le - 200.0).abs() < 0.05, "elevação 1:25 no PDF: {le} mm");
    // A altura da parede (2700 mm) a 1:25: 108 mm; as duas paredes da planta: 63 mm.
    assert!(((elev.3 - elev.1) - 108.0).abs() < 0.05);
    assert!(((planta.3 - planta.1) - 63.0).abs() < 0.05);
    // O meio de cada janela.
    assert!((((elev.0 + elev.2) / 2.0) - 290.0).abs() < 0.05);
    assert!((((planta.0 + planta.2) / 2.0) - 95.0).abs() < 0.05);

    // Os mesmos números das primitivas montadas (a diferença é só o arredondamento do arquivo).
    for (janela, depois) in [(PLANTA, planta), (ELEVACAO, elev)] {
        let antes = caixa_da_camada(&r.exibicao, "AX-PAREDE", janela).unwrap();
        for (a, b) in [
            (antes.0, depois.0),
            (antes.1, depois.1),
            (antes.2, depois.2),
            (antes.3, depois.3),
        ] {
            assert!((a - b).abs() < 0.002, "{antes:?} contra {depois:?}");
        }
    }
}

#[test]
fn catalogo_pede_para_nao_ajustar_a_escala_ao_imprimir() {
    let (r, _p, _) = montar();
    let (_, d) = pdf_da(&r, NOME_ABNT, true);
    let prefs = d.catalogo.pega("ViewerPreferences").expect("preferências");
    assert_eq!(prefs.pega("PrintScaling").unwrap().nome(), "None");
    assert_eq!(d.versao, "1.7");
    assert!(d.paginas[0].conteudo.starts_with(b"1 J\n1 j\n"));
}

#[test]
fn cada_traco_sai_com_a_cor_e_a_espessura_da_pena() {
    let (r, _p, _) = montar();
    for nome in [NOME_ABNT, NOME_MONOCROMATICA, NOME_CORES_DO_DESENHO] {
        let tabela = resolver_tabela(Some(nome), &[]).tabela;
        let (_, d) = pdf_da(&r, nome, true);
        // O que se espera: as combinações (cor, espessura) dos traços das primitivas.
        let mut esperado: BTreeSet<(u32, i64)> = BTreeSet::new();
        for p in &r.exibicao.primitivas {
            if matches!(
                p.forma,
                FormaPrimitiva::Segmento { .. } | FormaPrimitiva::Arco { .. }
            ) {
                let t = tabela.aplicar(p.cor, p.espessura);
                if t.visivel() {
                    esperado.insert((
                        t.rgb_com_intensidade(),
                        (t.espessura_mm * 10_000.0).round() as i64,
                    ));
                }
            }
        }
        // O que saiu: espessura do arquivo (pt) de volta em mm, com a tolerância do arredondamento.
        let mut achado: BTreeSet<(u32, i64)> = BTreeSet::new();
        for t in d.paginas[0].tracos() {
            achado.insert((t.rgb, (t.largura_mm * 10_000.0).round() as i64));
            assert_eq!((t.ponta, t.canto), (1, 1), "ponta e canto redondos");
        }
        // Cada traço do arquivo é de uma combinação esperada (±0,0001 mm) e vice-versa.
        for &(rgb, w) in &achado {
            assert!(
                esperado
                    .iter()
                    .any(|&(r2, w2)| r2 == rgb && (w - w2).abs() <= 2),
                "{nome}: traço {rgb:06X} de {} mm não é de nenhuma pena",
                w as f64 / 1e4
            );
        }
        for &(rgb, w) in &esperado {
            assert!(
                achado
                    .iter()
                    .any(|&(r2, w2)| r2 == rgb && (w - w2).abs() <= 2),
                "{nome}: faltou o traço {rgb:06X} de {} mm",
                w as f64 / 1e4
            );
        }
    }
}

#[test]
fn camadas_do_desenho_viram_ocgs_na_ordem_da_primeira_aparicao() {
    let (r, _p, _) = montar();
    let (_, d) = pdf_da(&r, NOME_ABNT, true);
    let mut esperado: Vec<String> = Vec::new();
    for p in &r.exibicao.primitivas {
        if !esperado.iter().any(|c| c == &*p.camada) {
            esperado.push(p.camada.to_string());
        }
    }
    // Só as camadas com traço visível entram (todas, na tabela ABNT).
    assert_eq!(d.ocgs, esperado);
    assert!(d.ocgs.iter().any(|c| c == "AX-PAREDE"));
    // Todo traço e toda letra estão numa camada.
    assert!(d.paginas[0].desenhos.iter().all(|x| x.camada.is_some()));
    // A ordem de desenho é a das primitivas: o primeiro desenho é da primeira camada.
    assert_eq!(
        d.paginas[0].desenhos[0].camada.as_deref(),
        Some(esperado[0].as_str())
    );
}

#[test]
fn texto_invisivel_cobre_a_caixa_de_cada_texto() {
    let (r, _p, _) = montar();
    let (_, d) = pdf_da(&r, NOME_ABNT, true);
    let pg = &d.paginas[0];
    let esperados: Vec<&cad2d::exibicao::TextoDesenhado> = r
        .exibicao
        .primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Texto(t) if !t.texto.trim().is_empty() => Some(t),
            _ => None,
        })
        .collect();
    assert!(
        !esperados.is_empty(),
        "a prancha tem texto (carimbo, cotas)"
    );
    assert_eq!(pg.textos.len(), esperados.len());
    for (lido, t) in pg.textos.iter().zip(&esperados) {
        assert_eq!(lido.modo, 3, "invisível");
        assert_eq!(lido.fonte, "F1");
        // O mesmo texto (os acentos do português saem como bytes da WinAnsi).
        let volta: String = lido.bytes.iter().map(|&b| char::from(b)).collect();
        let esperado: String = t
            .texto
            .chars()
            .map(|c| if (c as u32) < 0x100 { c } else { '?' })
            .collect();
        assert_eq!(volta, esperado);
        // A base do texto é a base da caixa (a conta do PDF é em mm).
        assert!((lido.matriz[4] - t.base.x).abs() < 0.002);
        assert!((lido.matriz[5] - t.base.y).abs() < 0.002);
        // Maiúscula na altura do texto.
        assert!((lido.tamanho_mm * 0.718 - t.altura).abs() < 0.005 + t.altura * 0.002);
    }
}

#[test]
fn mesma_entrada_mesmos_bytes_e_sem_data_por_padrao() {
    let (r, _p, _) = montar();
    let (a, _) = pdf_da(&r, NOME_ABNT, true);
    let (b, _) = pdf_da(&r, NOME_ABNT, true);
    assert_eq!(a.bytes, b.bytes);
    let texto = String::from_utf8_lossy(&a.bytes);
    assert!(!texto.contains("CreationDate") && !texto.contains("ModDate"));
    assert!(!texto.contains("/ID"), "sem /ID aleatório");
    // Com a data: muda só a informação do documento.
    let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let com_data = gerar_pdf(
        &[PaginaDoPdf {
            prancha: &r,
            tabela: &tabela,
        }],
        &OpcoesDoPdf {
            metadados: MetadadosDoPdf {
                titulo: Some("Planta e elevação — Casa dos testes".into()),
                autor: Some("Marcenaria do Felipe".into()),
                assunto: None,
                data: Some(DataDoPdf {
                    ano: 2026,
                    mes: 12,
                    dia: 7,
                    hora: 9,
                    minuto: 30,
                    segundo: 5,
                }),
            },
            ..OpcoesDoPdf::default()
        },
    )
    .unwrap();
    let d = Documento::ler(&com_data.bytes);
    let info = d.informacao.expect("informação");
    let texto_de = |k: &str| match info.pega(k).unwrap_or_else(|| panic!("falta {k}")) {
        Obj::Texto(b) => texto_pdf(b),
        o => panic!("{o:?}"),
    };
    assert_eq!(texto_de("Title"), "Planta e elevação — Casa dos testes");
    assert_eq!(texto_de("Author"), "Marcenaria do Felipe");
    assert_eq!(texto_de("CreationDate"), "D:20261207093005Z");
    assert_eq!(texto_de("ModDate"), "D:20261207093005Z");
    // A página é a mesma.
    assert_eq!(
        d.paginas[0].conteudo,
        Documento::ler(&a.bytes).paginas[0].conteudo
    );
}

#[test]
fn varias_pranchas_num_pdf_ou_um_pdf_por_prancha() {
    let (r, _p, _) = montar();
    let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let pagina = PaginaDoPdf {
        prancha: &r,
        tabela: &tabela,
    };
    let juntos = gerar_pdf(&[pagina, pagina, pagina], &OpcoesDoPdf::default()).unwrap();
    let d = Documento::ler(&juntos.bytes);
    assert_eq!(d.paginas.len(), 3);
    // As camadas são as mesmas nas três páginas: um OCG por camada, não três.
    let um = Documento::ler(&gerar_pdf(&[pagina], &OpcoesDoPdf::default()).unwrap().bytes);
    assert_eq!(d.ocgs, um.ocgs);
    assert_eq!(d.paginas[1].conteudo, d.paginas[0].conteudo);
    let separados = gerar_pdfs_separados(&[pagina, pagina], &OpcoesDoPdf::default()).unwrap();
    assert_eq!(separados.len(), 2);
    for s in &separados {
        let d = Documento::ler(&s.bytes);
        assert_eq!(d.paginas.len(), 1);
        assert_eq!(d.paginas[0].conteudo, um.paginas[0].conteudo);
    }
    assert_eq!(separados[0].bytes, separados[1].bytes);
}
