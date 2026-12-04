//! Onde a configuração do usuário fica no disco e como ler e gravar.
//!
//! O pacote `editor` só conhece o *conteúdo* (texto JSON); a pasta depende do sistema e por
//! isso mora aqui, no único pacote que conhece o sistema operacional. Sem crate extra: as
//! variáveis de ambiente `APPDATA` (Windows), `XDG_CONFIG_HOME` e `HOME` (Linux e macOS).

use std::path::{Path, PathBuf};

use editor::Configuracao;

/// Nome da pasta do programa dentro da pasta de configuração do usuário.
pub const PASTA_DO_PROGRAMA: &str = "AxiordosArq";
/// Nome do arquivo de configuração.
pub const ARQUIVO: &str = "configuracao.json";

/// Em que família de sistema a pasta é procurada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sistema {
    Windows,
    MacOs,
    Outro,
}

impl Sistema {
    /// O sistema para o qual o programa foi compilado.
    pub const fn atual() -> Self {
        if cfg!(windows) {
            Sistema::Windows
        } else if cfg!(target_os = "macos") {
            Sistema::MacOs
        } else {
            Sistema::Outro
        }
    }
}

/// A pasta de configuração do programa, a partir de uma função que lê variáveis de ambiente
/// (injetada para poder testar). Variável vazia vale como ausente.
pub fn pasta_a_partir_do_ambiente(
    sistema: Sistema,
    ambiente: impl Fn(&str) -> Option<String>,
) -> Option<PathBuf> {
    let ler = |nome: &str| {
        ambiente(nome)
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
    };
    let base = match sistema {
        Sistema::Windows => ler("APPDATA"),
        Sistema::MacOs => ler("HOME").map(|h| h.join("Library").join("Application Support")),
        Sistema::Outro => ler("XDG_CONFIG_HOME").or_else(|| ler("HOME").map(|h| h.join(".config"))),
    }?;
    Some(base.join(PASTA_DO_PROGRAMA))
}

/// A pasta de configuração deste usuário neste sistema.
pub fn pasta_de_configuracao() -> Option<PathBuf> {
    pasta_a_partir_do_ambiente(Sistema::atual(), |n| std::env::var(n).ok())
}

/// O caminho completo do arquivo de configuração.
pub fn caminho_do_arquivo() -> Option<PathBuf> {
    pasta_de_configuracao().map(|p| p.join(ARQUIVO))
}

/// Lê a configuração. Arquivo ausente, ilegível ou quebrado dá a primeira abertura (a pessoa
/// escolhe de novo). Nada é apagado na leitura, mas um arquivo quebrado é sobrescrito quando a
/// pessoa escolher o esquema.
pub fn carregar(caminho: Option<&Path>) -> Configuracao {
    caminho
        .and_then(|c| std::fs::read_to_string(c).ok())
        .and_then(|t| Configuracao::de_texto(&t).ok())
        .unwrap_or_else(Configuracao::primeira_abertura)
}

/// Grava a configuração (cria a pasta; escreve num arquivo temporário e renomeia, para não
/// deixar o arquivo pela metade).
pub fn gravar(caminho: &Path, configuracao: &Configuracao) -> std::io::Result<()> {
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    let temporario = caminho.with_extension("json.tmp");
    std::fs::write(&temporario, configuracao.para_texto())?;
    std::fs::rename(&temporario, caminho)
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::EsquemaMouse;
    use std::collections::HashMap;

    fn amb(pares: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pares
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |n| m.get(n).cloned()
    }

    #[test]
    fn windows_usa_appdata() {
        let p = pasta_a_partir_do_ambiente(
            Sistema::Windows,
            amb(&[("APPDATA", "C:\\Users\\a\\AppData\\Roaming")]),
        );
        assert_eq!(
            p,
            Some(PathBuf::from("C:\\Users\\a\\AppData\\Roaming").join(PASTA_DO_PROGRAMA))
        );
        assert_eq!(
            pasta_a_partir_do_ambiente(Sistema::Windows, amb(&[("HOME", "/h")])),
            None
        );
    }

    #[test]
    fn linux_prefere_xdg_config_home_e_cai_no_home() {
        let p = pasta_a_partir_do_ambiente(
            Sistema::Outro,
            amb(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")]),
        );
        assert_eq!(p, Some(PathBuf::from("/x").join(PASTA_DO_PROGRAMA)));
        let p = pasta_a_partir_do_ambiente(Sistema::Outro, amb(&[("HOME", "/h")]));
        assert_eq!(p, Some(PathBuf::from("/h/.config").join(PASTA_DO_PROGRAMA)));
        assert_eq!(pasta_a_partir_do_ambiente(Sistema::Outro, amb(&[])), None);
    }

    #[test]
    fn variavel_vazia_vale_como_ausente() {
        let p = pasta_a_partir_do_ambiente(
            Sistema::Outro,
            amb(&[("XDG_CONFIG_HOME", "  "), ("HOME", "/h")]),
        );
        assert_eq!(p, Some(PathBuf::from("/h/.config").join(PASTA_DO_PROGRAMA)));
    }

    #[test]
    fn macos_usa_application_support() {
        let p = pasta_a_partir_do_ambiente(Sistema::MacOs, amb(&[("HOME", "/Users/a")]));
        assert_eq!(
            p,
            Some(PathBuf::from("/Users/a/Library/Application Support").join(PASTA_DO_PROGRAMA))
        );
    }

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-teste-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn gravar_e_carregar_fazem_ida_e_volta() {
        let pasta = pasta_temporaria("ida-e-volta");
        let caminho = pasta.join("sub").join(ARQUIVO);
        let mut c = Configuracao::primeira_abertura();
        c.escolher_esquema(EsquemaMouse::Promob);
        gravar(&caminho, &c).unwrap();
        assert_eq!(carregar(Some(&caminho)), c);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn arquivo_ausente_ou_quebrado_e_primeira_abertura() {
        let pasta = pasta_temporaria("quebrado");
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join(ARQUIVO);
        assert!(carregar(Some(&caminho)).e_primeira_abertura());
        std::fs::write(&caminho, "isto não é json").unwrap();
        assert!(carregar(Some(&caminho)).e_primeira_abertura());
        assert!(carregar(None).e_primeira_abertura());
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
