//! O cabideiro na sessão (motor 10): pôr e tirar no vão livre vazio da elevação aberta, o painel
//! do vão (tubo, suporte, distância do topo) e o que a sessão recusa. Cada ação é **um passo** de
//! desfazer ([`EdicaoDoMovel::PorCabideiro`], [`EdicaoDoMovel::RemoverItem`] e
//! [`EdicaoDoMovel::CampoDoCabideiro`]). O tubo e o suporte do padrão são os do móvel
//! (`PadraoConstrutivo::itens`); sem eles, o primeiro item do projeto com a regra certa.

use chapas::CodigoPendencia;
use chapas::motor::Geracao;
use modelo::{Conteudo, Id, Item, ItemFerragem, Medida, Movel, Receita, RegraFuracao, Vao};

use super::Sessao;
use crate::movel::{CampoDoCabideiro, EdicaoDoMovel, ErroEdicao, ResultadoDaEdicao};

/// O cabideiro de um vão, como o painel o mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDoCabideiro {
    /// O móvel e o vão livre (nó) do cabideiro.
    pub movel: Id<Movel>,
    pub no: u32,
    /// O nó do item do cabideiro (o que [`EdicaoDoMovel::RemoverItem`] tira).
    pub item: u32,
    pub tubo: Id<ItemFerragem>,
    /// `None` = sem suporte (o motor avisa).
    pub suporte: Option<Id<ItemFerragem>>,
    /// `None` = a distância da regra do tubo ([`PainelDoCabideiro::distancia_da_regra`]).
    pub distancia_topo: Option<Medida>,
    /// A distância do topo que vale (a do item, ou a da regra do tubo).
    pub distancia_da_regra: Medida,
    /// Os tubos e os suportes que o projeto tem, para escolher (nome em ordem).
    pub tubos: Vec<(Id<ItemFerragem>, String)>,
    pub suportes: Vec<(Id<ItemFerragem>, String)>,
}

/// O vão de número `no` na árvore de um trecho.
fn achar_vao(v: &Vao, no: u32) -> Option<&Vao> {
    if v.no == no {
        return Some(v);
    }
    match &v.conteudo {
        Conteudo::Livre(_) => None,
        Conteudo::Dividido { partes, .. } => partes.iter().find_map(|p| achar_vao(&p.vao, no)),
    }
}

fn vao_do_no(r: &Receita, no: u32) -> Option<&Vao> {
    r.trechos.iter().find_map(|t| achar_vao(&t.interior, no))
}

/// O vão livre `no` está vazio (não é dividido e não tem item).
fn vao_livre_vazio(r: &Receita, no: u32) -> bool {
    matches!(
        vao_do_no(r, no),
        Some(Vao { conteudo: Conteudo::Livre(itens), .. }) if itens.is_empty()
    )
}

/// O item de cabideiro do vão livre `no`, se ele tem um.
fn item_do_cabideiro(r: &Receita, no: u32) -> Option<&Item> {
    match &vao_do_no(r, no)?.conteudo {
        Conteudo::Livre(itens) => itens.iter().find(|i| matches!(i, Item::Cabideiro { .. })),
        Conteudo::Dividido { .. } => None,
    }
}

impl Sessao {
    /// O móvel da elevação aberta, se há edição.
    fn movel_da_edicao(&self) -> Option<Id<Movel>> {
        self.edicao_do_movel().map(|e| e.movel())
    }

    /// O tubo de cabideiro do padrão do móvel (se o projeto ainda o tem) ou o primeiro do projeto.
    fn tubo_padrao(&self, r: &Receita) -> Option<Id<ItemFerragem>> {
        self.item_padrao_ou_primeiro(r.padrao.itens.tubo_cabideiro, |g| {
            matches!(g, RegraFuracao::TuboCabideiro(_))
        })
    }

    /// O suporte do padrão do móvel ou o primeiro do projeto; `None` se não há nenhum (sem suporte).
    fn suporte_padrao(&self, r: &Receita) -> Option<Id<ItemFerragem>> {
        self.item_padrao_ou_primeiro(r.padrao.itens.suporte_cabideiro, |g| {
            matches!(g, RegraFuracao::SuporteCabideiro(_))
        })
    }

