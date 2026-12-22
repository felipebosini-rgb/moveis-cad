//! Desenho no modo de edição do modelo livre (PR 2B, parte B): a gravação de cada ação como um passo de desfazer e as
//! ferramentas de linha, retângulo, círculo e borracha por cima dela. A conta da geometria é do `modelo_livre`
//! (`desenho`); a tela só mostra o que a sessão decide aqui.
//!
//! **Gravação.** Cada ação lê a geometria do objeto, põe o `ModeloLivre` para operar, e grava o resultado num passo
//! ("Desenhar linha", "Apagar do modelo livre", ...). Se o `ModeloLivre` não mudou, não há passo. A alteração entra no
//! diário como `DiferencaModeloLivre` (só o que mudou) e o teto do arquivo é conferido antes.

use modelo::{GeometriaLivre, Id, ObjetoLivre};
use modelo_livre::{ErroLivre, ModeloLivre, de_geometria, para_geometria};

use super::Sessao;

/// Prazo de uma ação de desenho no núcleo (segundos). Passou disso, a ação é recusada e o modelo fica como estava.
pub(crate) const PRAZO_DA_ACAO: std::time::Duration = std::time::Duration::from_secs(5);

/// Por que a gravação de uma ação de desenho não aconteceu. O projeto não muda em nenhum dos casos.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroDesenhoLivre {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// O modelo livre não está no projeto.
    Inexistente,
    /// A geometria não abre ou o núcleo recusou a ação: a frase vai para quem usa.
    Recusado(String),
    /// O projeto recusou a gravação (o diário, o teto do arquivo ou outra regra do projeto).
    Projeto(String),
}

impl std::fmt::Display for ErroDesenhoLivre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDesenhoLivre::SomenteLeitura => {
                write!(
                    f,
                    "O projeto está aberto só para leitura: nada foi desenhado."
                )
            }
            ErroDesenhoLivre::Inexistente => {
                write!(f, "O modelo livre não está no projeto: nada foi desenhado.")
            }
            ErroDesenhoLivre::Recusado(motivo) => write!(f, "{motivo}"),
            ErroDesenhoLivre::Projeto(motivo) => write!(f, "{motivo}"),
        }
    }
}

impl Sessao {
    /// O `ModeloLivre` da geometria que está no projeto para `objeto`. `None` se o objeto não existe ou não abre.
    pub(crate) fn modelo_livre_do_projeto(&self, objeto: Id<ObjetoLivre>) -> Option<ModeloLivre> {
        let geometria = &self.projeto.modelos_livres().obter(objeto)?.geometria;
        de_geometria(geometria).ok().map(|(m, _)| m)
    }

    /// Grava uma ação de desenho: `operar` mexe no `ModeloLivre` (a porta do núcleo confere e desfaz sozinha se
    /// recusar) e, se a geometria mudou, o resultado entra no projeto como um passo com `nome`. `operar` devolve o que
    /// a ação deixou. Sem mudança, não há passo nem versão nova do projeto. O texto do erro é para quem usa.
    pub(crate) fn gravar_acao_livre<T>(
        &mut self,
        objeto: Id<ObjetoLivre>,
        nome: &str,
        operar: impl FnOnce(&mut ModeloLivre) -> Result<(T, bool), ErroLivre>,
    ) -> Result<Option<T>, ErroDesenhoLivre> {
        if self.somente_leitura {
            return Err(ErroDesenhoLivre::SomenteLeitura);
        }
        let Some(mut modelo) = self.modelo_livre_do_projeto(objeto) else {
            return Err(ErroDesenhoLivre::Inexistente);
        };
        let (resultado, mudou) =
            operar(&mut modelo).map_err(|erro| ErroDesenhoLivre::Recusado(erro.to_string()))?;
        if !mudou {
            return Ok(None);
        }
        let nova =
            para_geometria(&modelo).map_err(|erro| ErroDesenhoLivre::Recusado(erro.to_string()))?;
        self.gravar_geometria_livre(objeto, nova, nome)?;
        Ok(Some(resultado))
    }

