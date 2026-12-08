//! Roupeiro em L com canto aberto (F2c-1, seções 3.4 e 7.11): a lista de corte e o DXF da
//! prateleira de canto. O projeto é o que o editor insere com o ponto de partida Roupeiro em L,
//! gravado em `tests/dados/roupeiro-em-l-canto-aberto.json` (formato 11). Esta crate não depende
//! do editor, então o teste lê o projeto gravado. Para regravá-lo (os ids mudam a cada geração):
//! `REGRAVAR_FIXTURE=1 cargo test -p editor --test cantos regravar_fixture_da_fabricacao`.
mod comum;

use std::collections::BTreeSet;
use std::path::PathBuf;

use fabricacao::{ErroExportacao, Exportacao, chave_do_aviso, exportar, perfis_de_fabrica};
use modelo::Projeto;

const DATA: &str = "2026-12-08";

fn projeto_do_roupeiro() -> Projeto {
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("dados")
        .join("roupeiro-em-l-canto-aberto.json");
    let texto = std::fs::read_to_string(&caminho).expect("o projeto gravado");
    serde_json::from_str(&texto).expect("o projeto do roupeiro em L (formato 11)")
}

/// A exportação do perfil "Fornecedor padrão" (lista e DXF). Sem erro nenhum; os avisos (a
/// furação de borda que a máquina do perfil não faz) são aceitos como a tela aceita.
fn exportacao(p: &Projeto) -> Exportacao {
    let perfil = perfis_de_fabrica().remove(2);
    match exportar(p, &perfil, DATA, &BTreeSet::new()) {
        Ok(e) => e,
        Err(ErroExportacao::Bloqueada {
            erros,
            avisos_pendentes,
        }) => {
            assert!(erros.is_empty(), "{erros:#?}");
            let aceitos = avisos_pendentes.iter().map(chave_do_aviso).collect();
            exportar(p, &perfil, DATA, &aceitos).expect("sai com os avisos aceitos")
        }
        Err(outro) => panic!("{outro}"),
    }
}

fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
}

#[test]
fn lista_do_roupeiro_em_l_tem_o_reforco_de_canto_b_e_a_prateleira_de_canto_com_a_caixa_dela() {
    let e = exportacao(&projeto_do_roupeiro());
    let lista = String::from_utf8(e.arquivos["lista.csv"].clone()).unwrap();
    let linhas: Vec<&str> = lista.lines().collect();
    // O reforço de canto de B (o que para): 2200 × 100 × 18, no lugar da lateral da ponta de canto.
    let reforco: Vec<&&str> = linhas
        .iter()
        .filter(|l| l.contains(";Reforço de canto B;"))
        .collect();
    assert_eq!(reforco.len(), 1, "{linhas:#?}");
    assert!(
        reforco[0].contains(";1;2200,0;100,0;18,0;2200,0;100,0;"),
        "{}",
        reforco[0]
    );
    // A lateral da ponta de canto de B saiu da lista.
    assert!(
        !linhas.iter().any(|l| l.contains("Lateral esquerda B")),
        "{linhas:#?}"
    );
    // As 4 prateleiras de canto de A (o que passa): 598 × 992,8 × 18, a caixa da peça no móvel.
    let prateleira: Vec<&&str> = linhas
        .iter()
        .filter(|l| l.contains(";Prateleira regulável A;4;598,0;992,8;18,0;598,0;992,8;"))
        .collect();
    assert_eq!(prateleira.len(), 1, "{linhas:#?}");
}

#[test]
fn dxf_das_prateleiras_de_canto_tem_o_contorno_e_os_dois_recortes() {
    let e = exportacao(&projeto_do_roupeiro());
    // As prateleiras com o contorno de 598 × 992,8 são as de canto de A: quatro peças, cada uma
    // com os dois recortes (x ∈ [0, 118] e x ∈ [592,8, 598], y ∈ [0, 437]) no sistema da peça.
    let mut de_canto = 0;
    for (nome, bytes) in &e.arquivos {
        if !nome.starts_with("dxf/") {
            continue;
        }
        let d = comum::leitor_dxf::ler(bytes);
        let (x0, y0, x1, y1) = d.caixa("CONTORNO");
        if !(perto((x1 - x0, y1 - y0), (598.0, 992.8))) {
            continue;
        }
        de_canto += 1;
        let recortes: Vec<Vec<(f64, f64)>> = d
            .da_camada("RECORTE")
            .iter()
            .map(|r| r.vertices.clone())
            .collect();
        assert_eq!(recortes.len(), 2, "{nome}: {recortes:?}");
        let esperados = [
            [(0.0, 0.0), (118.0, 0.0), (118.0, 437.0), (0.0, 437.0)],
            [(592.8, 0.0), (598.0, 0.0), (598.0, 437.0), (592.8, 437.0)],
        ];
        for (r, esperado) in recortes.iter().zip(esperados) {
            assert_eq!(r.len(), 4, "{nome}");
            for (p, q) in r.iter().zip(esperado) {
                assert!(perto(*p, q), "{nome}: {p:?} não é {q:?}");
            }
        }
    }
    assert_eq!(de_canto, 4, "as quatro prateleiras de canto de A");
}
