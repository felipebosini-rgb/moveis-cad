//! Cola da tela de exportação com o disco: onde ficam os perfis da empresa.
//!
//! A lógica (catálogo de perfis e sessão de exportação) mora no pacote `fabricacao`; aqui só se
//! decide a pasta, dentro da pasta de configuração do usuário (a mesma de `configuracao_disco`).

use std::path::{Path, PathBuf};

use fabricacao::perfis_da_empresa::CatalogoDePerfis;

use crate::configuracao_disco;

/// Nome da subpasta dos perfis da empresa, dentro da pasta de configuração.
pub const SUBPASTA_DOS_PERFIS: &str = "perfis";

/// A pasta dos perfis da empresa dentro de uma pasta de configuração.
pub fn pasta_dos_perfis_em(pasta_de_configuracao: &Path) -> PathBuf {
    pasta_de_configuracao.join(SUBPASTA_DOS_PERFIS)
}

/// A pasta dos perfis da empresa deste usuário (`<configuração>/perfis`). `None` quando o sistema
/// não diz onde fica a configuração: a tela usa só os perfis de fábrica.
pub fn pasta_dos_perfis_da_empresa() -> Option<PathBuf> {
    configuracao_disco::pasta_de_configuracao().map(|p| pasta_dos_perfis_em(&p))
}

/// Carrega o catálogo (fábrica + empresa). Sem pasta de configuração, só os de fábrica.
pub fn carregar_catalogo() -> CatalogoDePerfis {
    match pasta_dos_perfis_da_empresa() {
        Some(pasta) => CatalogoDePerfis::carregar_de(&pasta),
        None => CatalogoDePerfis::novo(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use configuracao_disco::{Sistema, pasta_a_partir_do_ambiente};

    #[test]
    fn a_pasta_dos_perfis_fica_dentro_da_pasta_de_configuracao() {
        let config = pasta_a_partir_do_ambiente(Sistema::Outro, |n| {
            (n == "XDG_CONFIG_HOME").then(|| "/x".to_owned())
        })
        .expect("pasta");
        let perfis = pasta_dos_perfis_em(&config);
        assert!(perfis.starts_with(&config));
        assert_eq!(perfis.file_name().and_then(|n| n.to_str()), Some("perfis"));
    }

    #[test]
    fn catalogo_grava_e_carrega_na_pasta_dos_perfis() {
        let raiz = std::env::temp_dir().join(format!("axiordos-exp-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut c = CatalogoDePerfis::novo();
        let origem = c.fabrica()[0].identificacao.nome.clone();
        c.duplicar(&origem, "Minha serraria").expect("duplica");
        c.gravar_em(&pasta).expect("grava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa().len(), 1);
        assert!(lido.problemas().is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
