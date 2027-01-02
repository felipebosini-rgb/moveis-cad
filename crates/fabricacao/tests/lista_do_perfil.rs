//! A lista de corte que o perfil consegue descrever: sem cabeçalho, com o primeiro lado no sentido
//! do veio, com as colunas novas (material, chapa, giro, texto fixo), com a validação do agrupamento
//! e com a versão do formato. Os valores esperados são escritos à mão: não saem do código testado.

use std::collections::BTreeMap;

use fabricacao::lista::linhas_da_lista;
use fabricacao::perfil::{
    CampoColuna, Coluna, DescontoFita, FitaComo, MedidaEnviada, Perfil, PrimeiroLado,
    SeparadorColunas, perfis_de_fabrica,
};
use fabricacao::perfis_da_empresa::CatalogoDePerfis;
use fabricacao::{
    DadosDoResumo, Nivel, PecaFabricacao, Saidas, Verificacao, chave_do_aviso, escrever_lista,
    escrever_orcamento, escrever_resumo, ferragens_do_projeto, pecas_do_projeto, sha256_hex,
    verificar,
};
use modelo::{
    Ambiente, Arremate, Base, Chapa, Conferencia, Fitas, Id, ItemFerragem, LadoDoArremate,
    Material, Medida, Movel, Origem, OrigemUsinagem, Papel, Ponto2, Projeto, TipoMaterial,
    Transformacao, Usinagem, Veio,
};

// Os fixtures de peça de teste: o projeto de ferragem e as peças do motor (o roupeiro do arremate).
// Cada módulo já traz o `#![allow(dead_code)]` dele.
#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;
mod comum;

use chapas::catalogo::CatalogoMapa;
use chapas::pontos_de_partida::MateriaisPartida;
use comum::projeto_com_ferragem;

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

fn material_fita(nome: &str) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.to_uppercase().replace(' ', "-"),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: mm(22.0),
            espessura: mm(1.0),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

/// Uma peça do teste: medidas, veio, e se ela tem um canto diagonal com fita (borda inclinada).
#[derive(Clone, Copy)]
struct Peca {
    comprimento: f64,
    largura: f64,
    veio: Veio,
    canto_diagonal: bool,
}

impl Peca {
    fn simples(comprimento: f64, largura: f64, veio: Veio) -> Self {
        Peca {
            comprimento,
            largura,
            veio,
            canto_diagonal: false,
        }
    }
}

/// Um projeto com uma chapa de MDF (`tem_veio`, 2750 x 1850) e uma peça por `pecas` (comprimento,
/// largura e veio). Cada peça tem fita em todas as bordas, de quatro materiais com nome próprio:
/// "Fita 1" em `c1`, "Fita 2" em `c2`, "Fita 3" em `l1` e "Fita 4" em `l2`.
fn projeto(tem_veio: bool, pecas: &[(f64, f64, Veio)]) -> Projeto {
    let pecas: Vec<Peca> = pecas
        .iter()
        .map(|(c, l, v)| Peca::simples(*c, *l, *v))
        .collect();
    projeto_com(tem_veio, 2750.0, &pecas)
}

/// Como `projeto`, com o comprimento da chapa de MDF escolhido (para medida com casas a mais).
fn projeto_com(tem_veio: bool, comprimento_da_chapa: f64, pecas: &[Peca]) -> Projeto {
    let mut p = Projeto::novo("Lista do perfil");
    p.transacao("lista do perfil", |tx| {
        let mdf = tx.inserir(Material {
            nome: "MDF Teste".into(),
            codigo: "MDF-TESTE".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(18.0),
                comprimento: mm(comprimento_da_chapa),
                largura: mm(1850.0),
                tem_veio,
                refilo: mm(10.0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        });
        let f1 = tx.inserir(material_fita("Fita 1"));
        let f2 = tx.inserir(material_fita("Fita 2"));
        let f3 = tx.inserir(material_fita("Fita 3"));
        let f4 = tx.inserir(material_fita("Fita 4"));
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nivel: None,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let movel = tx.inserir_movel(Movel {
            proximo_numero_peca: 1,
            ambiente,
            nome: "Armário".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        });
        for p in pecas {
            // O canto diagonal: o triângulo no canto (0, 0), com a fita da "Fita 1" na aresta de fora.
            let usinagens = if p.canto_diagonal {
                vec![Usinagem::Recorte {
                    contorno: vec![
                        Ponto2::novo(mm(0.0), mm(0.0)),
                        Ponto2::novo(mm(100.0), mm(0.0)),
                        Ponto2::novo(mm(0.0), mm(100.0)),
                    ],
                    origem: OrigemUsinagem::Manual,
                    fita: Some(f1),
                }]
            } else {
                vec![]
            };
            tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: Some("Base".into()),
                origem: Origem::Manual,
                papel: Papel::Base,
                comprimento: mm(p.comprimento),
                largura: mm(p.largura),
                espessura: mm(18.0),
                material: mdf,
                veio: p.veio,
                fitas: Fitas {
                    c1: Some(f1),
                    c2: Some(f2),
                    l1: Some(f3),
                    l2: Some(f4),
                },
                usinagens,
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
            });
        }
        Ok(())
    })
    .expect("montar o projeto de teste");
    p
}

/// O perfil de fábrica com a lista ligada, sem agrupar (uma linha por peça), medidas finais e
/// nenhum desconto de fita (a fita de 1 mm não desconta: o corte é o final).
fn perfil_de_teste() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.medidas.medida_enviada = MedidaEnviada::Final;
    p.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(mm(2.0));
    p.lista.agrupar_iguais = false;
    p
}

fn col(campo: CampoColuna, titulo: &str) -> Coluna {
    Coluna {
        campo,
        titulo: titulo.to_owned(),
        texto: None,
    }
}

/// Escreve a lista do perfil com as peças do projeto e devolve as linhas (sem o BOM), campo a campo.
fn linhas_da(projeto: &Projeto, perfil: &Perfil) -> Vec<Vec<String>> {
    let pecas = pecas_do_projeto(projeto, perfil);
    let ferragens = ferragens_do_projeto(projeto, perfil);
    let bytes = escrever_lista(projeto, perfil, &pecas, &ferragens);
    let texto = String::from_utf8(bytes).expect("utf-8");
    texto
        .trim_start_matches('\u{feff}')
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .map(|l| l.split(';').map(str::to_owned).collect())
        .collect()
}

/// A saída de `versao_formato` do JSON de um perfil.
fn versao_no_json(perfil: &Perfil) -> u64 {
    let json: serde_json::Value = serde_json::from_str(&perfil.para_json()).expect("json");
    json["versao_formato"].as_u64().expect("versao_formato")
}

#[test]
fn sem_cabecalho_a_primeira_linha_e_a_primeira_peca() {
    let proj = projeto(
        true,
        &[
            (700.0, 300.0, Veio::Comprimento),
            (500.0, 300.0, Veio::Comprimento),
        ],
    );
    let mut perfil = perfil_de_teste();
    perfil.lista.cabecalho = false;
    perfil.lista.colunas = vec![
        col(CampoColuna::Comprimento, "Comprimento"),
        col(CampoColuna::Largura, "Largura"),
    ];
    let linhas = linhas_da(&proj, &perfil);
    // Duas peças, sem título: a primeira linha já é a primeira peça (700 x 300, nesta ordem).
    assert_eq!(linhas, vec![vec!["700,0", "300,0"], vec!["500,0", "300,0"]]);
    let pecas = pecas_do_projeto(&proj, &perfil);
    let ferragens = ferragens_do_projeto(&proj, &perfil);
    assert_eq!(linhas_da_lista(&perfil, &pecas, &ferragens), linhas.len());
}

#[test]
fn veio_na_largura_com_sentido_do_veio_gira_a_peca() {
    // Peça 700 x 300 com veio na largura: sai girada, 300 x 700, com as fitas da borda certa.
    let proj = projeto(true, &[(700.0, 300.0, Veio::Largura)]);
    let mut perfil = perfil_de_teste();
    perfil.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
    perfil.lista.colunas = vec![
        col(CampoColuna::Comprimento, "Comprimento"),
        col(CampoColuna::Largura, "Largura"),
        col(CampoColuna::BordaYmin, "C1"),
        col(CampoColuna::BordaYmax, "C2"),
        col(CampoColuna::BordaXmin, "L1"),
        col(CampoColuna::BordaXmax, "L2"),
        col(CampoColuna::Veio, "Veio"),
    ];
    let linhas = linhas_da(&proj, &perfil);
    // C1 = L1 antigo (Fita 3), C2 = L2 antigo (Fita 4), L1 = C2 antigo (Fita 2), L2 = C1 antigo (Fita 1).
    assert_eq!(
        linhas[1],
        vec![
            "300,0",
            "700,0",
            "Fita 3",
            "Fita 4",
            "Fita 2",
            "Fita 1",
            "Comprimento"
        ]
    );
}

#[test]
fn veio_na_largura_com_sentido_do_veio_gira_medidas_de_corte_e_finais() {
    let proj = projeto(true, &[(700.0, 300.0, Veio::Largura)]);
    let mut perfil = perfil_de_teste();
    // A fita de 1 mm desconta (limite de 0,5 mm): o corte sai 2 mm menor em cada medida, e o final
    // não. Assim a medida de corte e a final não se confundem no teste.
    perfil.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(mm(0.5));
    perfil.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
    perfil.lista.colunas = vec![
        col(CampoColuna::ComprimentoCorte, "Comprimento de corte"),
        col(CampoColuna::LarguraCorte, "Largura de corte"),
        col(CampoColuna::Comprimento, "Comprimento"),
        col(CampoColuna::Largura, "Largura"),
    ];
    let linhas = linhas_da(&proj, &perfil);
    // Antes de girar, o corte é 698 x 298 e o final 700 x 300. Girada, a peça sai 298 x 698 de corte
    // e 300 x 700 de final.
    assert_eq!(linhas[1], vec!["298,0", "698,0", "300,0", "700,0"]);
}

#[test]
fn veio_no_comprimento_ou_indiferente_nao_gira() {
    let colunas = || {
        vec![
            col(CampoColuna::Comprimento, "Comprimento"),
            col(CampoColuna::Largura, "Largura"),
            col(CampoColuna::BordaYmin, "C1"),
            col(CampoColuna::BordaYmax, "C2"),
            col(CampoColuna::BordaXmin, "L1"),
            col(CampoColuna::BordaXmax, "L2"),
        ]
    };
    for veio in [Veio::Comprimento, Veio::Indiferente] {
        let proj = projeto(true, &[(700.0, 300.0, veio)]);
        let mut padrao = perfil_de_teste();
        padrao.lista.colunas = colunas();
        let mut girado = padrao.clone();
        girado.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
        assert_eq!(
            linhas_da(&proj, &padrao)[1],
            linhas_da(&proj, &girado)[1],
            "{veio:?}"
        );
        assert_eq!(
            linhas_da(&proj, &girado)[1][..4],
            ["700,0", "300,0", "Fita 1", "Fita 2"],
            "{veio:?}"
        );
    }
}