    fn item_padrao_ou_primeiro(
        &self,
        padrao: Option<Id<ItemFerragem>>,
        regra: fn(&RegraFuracao) -> bool,
    ) -> Option<Id<ItemFerragem>> {
        padrao
            .filter(|id| self.projeto.obter(*id).is_some_and(|i| regra(&i.regra)))
            .or_else(|| {
                self.projeto
                    .itens_ferragem()
                    .iter()
                    .find(|(_, i)| regra(&i.regra))
                    .map(|(id, _)| id)
            })
    }

    /// Dá para pôr um cabideiro no vão `no` da elevação aberta: vão livre e vazio, e o projeto
    /// tem um tubo de cabideiro.
    pub fn pode_por_cabideiro(&self, no: u32) -> bool {
        let Some(movel) = self.movel_da_edicao() else {
            return false;
        };
        let Some(r) = self.projeto.obter(movel).and_then(|m| m.receita.as_ref()) else {
            return false;
        };
        vao_livre_vazio(r, no) && self.tubo_padrao(r).is_some()
    }

    /// Põe o cabideiro no vão `no` (com o tubo e o suporte do padrão) ou, se ele já tem um, tira.
    /// Um passo de desfazer. Recusa (nada muda) sem tubo no projeto ou em vão com outros itens.
    pub fn alternar_cabideiro(&mut self, no: u32) -> Result<ResultadoDaEdicao, ErroEdicao> {
        let movel = self.movel_da_edicao().ok_or(ErroEdicao::MovelLivre)?;
        let r = self
            .projeto
            .obter(movel)
            .and_then(|m| m.receita.clone())
            .ok_or(ErroEdicao::MovelLivre)?;
        if let Some(Item::Cabideiro { no: item, .. }) = item_do_cabideiro(&r, no) {
            return self.editar_movel(movel, EdicaoDoMovel::RemoverItem { no: *item });
        }
        // O vão tem de estar livre e vazio antes de qualquer outra coisa (a frase é a do motor).
        match vao_do_no(&r, no) {
            None => return Err(ErroEdicao::VaoInexistente(no)),
            Some(Vao {
                conteudo: Conteudo::Dividido { .. },
                ..
            }) => return Err(ErroEdicao::VaoDividido(no)),
            Some(Vao {
                conteudo: Conteudo::Livre(itens),
                ..
            }) if !itens.is_empty() => {
                return Err(ErroEdicao::VaoOcupado {
                    no,
                    motivo: "já tem itens; o cabideiro ocupa o vão inteiro (tire os itens antes)",
                });
            }
            Some(_) => {}
        }
        let tubo = self.tubo_padrao(&r).ok_or_else(|| {
            ErroEdicao::Cabideiro("o catálogo do projeto não tem tubo de cabideiro".into())
        })?;
        let suporte = self.suporte_padrao(&r);
        self.editar_movel(
            movel,
            EdicaoDoMovel::PorCabideiro {
                no,
                tubo,
                suporte,
                distancia_topo: None,
            },
        )
    }

    /// O estado do botão Cabideiro da barra da elevação, para o vão selecionado: o alvo da edição
    /// ou, sem alvo, o vão escolhido pelo último clique na elevação. `None` sem vão; senão
    /// `(tem, pode)`, em que `tem` diz que o vão já tem cabideiro (o botão tira) e `pode` que o
    /// botão está habilitado (põe, ou tira).
    pub fn botao_do_cabideiro_na_elevacao(&self) -> Option<(bool, bool)> {
        let edicao = self.edicao_do_movel()?;
        let no = edicao.alvo().or(edicao.vao_escolhido())?;
        let movel = self.movel_da_edicao()?;
        let r = self.projeto.obter(movel)?.receita.as_ref()?;
        let tem = item_do_cabideiro(r, no).is_some();
        Some((tem, tem || self.pode_por_cabideiro(no)))
    }

