//! O céu do modo Realista guardado no projeto (PR 4 do acervo): trocar o céu, ou o giro, é uma edição do
//! projeto com um passo de desfazer, como os dados gerais. Quem aplica o céu ao Realista e carrega o
//! HDR do acervo é o app; aqui só vai o que o projeto guarda.

use modelo::CeuDoProjeto;

use super::Sessao;
use crate::movel::ErroEdicao;

impl Sessao {
    /// O céu do Realista que o projeto guarda, se escolheu um (`None`: o padrão do programa).
    pub fn ceu_realista(&self) -> Option<&CeuDoProjeto> {
        self.projeto.meta().ceu_realista.as_ref()
    }

    /// Grava o céu do Realista no projeto num passo de desfazer. Se o céu já é este, não faz nada (não
    /// entra no histórico). Recusa sem mudar nada se o projeto está só para leitura, ou se o modelo
    /// recusa o valor (giro fora de [0, 360), id vazio ou grande demais).
    pub fn definir_ceu_realista(&mut self, ceu: Option<CeuDoProjeto>) -> Result<(), ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        if self.projeto.meta().ceu_realista == ceu {
            return Ok(());
        }
        let ((), registro) = self
            .projeto
            .transacao("Céu do Realista", move |tx| {
                tx.alterar_meta(|m| m.ceu_realista = ceu);
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        Ok(())
    }
}