#[test]
fn pode_girar_e_chapa_tem_veio_nos_seis_casos() {
    // (chapa com veio, veio da peça) -> PodeGirar: só a peça com veio fixo na chapa com veio não gira.
    let casos = [
        (true, Veio::Comprimento, "N"),
        (true, Veio::Largura, "N"),
        (true, Veio::Indiferente, "S"),
        (false, Veio::Comprimento, "S"),
        (false, Veio::Largura, "S"),
        (false, Veio::Indiferente, "S"),
    ];
    for (tem_veio, veio, pode) in casos {
        let proj = projeto(tem_veio, &[(700.0, 300.0, veio)]);
        let mut perfil = perfil_de_teste();
        perfil.lista.colunas = vec![
            col(CampoColuna::PodeGirar, "Pode girar"),
            col(CampoColuna::ChapaTemVeio, "Chapa com veio"),
        ];
        let linha = &linhas_da(&proj, &perfil)[1];
        assert_eq!(linha[0], pode, "chapa com veio {tem_veio}, {veio:?}");
        let tem = if tem_veio { "S" } else { "N" };
        assert_eq!(linha[1], tem, "chapa com veio {tem_veio}, {veio:?}");
    }
}

#[test]
fn colunas_novas_de_material_e_chapa() {
    let proj = projeto(true, &[(700.0, 300.0, Veio::Comprimento)]);
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![
        col(CampoColuna::NomeDoMaterial, "Material do catálogo"),
        col(CampoColuna::ChapaComprimento, "Chapa comprimento"),
        col(CampoColuna::ChapaLargura, "Chapa largura"),
    ];
    let linha = &linhas_da(&proj, &perfil)[1];
    assert_eq!(linha, &vec!["MDF Teste", "2750,0", "1850,0"]);
}

#[test]
fn texto_fixo_sai_em_toda_linha_e_escapa_o_separador() {
    let proj = projeto(
        true,
        &[
            (700.0, 300.0, Veio::Comprimento),
            (500.0, 300.0, Veio::Comprimento),
        ],
    );
    let mut perfil = perfil_de_teste();
    perfil.lista.cabecalho = false;
    perfil.lista.colunas = vec![
        Coluna {
            campo: CampoColuna::TextoFixo,
            titulo: "Obra".to_owned(),
            texto: Some("Sala; 2".to_owned()),
        },
        col(CampoColuna::Comprimento, "Comprimento"),
    ];
    let pecas = pecas_do_projeto(&proj, &perfil);
    let ferragens = ferragens_do_projeto(&proj, &perfil);
    let texto =
        String::from_utf8(escrever_lista(&proj, &perfil, &pecas, &ferragens)).expect("utf-8");
    assert!(texto.contains("\"Sala; 2\";700,0\r\n"), "{texto}");
    assert!(texto.contains("\"Sala; 2\";500,0\r\n"), "{texto}");
    assert_eq!(texto.matches("\"Sala; 2\"").count(), 2);
}

#[test]
fn agrupar_sem_coluna_de_quantidade_e_erro_so_com_a_lista_ligada() {
    let mut perfil = perfil_de_teste();
    perfil.lista.agrupar_iguais = true;
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    let erros = perfil.validar();
    assert!(
        erros.iter().any(|e| e.campo == "lista.agrupar_iguais"),
        "{erros:?}"
    );
    perfil.identificacao.saidas.lista = false;
    assert!(
        !perfil
            .validar()
            .iter()
            .any(|e| e.campo == "lista.agrupar_iguais")
    );
}

#[test]
fn perfil_v1_com_agrupar_sem_quantidade_carrega_desligado_e_sem_problema() {
    let mut perfil = perfil_de_teste();
    perfil.lista.agrupar_iguais = false;
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    let mut json: serde_json::Value = serde_json::from_str(&perfil.para_json()).expect("json");
    // O arquivo como o programa antigo o gravava: formato 1, agrupando peças iguais.
    json["versao_formato"] = serde_json::json!(1);
    json["lista"]["agrupar_iguais"] = serde_json::json!(true);
    let lido = Perfil::de_json(&json.to_string()).expect("carrega");
    assert!(!lido.lista.agrupar_iguais);
    assert!(lido.validar().is_empty(), "{:?}", lido.validar());
}

#[test]
fn os_quatro_primeiros_de_fabrica_gravam_1_e_cada_recurso_novo_grava_2() {
    for p in perfis_de_fabrica().into_iter().take(4) {
        assert_eq!(versao_no_json(&p), 1, "{}", p.identificacao.nome);
    }
    // As centrais de lista colada (e o Cut Pro, que importa arquivo) têm o que conferir no destino: gravam 3 (ver perfis_das_centrais.rs).
    for p in perfis_de_fabrica().into_iter().skip(4) {
        assert_eq!(versao_no_json(&p), 3, "{}", p.identificacao.nome);
    }
    type Mudanca = fn(&mut Perfil);
    let recursos: Vec<(&str, Mudanca)> = vec![
        ("sem cabeçalho", |p| p.lista.cabecalho = false),
        ("sentido do veio", |p| {
            p.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio
        }),
        ("texto fixo", |p| {
            p.lista.colunas.push(Coluna {
                campo: CampoColuna::TextoFixo,
                titulo: "Obra".into(),
                texto: Some("x".into()),
            })
        }),
        ("nome do material", |p| {
            p.lista.colunas.push(col(CampoColuna::NomeDoMaterial, "M"))
        }),
        ("comprimento da chapa", |p| {
            p.lista
                .colunas
                .push(col(CampoColuna::ChapaComprimento, "C"))
        }),
        ("largura da chapa", |p| {
            p.lista.colunas.push(col(CampoColuna::ChapaLargura, "L"))
        }),
        ("chapa tem veio", |p| {
            p.lista.colunas.push(col(CampoColuna::ChapaTemVeio, "V"))
        }),
        ("pode girar", |p| {
            p.lista.colunas.push(col(CampoColuna::PodeGirar, "G"))
        }),
        ("texto de chapa com veio", |p| {
            p.lista.textos.chapa_com_veio = "SIM".into()
        }),
        ("texto de chapa sem veio", |p| {
            p.lista.textos.chapa_sem_veio = "NAO".into()
        }),
        ("texto de pode girar", |p| {
            p.lista.textos.pode_girar = "SIM".into()
        }),
        ("texto de não pode girar", |p| {
            p.lista.textos.nao_pode_girar = "NAO".into()
        }),
    ];
    for (nome, aplicar) in recursos {
        let mut p = perfil_de_teste();
        aplicar(&mut p);
        assert_eq!(p.versao_necessaria(), 2, "{nome}");
        assert_eq!(versao_no_json(&p), 2, "{nome}");
        assert!(p.validar().is_empty(), "{nome}: {:?}", p.validar());
    }
}

#[test]
fn tirar_o_recurso_volta_a_gravar_1() {
    let mut p = perfil_de_teste();
    p.lista.cabecalho = false;
    assert_eq!(versao_no_json(&p), 2);
    p.lista.cabecalho = true;
    assert_eq!(versao_no_json(&p), 1);
}

#[test]
fn perfil_v2_sem_cabecalho_salva_e_recarrega_igual() {
    let mut p = perfil_de_teste();
    p.lista.cabecalho = false;
    p.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
    p.versao_formato = 2;
    let volta = Perfil::de_json(&p.para_json()).expect("carrega");
    assert_eq!(volta, p);
}

#[test]
fn versao_mais_nova_que_o_programa_e_recusada_com_mensagem_de_atualizar() {
    // O arquivo de um programa mais novo: a versão 4 no JSON (o `para_json` não a grava assim).
    let mut json: serde_json::Value =
        serde_json::from_str(&perfil_de_teste().para_json()).expect("json");
    json["versao_formato"] = serde_json::json!(4);
    let erro = Perfil::de_json(&json.to_string()).expect_err("versão 4 não entra");
    assert!(erro.contains("versão mais nova do programa"), "{erro}");
    assert!(erro.contains("atualize o programa"), "{erro}");
}

#[test]
fn catalogo_grava_a_versao_que_o_conteudo_pede() {
    let mut catalogo = CatalogoDePerfis::novo();
    let mut p = perfil_de_teste();
    p.identificacao.nome = "Fornecedor sem cabeçalho".into();
    p.lista.cabecalho = false;
    p.versao_formato = 1;
    let salvo = catalogo.salvar(p).expect("salvar");
    assert_eq!(salvo.versao_formato, 2);
}

