//! Testes da caixa de opções (`CaixaDeOpcoes`, em `estilo.slint`). O `ComboBox` do Slint troca o
//! valor com a roda do mouse quando tem o foco, então nenhuma tela pode usá-lo. Lê os `.slint` de
//! `ui/` como texto; não abre janela.

use std::fs;
use std::path::{Path, PathBuf};

fn arquivos_slint(pasta: &Path, saida: &mut Vec<PathBuf>) {
    for entrada in fs::read_dir(pasta).expect("ler a pasta ui") {
        let caminho = entrada.expect("entrada da pasta ui").path();
        if caminho.is_dir() {
            arquivos_slint(&caminho, saida);
        } else if caminho
            .extension()
            .is_some_and(|extensao| extensao == "slint")
        {
            saida.push(caminho);
        }
    }
}

#[test]
fn nenhuma_tela_usa_o_combobox_do_slint() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut arquivos = Vec::new();
    arquivos_slint(&ui, &mut arquivos);
    assert!(
        arquivos.len() >= 6,
        "a pasta ui tem só {} arquivos .slint; o teste leu pouco",
        arquivos.len()
    );

    let mut com_caixa = 0;
    let mut achados = Vec::new();
    for arquivo in &arquivos {
        let texto = fs::read_to_string(arquivo).expect("ler arquivo .slint");
        if texto.contains("CaixaDeOpcoes") {
            com_caixa += 1;
        }
        let nome = arquivo.display();
        for (indice, linha) in texto.lines().enumerate() {
            if linha.trim_start().starts_with("//") {
                continue;
            }
            if linha.contains("ComboBox") {
                let numero = indice + 1;
                let trecho = linha.trim();
                achados.push(format!("{nome}:{numero}: {trecho}"));
            }
        }
    }

    assert!(
        achados.is_empty(),
        "tela usando o ComboBox do Slint (a roda troca o valor). Trocar por CaixaDeOpcoes:\n{}",
        achados.join("\n")
    );
    assert!(
        com_caixa >= 6,
        "só {com_caixa} arquivos .slint citam CaixaDeOpcoes; eram pelo menos 6 (estilo e as telas)"
    );
}
