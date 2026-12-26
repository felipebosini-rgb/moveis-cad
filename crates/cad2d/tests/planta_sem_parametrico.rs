//! A planta de um projeto SEM eletrodoméstico gerado por código sai igual à de antes do PR 6: o
//! símbolo 2D não toca nos objetos sem receita nem no que já havia. A conferência é pelo hash
//! (FNV-1a de 64 bits) das entidades (camada e forma), dos avisos e dos contadores da vista, fixado
//! no teste. Os ids ficam de fora: vêm de uuid aleatório a cada projeto.

mod comum_vistas;

use cad2d::vistas::{Escopo, ParametrosVista, Vista, gerar_planta};
use comum_vistas::*;
use modelo::{Forma2D, ObjetoMalha, Projeto, Quarentena, Recurso, Transformacao};

fn fnv1a(texto: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in texto.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn projeto_com_decoracao_comum() -> (Projeto, modelo::Id<modelo::Ambiente>) {
    let (mut p, amb) = projeto_grande(1, 3);
    p.transacao("decoração comum", |tx| {
        let rec = tx.inserir(Recurso {
            hash: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            extensao: "glb".into(),
            nome_original: "vaso.glb".into(),
        });
        for (i, x) in [800.0, 1600.0].into_iter().enumerate() {
            tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: format!("Vaso {i}"),
                posicao: Transformacao::translacao(x, 900.0, 0.0),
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
            });
        }
        tx.inserir(ObjetoMalha {
            credito: None,
            parametrico: None,
            ambiente: amb,
            recurso: rec,
            nome: "Bloco em quarentena".into(),
            posicao: Transformacao::translacao(2400.0, 900.0, 0.0),
            dicas: None,
            etiquetas: vec![],
            partes_ocultas: vec![],
            mm_por_unidade: None,
            impressoes_das_partes: vec![],
            quarentena: Some(Quarentena {
                codigos: vec!["B01".into()],
            }),
            partes_em_quarentena: vec![],
            impressoes_das_partes_em_quarentena: vec![],
            liberado_pela_pessoa: false,
            recurso_original: None,
            arquivo_original: None,
            laudo: None,
        });
        Ok(())
    })
    .unwrap();
    (p, amb)
}

