//! O resumo do projeto que a tela inicial mostra depois de abrir o `.axarq`: nome, versão do
//! formato e quantos níveis, paredes, aberturas, cômodos e móveis ele tem. Sem web_sys.

use modelo::Projeto;

/// Os números e o nome de um projeto, já prontos para mostrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumo {
    pub nome: String,
    pub versao_formato: u32,
    pub niveis: usize,
    pub paredes: usize,
    pub aberturas: usize,
    pub comodos: usize,
    pub moveis: usize,
}

impl Resumo {
    /// O resumo do projeto aberto.
    pub fn de(projeto: &Projeto) -> Resumo {
        Resumo {
            nome: projeto.meta().nome.trim().to_owned(),
            versao_formato: projeto.meta().versao_formato,
            niveis: projeto.niveis().len(),
            paredes: projeto.paredes().len(),
            aberturas: projeto.aberturas().len(),
            comodos: projeto.comodos().len(),
            moveis: projeto.moveis().len(),
        }
    }

    /// As linhas da tela, na ordem de leitura: (rótulo, valor).
    pub fn linhas(&self) -> Vec<(&'static str, String)> {
        let nome = if self.nome.is_empty() {
            "(sem nome)".to_owned()
        } else {
            self.nome.clone()
        };
        vec![
            ("Projeto", nome),
            ("Versão do formato", self.versao_formato.to_string()),
            ("Níveis", self.niveis.to_string()),
            ("Paredes", self.paredes.to_string()),
            ("Aberturas", self.aberturas.to_string()),
            ("Cômodos", self.comodos.to_string()),
            ("Móveis", self.moveis.to_string()),
        ]
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn projeto_vazio_tem_zeros_e_nome_sem_nome() {
        let projeto = Projeto::novo("");
        let resumo = Resumo::de(&projeto);
        assert_eq!(resumo.paredes, 0);
        assert_eq!(resumo.moveis, 0);
        let linhas = resumo.linhas();
        assert_eq!(linhas[0], ("Projeto", "(sem nome)".to_owned()));
        assert_eq!(linhas[3], ("Paredes", "0".to_owned()));
    }

    #[test]
    fn nome_vem_sem_espacos_nas_bordas() {
        let projeto = Projeto::novo("  Cozinha Silva  ");
        let resumo = Resumo::de(&projeto);
        assert_eq!(resumo.nome, "Cozinha Silva");
        assert_eq!(resumo.linhas()[0].1, "Cozinha Silva");
    }

    #[test]
    fn linhas_seguem_a_ordem_da_tela() {
        let resumo = Resumo {
            nome: "P".into(),
            versao_formato: 22,
            niveis: 2,
            paredes: 3,
            aberturas: 4,
            comodos: 5,
            moveis: 6,
        };
        let rotulos: Vec<&str> = resumo.linhas().iter().map(|(r, _)| *r).collect();
        assert_eq!(
            rotulos,
            [
                "Projeto",
                "Versão do formato",
                "Níveis",
                "Paredes",
                "Aberturas",
                "Cômodos",
                "Móveis"
            ]
        );
        assert_eq!(resumo.linhas()[1].1, "22");
    }
}