    /// Troca a geometria do objeto no projeto num passo de desfazer com `nome`. Só o diário da transação
    /// (`DiferencaModeloLivre`), sem copiar o objeto. Depois da gravação, a malha em cache e a escolha se põem em dia.
    pub(crate) fn gravar_geometria_livre(
        &mut self,
        objeto: Id<ObjetoLivre>,
        nova: GeometriaLivre,
        nome: &str,
    ) -> Result<(), ErroDesenhoLivre> {
        let (_, registro) = self
            .projeto
            .transacao(nome, |tx| {
                tx.alterar(objeto, |o: &mut ObjetoLivre| o.geometria = nova)
            })
            .map_err(|erro| ErroDesenhoLivre::Projeto(erro.to_string()))?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.atualizar_malhas_livres();
        self.sincronizar_edicao_livre();
        Ok(())
    }

    /// Esvazia o modelo livre (sem nenhuma aresta, face ou instância) num passo com o nome dado. Usado pelos testes e
    /// pela borracha quando apaga tudo.
    #[cfg(test)]
    pub(crate) fn esvaziar_modelo_livre_para_teste(&mut self, objeto: Id<ObjetoLivre>) {
        let vazia = para_geometria(&ModeloLivre::novo()).expect("modelo vazio");
        self.gravar_geometria_livre(objeto, vazia, "Teste")
            .expect("gravar vazio");
    }
}

#[cfg(test)]
mod testes {
    use crate::{Ferramenta, Sessao};

    fn sessao_com_caixa() -> (Sessao, modelo::Id<modelo::ObjetoLivre>) {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        (s, id)
    }

    #[test]
    fn ferramenta_de_desenho_fora_do_modo_nao_troca_e_avisa() {
        let (mut s, _) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Linha);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert_eq!(
            s.status(),
            "Entre num modelo livre (duplo clique) para desenhar."
        );
    }

    #[test]
    fn ferramenta_de_desenho_no_modo_troca_e_sair_volta_a_selecionar() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Retangulo);
        assert_eq!(s.ferramenta(), Ferramenta::Retangulo);
        s.fechar_modo();
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Selecionar,
            "fechar o modo volta a Selecionar"
        );
        assert!(s.editando_livre().is_none());
    }

    #[test]
    fn somente_leitura_nao_deixa_entrar_na_ferramenta_de_desenho() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_somente_leitura(true);
        s.definir_ferramenta(Ferramenta::Linha);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert!(s.status().contains("só para leitura"), "{}", s.status());
    }

    #[test]
    fn sair_com_modelo_vazio_tira_o_objeto_num_passo() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        let versao = s.versao_do_projeto();
        s.sair_da_edicao_livre();
        assert!(
            s.projeto().modelos_livres().obter(id).is_none(),
            "o vazio sai"
        );
        assert!(s.editando_livre().is_none());
        assert!(
            s.versao_do_projeto() > versao,
            "a saída é uma mudança do projeto"
        );
    }

    #[test]
    fn sair_com_modelo_com_geometria_nao_tira_nada() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.sair_da_edicao_livre();
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn fechar_o_modo_com_modelo_vazio_nao_tira_nada() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        s.fechar_modo();
        assert!(
            s.projeto().modelos_livres().obter(id).is_some(),
            "abrir ou fechar projeto não tira o objeto"
        );
    }

    #[test]
    fn somente_leitura_nao_tira_o_vazio_ao_sair() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        s.definir_somente_leitura(true);
        s.sair_da_edicao_livre();
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn entrar_em_outro_objeto_sai_do_primeiro_e_tira_o_vazio() {
        let (mut s, primeiro) = sessao_com_caixa();
        s.entrar_na_edicao_livre(primeiro).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(primeiro);
        let segundo = s.inserir_modelo_livre().expect("segundo");
        s.entrar_na_edicao_livre(segundo)
            .expect("entrar no segundo");
        assert_eq!(s.editando_livre(), Some(segundo));
        assert!(s.projeto().modelos_livres().obter(primeiro).is_none());
    }
}