/// Assinatura estável da vista: por camada, a quantidade de entidades de cada forma, o comprimento
/// total das linhas e a caixa de todos os pontos (arredondados a 0,1 mm). Não depende de ids nem da
/// ordem das entidades, que o projeto não garante entre execuções (as paredes ficam em mapa).
fn assinatura(vista: &Vista) -> String {
    use std::collections::BTreeMap;
    let mut por_camada: BTreeMap<String, (BTreeMap<&'static str, usize>, f64)> = BTreeMap::new();
    let mut caixa = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for e in &vista.documento.modelo {
        let (tipo, comp): (&'static str, f64) = match &e.forma {
            Forma2D::Linha(l) => {
                let d = (l.fim.x - l.inicio.x).hypot(l.fim.y - l.inicio.y);
                for p in [(l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y)] {
                    caixa = [
                        caixa[0].min(p.0),
                        caixa[1].min(p.1),
                        caixa[2].max(p.0),
                        caixa[3].max(p.1),
                    ];
                }
                ("linha", d)
            }
            Forma2D::Polilinha(pl) => {
                for v in &pl.vertices {
                    caixa = [
                        caixa[0].min(v.x),
                        caixa[1].min(v.y),
                        caixa[2].max(v.x),
                        caixa[3].max(v.y),
                    ];
                }
                ("polilinha", 0.0)
            }
            outra => (
                match outra {
                    Forma2D::Circulo(_) => "circulo",
                    Forma2D::Arco(_) => "arco",
                    _ => "outra",
                },
                0.0,
            ),
        };
        let entrada = por_camada.entry(e.comuns.camada.clone()).or_default();
        *entrada.0.entry(tipo).or_insert(0) += 1;
        entrada.1 += comp;
    }
    let mut texto = String::new();
    for (camada, (formas, comp)) in &por_camada {
        texto.push_str(&format!("{camada} {formas:?} {:.1};", comp));
    }
    texto.push_str(&format!(
        "caixa {:.1} {:.1} {:.1} {:.1};",
        caixa[0], caixa[1], caixa[2], caixa[3]
    ));
    texto.push_str(&format!(
        "{:?}|{}|{}|{}|{}|{}",
        vista.avisos,
        vista.paredes,
        vista.aberturas,
        vista.moveis,
        vista.cotas,
        vista.documento.camadas.len()
    ));
    texto
}

#[test]
fn planta_sem_objeto_parametrico_e_a_de_antes() {
    let (p, amb) = projeto_com_decoracao_comum();
    let vista: Vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let texto = assinatura(&vista);
    eprintln!("HASH_PLANTA_SEM_PARAMETRICO={:016x}", fnv1a(&texto));
    assert_eq!(fnv1a(&texto), HASH_ANTES_DO_PR6);
}

/// Assinatura da planta acima gerada pelo código do PR 5, antes do símbolo 2D do PR 6.
const HASH_ANTES_DO_PR6: u64 = 0x2289_6ad7_d787_ff16;

/// Quantas entidades de cada tipo e em cada camada o DXF da planta leva (ex.: `LINE@AX-PAREDE`). Os
/// bytes do DXF não servem de hash: os handles saem do uuid aleatório do projeto e mudam de uma
/// execução para outra. Tipo e camada não mudam.
fn resumo_do_dxf(bytes: &[u8]) -> String {
    use std::collections::BTreeMap;
    let texto = String::from_utf8_lossy(bytes);
    let linhas: Vec<&str> = texto.lines().map(str::trim).collect();
    let mut contagem: BTreeMap<String, usize> = BTreeMap::new();
    let mut tipo = String::new();
    for par in linhas.chunks(2) {
        let [codigo, valor] = par else { continue };
        match *codigo {
            "0" => tipo = (*valor).to_owned(),
            "8" => *contagem.entry(format!("{tipo}@{valor}")).or_insert(0) += 1,
            _ => {}
        }
    }
    format!("{contagem:?}")
}

/// Textos (valor, posição, altura e camada), cotas, hachuras e as entidades do DXF da planta, em
/// texto. O `assinatura` acima não cobre isto (M6 da revisão): um eletrodoméstico sem receita não
/// pode mudar nenhum deles.
fn assinatura_de_texto_cota_hachura_e_dxf(vista: &Vista) -> String {
    let mut textos: Vec<String> = Vec::new();
    let (mut cotas, mut hachuras) = (0usize, 0usize);
    for e in &vista.documento.modelo {
        match &e.forma {
            Forma2D::Texto(t) => textos.push(format!(
                "{}|{:.1}|{:.1}|{:.1}|{}",
                t.valor, t.posicao.x, t.posicao.y, t.altura, e.comuns.camada
            )),
            Forma2D::TextoMultilinha(t) => textos.push(format!(
                "{}|{:.1}|{:.1}|{:.1}|{}",
                t.valor, t.posicao.x, t.posicao.y, t.altura, e.comuns.camada
            )),
            Forma2D::Cota(_) => cotas += 1,
            Forma2D::Hachura(_) => hachuras += 1,
            _ => {}
        }
    }
    textos.sort();
    let dxf = cad2d::vistas::para_dxf(vista).expect("o DXF da planta");
    format!(
        "textos {} cotas {cotas} hachuras {hachuras} dxf {}",
        textos.join(";"),
        resumo_do_dxf(&dxf.bytes)
    )
}

#[test]
fn planta_sem_parametrico_tem_os_mesmos_textos_cotas_hachuras_e_dxf() {
    let (p, amb) = projeto_com_decoracao_comum();
    let vista: Vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let texto = assinatura_de_texto_cota_hachura_e_dxf(&vista);
    eprintln!("HASH_TEXTO_COTA_HACHURA_DXF={:016x}", fnv1a(&texto));
    assert_eq!(fnv1a(&texto), HASH_TEXTO_COTA_HACHURA_DXF, "{texto}");
}

/// Assinatura de textos, cotas, hachuras e entidades do DXF por tipo e camada, da planta do projeto de
/// `projeto_com_decoracao_comum` no HEAD da 2ª rodada, antes de o eletrodoméstico ter símbolo (não é
/// o código de antes do PR 6: essa comparação não foi feita).
const HASH_TEXTO_COTA_HACHURA_DXF: u64 = 0x3ff6_a63f_914e_a982;
