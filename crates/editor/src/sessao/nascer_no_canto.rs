//! O primeiro móvel do cômodo nasce encostado por dentro no canto mais perto (contrato D1). Antes,
//! ele nascia em (0, 0), no eixo da parede: metade dentro dela e fora da elevação. A conta do canto
//! é a de [`Sessao::encaixes_no_canto`]; aqui se escolhe o canto e se grava a posição no mesmo passo
//! de desfazer da inserção, "Inserir <nome>".

use catalogo::CatalogoDaEmpresa;
use modelo::{Fase, Id, Medida, Movel};

use super::Sessao;
use crate::movel::{ErroEdicao, PedidoDeInsercao, ResultadoDaEdicao};

impl Sessao {
    /// Insere um móvel como [`Sessao::inserir_movel_com_medidas`] e, se ele é o primeiro do ambiente,
    /// leva-o ao canto mais perto. Um passo só de desfazer, "Inserir <nome>". Não leva ao canto se: já
    /// há outro móvel no ambiente; o ambiente não tem parede; nenhum canto serve (com avisos, ou com
    /// parede marcada para demolir). Nesses casos, o móvel fica onde a inserção de hoje o põe.
    pub fn inserir_primeiro_no_canto(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
    ) -> Result<(Id<Movel>, ResultadoDaEdicao), ErroEdicao> {
        self.sair_do_modo_antes_de_agir();
        self.passo_unico(|s| {
            let (id, resultado) = s.inserir_movel_com_medidas(pedido, catalogo, medidas)?;
            s.levar_ao_canto(id)?;
            Ok((id, resultado))
        })
    }

    /// Grava no móvel a posição do primeiro canto que serve. Não mexe na mensagem da inserção.
    fn levar_ao_canto(&mut self, movel: Id<Movel>) -> Result<(), ErroEdicao> {
        let atual = self
            .projeto
            .obter(movel)
            .cloned()
            .ok_or(ErroEdicao::MovelInexistente)?;
        let ambiente = atual.ambiente;
        let outro_no_ambiente = self
            .projeto
            .moveis()
            .iter()
            .any(|(id, o)| id != movel && o.ambiente == ambiente);
        let ha_parede_no_ambiente = self
            .projeto
            .paredes()
            .iter()
            .any(|(_, p)| p.ambiente == ambiente);
        if outro_no_ambiente || !ha_parede_no_ambiente {
            return Ok(());
        }
        let encaixe = self.encaixes_no_canto(movel).into_iter().find(|e| {
            e.avisos.is_empty()
                && [e.parede_do_fundo, e.parede_do_lado]
                    .into_iter()
                    .all(|parede| {
                        self.projeto
                            .paredes()
                            .obter(parede)
                            .is_some_and(|p| !matches!(p.fase, Fase::Demolir))
                    })
        });
        let Some(encaixe) = encaixe else {
            return Ok(());
        };
        let nome_do_passo = format!("Inserir {}", atual.nome);
        let mut novo = atual;
        novo.posicao = encaixe.posicao;
        novo.encostado_em = Some(encaixe.parede_do_fundo);
        let (_, registro) = self
            .projeto
            .transacao(&nome_do_passo, |tx| {
                tx.substituir(movel, novo)?;
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }
}
