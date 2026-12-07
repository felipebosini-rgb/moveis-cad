//! O arquivo de ouro do PDF (etapa 6B, parte 2): uma prancha A4 paisagem montada à mão (reta,
//! polilinha, círculo, arco, hachura sólida com furo, janela com recorte retangular e outra com
//! recorte poligonal, texto com acentos, texto girado, cor verdadeira, camadas de nomes
//! estranhos) com uma tabela de penas também feita à mão (assim o ouro não muda se as tabelas
//! prontas mudarem), **sem compressão**, com título, autor e data.
//!
//! O teste compara os bytes com `tests/ouro_pdf/prancha_ouro.pdf`. **Mudar o ouro precisa de
//! motivo**: ele existe para pegar mudança de bytes que ninguém pediu (nova versão do
//! `pdf-writer`, mudança de formato de número, de ordem de objeto). Quando a mudança for
//! de propósito, regrave com
//!
//! `CAD2D_REGRAVAR_OURO=1 cargo test -p cad2d --test saida_pdf_ouro`
//!
//! e escreva o motivo na seção "Etapa 6B, parte 2 (PDF)" do `docs/cad2d-rastreio.md`.
//! O ouro tem também o `.txt` com o conteúdo da página legível (só para quem for olhar o diff).

mod comum_pdf;

use std::path::PathBuf;
use std::sync::Arc;

use cad2d::exibicao::{CorExibicao, FormaPrimitiva, Recorte, TextoDesenhado};
use cad2d::penas::{CorDaPena, EspessuraDaPena, Pena, TabelaDePenas};
use cad2d::saida::pdf::*;
use comum_pdf::*;

fn tabela() -> TabelaDePenas {
    let mut t = TabelaDePenas::uniforme("Ouro", "tabela do teste de ouro", Pena::DO_OBJETO);
    t.penas[6] = Pena {
        cor: CorDaPena::PRETO,
        espessura: EspessuraDaPena::Mm(0.5),
        intensidade: 100,
    }; // ACI 7
    t.penas[0] = Pena {
        cor: CorDaPena::DoObjeto,
        espessura: EspessuraDaPena::Mm(0.35),
        intensidade: 80,
    }; // ACI 1
    t
}

fn prancha() -> cad2d::prancha::ExibicaoDaPrancha {
    let mut prim = vec![
        // Moldura do papel.
        segmento("AX-PAPEL", 7, 50, (0.0, 0.0), (297.0, 0.0)),
        segmento("AX-PAPEL", 7, 50, (297.0, 0.0), (297.0, 210.0)),
        segmento("AX-PAPEL", 7, 50, (297.0, 210.0), (0.0, 210.0)),
        segmento("AX-PAPEL", 7, 50, (0.0, 210.0), (0.0, 0.0)),
        // Uma reta e uma polilinha.
        segmento("AX-PAREDE", 7, 25, (20.0, 20.0), (120.0, 20.5)),
        segmento("AX-PAREDE", 7, 25, (120.0, 20.5), (120.0, 60.0)),
        // Círculo e arco.
        circulo("AX-MOVEL", 3, (60.0, 120.0), 25.0),
        primitiva(
            "AX-MOVEL",
            3,
            25,
            FormaPrimitiva::Arco {
                centro: p2(150.0, 120.0),
                raio: 30.0,
                angulo_inicio: 300.0,
                angulo_fim: 60.0,
                circulo: false,
            },
        ),
        // Hachura sólida com furo.
        primitiva(
            "AX-HACHURA",
            1,
            25,
            FormaPrimitiva::Poligono {
                pontos: vec![
                    p2(200.0, 20.0),
                    p2(260.0, 20.0),
                    p2(260.0, 70.0),
                    p2(200.0, 70.0),
                    p2(215.0, 30.0),
                    p2(245.0, 30.0),
                    p2(245.0, 60.0),
                    p2(215.0, 60.0),
                ],
                inicio_aneis: vec![0, 4],
            },
        ),
        // Cor verdadeira.
        {
            let mut s = segmento("AX-COTA", 7, 18, (20.0, 190.0), (100.0, 190.0));
            s.cor = CorExibicao::de_rgb(0x20A040);
            s
        },
        // Texto com acentos e texto girado.
        texto("AX-TEXTO", 7, "Cozinha ção º é Ø", (20.0, 170.0), 5.0, 62.0),
        primitiva(
            "AX-TEXTO",
            7,
            25,
            FormaPrimitiva::Texto(TextoDesenhado {
                texto: "Girado 90°".into(),
                base: p2(280.0, 100.0),
                altura: 3.5,
                largura: 25.0,
                rotacao: 90.0,
                espelhado: false,
            }),
        ),
    ];
    // Janela retangular com duas camadas e janela com recorte poligonal.
    let retangular = Recorte {
        min: p2(130.0, 140.0),
        max: p2(190.0, 200.0),
        poligono: None,
    };
    let poligonal = Recorte {
        min: p2(200.0, 100.0),
        max: p2(280.0, 160.0),
        poligono: Some(Arc::new(vec![
            p2(200.0, 100.0),
            p2(280.0, 100.0),
            p2(240.0, 160.0),
        ])),
    };
    for (rec, camada, a, b) in [
        (&retangular, "A(B)", (120.0, 150.0), (200.0, 190.0)),
        (&retangular, "", (120.0, 190.0), (200.0, 150.0)),
        (&poligonal, "A(B)", (190.0, 110.0), (290.0, 150.0)),
    ] {
        let mut s = segmento(camada, 7, 25, a, b);
        s.recorte = Some(rec.clone());
        prim.push(s);
    }
    prancha_de((297.0, 210.0), prim)
}

