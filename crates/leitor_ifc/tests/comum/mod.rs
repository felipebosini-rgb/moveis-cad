//! Peças comuns dos testes do leitor de IFC: arquivos do corpus público, exportação do nosso
//! projeto de exemplo (o mesmo do exportador) e gravação de `.ifczip` nos testes.
#![allow(dead_code)]

pub mod oraculo;

/// O projeto de exemplo e os perfis do exportador (`crates/ifc/tests/comum`).
#[path = "../../../ifc/tests/comum/mod.rs"]
pub mod projetos_ifc;

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use leitor_ifc::Opcoes;

/// Instante fixo para a exportação (o mesmo do exemplo do exportador).
pub const INSTANTE: i64 = 1_796_434_386;

/// Pasta com o corpus pequeno (copiado do buildingSMART, CC BY 4.0; ver `ATRIBUICAO.md`).
pub fn pasta_publica() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados/publico")
}

/// Arquivos `.ifc` do corpus pequeno, em ordem.
pub fn arquivos_publicos() -> Vec<PathBuf> {
    let mut lista: Vec<PathBuf> = std::fs::read_dir(pasta_publica())
        .expect("corpus público")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "ifc"))
        .collect();
    lista.sort();
    lista
}

/// Opções de teste: os limites do produto, com a geometria ligada se pedido, e sem a trava de
/// leituras simultâneas (os testes de um mesmo binário rodam em paralelo; a trava é testada em
/// `ocupado.rs`, um binário com um único teste).
pub fn opcoes(geometria: bool) -> Opcoes {
    Opcoes {
        gerar_geometria: geometria,
        leituras_simultaneas_maximas: usize::MAX,
        ..Opcoes::default()
    }
}

/// Exporta o projeto de exemplo com o perfil de fábrica `indice` (0: completo; 1: leve) e devolve
/// o `modelo.ifc`, o projeto, o perfil e a exportação (contagens e avisos).
pub fn exportar_exemplo(
    indice: usize,
) -> (Vec<u8>, modelo::Projeto, ifc::PerfilIfc, ifc::ExportacaoIfc) {
    let projeto = projetos_ifc::projeto_completo();
    let perfil = ifc::perfis_de_fabrica().remove(indice);
    let exportacao = ifc::exportar(&projeto, &perfil, INSTANTE).expect("exportar o exemplo");
    let ifc_bytes = exportacao.arquivos["modelo.ifc"].clone();
    (ifc_bytes, projeto, perfil, exportacao)
}

/// Monta um `.ifczip` com as entradas dadas (nome, conteúdo), em deflate.
pub fn zip_com(entradas: &[(&str, &[u8])]) -> Vec<u8> {
    let mut escritor = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opcoes = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (nome, dados) in entradas {
        escritor.start_file(*nome, opcoes).expect("entrada do zip");
        escritor.write_all(dados).expect("escrever entrada");
    }
    escritor.finish().expect("fechar o zip").into_inner()
}

/// Um `.ifc` mínimo e válido: uma parede (sem geometria) e o cabeçalho completo.
pub fn ifc_minimo() -> Vec<u8> {
    b"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\nFILE_NAME('minimo.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Projeto',$,$,$,$,$,$);\n#2=IFCWALL('1uvZtXNMH1pOIkI7U4_LGR',$,'Parede',$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n".to_vec()
}

/// Posição da última ocorrência de `padrao` em `texto`.
pub fn encontrar_ultimo(texto: &[u8], padrao: &[u8]) -> Option<usize> {
    texto.windows(padrao.len()).rposition(|w| w == padrao)
}

/// Copia do `modelo.ifc` com as entidades da seção DATA repetidas `copias` vezes, com os
/// números `#n` deslocados a cada cópia (arquivo sintético de tamanho controlado: só para medir
/// tempo e memória; as cópias repetem projeto e GlobalIds, o que um modelo real não faz).
pub fn repetir_dados(modelo: &[u8], copias: usize) -> Vec<u8> {
    let inicio = encontrar_inicio_dados(modelo).expect("seção DATA");
    let fim = encontrar_ultimo(modelo, b"ENDSEC;").expect("fim da seção DATA");
    let cabecalho = &modelo[..inicio];
    let dados = std::str::from_utf8(&modelo[inicio..fim]).expect("texto");
    let maior = dados
        .split('#')
        .skip(1)
        .filter_map(|t| {
            t.split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse::<u64>()
                .ok()
        })
        .max()
        .unwrap_or(0);
    let mut saida = cabecalho.to_vec();
    for c in 0..copias {
        let deslocamento = (c as u64) * (maior + 1);
        let mut resto = dados;
        while let Some(p) = resto.find('#') {
            saida.extend_from_slice(&resto.as_bytes()[..p]);
            let depois = &resto[p + 1..];
            let digitos: String = depois
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect();
            if digitos.is_empty() {
                saida.push(b'#');
                resto = depois;
                continue;
            }
            let numero: u64 = digitos.parse().expect("número");
            saida.extend_from_slice(format!("#{}", numero + deslocamento).as_bytes());
            resto = &depois[digitos.len()..];
        }
        saida.extend_from_slice(resto.as_bytes());
    }
    saida.extend_from_slice(&modelo[fim..]);
    saida
}

/// Posição logo depois da linha `DATA;` (a seção de dados).
pub fn encontrar_inicio_dados(texto: &[u8]) -> Option<usize> {
    let p = texto.windows(5).position(|w| w == b"DATA;")?;
    Some(p + 5)
}