#[test]
fn catalogo_le_perfil_v1_do_disco_sem_problema() {
    let mut perfil = perfil_de_teste();
    perfil.identificacao.nome = "Antigo agrupado".into();
    perfil.lista.agrupar_iguais = false;
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    let mut json: serde_json::Value = serde_json::from_str(&perfil.para_json()).expect("json");
    json["versao_formato"] = serde_json::json!(1);
    json["lista"]["agrupar_iguais"] = serde_json::json!(true);
    let pasta = std::env::temp_dir().join(format!("lista-do-perfil-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).expect("pasta");
    std::fs::write(pasta.join("antigo.json"), json.to_string()).expect("grava");
    let catalogo = CatalogoDePerfis::carregar_de(&pasta);
    let _ = std::fs::remove_dir_all(&pasta);
    assert!(
        catalogo.problemas().is_empty(),
        "{:?}",
        catalogo.problemas()
    );
    let lido = catalogo
        .buscar("Antigo agrupado")
        .expect("o perfil carrega");
    assert!(!lido.lista.agrupar_iguais);
}

#[test]
fn orcamento_igual_com_perfil_que_usa_tudo_o_que_e_novo() {
    let proj = projeto(
        true,
        &[
            (700.0, 300.0, Veio::Largura),
            (500.0, 300.0, Veio::Comprimento),
        ],
    );
    let padrao = perfis_de_fabrica().remove(2);
    let mut novo = padrao.clone();
    novo.lista.cabecalho = false;
    novo.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
    novo.lista.colunas.push(Coluna {
        campo: CampoColuna::TextoFixo,
        titulo: "Obra".into(),
        texto: Some("Sala".into()),
    });
    novo.lista
        .colunas
        .push(col(CampoColuna::PodeGirar, "Pode girar"));
    novo.lista.textos.pode_girar = "SIM".into();
    novo.lista.separador = SeparadorColunas::Virgula;
    let escrever = |perfil: &Perfil| {
        let pecas = pecas_do_projeto(&proj, perfil);
        let ferragens = ferragens_do_projeto(&proj, perfil);
        escrever_orcamento(&proj, &pecas, &ferragens)
    };
    assert_eq!(escrever(&padrao), escrever(&novo));
}

/// Os achados de um código que `verificar` devolve para o projeto e o perfil.
fn achados(projeto: &Projeto, perfil: &Perfil, codigo: &str) -> Vec<Verificacao> {
    let pecas = pecas_do_projeto(projeto, perfil);
    verificar(projeto, perfil, &pecas)
        .into_iter()
        .filter(|v| v.codigo == codigo)
        .collect()
}

/// Os números de peça que um `FB025` lista: o trecho entre "peça(s) (" e "): o perfil".
fn numeros_do_aviso(mensagem: &str) -> Vec<String> {
    let dentro = mensagem
        .split(" peça(s) (")
        .nth(1)
        .and_then(|resto| resto.split("): o perfil").next())
        .expect("a mensagem lista as peças");
    dentro.split(", ").map(str::to_owned).collect()
}

/// O texto da lista como o programa a escreve (com o BOM, se o perfil pede).
fn texto_da_lista(projeto: &Projeto, perfil: &Perfil) -> String {
    let pecas = pecas_do_projeto(projeto, perfil);
    let ferragens = ferragens_do_projeto(projeto, perfil);
    String::from_utf8(escrever_lista(projeto, perfil, &pecas, &ferragens)).expect("utf-8")
}

#[test]
fn fb011_mede_a_peca_como_a_lista_a_escreve_com_o_primeiro_lado() {
    // A largura tem três casas e o perfil escreve uma. Com o comprimento primeiro, a coluna
    // Comprimento leva 700,0 e não avisa. Girada (sentido do veio), leva a largura, e avisa.
    let proj = projeto(true, &[(700.0, 300.05, Veio::Largura)]);
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    assert!(achados(&proj, &perfil, "FB011").is_empty());
    perfil.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
    let avisos = achados(&proj, &perfil, "FB011");
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].nivel, Nivel::Aviso);
    assert!(
        avisos[0].mensagem.contains("comprimento final"),
        "{}",
        avisos[0].mensagem
    );
}

#[test]
fn fb011_medida_da_chapa_so_avisa_com_a_coluna_da_chapa() {
    // A chapa de 2750,05 mm tem casas a mais; sem a coluna da chapa, a lista não a escreve.
    let peca = [Peca::simples(700.0, 300.0, Veio::Comprimento)];
    let proj = projeto_com(true, 2750.05, &peca);
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    assert!(achados(&proj, &perfil, "FB011").is_empty());
    perfil.lista.colunas = vec![col(CampoColuna::ChapaComprimento, "Chapa comprimento")];
    let avisos = achados(&proj, &perfil, "FB011");
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(
        avisos[0].mensagem.contains("comprimento da chapa"),
        "{}",
        avisos[0].mensagem
    );
    // Com a chapa de 2750,0 exata, a coluna escreve 2750,0 e não avisa.
    let exata = projeto_com(true, 2750.0, &peca);
    assert!(achados(&exata, &perfil, "FB011").is_empty());
}

/// Data da conferência das ferragens do roupeiro (como em `tests/arremate.rs`).
const DATA: &str = "2026-12-09";

/// O roupeiro do arremate (1000 x 2200 x 560, como em `tests/arremate.rs`), com um arremate
/// esquerdo de folga 40. O motor gera as chapas: a frente leva observação (`Papel::Fechamento`).
fn roupeiro_com_arremate() -> Projeto {
    let materiais = MateriaisPartida {
        caixa: cc::id(cc::MDF18),
        fundo: cc::id(cc::MDF6),
        frente: cc::id(cc::MDF18),
        fita_caixa: Some(cc::id(cc::FITA)),
        fita_frente: Some(cc::id(cc::FITA)),
    };
    let mut receita = chapas::pontos_de_partida::balcao(&materiais, &cc::ferragens_partida());
    receita.trechos[0].caixa.largura = cc::mm(1000.0);
    receita.trechos[0].caixa.altura = cc::mm(2200.0);
    receita.trechos[0].caixa.base = Base::Chao;
    receita.trechos[0].acabamentos.arremate[LadoDoArremate::Esquerdo.indice()] = Some(Arremate {
        folga: cc::mm(40.0),
        sobra: None,
        retorno: None,
        material: None,
    });
    let lista: Vec<_> = cc::itens();
    let cat = CatalogoMapa {
        materiais: cc::materiais().into_iter().collect(),
        itens: lista.clone().into_iter().collect(),
    };
    let mut proj = Projeto::novo("arremate");
    proj.transacao("montar", |tx| {
        for (i, m) in cat.materiais.clone() {
            tx.inserir_com_id(i, m)?;
        }
        for (i, it) in lista.clone() {
            tx.inserir_com_id(i, it)?;
        }
        tx.inserir_com_id(
            cc::id(cc::AMBIENTE),
            Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            },
        )?;
        tx.inserir_com_id(
            cc::id(cc::MOVEL),
            Movel {
                proximo_numero_peca: 1,
                ambiente: cc::id(cc::AMBIENTE),
                nome: "Roupeiro".into(),
                posicao: Transformacao::identidade(),
                receita: Some(receita),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            },
        )?;
        Ok(())
    })
    .expect("montar projeto");
    proj.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in lista.clone() {
            tx.alterar(i, |it: &mut ItemFerragem| {
                it.conferido_em = Some(Conferencia {
                    data: DATA.into(),
                    por: "teste".into(),
                })
            })?;
        }
        Ok(())
    })
    .expect("conferir");
    let mut ids = chapas::IdsSequenciais::novo(cc::INICIO_IDS);
    let (resumo, _) =
        chapas::recalcular_movel(&mut proj, cc::id(cc::MOVEL), &mut ids).expect("recalcular");
    assert!(resumo.pendencias.is_empty(), "{:?}", resumo.pendencias);
    proj
}

/// O roupeiro do arremate, mais um nicho sem receita com um canto diagonal com fita (a borda
/// inclinada): a frente leva observação e o nicho, borda inclinada.
fn projeto_com_observacao_e_borda() -> Projeto {
    let mut proj = roupeiro_com_arremate();
    proj.transacao("nicho com canto diagonal", |tx| {
        let movel = tx.inserir_movel(Movel {
            proximo_numero_peca: 1,
            ambiente: cc::id(cc::AMBIENTE),
            nome: "Nicho".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        });
        tx.inserir(Chapa {
            numero: 0,
            movel,
            nome: Some("Canto".into()),
            origem: Origem::Manual,
            papel: Papel::Base,
            comprimento: mm(700.0),
            largura: mm(300.0),
            espessura: mm(18.0),
            material: cc::id(cc::MDF18),
            veio: Veio::Indiferente,
            fitas: Fitas::default(),
            usinagens: vec![Usinagem::Recorte {
                contorno: vec![
                    Ponto2::novo(mm(0.0), mm(0.0)),
                    Ponto2::novo(mm(100.0), mm(0.0)),
                    Ponto2::novo(mm(0.0), mm(100.0)),
                ],
                origem: OrigemUsinagem::Manual,
                fita: Some(cc::id(cc::FITA)),
            }],
            posicao: Transformacao::identidade(),
            etiquetas: vec![],
        });
        tx.numerar_moveis_sem_numero();
        Ok(())
    })
    .expect("montar o nicho");
    proj
}

/// A peça que leva borda inclinada, e a frente do arremate (a observação), na ordem das peças.
fn peca_com_borda_e_frente(pecas: &[PecaFabricacao]) -> (String, String) {
    let borda = pecas
        .iter()
        .find(|p| !p.bordas_inclinadas.is_empty())
        .expect("peça com borda inclinada");
    let frente = pecas
        .iter()
        .find(|p| {
            p.chave
                .as_ref()
                .is_some_and(|k| k.papel == Papel::Fechamento && k.indice == 0)
        })
        .expect("frente do arremate");
    (borda.numero.clone(), frente.numero.clone())
}

#[test]
fn fb025_borda_inclinada_e_observacao_dao_um_aviso_cada_com_chaves_diferentes() {
    let proj = projeto_com_observacao_e_borda();
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    let (canto, frente) = peca_com_borda_e_frente(&pecas_do_projeto(&proj, &perfil));
    let avisos = achados(&proj, &perfil, "FB025");
    assert_eq!(avisos.len(), 2, "{avisos:?}");
    assert!(avisos.iter().all(|v| v.nivel == Nivel::Aviso), "{avisos:?}");
    let borda = avisos
        .iter()
        .find(|v| v.mensagem.contains("borda inclinada"))
        .expect("o aviso da borda");
    let observacao = avisos
        .iter()
        .find(|v| v.mensagem.contains("observação"))
        .expect("o aviso da observação");
    assert_eq!(numeros_do_aviso(&borda.mensagem), vec![canto]);
    assert_eq!(numeros_do_aviso(&observacao.mensagem), vec![frente]);
    assert!(
        borda
            .mensagem
            .contains("Inclua a coluna no perfil ou avise o fornecedor."),
        "{}",
        borda.mensagem
    );
    // Dois achados do mesmo código: a chave de aceite é a da mensagem, e elas diferem.
    assert_ne!(chave_do_aviso(borda), chave_do_aviso(observacao));
}

#[test]
fn fb025_some_com_a_coluna_e_com_a_lista_desligada() {
    let proj = projeto_com_observacao_e_borda();
    let com = |colunas: Vec<Coluna>| {
        let mut perfil = perfil_de_teste();
        perfil.lista.colunas = colunas;
        perfil
    };
    let comprimento = || col(CampoColuna::Comprimento, "Comprimento");
    let borda = || col(CampoColuna::BordaInclinada, "Borda inclinada");
    let observacao = || col(CampoColuna::Observacao, "Observação");
    // Com as duas colunas, nada falta.
    let tudo = com(vec![comprimento(), borda(), observacao()]);
    assert!(achados(&proj, &tudo, "FB025").is_empty());
    // Só com a borda, falta a observação; só com a observação, falta a borda.
    let so_borda = achados(&proj, &com(vec![comprimento(), borda()]), "FB025");
    assert_eq!(so_borda.len(), 1, "{so_borda:?}");
    assert!(so_borda[0].mensagem.contains("observação"));
    let so_observacao = achados(&proj, &com(vec![comprimento(), observacao()]), "FB025");
    assert_eq!(so_observacao.len(), 1, "{so_observacao:?}");
    assert!(so_observacao[0].mensagem.contains("borda inclinada"));
    // Com a lista desligada, nenhuma lista perde dado: nada a avisar.
    let mut desligada = com(vec![comprimento()]);
    desligada.identificacao.saidas.lista = false;
    assert!(achados(&proj, &desligada, "FB025").is_empty());
}

