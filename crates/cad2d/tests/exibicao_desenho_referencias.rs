//! O `Desenho` dos DXF de referência na tolerância padrão (revisão do PR 32, segunda passada,
//! achado N2): nenhum desenho normal do AutoCAD pode ser cortado pelos tetos. Antes, cada letra
//! virava cerca de 600 triângulos com tolerância 0,01 e o cad7, o cad8 e o cad10 passavam do teto
//! de 1 milhão de segmentos e triângulos ("Desenho cortado").

use std::path::{Path, PathBuf};

use cad2d::exibicao::{Desenho, Exibicao, OpcoesExibicao, TETO_DE_SAIDA};
use cad2d::ler_dxf;

/// Todos os `.dxf` de `tests/dxf`, inclusive os da subpasta `casos`.
fn arquivos(pasta: &Path, saida: &mut Vec<PathBuf>) {
    let Ok(lista) = std::fs::read_dir(pasta) else {
        return;
    };
    for e in lista.flatten() {
        let p = e.path();
        if p.is_dir() {
            arquivos(&p, saida);
        } else if p.extension().is_some_and(|x| x == "dxf") {
            saida.push(p);
        }
    }
    saida.sort();
}

/// Avisos que dizem que algo foi cortado, simplificado ou deixou de ser desenhado por teto.
fn aviso_de_teto(a: &str) -> bool {
    ["cortad", "teto", "demais", "menos lados"]
        .iter()
        .any(|p| a.contains(p))
}

#[test]
fn desenho_de_todos_os_dxf_de_referencia_sai_inteiro() {
    let mut todos = Vec::new();
    arquivos(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/dxf"),
        &mut todos,
    );
    assert!(todos.len() >= 50, "poucos arquivos: {}", todos.len());
    let opcoes = OpcoesExibicao::default();
    let (mut montados, mut maior) = (0usize, 0usize);
    let mut problemas: Vec<String> = Vec::new();
    for caminho in &todos {
        let nome = caminho
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let Ok(bytes) = std::fs::read(caminho) else {
            problemas.push(format!("{nome}: não leu"));
            continue;
        };
        // Arquivos que a leitura recusa de propósito (casos de erro) não têm desenho.
        let Ok(leitura) = ler_dxf(&bytes) else {
            continue;
        };
        let d = leitura.documento;
        let mut exibicoes = vec![Exibicao::montar(&d, &opcoes)];
        for f in &d.folhas {
            exibicoes.push(Exibicao::montar_folha(&d, f, &opcoes));
        }
        for x in exibicoes {
            let desenho = Desenho::montar(&x, opcoes.tolerancia_mm);
            montados += 1;
            maior = maior.max(desenho.segmentos.len() + desenho.triangulos.len());
            for a in x.avisos.iter().chain(&desenho.avisos) {
                if aviso_de_teto(a) {
                    problemas.push(format!("{nome}: {a}"));
                }
            }
        }
    }
    assert!(montados >= 50, "poucos desenhos: {montados}");
    assert!(
        problemas.is_empty(),
        "desenhos cortados ou com aviso de teto:\n{}",
        problemas.join("\n")
    );
    // Folga: o maior desenho de referência (cad8, cerca de 500 mil) fica a 60% do teto, no máximo.
    assert!(
        maior * 10 <= TETO_DE_SAIDA * 6,
        "maior desenho: {maior} (teto {TETO_DE_SAIDA})"
    );
}
