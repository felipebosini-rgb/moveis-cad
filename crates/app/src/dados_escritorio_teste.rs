//! Testes do painel "Dados do escritório" (PR 9b, item 2) sem a janela: os dados vão para a
//! configuração pela sessão (com os espaços tirados) e voltam do disco iguais.

use editor::{DadosDoEscritorio, Sessao};
use modelo::Projeto;

use crate::configuracao_disco;

fn pasta_temporaria(nome: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("axiordos-9b-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    p
}

#[test]
fn dados_do_escritorio_vao_ao_disco_aparados_e_voltam_iguais() {
    let pasta = pasta_temporaria("disco");
    let caminho = pasta.join(configuracao_disco::ARQUIVO);
    let mut sessao = Sessao::com_projeto(Projeto::novo("Obra"));
    let digitados = DadosDoEscritorio {
        nome: "  Atelier Exemplo ".into(),
        arquiteto: "Ana Exemplo".into(),
        registro: "CAU A12345-6".into(),
        telefone: "".into(),
        email: "contato@exemplo.test ".into(),
        site: "exemplo.test".into(),
        logotipo: "".into(),
    };
    let configuracao = sessao.escolher_dados_do_escritorio(digitados).clone();
    configuracao_disco::gravar(&caminho, &configuracao).expect("gravar");

    let lida = configuracao_disco::carregar(Some(&caminho));
    let esperado = DadosDoEscritorio {
        nome: "Atelier Exemplo".into(),
        arquiteto: "Ana Exemplo".into(),
        registro: "CAU A12345-6".into(),
        telefone: "".into(),
        email: "contato@exemplo.test".into(),
        site: "exemplo.test".into(),
        logotipo: "".into(),
    };
    assert_eq!(lida.dados_do_escritorio(), &esperado);
    assert!(
        lida.e_primeira_abertura(),
        "os dados do escritório não escolhem o esquema de mouse"
    );
    let _ = std::fs::remove_dir_all(&pasta);
}