#[test]
fn fb025_com_mais_de_dez_pecas_lista_as_dez_e_diz_quantas_faltam() {
    let pecas = vec![
        Peca {
            canto_diagonal: true,
            ..Peca::simples(700.0, 300.0, Veio::Indiferente)
        };
        12
    ];
    let proj = projeto_com(true, 2750.0, &pecas);
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    let todas: Vec<String> = pecas_do_projeto(&proj, &perfil)
        .iter()
        .map(|p: &PecaFabricacao| p.numero.clone())
        .collect();
    assert_eq!(todas.len(), 12);
    let avisos = achados(&proj, &perfil, "FB025");
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    let m = &avisos[0].mensagem;
    assert!(m.contains("de 12 peça(s)"), "{m}");
    let numeros = numeros_do_aviso(m);
    assert_eq!(numeros.len(), 10, "{numeros:?}");
    assert_eq!(numeros[..9], todas[..9]);
    assert_eq!(numeros[9], format!("{} e mais 2", todas[9]));
}

#[test]
fn celulas_de_ferragem_nome_do_material_e_texto_fixo_com_escape() {
    let proj = projeto_com_ferragem(true);
    let mut perfil = perfil_de_teste();
    perfil.lista.incluir_ferragens = true;
    perfil.lista.colunas = vec![
        col(CampoColuna::NomeDoMaterial, "Material do catálogo"),
        Coluna {
            campo: CampoColuna::TextoFixo,
            titulo: "Obra".into(),
            texto: Some("Obra; 7".into()),
        },
        col(CampoColuna::Nome, "Nome"),
    ];
    let texto = texto_da_lista(&proj, &perfil);
    let linhas: Vec<&str> = texto.split("\r\n").filter(|l| !l.is_empty()).collect();
    // O cabeçalho, a peça e a ferragem.
    assert_eq!(linhas.len(), 3, "{texto}");
    assert!(
        linhas[1].starts_with("MDF Branco 18;\"Obra; 7\";"),
        "{}",
        linhas[1]
    );
    // A ferragem leva o nome do item na coluna de material, e o texto fixo com o separador escapado.
    assert_eq!(linhas[2], "Puxador barra;\"Obra; 7\";Puxador barra");
}

#[test]
fn celulas_de_ferragem_das_colunas_de_chapa_e_de_giro_ficam_vazias() {
    let proj = projeto_com_ferragem(true);
    let mut perfil = perfil_de_teste();
    perfil.lista.incluir_ferragens = true;
    perfil.lista.colunas = vec![
        col(CampoColuna::ChapaComprimento, "Chapa comprimento"),
        col(CampoColuna::ChapaTemVeio, "Chapa com veio"),
        col(CampoColuna::PodeGirar, "Pode girar"),
        col(CampoColuna::Nome, "Nome"),
    ];
    let linhas = linhas_da(&proj, &perfil);
    assert_eq!(linhas[2], vec!["", "", "", "Puxador barra"]);
}

// Testes da rodada 1 de correções da revisão do F1 (Opus, 24/12/2026): o veio que a lista não diz,
// a borda inclinada com duas colunas, a validação dos textos, o `NomeDoMaterial` com código, o
// `resumo.txt` e o catálogo com o formato 2, o agrupamento girado e o `FB007` por coluna.