fn gerar() -> Vec<u8> {
    let p = prancha();
    let t = tabela();
    let s = gerar_pdf(
        &[PaginaDoPdf {
            prancha: &p,
            tabela: &t,
        }],
        &OpcoesDoPdf {
            comprimir: false,
            metadados: MetadadosDoPdf {
                titulo: Some("Prancha de ouro".into()),
                autor: Some("Axiordos".into()),
                assunto: Some("Teste de bytes".into()),
                data: Some(DataDoPdf {
                    ano: 2026,
                    mes: 12,
                    dia: 7,
                    hora: 12,
                    minuto: 0,
                    segundo: 0,
                }),
            },
        },
    )
    .expect("gerar o PDF");
    assert!(s.avisos.is_empty(), "{:?}", s.avisos);
    s.bytes
}

fn caminho_do_ouro(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("ouro_pdf")
        .join(nome)
}

#[test]
fn bytes_do_pdf_iguais_ao_ouro() {
    let bytes = gerar();
    // O ouro tem de ser um PDF que o extrator entende (e que os leitores abrem).
    let d = Documento::ler(&bytes);
    assert_eq!(d.paginas.len(), 1);
    let ouro = caminho_do_ouro("prancha_ouro.pdf");
    if std::env::var_os("CAD2D_REGRAVAR_OURO").is_some() {
        std::fs::write(&ouro, &bytes).unwrap();
        std::fs::write(
            caminho_do_ouro("prancha_ouro.conteudo.txt"),
            &d.paginas[0].conteudo,
        )
        .unwrap();
        eprintln!("ouro regravado em {}", ouro.display());
        return;
    }
    let esperado = std::fs::read(&ouro).unwrap_or_else(|e| {
        panic!(
            "falta o ouro {}: {e}. Gere com CAD2D_REGRAVAR_OURO=1",
            ouro.display()
        )
    });
    if bytes != esperado {
        let a = String::from_utf8_lossy(&esperado);
        let b = String::from_utf8_lossy(&bytes);
        let primeira = a
            .lines()
            .zip(b.lines())
            .position(|(x, y)| x != y)
            .unwrap_or_else(|| a.lines().count().min(b.lines().count()));
        panic!(
            "o PDF mudou em relação ao ouro (primeira linha diferente: {}).\n  ouro: {:?}\n  novo: {:?}\n\
             Se a mudança é de propósito, regrave com CAD2D_REGRAVAR_OURO=1 e registre o motivo no rastreio.",
            primeira + 1,
            a.lines().nth(primeira),
            b.lines().nth(primeira)
        );
    }
}

#[test]
fn o_conteudo_do_ouro_acompanha_o_pdf() {
    // Falta do arquivo é falha (como no teste dos bytes), não teste que passa calado. Ao regravar
    // o ouro, o outro teste cria este arquivo; rode os dois juntos.
    let caminho = caminho_do_ouro("prancha_ouro.conteudo.txt");
    if std::env::var_os("CAD2D_REGRAVAR_OURO").is_some() && !caminho.exists() {
        return;
    }
    let esperado = std::fs::read(&caminho).unwrap_or_else(|e| {
        panic!(
            "falta o conteúdo do ouro {}: {e}. Gere com CAD2D_REGRAVAR_OURO=1",
            caminho.display()
        )
    });
    let d = Documento::ler(&gerar());
    assert_eq!(d.paginas[0].conteudo, esperado);
}
