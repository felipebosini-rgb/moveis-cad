//! Arquivos .skp reais (só com `LEITOR_SKP_REAIS=<pasta>`; sem a variável o teste avisa e passa).
//!
//! Mesma medição dos fixtures, com um cuidado a mais: os arquivos são de clientes ou de usuários. Por isso
//! a saída é anônima (`real-001`, `real-002`...), nenhum nome de arquivo, camada, texto ou coordenada sai
//! daqui, e os erros aparecem só como categoria. O relatório vai para `LEITOR_SKP_RELATORIO`, se definida.
//! Os arquivos reais ficam só na pasta indicada: nunca são copiados para o repositório.

mod comum;

use std::path::Path;

use comum::listar_skp;
use comum::medicao::{gravar, markdown, medir};
use comum::opcoes_padrao;

#[test]
fn arquivos_reais_relatorio_anonimo() {
    let Some(pasta) = std::env::var_os("LEITOR_SKP_REAIS") else {
        eprintln!("aviso: LEITOR_SKP_REAIS não definida; relatório dos arquivos reais pulado");
        return;
    };
    let arquivos = listar_skp(Path::new(&pasta));
    eprintln!("arquivos reais encontrados: {}", arquivos.len());
    // A variável foi pedida de propósito: pasta sem .skp é erro de configuração, não um teste verde.
    assert!(
        !arquivos.is_empty(),
        "LEITOR_SKP_REAIS aponta para uma pasta sem arquivos .skp: nenhuma leitura real foi feita. \
         Coloque os arquivos na pasta ou tire a variável para pular esta bateria."
    );

    let opcoes = opcoes_padrao();
    let linhas: Vec<_> = arquivos
        .iter()
        .enumerate()
        .map(|(i, caminho)| medir(caminho, format!("real-{:03}", i + 1), &opcoes))
        .collect();

    let texto = markdown("Relatório dos arquivos reais (anônimo)", &linhas);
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