    /// Põe ou tira o cabideiro do vão selecionado na elevação (o alvo da edição ou, sem alvo, o
    /// vão escolhido pelo último clique). A mesma ação do painel do vão
    /// ([`alternar_cabideiro`](Self::alternar_cabideiro)). Depois da ação o vão continua escolhido
    /// (e o alvo, se havia), para pôr ou tirar de novo sem passar o mouse. Sem vão, a frase vai
    /// para a mensagem e nada muda.
    pub fn alternar_cabideiro_na_elevacao(&mut self) -> Result<ResultadoDaEdicao, ErroEdicao> {
        self.sincronizar_edicao_do_movel();
        let escolhido = self.edicao_do_movel().and_then(|e| {
            Some((
                e.alvo().or(e.vao_escolhido())?,
                e.alvo_fixado(),
                e.vao_escolhido(),
            ))
        });
        let Some((no, alvo_fixado, vao_escolhido)) = escolhido else {
            let erro =
                ErroEdicao::SemAlvo("escolha o vão na elevação para pôr ou tirar o cabideiro");
            self.mensagem = erro.to_string();
            return Err(erro);
        };
        let resultado = self.alternar_cabideiro(no)?;
        // A ação mudou o projeto, e a sincronização já esqueceu o que a elevação guardava: o
        // alvo e o vão escolhido voltam, se o vão ainda existe.
        if let Some(vaos) = self.vaos_da_elevacao()
            && let Some(edicao) = self.edicao_movel.as_mut()
        {
            edicao.refixar_o_alvo(alvo_fixado, &vaos);
            edicao.refixar_o_vao_escolhido(vao_escolhido, &vaos);
        }
        Ok(resultado)
    }

    /// Muda um campo (tubo, suporte ou distância do topo) do cabideiro do vão `no`. Um passo de
    /// desfazer; recusa (nada muda) se o vão não tem cabideiro ou o motor ganharia pendência nova.
    pub fn aplicar_campo_do_cabideiro(
        &mut self,
        no: u32,
        campo: CampoDoCabideiro,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        let movel = self.movel_da_edicao().ok_or(ErroEdicao::MovelLivre)?;
        self.editar_movel(movel, EdicaoDoMovel::CampoDoCabideiro { no, campo })
    }

    /// O painel do cabideiro do vão `no` da elevação aberta; `None` se o vão não tem cabideiro.
    pub fn painel_do_cabideiro(&self, no: u32) -> Option<PainelDoCabideiro> {
        let movel = self.movel_da_edicao()?;
        let r = self.projeto.obter(movel)?.receita.as_ref()?;
        let Item::Cabideiro {
            no: item,
            tubo,
            suporte,
            distancia_topo,
        } = item_do_cabideiro(r, no)?
        else {
            return None;
        };
        let distancia_da_regra = match self.projeto.obter(*tubo).map(|i| &i.regra) {
            Some(RegraFuracao::TuboCabideiro(t)) => t.distancia_topo,
            _ => Medida::ZERO,
        };
        let com_regra = |pred: fn(&RegraFuracao) -> bool| -> Vec<(Id<ItemFerragem>, String)> {
            let mut v: Vec<_> = self
                .projeto
                .itens_ferragem()
                .iter()
                .filter(|(_, i)| pred(&i.regra))
                .map(|(id, i)| (id, i.nome.clone()))
                .collect();
            v.sort_by(|a, b| a.1.cmp(&b.1));
            v
        };
        Some(PainelDoCabideiro {
            movel,
            no,
            item: *item,
            tubo: *tubo,
            suporte: *suporte,
            distancia_topo: *distancia_topo,
            distancia_da_regra,
            tubos: com_regra(|g| matches!(g, RegraFuracao::TuboCabideiro(_))),
            suportes: com_regra(|g| matches!(g, RegraFuracao::SuporteCabideiro(_))),
        })
    }

    /// A conferência de pôr ou mudar o cabideiro: o motor não pode ganhar pendência nova com a
    /// edição (uma pendência de código que antes não havia, ou mais uma do mesmo código). Antes
    /// de gravar, em `editar_movel`.
    pub(super) fn conferir_cabideiro(
        &self,
        movel: Id<Movel>,
        antes: &Movel,
        depois: &Movel,
        edicao: &EdicaoDoMovel,
    ) -> Result<(), ErroEdicao> {
        if !matches!(
            edicao,
            EdicaoDoMovel::PorCabideiro { .. } | EdicaoDoMovel::CampoDoCabideiro { .. }
        ) {
            return Ok(());
        }
        let (Some(g_antes), Some(g_depois)) =
            (self.simular(movel, antes), self.simular(movel, depois))
        else {
            return Ok(());
        };
        let conta =
            |g: &Geracao, c: CodigoPendencia| g.pendencias.iter().filter(|p| p.codigo == c).count();
        for p in &g_depois.pendencias {
            if conta(&g_depois, p.codigo) > conta(&g_antes, p.codigo) {
                return Err(ErroEdicao::Cabideiro(format!(
                    "o cabideiro não pode ficar assim: {}",
                    p.mensagem
                )));
            }
        }
        Ok(())
    }
}