/// Uma peça 700 x 300 com dois recortes diagonais, cada um com a fita de um material: duas bordas
/// inclinadas de materiais diferentes na mesma peça. O primeiro está no canto (0, 0); o segundo, em
/// x = 400, é um entalhe no meio da borda de baixo, não um canto.
fn projeto_com_duas_bordas_inclinadas() -> Projeto {
    let mut p = Projeto::novo("Duas bordas");
    p.transacao("duas bordas", |tx| {
        let mdf = tx.inserir(Material {
            nome: "MDF Teste".into(),
            codigo: "MDF-TESTE".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(18.0),
                comprimento: mm(2750.0),
                largura: mm(1850.0),
                tem_veio: false,
                refilo: mm(10.0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        });
        let f1 = tx.inserir(material_fita("Fita 1"));
        let f2 = tx.inserir(material_fita("Fita 2"));
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nivel: None,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let movel = tx.inserir_movel(Movel {
            proximo_numero_peca: 1,
            ambiente,
            nome: "Armário".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        });
        // Um triângulo de 100 mm com a fita na aresta diagonal. O segundo é um entalhe na borda de
        // baixo (x = 400), não um canto: o teste só precisa de duas bordas inclinadas.
        let triangulo = |x: f64, fita: Id<Material>| Usinagem::Recorte {
            contorno: vec![
                Ponto2::novo(mm(x), mm(0.0)),
                Ponto2::novo(mm(x + 100.0), mm(0.0)),
                Ponto2::novo(mm(x), mm(100.0)),
            ],
            origem: OrigemUsinagem::Manual,
            fita: Some(fita),
        };
        tx.inserir(Chapa {
            numero: 0,
            movel,
            nome: Some("Base".into()),
            origem: Origem::Manual,
            papel: Papel::Base,
            comprimento: mm(700.0),
            largura: mm(300.0),
            espessura: mm(18.0),
            material: mdf,
            veio: Veio::Indiferente,
            fitas: Fitas::default(),
            usinagens: vec![triangulo(0.0, f1), triangulo(400.0, f2)],
            posicao: Transformacao::identidade(),
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("montar o projeto com duas bordas");
    p
}

#[test]
fn fb025_veio_na_largura_sem_coluna_veio_avisa_com_o_primeiro_lado_no_comprimento() {
    let com_veio = projeto(true, &[(700.0, 300.0, Veio::Largura)]);
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![
        col(CampoColuna::Comprimento, "Comprimento"),
        col(CampoColuna::Largura, "Largura"),
    ];
    let avisos = achados(&com_veio, &perfil, "FB025");
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].nivel, Nivel::Aviso);
    assert!(
        avisos[0]
            .mensagem
            .contains("veio corre na largura de 1 peça(s) ("),
        "{}",
        avisos[0].mensagem
    );
    assert!(
        avisos[0]
            .mensagem
            .contains("Inclua a coluna Veio no perfil"),
        "{}",
        avisos[0].mensagem
    );
    // Com a coluna Veio, a lista diz o sentido do veio: nada a avisar.
    perfil.lista.colunas.push(col(CampoColuna::Veio, "Veio"));
    assert!(achados(&com_veio, &perfil, "FB025").is_empty());
    perfil.lista.colunas.pop();
    // Com o primeiro lado no sentido do veio, a peça sai girada e o veio corre no comprimento escrito.
    perfil.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
    assert!(achados(&com_veio, &perfil, "FB025").is_empty());
    perfil.lista.primeiro_lado = PrimeiroLado::Comprimento;
    // Veio no comprimento, ou chapa sem veio: o veio não atravessa a peça.
    let veio_no_comprimento = projeto(true, &[(700.0, 300.0, Veio::Comprimento)]);
    assert!(achados(&veio_no_comprimento, &perfil, "FB025").is_empty());
    let chapa_sem_veio = projeto(false, &[(700.0, 300.0, Veio::Largura)]);
    assert!(achados(&chapa_sem_veio, &perfil, "FB025").is_empty());
}

#[test]
fn fb025_veio_na_largura_avisa_mesmo_com_as_colunas_de_giro_e_de_chapa() {
    // A coluna de giro e a de chapa com veio não dizem o sentido do veio: o aviso continua.
    let proj = projeto(true, &[(700.0, 300.0, Veio::Largura)]);
    for coluna in [
        col(CampoColuna::PodeGirar, "Pode girar"),
        col(CampoColuna::ChapaTemVeio, "Chapa com veio"),
    ] {
        let mut perfil = perfil_de_teste();
        perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento"), coluna];
        assert_eq!(
            achados(&proj, &perfil, "FB025").len(),
            1,
            "{:?}",
            perfil.lista.colunas
        );
    }
}

#[test]
fn fb025_borda_com_as_duas_colunas_da_borda_so_cobre_a_peca_com_uma_borda() {
    let com_colunas = |colunas: Vec<Coluna>| {
        let mut perfil = perfil_de_teste();
        perfil.lista.colunas = colunas;
        perfil
    };
    let comprimento = || col(CampoColuna::Comprimento, "Comprimento");
    let fita = || col(CampoColuna::FitaDaBordaInclinada, "Fita da borda inclinada");
    let comprimento_da_borda = || {
        col(
            CampoColuna::ComprimentoDaBordaInclinada,
            "Comprimento da borda inclinada",
        )
    };
    // Uma borda só: as duas colunas levam a maior, que é a dela. Nada a avisar.
    let uma = projeto_com(
        true,
        2750.0,
        &[Peca {
            canto_diagonal: true,
            ..Peca::simples(700.0, 300.0, Veio::Indiferente)
        }],
    );
    let perfil = com_colunas(vec![comprimento(), fita(), comprimento_da_borda()]);
    assert_eq!(
        pecas_do_projeto(&uma, &perfil)[0].bordas_inclinadas.len(),
        1
    );
    assert!(achados(&uma, &perfil, "FB025").is_empty());
    // Duas bordas na mesma peça: as colunas levam só a maior, e a outra se perde. Aviso com a peça.
    let duas = projeto_com_duas_bordas_inclinadas();
    assert_eq!(
        pecas_do_projeto(&duas, &perfil)[0].bordas_inclinadas.len(),
        2
    );
    // O triângulo do meio da borda (x = 400) não é canto cortado: a borda que se perde e o recorte
    // avisam, os dois com a peça.
    let avisos = achados(&duas, &perfil, "FB025");
    assert_eq!(avisos.len(), 2, "{avisos:?}");
    let numero = pecas_do_projeto(&duas, &perfil)[0].numero.clone();
    let da_recorte: Vec<_> = avisos
        .iter()
        .filter(|v| v.mensagem.contains("o aviso de recorte"))
        .collect();
    assert_eq!(da_recorte.len(), 1, "{avisos:?}");
    assert!(
        da_recorte[0].mensagem.contains(&numero),
        "{}",
        da_recorte[0].mensagem
    );
    let da_borda: Vec<_> = avisos
        .iter()
        .filter(|v| v.mensagem.contains("borda inclinada"))
        .collect();
    assert_eq!(da_borda.len(), 1, "{avisos:?}");
    let borda = da_borda[0];
    assert!(
        borda.mensagem.contains("de 1 peça(s)"),
        "{}",
        borda.mensagem
    );
    // Com as duas colunas presentes, o aviso não diz que falta a coluna que já está lá: diz que elas
    // levam só a maior e pede a BordaInclinada.
    assert!(
        borda.mensagem.contains("a coluna BordaInclinada")
            && borda.mensagem.contains("levam só a maior borda"),
        "{}",
        borda.mensagem
    );
    // Só uma das duas colunas não basta: a peça com uma borda também avisa.
    let so_uma_coluna = com_colunas(vec![comprimento(), fita()]);
    assert_eq!(achados(&uma, &so_uma_coluna, "FB025").len(), 1);
}

#[test]
fn texto_fixo_sem_texto_com_quebra_ou_em_coluna_de_outro_campo_e_erro() {
    let com_coluna = |campo: CampoColuna, texto: Option<&str>| {
        let mut p = perfil_de_teste();
        p.lista.colunas = vec![Coluna {
            campo,
            titulo: "Obra".into(),
            texto: texto.map(str::to_owned),
        }];
        p
    };
    let erros_no_texto = |p: &Perfil| {
        p.validar()
            .iter()
            .filter(|e| e.campo == "lista.colunas[0].texto")
            .count()
    };
    assert_eq!(erros_no_texto(&com_coluna(CampoColuna::TextoFixo, None)), 1);
    assert_eq!(
        erros_no_texto(&com_coluna(CampoColuna::TextoFixo, Some("  "))),
        1
    );
    assert_eq!(
        erros_no_texto(&com_coluna(CampoColuna::TextoFixo, Some("a\nb"))),
        1
    );
    assert_eq!(
        erros_no_texto(&com_coluna(CampoColuna::Comprimento, Some("x"))),
        1
    );
    // O texto fixo bom passa, e a coluna de outro campo sem texto também.
    assert_eq!(
        erros_no_texto(&com_coluna(CampoColuna::TextoFixo, Some("Sala"))),
        0
    );
    assert_eq!(
        erros_no_texto(&com_coluna(CampoColuna::Comprimento, None)),
        0
    );
}

#[test]
fn textos_novos_com_quebra_de_linha_sao_erro() {
    type Mudanca = fn(&mut Perfil);
    let casos: [(&str, Mudanca); 4] = [
        ("chapa_com_veio", |p| {
            p.lista.textos.chapa_com_veio = "S\nN".into()
        }),
        ("chapa_sem_veio", |p| {
            p.lista.textos.chapa_sem_veio = "N\r".into()
        }),
        ("pode_girar", |p| p.lista.textos.pode_girar = "S\n".into()),
        ("nao_pode_girar", |p| {
            p.lista.textos.nao_pode_girar = "\rN".into()
        }),
    ];
    for (campo, mudar) in casos {
        let mut p = perfil_de_teste();
        mudar(&mut p);
        let esperado = format!("lista.textos.{campo}");
        assert!(
            p.validar().iter().any(|e| e.campo == esperado),
            "{campo}: {:?}",
            p.validar()
        );
    }
}

#[test]
fn sim_e_nao_com_o_mesmo_texto_e_erro_so_com_a_coluna() {
    let erro_em = |p: &Perfil, campo: &str| p.validar().iter().any(|e| e.campo == campo);
    let com_giro = |sim: &str, nao: &str| {
        let mut p = perfil_de_teste();
        p.lista.colunas = vec![col(CampoColuna::PodeGirar, "Pode girar")];
        p.lista.textos.pode_girar = sim.into();
        p.lista.textos.nao_pode_girar = nao.into();
        p
    };
    let campo_giro = "lista.textos.nao_pode_girar";
    assert!(erro_em(&com_giro("S", "S"), campo_giro));
    // Espaço nas pontas não separa os textos.
    assert!(erro_em(&com_giro(" S ", "S"), campo_giro));
    assert!(erro_em(&com_giro("", ""), campo_giro));
    assert!(!erro_em(&com_giro("S", "N"), campo_giro));
    // Vazio contra preenchido não é erro: o vazio pode ser o "não" do importador.
    assert!(!erro_em(&com_giro("S", ""), campo_giro));
    assert!(!erro_em(&com_giro("", "N"), campo_giro));
    // Sem a coluna, os textos não saem na lista: nada a conferir.
    let mut sem_coluna = com_giro("S", "S");
    sem_coluna.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    assert!(!erro_em(&sem_coluna, campo_giro));
    let com_chapa = |com: &str, sem: &str| {
        let mut p = perfil_de_teste();
        p.lista.colunas = vec![col(CampoColuna::ChapaTemVeio, "Chapa com veio")];
        p.lista.textos.chapa_com_veio = com.into();
        p.lista.textos.chapa_sem_veio = sem.into();
        p
    };
    let campo_chapa = "lista.textos.chapa_sem_veio";
    assert!(erro_em(&com_chapa("S", "S"), campo_chapa));
    assert!(erro_em(&com_chapa("", ""), campo_chapa));
    assert!(!erro_em(&com_chapa("S", "N"), campo_chapa));
    assert!(!erro_em(&com_chapa("S", ""), campo_chapa));
    let mut sem_coluna = com_chapa("S", "S");
    sem_coluna.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    assert!(!erro_em(&sem_coluna, campo_chapa));
}

#[test]
fn versao_zero_e_erro_de_validacao() {
    let mut p = perfil_de_teste();
    p.versao_formato = 0;
    assert!(
        p.validar().iter().any(|e| e.campo == "versao_formato"),
        "{:?}",
        p.validar()
    );
}

#[test]
fn pecas_iguais_de_veio_na_largura_girada_viram_uma_linha_com_quantidade_dois() {
    let proj = projeto(
        true,
        &[(700.0, 300.0, Veio::Largura), (700.0, 300.0, Veio::Largura)],
    );
    let mut perfil = perfil_de_teste();
    perfil.lista.agrupar_iguais = true;
    perfil.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
    perfil.lista.colunas = vec![
        col(CampoColuna::Comprimento, "Comprimento"),
        col(CampoColuna::Largura, "Largura"),
        col(CampoColuna::Quantidade, "Quantidade"),
    ];
    let linhas = linhas_da(&proj, &perfil);
    // Cabeçalho e uma linha: as duas peças (girada, 300 x 700) são iguais e se juntam.
    assert_eq!(
        linhas,
        vec![
            vec!["Comprimento", "Largura", "Quantidade"],
            vec!["300,0", "700,0", "2"],
        ]
    );
}

#[test]
fn nome_do_material_sai_o_nome_do_catalogo_mesmo_com_codigo_externo() {
    let mut proj = projeto_com_ferragem(true);
    // Todo material e todo item ganham o código do sistema "forn".
    let materiais: Vec<Id<Material>> = proj.materiais().iter().map(|(id, _)| id).collect();
    let itens: Vec<Id<ItemFerragem>> = proj.itens_ferragem().iter().map(|(id, _)| id).collect();
    proj.transacao("codigos do fornecedor", |tx| {
        for id in materiais {
            tx.alterar(id, |m: &mut Material| {
                m.codigos_externos.insert("forn".into(), "COD-FORN".into());
            })?;
        }
        for id in itens {
            tx.alterar(id, |i: &mut ItemFerragem| {
                i.codigos_externos.insert("forn".into(), "COD-FORN".into());
            })?;
        }
        Ok(())
    })
    .expect("codigos do fornecedor");
    let mut perfil = perfil_de_teste();
    perfil.identificacao.sistema_codigo_externo = Some("forn".into());
    perfil.lista.incluir_ferragens = true;
    perfil.lista.colunas = vec![
        col(CampoColuna::Material, "Material"),
        col(CampoColuna::NomeDoMaterial, "Material do catálogo"),
        col(CampoColuna::Nome, "Nome"),
    ];
    let linhas = linhas_da(&proj, &perfil);
    // Cabeçalho, a peça e a ferragem. A coluna Material leva o código; NomeDoMaterial, sempre o
    // nome (na ferragem, o nome do item).
    assert_eq!(linhas.len(), 3, "{linhas:?}");
    assert_eq!(linhas[1][0], "COD-FORN");
    assert_eq!(linhas[1][1], "MDF Branco 18");
    assert_eq!(linhas[2][0], "COD-FORN");
    assert_eq!(linhas[2][1], "Puxador barra");
}

#[test]
fn resumo_escreve_a_versao_que_o_json_grava_e_o_sha_dele() {
    let mut perfil = perfil_de_teste();
    perfil.lista.cabecalho = false;
    // Em memória, a versão 1; o JSON e o resumo mostram a 2, que é a que o conteúdo pede.
    perfil.versao_formato = 1;
    let json = perfil.para_json();
    assert!(json.contains("\"versao_formato\": 2"), "{json}");
    let ferragens = BTreeMap::new();
    let arquivos = BTreeMap::new();
    let dados = DadosDoResumo {
        obra: "Obra",
        perfil: &perfil,
        data: "2026-12-24",
        versoes_do_desenho: &[],
        pecas: 1,
        linhas_lista: Some(1),
        linhas_orcamento: None,
        ferragens_linhas: 0,
        ferragens_por_unidade: &ferragens,
        verificacoes: &[],
        saidas_bloqueadas: Saidas::NENHUMA,
        dxf: None,
        etiquetas: None,
        plano: None,
        chapas: None,
        ferragens_que_furam: &[],
        informacoes_do_plano: &[],
        arquivos: &arquivos,
    };
    let texto = String::from_utf8(escrever_resumo(&dados)).expect("utf-8");
    assert!(texto.contains("(formato versão 2)"), "{texto}");
    let sha = sha256_hex(json.as_bytes());
    assert!(
        texto.contains(&format!("SHA-256 do perfil: {sha}")),
        "{texto}"
    );
}

#[test]
fn catalogo_substitui_e_grava_o_perfil_v2_que_le_de_volta() {
    let mut catalogo = CatalogoDePerfis::novo();
    let mut perfil = perfil_de_teste();
    perfil.identificacao.nome = "Fornecedor sem cabeçalho".into();
    catalogo.salvar(perfil.clone()).expect("salvar");
    // Salvar sobre o perfil que já existe (o da empresa com o mesmo nome) também recalcula a versão.
    perfil.lista.cabecalho = false;
    let por_cima = catalogo
        .salvar(perfil.clone())
        .expect("salvar por cima do perfil existente");
    assert_eq!(por_cima.versao_formato, 2);
    assert_eq!(
        catalogo
            .buscar("Fornecedor sem cabeçalho")
            .map(|p| p.versao_formato),
        Some(2)
    );
    // Edita o mesmo perfil (sem cabeçalho) pelo substituir.
    let trocado = catalogo
        .substituir("Fornecedor sem cabeçalho", perfil)
        .expect("substituir");
    assert_eq!(trocado.versao_formato, 2);
    let pasta = std::env::temp_dir().join(format!("lista-do-perfil-v2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).expect("pasta");
    catalogo.gravar_em(&pasta).expect("gravar");
    let gravados: Vec<String> = std::fs::read_dir(&pasta)
        .expect("ler a pasta")
        .map(|e| std::fs::read_to_string(e.expect("entrada").path()).expect("ler o arquivo"))
        .collect();
    let volta = CatalogoDePerfis::carregar_de(&pasta);
    let _ = std::fs::remove_dir_all(&pasta);
    assert!(
        gravados.iter().any(|t| t.contains("\"versao_formato\": 2")),
        "{gravados:?}"
    );
    assert!(volta.problemas().is_empty(), "{:?}", volta.problemas());
    let lido = volta
        .buscar("Fornecedor sem cabeçalho")
        .expect("o perfil volta do disco");
    assert!(!lido.lista.cabecalho);
    assert_eq!(lido.versao_formato, 2);
}

#[test]
fn fb007_so_avisa_do_que_a_lista_escreve_com_codigo() {
    let proj = projeto(true, &[(700.0, 300.0, Veio::Comprimento)]);
    let com = |colunas: Vec<Coluna>, fita: FitaComo| {
        let mut perfil = perfil_de_teste();
        perfil.identificacao.sistema_codigo_externo = Some("forn".into());
        perfil.lista.colunas = colunas;
        perfil.lista.fita_como = fita;
        perfil
    };
    let comprimento = || col(CampoColuna::Comprimento, "Comprimento");
    let material = || col(CampoColuna::Material, "Material");
    let nome_do_material = || col(CampoColuna::NomeDoMaterial, "Material do catálogo");
    let borda = || col(CampoColuna::BordaYmin, "C1");
    // Sem a coluna Material, a lista escreve o nome do catálogo: nada de código a avisar.
    assert!(
        achados(
            &proj,
            &com(vec![comprimento(), nome_do_material()], FitaComo::Codigo),
            "FB007"
        )
        .is_empty()
    );
    // Com a coluna Material, avisa do material. A fita, sem coluna de borda, não sai por código.
    assert_eq!(
        achados(
            &proj,
            &com(vec![comprimento(), material()], FitaComo::Codigo),
            "FB007"
        )
        .len(),
        1
    );
    // Com só a coluna C1 e a fita por código, avisa só da fita de C1 ("Fita 1"), não das outras três.
    assert_eq!(
        achados(
            &proj,
            &com(vec![comprimento(), borda()], FitaComo::Codigo),
            "FB007"
        )
        .len(),
        1
    );
    // Com as quatro colunas de borda e a fita por código, avisa de cada uma das quatro fitas.
    let quatro_bordas = vec![
        comprimento(),
        borda(),
        col(CampoColuna::BordaYmax, "C2"),
        col(CampoColuna::BordaXmin, "L1"),
        col(CampoColuna::BordaXmax, "L2"),
    ];
    assert_eq!(
        achados(&proj, &com(quatro_bordas, FitaComo::Codigo), "FB007").len(),
        4
    );
    // Com a fita pelo nome, a coluna de borda não usa código.
    assert!(
        achados(
            &proj,
            &com(vec![comprimento(), borda()], FitaComo::Nome),
            "FB007"
        )
        .is_empty()
    );
    // Material e a fita de C1: um aviso do material e um da fita.
    assert_eq!(
        achados(
            &proj,
            &com(vec![material(), borda()], FitaComo::Codigo),
            "FB007"
        )
        .len(),
        2
    );
}

#[test]
fn fb007_de_fita_segue_o_lado_que_a_lista_escreve_na_peca_girada() {
    // Peça 700 x 300 com veio na largura: com o primeiro lado no sentido do veio, sai girada, e a
    // coluna C1 escreve a fita que era a L1 ("Fita 3"). Sem o giro, C1 é a "Fita 1".
    let proj = projeto(true, &[(700.0, 300.0, Veio::Largura)]);
    let com = |primeiro_lado: PrimeiroLado| {
        let mut perfil = perfil_de_teste();
        perfil.identificacao.sistema_codigo_externo = Some("forn".into());
        perfil.lista.colunas = vec![
            col(CampoColuna::Comprimento, "Comprimento"),
            col(CampoColuna::BordaYmin, "C1"),
        ];
        perfil.lista.fita_como = FitaComo::Codigo;
        perfil.lista.primeiro_lado = primeiro_lado;
        perfil
    };
    let girada = achados(&proj, &com(PrimeiroLado::SentidoDoVeio), "FB007");
    assert_eq!(girada.len(), 1, "{girada:?}");
    assert!(
        girada[0].mensagem.contains("\"Fita 3\""),
        "{}",
        girada[0].mensagem
    );
    let comprimento = achados(&proj, &com(PrimeiroLado::Comprimento), "FB007");
    assert_eq!(comprimento.len(), 1, "{comprimento:?}");
    assert!(
        comprimento[0].mensagem.contains("\"Fita 1\""),
        "{}",
        comprimento[0].mensagem
    );
}

#[test]
fn fb007_de_fita_da_borda_inclinada_so_com_a_coluna_que_a_leva() {
    // Só fita no canto diagonal: "Fita 1" e "Fita 2" em dois recortes, nenhuma borda reta.
    let proj = projeto_com_duas_bordas_inclinadas();
    let com = |colunas: Vec<Coluna>| {
        let mut perfil = perfil_de_teste();
        perfil.identificacao.sistema_codigo_externo = Some("forn".into());
        perfil.lista.colunas = colunas;
        perfil.lista.fita_como = FitaComo::Codigo;
        perfil
    };
    let comprimento = || col(CampoColuna::Comprimento, "Comprimento");
    // Sem coluna de borda inclinada, a lista não escreve a fita: nada a avisar.
    assert!(achados(&proj, &com(vec![comprimento()]), "FB007").is_empty());
    // Com a coluna BordaInclinada, avisa de cada uma das duas fitas.
    assert_eq!(
        achados(
            &proj,
            &com(vec![
                comprimento(),
                col(CampoColuna::BordaInclinada, "Borda")
            ]),
            "FB007"
        )
        .len(),
        2
    );
    // Com a coluna de fita da borda inclinada, só a principal. A "Fita 1" tem 141 mm de aresta
    // inclinada (a diagonal do canto). A "Fita 2" tem 241 mm: a diagonal e a aresta de 100 mm do
    // entalhe, que não está na borda da chapa. Então a principal é a "Fita 2".
    let principal = achados(
        &proj,
        &com(vec![
            comprimento(),
            col(CampoColuna::FitaDaBordaInclinada, "Fita da borda inclinada"),
        ]),
        "FB007",
    );
    assert_eq!(principal.len(), 1, "{principal:?}");
    assert!(
        principal[0].mensagem.contains("\"Fita 2\""),
        "{}",
        principal[0].mensagem
    );
}

#[test]
fn fita_da_borda_inclinada_escreve_como_as_outras_fitas() {
    let mut proj = projeto_com_duas_bordas_inclinadas();
    // "Fita 2" é a principal (241 mm de aresta inclinada, ver o teste anterior) e ganha o código do
    // fornecedor; "Fita 1" fica sem código.
    let fita_2 = proj
        .materiais()
        .iter()
        .find(|(_, m)| m.nome == "Fita 2")
        .map(|(id, _)| id)
        .expect("a Fita 2 do projeto");
    proj.transacao("codigo da fita 2", |tx| {
        tx.alterar(fita_2, |m: &mut Material| {
            m.codigos_externos.insert("forn".into(), "COD-2".into());
        })
    })
    .expect("pôr o código na fita");
    let escrita = |fita_como: FitaComo| {
        let mut perfil = perfil_de_teste();
        perfil.identificacao.sistema_codigo_externo = Some("forn".into());
        perfil.lista.colunas = vec![col(
            CampoColuna::FitaDaBordaInclinada,
            "Fita da borda inclinada",
        )];
        perfil.lista.fita_como = fita_como;
        // Linha 0 é o título; a linha 1 é a única peça.
        linhas_da(&proj, &perfil)[1][0].clone()
    };
    assert_eq!(escrita(FitaComo::Nome), "Fita 2");
    assert_eq!(escrita(FitaComo::Codigo), "COD-2");
    assert_eq!(escrita(FitaComo::Simbolo), "X");
}

#[test]
fn fb007_da_ferragem_so_com_a_coluna_material() {
    let proj = projeto_com_ferragem(true);
    let com = |colunas: Vec<Coluna>| {
        let mut perfil = perfil_de_teste();
        perfil.identificacao.sistema_codigo_externo = Some("forn".into());
        perfil.lista.incluir_ferragens = true;
        perfil.lista.colunas = colunas;
        perfil
    };
    let da_ferragem = |v: &[Verificacao]| v.iter().filter(|x| x.ferragem.is_some()).count();
    let sem_coluna = achados(&proj, &com(vec![col(CampoColuna::Nome, "Nome")]), "FB007");
    assert_eq!(da_ferragem(&sem_coluna), 0, "{sem_coluna:?}");
    let com_coluna = achados(
        &proj,
        &com(vec![
            col(CampoColuna::Material, "Material"),
            col(CampoColuna::Nome, "Nome"),
        ]),
        "FB007",
    );
    assert_eq!(da_ferragem(&com_coluna), 1, "{com_coluna:?}");
    assert!(
        com_coluna
            .iter()
            .any(|v| v.mensagem.starts_with("A ferragem"))
    );
    // O último conselho da ferragem manda atualizar pelo catálogo da empresa, não trocar no móvel.
    let msg = com_coluna
        .iter()
        .find(|v| v.mensagem.starts_with("A ferragem"))
        .map(|v| v.mensagem.clone())
        .expect("o aviso da ferragem");
    assert!(
        msg.ends_with(
            "Se ela tem outra medida no catálogo, use \"Atualizar ferragens do projeto\" em Móveis > Catálogo da empresa; se não é do catálogo, troque-a no móvel."
        ),
        "{msg}"
    );
}

/// Um perfil que escreve a fita por código numa coluna de borda, sem sistema escolhido.
fn perfil_com_fita_por_codigo_sem_sistema() -> Perfil {
    let mut perfil = perfil_de_teste();
    perfil.identificacao.sistema_codigo_externo = None;
    perfil.lista.fita_como = FitaComo::Codigo;
    perfil.lista.colunas = vec![
        col(CampoColuna::Comprimento, "Comprimento"),
        col(CampoColuna::BordaYmin, "C1"),
    ];
    perfil
}

fn erro_do_sistema(perfil: &Perfil) -> bool {
    perfil
        .validar()
        .iter()
        .any(|e| e.campo == "identificacao.sistema_codigo_externo")
}

#[test]
fn fita_por_codigo_sem_sistema_e_erro_so_com_a_lista_ligada_e_coluna_de_borda() {
    let mut perfil = perfil_com_fita_por_codigo_sem_sistema();
    let erro = perfil
        .validar()
        .into_iter()
        .find(|e| e.campo == "identificacao.sistema_codigo_externo")
        .expect("a fita por código sem sistema é erro");
    assert!(
        erro.mensagem
            .contains("escolha o sistema ou escreva a fita pelo nome"),
        "{}",
        erro.mensagem
    );
    // Escolhido o sistema, ou a fita pelo nome, não há erro.
    perfil.identificacao.sistema_codigo_externo = Some("Leo (SP)".into());
    assert!(!erro_do_sistema(&perfil));
    perfil.identificacao.sistema_codigo_externo = None;
    perfil.lista.fita_como = FitaComo::Nome;
    assert!(!erro_do_sistema(&perfil));
    // Lista desligada não escreve a fita: nada a recusar.
    perfil.lista.fita_como = FitaComo::Codigo;
    perfil.identificacao.saidas.lista = false;
    assert!(!erro_do_sistema(&perfil));
    // Sem coluna de borda a lista não leva a fita: nada a recusar.
    perfil.identificacao.saidas.lista = true;
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    assert!(!erro_do_sistema(&perfil));
}

#[test]
fn fita_por_codigo_sem_sistema_carrega_como_nome_e_a_lista_sai_igual_nos_dois_formatos() {
    let proj = projeto(true, &[(700.0, 300.0, Veio::Comprimento)]);
    for versao in [1u64, 2] {
        let perfil = perfil_com_fita_por_codigo_sem_sistema();
        // Antes da conversão, a lista já escrevia o nome (sem sistema não há código).
        let antes = texto_da_lista(&proj, &perfil);
        let mut json: serde_json::Value = serde_json::from_str(&perfil.para_json()).expect("json");
        json["versao_formato"] = serde_json::json!(versao);
        let lido = Perfil::de_json(&json.to_string()).expect("o perfil antigo abre");
        assert_eq!(lido.lista.fita_como, FitaComo::Nome, "formato {versao}");
        assert!(!erro_do_sistema(&lido), "formato {versao}");
        assert_eq!(
            texto_da_lista(&proj, &lido),
            antes,
            "a lista sai igual antes e depois da conversão (formato {versao})"
        );
    }
}

#[test]
fn fita_por_codigo_com_sistema_continua_por_codigo_ao_carregar() {
    let mut perfil = perfil_com_fita_por_codigo_sem_sistema();
    perfil.identificacao.sistema_codigo_externo = Some("Leo (SP)".into());
    let lido = Perfil::de_json(&perfil.para_json()).expect("carrega");
    assert_eq!(lido.lista.fita_como, FitaComo::Codigo);
}

#[test]
fn perfil_duplicado_com_sistema_e_fita_por_codigo_salva_e_sai_com_o_codigo_da_chapa_e_da_fita() {
    let mut proj = projeto(true, &[(700.0, 300.0, Veio::Comprimento)]);
    let materiais: Vec<(Id<Material>, String)> = proj
        .materiais()
        .iter()
        .map(|(id, m)| (id, m.nome.clone()))
        .collect();
    proj.transacao("códigos do fornecedor", |tx| {
        for (id, nome) in &materiais {
            // Todas as fitas da lista de fábrica têm código (senão o FB007 avisaria delas).
            let codigo = match nome.as_str() {
                "MDF Teste" => "COD-CHAPA".to_owned(),
                "Fita 1" => "COD-FITA".to_owned(),
                outro if outro.starts_with("Fita ") => format!("COD-F{}", &outro[5..]),
                _ => continue,
            };
            tx.alterar(*id, |m| {
                m.codigos_externos.insert("Leo (SP)".into(), codigo.clone());
            })?;
        }
        Ok(())
    })
    .expect("os códigos entram no projeto");

    // Duplicado o de fábrica (com as colunas dele, sem mexer em nenhuma), escolhido o sistema e a fita
    // por código. O perfil que sai é o salvo: salvar e reabrir.
    let de_fabrica = perfis_de_fabrica().remove(2);
    let mut catalogo = CatalogoDePerfis::novo();
    let mut perfil = catalogo
        .duplicar(&de_fabrica.identificacao.nome, "Fornecedor Leo")
        .expect("duplica o de fábrica");
    perfil.identificacao.sistema_codigo_externo = Some("Leo (SP)".into());
    perfil.lista.fita_como = FitaComo::Codigo;
    let salvo = Perfil::de_json(&perfil.para_json()).expect("salva e reabre");
    assert!(!erro_do_sistema(&salvo));
    let texto = texto_da_lista(&proj, &salvo);
    assert!(texto.contains("COD-CHAPA"), "{texto}");
    assert!(texto.contains("COD-FITA"), "{texto}");
    assert!(!texto.contains("MDF Teste"), "{texto}");
    let fb007: Vec<String> = achados(&proj, &salvo, "FB007")
        .iter()
        .map(|v| v.mensagem.clone())
        .collect();
    assert!(fb007.is_empty(), "{fb007:?}");
}

#[test]
fn fb007_diz_onde_cadastrar_o_codigo_e_que_fazer_com_o_item_fora_do_catalogo() {
    let proj = projeto(true, &[(700.0, 300.0, Veio::Comprimento)]);
    let mut perfil = perfil_com_fita_por_codigo_sem_sistema();
    perfil.identificacao.sistema_codigo_externo = Some("Leo (SP)".into());
    perfil.lista.colunas = vec![
        col(CampoColuna::Material, "Material"),
        col(CampoColuna::BordaYmin, "C1"),
    ];
    let avisos = achados(&proj, &perfil, "FB007");
    assert!(!avisos.is_empty());
    for aviso in &avisos {
        let msg = &aviso.mensagem;
        assert!(
            msg.contains("na aba \"Códigos em outros sistemas\" da planilha do catálogo"),
            "{msg}"
        );
        assert!(msg.contains("\"Trazer códigos do catálogo\""), "{msg}");
        // A ferragem tem o seu último conselho; material e fita, o de sempre.
        let fim = if msg.starts_with("A ferragem") {
            "Se ela tem outra medida no catálogo, use \"Atualizar ferragens do projeto\" em Móveis > Catálogo da empresa; se não é do catálogo, troque-a no móvel."
        } else {
            "Se o item não é do catálogo ou tem outra medida lá, troque-o no móvel pelo do catálogo."
        };
        assert!(msg.ends_with(fim), "{msg}");
    }
    perfil.identificacao.sistema_codigo_externo =
        Some(fabricacao::perfil::SISTEMA_MARCENARIA_APP.into());
    let avisos = achados(&proj, &perfil, "FB007");
    assert!(
        avisos[0]
            .mensagem
            .contains("na coluna \"código no Marcenaria App\" da planilha do catálogo"),
        "{}",
        avisos[0].mensagem
    );
    // O nome que a tela mostra é "Marcenaria App", não a chave `marcenaria_app`.
    assert!(
        avisos[0]
            .mensagem
            .contains("não tem código para \"Marcenaria App\""),
        "{}",
        avisos[0].mensagem
    );
    assert!(!avisos[0].mensagem.contains("marcenaria_app"));
}

/// O roupeiro do arremate com o nicho de canto diagonal, e a frente (a peça da observação) ganha um
/// recorte interno de 100 mm: a frente leva observação e recorte.
fn projeto_com_frente_recortada() -> Projeto {
    let mut proj = projeto_com_observacao_e_borda();
    let (_, frente) = peca_com_borda_e_frente(&pecas_do_projeto(&proj, &perfil_de_teste()));
    let id_frente = pecas_do_projeto(&proj, &perfil_de_teste())
        .into_iter()
        .find(|p| p.numero == frente)
        .expect("a frente")
        .chapa;
    proj.transacao("recorte interno na frente", |tx| {
        tx.alterar(id_frente, |c: &mut Chapa| {
            c.usinagens.push(Usinagem::Recorte {
                contorno: vec![
                    Ponto2::novo(mm(100.0), mm(100.0)),
                    Ponto2::novo(mm(200.0), mm(100.0)),
                    Ponto2::novo(mm(200.0), mm(200.0)),
                    Ponto2::novo(mm(100.0), mm(200.0)),
                ],
                origem: OrigemUsinagem::Manual,
                fita: None,
            });
        })?;
        Ok(())
    })
    .expect("recorte na frente");
    proj
}

#[test]
fn tem_recorte_so_com_recorte_de_tres_pontos_ou_mais() {
    let mut proj = projeto_com(
        true,
        2750.0,
        &[
            Peca::simples(700.0, 300.0, Veio::Indiferente),
            Peca {
                canto_diagonal: true,
                ..Peca::simples(700.0, 300.0, Veio::Indiferente)
            },
        ],
    );
    let pecas = pecas_do_projeto(&proj, &perfil_de_teste());
    assert_eq!(pecas.len(), 2);
    // Só o canto diagonal tem recorte (um triângulo, 3 pontos); a peça retangular não tem.
    assert_eq!(pecas.iter().filter(|p| p.tem_recorte()).count(), 1);
    // Um "recorte" de 2 pontos não é recorte: a peça retangular ganha um, e continua sem.
    let retangular = pecas
        .iter()
        .find(|p| !p.tem_recorte())
        .expect("peça retangular")
        .chapa;
    proj.transacao("recorte de dois pontos", |tx| {
        tx.alterar(retangular, |c: &mut Chapa| {
            c.usinagens.push(Usinagem::Recorte {
                contorno: vec![
                    Ponto2::novo(mm(0.0), mm(0.0)),
                    Ponto2::novo(mm(100.0), mm(0.0)),
                ],
                origem: OrigemUsinagem::Manual,
                fita: None,
            });
        })?;
        Ok(())
    })
    .expect("recorte de dois pontos");
    let depois = pecas_do_projeto(&proj, &perfil_de_teste());
    assert_eq!(depois.iter().filter(|p| p.tem_recorte()).count(), 1);
}

#[test]
fn observacao_da_frente_com_recorte_leva_o_arremate_antes_e_o_recorte_depois() {
    let proj = projeto_com_frente_recortada();
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![
        col(CampoColuna::Comprimento, "Comprimento"),
        col(CampoColuna::Observacao, "Observação"),
    ];
    let texto = texto_da_lista(&proj, &perfil);
    // A frente: a sobra do arremate, depois "; " e o recorte.
    let frente = texto
        .lines()
        .find(|l| l.contains("inclui "))
        .expect("linha da frente com o arremate");
    assert!(frente.contains("; com recorte: ver desenho"), "{frente}");
    assert!(
        frente.find("inclui ") < frente.find("com recorte"),
        "{frente}"
    );
    // O nicho de canto diagonal: só o recorte, sem o arremate.
    let nicho = texto
        .lines()
        .find(|l| l.contains("com recorte: ver desenho") && !l.contains("inclui "))
        .expect("linha do canto com recorte");
    assert!(!nicho.contains("inclui "), "{nicho}");
}

#[test]
fn fb025_avisa_o_recorte_sem_coluna_de_observacao_e_nao_repete_a_peca_com_borda() {
    let proj = projeto_com_frente_recortada();
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    let (canto, frente) = peca_com_borda_e_frente(&pecas_do_projeto(&proj, &perfil));
    let avisos = achados(&proj, &perfil, "FB025");
    let recorte: Vec<&Verificacao> = avisos
        .iter()
        .filter(|v| v.mensagem.contains("o aviso de recorte"))
        .collect();
    assert_eq!(recorte.len(), 1, "{avisos:?}");
    // Só a frente: o canto já é avisado pela borda inclinada, e não entra de novo.
    assert_eq!(numeros_do_aviso(&recorte[0].mensagem), vec![frente.clone()]);
    assert!(!numeros_do_aviso(&recorte[0].mensagem).contains(&canto));
    // Com a coluna BordaInclinada, o canto continua de fora (a lista já o leva).
    perfil
        .lista
        .colunas
        .push(col(CampoColuna::BordaInclinada, "Borda inclinada"));
    let com_borda = achados(&proj, &perfil, "FB025");
    let recorte_com_borda: Vec<&Verificacao> = com_borda
        .iter()
        .filter(|v| v.mensagem.contains("o aviso de recorte"))
        .collect();
    assert_eq!(
        numeros_do_aviso(&recorte_com_borda[0].mensagem),
        vec![frente.clone()]
    );
    // Com a coluna de observação, o aviso de recorte some.
    perfil
        .lista
        .colunas
        .push(col(CampoColuna::Observacao, "Observação"));
    assert!(
        achados(&proj, &perfil, "FB025")
            .iter()
            .all(|v| !v.mensagem.contains("o aviso de recorte"))
    );
}

/// Projeto de roupeiro com arremate mais uma chapa de teste de 800 x 800 com as `usinagens` dela.
/// Com `fita`, a chapa leva fita de 1 mm nas quatro bordas. Devolve o projeto e o número da peça
/// da chapa nova.
fn projeto_com_chapa_de_teste(usinagens: Vec<Usinagem>, fita: bool) -> (Projeto, String) {
    let mut proj = roupeiro_com_arremate();
    let mut id_chapa = None;
    proj.transacao("chapa de teste com recorte", |tx| {
        let movel = tx.inserir_movel(Movel {
            proximo_numero_peca: 1,
            ambiente: cc::id(cc::AMBIENTE),
            nome: "Teste".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        });
        let fitas = if fita {
            let f = tx.inserir(material_fita("Fita 1 mm"));
            Fitas {
                c1: Some(f),
                c2: Some(f),
                l1: Some(f),
                l2: Some(f),
            }
        } else {
            Fitas::default()
        };
        id_chapa = Some(tx.inserir(Chapa {
            numero: 0,
            movel,
            nome: Some("Teste".into()),
            origem: Origem::Manual,
            papel: Papel::Base,
            comprimento: mm(800.0),
            largura: mm(800.0),
            espessura: mm(18.0),
            material: cc::id(cc::MDF18),
            veio: Veio::Indiferente,
            fitas,
            usinagens,
            posicao: Transformacao::identidade(),
            etiquetas: vec![],
        }));
        tx.numerar_moveis_sem_numero();
        Ok(())
    })
    .expect("chapa de teste");
    let id = id_chapa.expect("a chapa de teste");
    let numero = pecas_do_projeto(&proj, &perfil_de_teste())
        .into_iter()
        .find(|p| p.chapa == id)
        .expect("a peça da chapa de teste")
        .numero;
    (proj, numero)
}

/// Canto diagonal (chanfro) de 100 mm com fita na aresta cortada.
fn chanfro_com_fita() -> Usinagem {
    Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(0.0), mm(0.0)),
            Ponto2::novo(mm(100.0), mm(0.0)),
            Ponto2::novo(mm(0.0), mm(100.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: Some(cc::id(cc::FITA)),
    }
}

/// Canto da chapa de 800 x 800 que sai do disco de raio 400 centrado no meio (400, 400): o canto, e
/// 8 pontos do arco de `ini` a `fim` graus (o arco começa no meio de uma borda e acaba no meio da
/// outra). Com fita na aresta curva.
fn canto_do_disco_com_fita(canto: (f64, f64), ini: f64, fim: f64) -> Usinagem {
    let mut contorno = vec![Ponto2::novo(mm(canto.0), mm(canto.1))];
    for k in 0..=8 {
        let g = (ini + (fim - ini) * f64::from(k) / 8.0).to_radians();
        let um = |v: f64| (v * 1000.0).round() / 1000.0;
        contorno.push(Ponto2::novo(
            mm(um(400.0 + 400.0 * g.cos())),
            mm(um(400.0 + 400.0 * g.sin())),
        ));
    }
    Usinagem::Recorte {
        contorno,
        origem: OrigemUsinagem::Manual,
        fita: Some(cc::id(cc::FITA)),
    }
}

/// Números que o aviso de recorte do FB025 lista. Com `com_borda`, a lista leva a coluna
/// BordaInclinada; sem ela, só a de comprimento.
fn numeros_do_aviso_de_recorte(proj: &Projeto, com_borda: bool) -> Vec<String> {
    aviso_de_recorte(proj, com_borda, perfil_de_teste())
}

/// Como `numeros_do_aviso_de_recorte`, com o perfil dado (desconto de fita e sobra).
fn aviso_de_recorte(proj: &Projeto, com_borda: bool, mut perfil: Perfil) -> Vec<String> {
    perfil.lista.colunas = vec![col(CampoColuna::Comprimento, "Comprimento")];
    if com_borda {
        perfil
            .lista
            .colunas
            .push(col(CampoColuna::BordaInclinada, "Borda inclinada"));
    }
    achados(proj, &perfil, "FB025")
        .iter()
        .filter(|v| v.mensagem.contains("o aviso de recorte"))
        .flat_map(|v| numeros_do_aviso(&v.mensagem))
        .collect()
}

#[test]
fn fb025_disco_com_fita_sai_no_recorte_com_e_sem_a_coluna_da_borda() {
    // O disco tem quatro arcos com fita: não é só chanfro, então o recorte avisa a peça com e sem a
    // coluna BordaInclinada. Com a coluna, a lista leva a borda; sem ela, a borda inclinada também
    // cita a peça (o achado da borda), e o recorte avisa mesmo assim.
    let disco = vec![
        canto_do_disco_com_fita((0.0, 0.0), 180.0, 270.0),
        canto_do_disco_com_fita((800.0, 0.0), 270.0, 360.0),
        canto_do_disco_com_fita((800.0, 800.0), 0.0, 90.0),
        canto_do_disco_com_fita((0.0, 800.0), 90.0, 180.0),
    ];
    let (proj, numero) = projeto_com_chapa_de_teste(disco, false);
    assert_eq!(
        numeros_do_aviso_de_recorte(&proj, false),
        vec![numero.clone()]
    );
    assert_eq!(numeros_do_aviso_de_recorte(&proj, true), vec![numero]);
}

#[test]
fn fb025_canto_diagonal_com_fita_nunca_repete_no_recorte() {
    // Só um chanfro com fita: a borda inclinada o cobre, com ou sem a coluna BordaInclinada.
    let (proj, _) = projeto_com_chapa_de_teste(vec![chanfro_com_fita()], false);
    assert!(numeros_do_aviso_de_recorte(&proj, false).is_empty());
    assert!(numeros_do_aviso_de_recorte(&proj, true).is_empty());
}

#[test]
fn fb025_peca_com_chanfro_e_furo_sai_no_recorte_com_e_sem_a_coluna_da_borda() {
    // O chanfro com fita, mais um furo que atravessa (recorte interno de 4 arestas): o furo não é
    // chanfro, então a peça avisa no recorte com e sem a coluna BordaInclinada.
    let furo = Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(300.0), mm(300.0)),
            Ponto2::novo(mm(400.0), mm(300.0)),
            Ponto2::novo(mm(400.0), mm(400.0)),
            Ponto2::novo(mm(300.0), mm(400.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    };
    let (proj, numero) = projeto_com_chapa_de_teste(vec![chanfro_com_fita(), furo], false);
    assert_eq!(
        numeros_do_aviso_de_recorte(&proj, false),
        vec![numero.clone()]
    );
    assert_eq!(numeros_do_aviso_de_recorte(&proj, true), vec![numero]);
}

/// O perfil de teste com o desconto de fita a partir de `desconto` mm e a sobra para esquadrejar de
/// `sobra` mm.
fn perfil_com_desconto_e_sobra(desconto: f64, sobra: f64) -> Perfil {
    let mut p = perfil_de_teste();
    p.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(mm(desconto));
    p.medidas.sobra_esquadrejar = mm(sobra);
    p
}

#[test]
fn canto_diagonal_com_fita_nas_quatro_bordas_nao_avisa_recorte_com_desconto_de_1_mm() {
    // Chapa com fita de 1 mm nas quatro bordas e desconto a partir de 1,0 mm: a chapa de corte sai
    // deslocada, mas o canto (0, 0) continua sendo só um chanfro. Com e sem a coluna BordaInclinada,
    // o recorte não avisa.
    let (proj, _) = projeto_com_chapa_de_teste(vec![chanfro_com_fita()], true);
    assert!(aviso_de_recorte(&proj, false, perfil_com_desconto_e_sobra(1.0, 0.0)).is_empty());
    assert!(aviso_de_recorte(&proj, true, perfil_com_desconto_e_sobra(1.0, 0.0)).is_empty());
}

#[test]
fn canto_diagonal_no_lado_l2_com_sobra_de_3_mm_nao_avisa_recorte() {
    // O mesmo chanfro no canto (800, 0), no lado L2 (x = comprimento), com fita de 1 mm nas quatro
    // bordas, desconto a partir de 1,0 mm e sobra de 3 mm. A conta é feita na medida final.
    let canto_l2 = Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(800.0), mm(0.0)),
            Ponto2::novo(mm(700.0), mm(0.0)),
            Ponto2::novo(mm(800.0), mm(100.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: Some(cc::id(cc::FITA)),
    };
    let (proj, _) = projeto_com_chapa_de_teste(vec![canto_l2], true);
    assert!(aviso_de_recorte(&proj, false, perfil_com_desconto_e_sobra(1.0, 3.0)).is_empty());
    assert!(aviso_de_recorte(&proj, true, perfil_com_desconto_e_sobra(1.0, 3.0)).is_empty());
}
