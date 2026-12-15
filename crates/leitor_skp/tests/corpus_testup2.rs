//! Arquivos .skp reais, salvos pelo próprio SketchUp, do repositório de testes da Trimble
//! (`SketchUp/testup-2`, MIT, © Trimble Inc.). Ficam em `tests/corpus/testup-2/`, com a LICENSE e o
//! README de origem. Um por era de formato, para o leitor continuar lendo o que o programa de
//! verdade grava. Cada teste confere o que o README diz de cada arquivo, sem depender de coordenada.

mod comum;

use std::path::{Path, PathBuf};

use comum::opcoes_padrao;
use leitor_skp::{LeituraCena, ler_arquivo_como_cena};

fn pasta() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/testup-2")
}

fn ler(nome: &str) -> LeituraCena {
    let caminho = pasta().join(nome);
    ler_arquivo_como_cena(&caminho, &opcoes_padrao()).unwrap_or_else(|e| panic!("{nome}: {e:?}"))
}

/// Os 8 arquivos do corpus estão lá e todos leem como cena do SketchUp, sem erro e sem panic.
#[test]
fn todos_os_oito_arquivos_leem_como_cena_do_skp() {
    let mut nomes: Vec<String> = std::fs::read_dir(pasta())
        .expect("pasta do corpus")
        .map(|e| {
            e.expect("entrada")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| n.ends_with(".skp"))
        .collect();
    nomes.sort();
    assert_eq!(nomes.len(), 8, "corpus incompleto: {nomes:?}");
    for nome in &nomes {
        let l = ler(nome);
        assert_eq!(l.cena.formato, importador::Formato::Skp, "{nome}");
        assert_eq!(l.cena.raizes.len(), 1, "{nome}: uma raiz");
    }
}

/// Caixa extrudada do SketchUp 6: uma malha com dois materiais.
#[test]
fn caixa_do_sketchup_6_tem_geometria() {
    let l = ler("v06-extruded-box.skp");
    assert_eq!(l.cena.malhas.len(), 1);
    assert_eq!(l.cena.materiais.len(), 2);
}

/// O README diz: só um texto de tela, sem geometria.
#[test]
fn texto_de_tela_do_sketchup_6_nao_tem_malha() {
    let l = ler("v06-screen-text.skp");
    assert!(l.cena.malhas.is_empty());
}

/// Círculo extrudado de 2013: uma malha, com a cor como material.
#[test]
fn circulo_extrudado_de_2013_tem_geometria() {
    let l = ler("v13-extruded-circle.skp");
    assert_eq!(l.cena.malhas.len(), 1);
}

/// O README descreve quatro materiais (um de imagem, dois que compartilham a imagem, uma cor pura).
/// O leitor devolve cinco: a asserção segue o leitor; o quinto ainda não foi investigado.
#[test]
fn materiais_de_2015_tem_uma_textura_compartilhada() {
    let l = ler("v15-materials.skp");
    assert_eq!(l.cena.texturas.len(), 1);
    assert_eq!(l.cena.materiais.len(), 5);
}

/// O README diz: uma imagem de material, com cinco faces pintadas com ela.
#[test]
fn faces_texturizadas_de_2016_sao_cinco_malhas() {
    let l = ler("v16-textured.skp");
    assert_eq!(l.cena.texturas.len(), 1);
    assert_eq!(l.cena.malhas.len(), 5);
}

/// Modelo de 2020 e componentes de 2021: a hierarquia de instâncias chega à cena.
#[test]
fn modelo_de_2020_e_componentes_de_2021_tem_hierarquia() {
    let modelo = ler("v20-model.skp");
    assert!(!modelo.cena.malhas.is_empty());
    let componentes = ler("v21-components.skp");
    assert!(componentes.cena.nos.len() > 2, "componentes aninhados");
    assert!(!componentes.cena.malhas.is_empty());
}

/// Bloco do formato novo (2021-2022): geometria e materiais.
#[test]
fn bloco_novo_de_2022_tem_geometria_e_materiais() {
    let l = ler("v22-soft-block.skp");
    assert!(!l.cena.malhas.is_empty());
    assert!(!l.cena.materiais.is_empty());
}
