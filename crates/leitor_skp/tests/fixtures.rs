//! Bateria com os fixtures da OpenSKP (só com `OPENSKP_FIXTURES=<pasta>`; sem a variável o teste avisa
//! e passa). Lê cada .skp da pasta (só o primeiro nível, sem busca recursiva), como cena do importador,
//! e gera o relatório em Markdown no caminho de `LEITOR_SKP_RELATORIO`, se a variável estiver definida.
//!
//! Propriedade: toda leitura termina com `Ok` ou com um `Erro` (sem panic que escape), e nenhuma leitura
//! cai em `FalhaInterna` (panic capturado), que seria defeito a investigar.

mod comum;

use std::path::Path;

use comum::medicao::{gravar, markdown, medir};
use comum::{listar_skp, opcoes_padrao};

#[test]
fn fixtures_da_openskp() {
    let Some(pasta) = std::env::var_os("OPENSKP_FIXTURES") else {
        eprintln!("aviso: OPENSKP_FIXTURES não definida; bateria de fixtures da OpenSKP pulada");
        return;
    };
    let arquivos = listar_skp(Path::new(&pasta));
    assert!(!arquivos.is_empty(), "nenhum .skp em OPENSKP_FIXTURES");

    let opcoes = opcoes_padrao();
    let linhas: Vec<_> = arquivos
        .iter()
        .map(|caminho| {
            let nome = caminho
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            medir(caminho, nome, &opcoes)
        })
        .collect();

    let texto = markdown("Relatório dos fixtures da OpenSKP", &linhas);
    if let Some(destino) = std::env::var_os("LEITOR_SKP_RELATORIO") {
        gravar(Path::new(&destino), &texto);
    }
    eprintln!("{texto}");

    let panicos: Vec<&str> = linhas
        .iter()
        .filter(|l| l.resultado == "falha interna (panic)")
        .map(|l| l.nome.as_str())
        .collect();
    assert!(
        panicos.is_empty(),
        "leituras que deram panic (pego pela proteção): {panicos:?}"
    );
}
