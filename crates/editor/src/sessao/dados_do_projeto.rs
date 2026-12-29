//! Dados gerais da obra para o carimbo (PR 9b, item 3): nome, cliente, endereço e responsável técnico.
//! São os campos que `Meta` já tem (`nome`, `cliente`, `endereco`, `responsavel`); a tela "Dados do
//! projeto" os edita por aqui, numa transação (um passo de desfazer). A fase do projeto não tem campo no
//! modelo: fica para uma decisão de formato (ver o relatório do PR 9b).

use crate::sessao::Sessao;

/// Os dados da obra como a tela os mostra e grava. Campo vazio é "não preenchido" (vira `None` no
/// projeto), e os espaços das pontas são tirados.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DadosDoProjeto {
    pub nome: String,
    pub cliente: String,
    pub endereco: String,
    pub responsavel: String,
}

/// `None` para o campo vazio (depois de tirar os espaços das pontas); senão o texto aparado.
fn opcional(texto: &str) -> Option<String> {
    let t = texto.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

impl Sessao {
    /// Os dados da obra do projeto aberto, como a tela os mostra.
    pub fn dados_do_projeto(&self) -> DadosDoProjeto {
        let meta = self.projeto.meta();
        DadosDoProjeto {
            nome: meta.nome.clone(),
            cliente: meta.cliente.clone().unwrap_or_default(),
            endereco: meta.endereco.clone().unwrap_or_default(),
            responsavel: meta.responsavel.clone().unwrap_or_default(),
        }
    }

    /// Grava os dados da obra numa transação. O nome é obrigatório (é o nome do projeto); os demais
    /// campos vazios ficam como não preenchidos.
    pub fn editar_dados_do_projeto(&mut self, dados: DadosDoProjeto) -> Result<(), String> {
        if self.somente_leitura {
            return Err("O projeto está aberto somente para leitura.".to_owned());
        }
        let nome = dados.nome.trim().to_owned();
        if nome.is_empty() {
            return Err("O projeto precisa de um nome.".to_owned());
        }
        let cliente = opcional(&dados.cliente);
        let endereco = opcional(&dados.endereco);
        let responsavel = opcional(&dados.responsavel);
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Dados do projeto", |tx| {
                tx.alterar_meta(|m| {
                    m.nome = nome;
                    m.cliente = cliente;
                    m.endereco = endereco;
                    m.responsavel = responsavel;
                });
                Ok(())
            })
        })?;
        self.mensagem = "Dados do projeto salvos.".into();
        Ok(())
    }

    /// Liga ou desliga "Dados e TV em folha própria" do caderno, numa transação de desfazer. Valor
    /// igual não cria passo; com o projeto somente de leitura, recusa.
    pub fn definir_dados_e_tv_em_folha_propria(&mut self, ligada: bool) -> Result<(), String> {
        if self.somente_leitura {
            return Err("O projeto está aberto somente para leitura.".to_owned());
        }
        if self.projeto.meta().dados_e_tv_em_folha_propria == ligada {
            return Ok(());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Dados e TV em folha própria", |tx| {
                tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = ligada);
                Ok(())
            })
        })?;
        self.mensagem = if ligada {
            "Dados e TV em folha própria."
        } else {
            "Dados e TV junto com a Força."
        }
        .into();
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::Projeto;

    fn sessao() -> Sessao {
        Sessao::com_projeto(Projeto::novo("Casa"))
    }

    #[test]
    fn editar_grava_na_meta_aparado_e_vazio_vira_none() {
        let mut s = sessao();
        s.editar_dados_do_projeto(DadosDoProjeto {
            nome: "  Casa Exemplo ".into(),
            cliente: " Família Exemplo".into(),
            endereco: "Rua Teste, 10".into(),
            responsavel: "   ".into(),
        })
        .expect("gravar");
        let meta = s.projeto().meta();
        assert_eq!(meta.nome, "Casa Exemplo");
        assert_eq!(meta.cliente.as_deref(), Some("Família Exemplo"));
        assert_eq!(meta.endereco.as_deref(), Some("Rua Teste, 10"));
        assert_eq!(meta.responsavel, None, "vazio não vira texto");
        assert_eq!(s.dados_do_projeto().responsavel, "");
    }

    #[test]
    fn nome_vazio_e_recusado_e_nada_muda() {
        let mut s = sessao();
        let antes = s.dados_do_projeto();
        let erro = s
            .editar_dados_do_projeto(DadosDoProjeto {
                nome: "  ".into(),
                cliente: "Outro".into(),
                ..DadosDoProjeto::default()
            })
            .unwrap_err();
        assert!(erro.contains("nome"), "{erro}");
        assert_eq!(s.dados_do_projeto(), antes);
    }

    #[test]
    fn somente_leitura_recusa() {
        let mut s = sessao();
        s.definir_somente_leitura(true);
        assert!(
            s.editar_dados_do_projeto(DadosDoProjeto {
                nome: "Casa".into(),
                ..DadosDoProjeto::default()
            })
            .is_err()
        );
    }

    #[test]
    fn a_edicao_entra_no_desfazer() {
        let mut s = sessao();
        s.editar_dados_do_projeto(DadosDoProjeto {
            nome: "Casa".into(),
            cliente: "Cliente X".into(),
            ..DadosDoProjeto::default()
        })
        .expect("gravar");
        assert!(s.projeto().meta().cliente.is_some());
        assert!(s.desfazer().is_some(), "a edição é um passo de desfazer");
        assert_eq!(s.projeto().meta().cliente, None);
    }
}
