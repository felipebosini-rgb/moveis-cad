//! Conversão: ida e volta pelo DXF, números inválidos, arquivos estragados e blocos circulares.

mod comum;

use std::time::Duration;

use acadrust::CadDocument;
use acadrust::entities::{EntityType, Insert, Line};
use acadrust::types::DxfVersion;
use acadrust::{BlockRecord, TableEntry};
use comum::comparar::{diferencas, sem_grupos_de_impressao};
use comum::{VERSOES, documento_de_teste, gravar_dwg, opcoes_de_teste};
use leitor_dwg::{Erro, ler_desenho_bytes};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};

/// DWG -> documento -> DXF (cad2d) -> documento: o que o conversor entrega sobrevive à
/// gravação e à leitura do DXF.
#[test]
fn ida_e_volta_pelo_dxf_do_cad2d() {
    let mut todas = Vec::new();
    for (versao, codigo, nome) in VERSOES {
        let doc = documento_de_teste(*versao);
        let dwg = gravar_dwg(&doc).expect("gravar dwg");
        let d = ler_desenho_bytes(dwg, &opcoes_de_teste()).expect("ler dwg");
        let grav = cad2d::gravar_dxf(&d.documento)
            .unwrap_or_else(|e| panic!("[{codigo} {nome}] gravar DXF: {e}"));
        let volta = cad2d::ler_dxf(&grav.bytes)
            .unwrap_or_else(|e| panic!("[{codigo} {nome}] ler DXF: {e}"));
        let mut a = serde_json::to_value(&d.documento).unwrap();
        let mut b = serde_json::to_value(&volta.documento).unwrap();
        sem_grupos_de_impressao(&mut a);
        sem_grupos_de_impressao(&mut b);
        // Cota sem bloco (`nome_bloco` vazio) não é gravada pelo DXF do cad2d, por regra do
        // documento (ver `Cota::nome_bloco`): sai da comparação.
        if let Some(serde_json::Value::Array(lista)) = a.get_mut("modelo") {
            lista.retain(|e| {
                !(e.get("forma").and_then(|f| f.as_str()) == Some("cota")
                    && e.get("nome_bloco").and_then(|f| f.as_str()) == Some(""))
            });
        }
        // A gravação sempre faz R2000, põe os estilos de cota e blocos de seta que o programa
        // acrescenta e normaliza o que mudou de versão: só o desenho (modelo) é comparado.
        for k in ["modelo"] {
            let (x, y) = (a.get(k).cloned().unwrap(), b.get(k).cloned().unwrap());
            for dif in diferencas(&x, &y, &[]) {
                todas.push(format!("[{codigo} {nome}] {k}{dif}"));
            }
        }
    }
    assert!(todas.is_empty(), "diferenças:\n{}", todas.join("\n"));
}

/// Número `NaN` ou infinito vindo do DWG: a entidade é descartada e contada, e o documento
/// inteiro cabe no JSON.
#[test]
fn numero_nao_finito_descarta_a_entidade_e_avisa() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0,
        0.0,
        0.0,
        f64::NAN,
        1.0,
        0.0,
    )))
    .expect("linha ruim");
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 10.0, 1.0, 0.0,
    )))
    .expect("linha boa");
    doc.add_entity(EntityType::Line(Line::from_coords(
        f64::INFINITY,
        0.0,
        0.0,
        10.0,
        1.0,
        0.0,
    )))
    .expect("linha infinita");
    let c = leitor_dwg::converter(&doc);
    assert_eq!(c.documento.modelo.len(), 1);
    assert!(c.documento.primeiro_numero_invalido().is_none());
    assert!(
        c.avisos.iter().any(|a| a.starts_with("2 entidade(s)")),
        "{:?}",
        c.avisos
    );
    serde_json::to_string(&c.documento).expect("cabe no JSON");
}

/// Bloco que se insere nele mesmo: só um aviso, sem laço nem estouro de pilha.
#[test]
fn bloco_circular_vira_aviso() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut registro = BlockRecord::new("Circular");
    let dono = doc.allocate_handle();
    registro.set_handle(dono);
    registro.block_entity_handle = doc.allocate_handle();
    registro.block_end_handle = doc.allocate_handle();
    doc.block_records.add(registro).expect("registro");
    let mut ins = EntityType::Insert(Insert::new("Circular", acadrust::types::Vector3::ZERO));
    ins.common_mut().owner_handle = dono;
    doc.add_entity(ins).expect("insert dentro do bloco");
    let c = leitor_dwg::converter(&doc);
    assert!(
        c.avisos.iter().any(|a| a.contains("referência circular")),
        "{:?}",
        c.avisos
    );
}

/// Documento vazio e sem folhas: converte para o documento padrão do programa.
#[test]
fn desenho_vazio_converte() {
    let doc = CadDocument::with_version(DxfVersion::AC1032);
    let c = leitor_dwg::converter(&doc);
    assert!(c.documento.modelo.is_empty());
    assert!(c.documento.camada("0").is_some());
}

/// Arquivos estragados passam pela leitura E pela conversão: a conversão nunca dá panic (o
/// `Erro::Danificado` de conversão é falha do teste) e o documento sai sem número inválido.
#[test]
fn arquivos_estragados_nao_derrubam_a_conversao() {
    let casos: u32 = std::env::var("LEITOR_DWG_CASOS_CONVERSAO")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(150);
    for (versao, codigo, _) in VERSOES.iter().filter(|(v, _, _)| {
        matches!(
            v,
            DxfVersion::AC1015 | DxfVersion::AC1024 | DxfVersion::AC1032
        )
    }) {
        let base = gravar_dwg(&documento_de_teste(*versao)).expect("gravar");
        let tamanho = base.len();
        let config = Config {
            cases: casos,
            rng_seed: RngSeed::Fixed(0xC0DE_D00D ^ codigo.len() as u64 ^ tamanho as u64),
            failure_persistence: None,
            ..Config::default()
        };
        let mut runner = TestRunner::new(config);
        let estrategia = (0..tamanho, 1usize..8, any::<u8>());
        let mut opcoes = opcoes_de_teste();
        opcoes.tempo_maximo = Duration::from_secs(10);
        let resultado = runner.run(&estrategia, |(posicao, largura, valor)| {
            let mut bytes = base.clone();
            for k in 0..largura {
                if let Some(b) = bytes.get_mut(posicao + k) {
                    *b = b.wrapping_add(valor).wrapping_add(k as u8);
                }
            }
            match ler_desenho_bytes(bytes, &opcoes) {
                Ok(d) => {
                    prop_assert!(
                        d.documento.primeiro_numero_invalido().is_none(),
                        "número inválido no documento"
                    );
                    // Gravar o DXF do que saiu não pode dar panic (erro é aceito).
                    let _ = cad2d::gravar_dxf(&d.documento);
                }
                Err(Erro::Danificado { detalhe }) => {
                    prop_assert!(
                        !detalhe.starts_with("conversão:"),
                        "panic na conversão: {detalhe}"
                    );
                }
                Err(_) => {}
            }
            Ok(())
        });
        if let Err(e) = resultado {
            panic!("[{codigo}] {e}");
        }
    }
}
