//! Gera as fixtures do navegador (`crates/web/testes/dados`): a obra de exemplo do editor com os
//! móveis e a mesma obra sem móveis, gravadas em `.axarq` pelo próprio motor. É `#[ignore]`: não
//! roda no `cargo test` normal, só quando se quer refazer os arquivos.
//!
//! Uso: `cargo test -p editor --test fixture_web -- --ignored`

use std::path::PathBuf;
use std::sync::Arc;

use arquivo::{ArmazenamentoMemoria, DocumentoLocal, RelogioSistema};
use editor::exemplo::projeto_de_exemplo_com_obra;

#[test]
#[ignore = "gera as fixtures do navegador (crates/web/testes/dados); rodar à mão"]
fn gera_fixtures_do_navegador() {
    let pasta = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web/testes/dados");
    std::fs::create_dir_all(&pasta).expect("criar a pasta das fixtures");

    let com_moveis = projeto_de_exemplo_com_obra();
    let mut sem_moveis = com_moveis.clone();
    let moveis: Vec<_> = sem_moveis.moveis().iter().map(|(id, _)| id).collect();
    sem_moveis
        .transacao("Tirar os móveis da obra", |tx| {
            for movel in moveis {
                tx.remover_movel_em_cascata(movel)?;
            }
            Ok(())
        })
        .expect("tirar os móveis");

    for (nome, projeto) in [
        ("obra-com-moveis.axarq", &com_moveis),
        ("obra-sem-moveis.axarq", &sem_moveis),
    ] {
        let documento = DocumentoLocal::novo(
            ArmazenamentoMemoria::default(),
            "obra",
            projeto,
            Arc::new(RelogioSistema),
        )
        .expect("criar o documento em memória");
        let bytes = documento.exportar(projeto).expect("gravar o .axarq");
        std::fs::write(pasta.join(nome), bytes).expect("escrever a fixture");
    }
}
