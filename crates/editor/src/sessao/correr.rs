//! O painel das portas de correr na sessão (PR E): o que ele mostra e as ações dele, cada uma
//! **um passo de desfazer** por [`Sessao::editar_movel`]
//! (`EdicaoDoMovel::FolhasDeCorrer`). Os tipos e as contas puras estão em [`crate::correr`].
//!
//! # Qual frente
//!
//! O painel abre quando a seleção tem peças de **uma** frente de correr
//! ([`Sessao::correr_da_selecao`]): as folhas. Quem tem a chapa em mãos usa
//! [`Sessao::correr_da_chapa`] (ou [`Sessao::correr_da_chave`], com a chave da peça).
//!
//! # As ações
//!
//! - [`Sessao::quantidade_de_folhas`]: de 2 a 6, as larguras voltam a ser todas proporcionais.
//! - [`Sessao::largura_da_folha`]: a largura fixa de uma folha (a medida digitada); as
//!   proporcionais redistribuem o resto. [`Sessao::soltar_largura`] a volta a proporcional.
//! - [`Sessao::trocar_trilho`], [`Sessao::trocar_roldanas`] e
//!   [`Sessao::trocar_puxador_das_folhas`].
//! - [`Sessao::trocar_montagem`]: por dentro ou por fora da caixa.
//!
//! O pedido que faria surgir uma pendência nova da frente (folha estreita demais, largura fixa
//! que não cabe, item que não serve) é recusado com a frase do motor e **nada muda**.

use std::collections::{BTreeMap, BTreeSet};

use chapas::geometria::caixa_envolvente;
use chapas::{CodigoPendencia, Pendencia};
use modelo::{
    Alvo, Chapa, Chave, FolhasDeCorrer, Frente, Id, ItemFerragem, Medida, MontagemCorrer, Movel,
    Papel, Receita, RegraFuracao, RegraTrilho, Tamanho, TipoFerragem, TipoFrente, nome_do_trecho,
};

use super::Sessao;
use crate::correr::{
    CorrerRef, FolhaNoPainel, ItemDoPainel, PainelDasPortasDeCorrer, ResultadoDoCorrer,
    larguras_iguais, ler_largura_da_folha,
};
use crate::movel::{AlteracaoDeFrente, EdicaoDoMovel, ErroEdicao};
use crate::selecao::{Contexto, Item as ItemSelecionado};

/// A frente de correr de nó `no` na receita: o trecho e a frente.
pub(crate) fn localizar(receita: &Receita, no: u32) -> Option<(usize, &Frente)> {
    receita.trechos.iter().enumerate().find_map(|(i, t)| {
        t.frentes
            .iter()
            .find(|f| f.no == no && f.tipo == TipoFrente::Correr)
            .map(|f| (i, f))
    })
}

/// Os códigos de pendência que dizem que a frente de correr não saiu como pedida.
fn e_impedimento(c: CodigoPendencia) -> bool {
    matches!(
        c,
        CodigoPendencia::MedidaImpossivel
            | CodigoPendencia::DivisaoInvalida
            | CodigoPendencia::FrenteInvalida
            | CodigoPendencia::ItemAusente
            | CodigoPendencia::RegraErrada
            | CodigoPendencia::NaoImplementado
    )
}

/// A pendência é da frente de correr de nó `frente`? Pelo alvo (a folha ou o trilho dela) ou,
/// no caso das larguras que só são fixas (sem alvo), pela frase "porta de correr do nó N".
fn e_da_frente(p: &Pendencia, frente: u32) -> bool {
    match &p.alvo {
        Some(Alvo::Chapa(k)) => k.no == frente && k.papel == Papel::PortaCorrer,
        Some(Alvo::Ferragem(k)) => {
            k.chapas.primeira.no == frente
                || k.chapas.segunda.as_ref().is_some_and(|s| s.no == frente)
        }
        None => p
            .mensagem
            .contains(&format!("porta de correr do nó {frente} ")),
    }
}

/// O que identifica uma pendência da frente para saber se é nova: o código, a folha e a frase
/// sem os números (a frase muda com as medidas e não conta, mas duas pendências do mesmo código
/// na mesma folha com frases diferentes são duas).
fn identidade(p: &Pendencia) -> (CodigoPendencia, Option<u16>, String) {
    let folha = match &p.alvo {
        Some(Alvo::Chapa(k)) => Some(k.indice),
        _ => None,
    };
    let frase = p
        .mensagem
        .chars()
        .filter(|c| !c.is_ascii_digit() && !matches!(c, ',' | '.'))
        .collect();
    (p.codigo, folha, frase)
}

impl Sessao {
    /// A frente de correr a que a chapa pertence (uma folha), se ela é gerada pela receita de
    /// um móvel que ainda tem essa frente.
    pub fn correr_da_chapa(&self, chapa: Id<Chapa>) -> Option<CorrerRef> {
        let c = self.projeto.obter(chapa)?;
        self.correr_da_chave(c.movel, c.chave()?)
    }

    /// O mesmo, pela chave da peça.
    pub fn correr_da_chave(&self, movel: Id<Movel>, chave: &Chave) -> Option<CorrerRef> {
        if chave.papel != Papel::PortaCorrer {
            return None;
        }
        let receita = self.projeto.obter(movel)?.receita.as_ref()?;
        localizar(receita, chave.no)?;
        Some(CorrerRef {
            movel,
            frente: chave.no,
        })
    }

    /// A frente de correr de nó `frente` do móvel, se ela existe e é de correr.
    pub fn correr_da_frente(&self, movel: Id<Movel>, frente: u32) -> Option<CorrerRef> {
        let receita = self.projeto.obter(movel)?.receita.as_ref()?;
        localizar(receita, frente)?;
        Some(CorrerRef { movel, frente })
    }

    /// A frente de correr das peças selecionadas, se todas as selecionadas **geradas pela
    /// receita** do móvel em contexto são folhas e da mesma frente (o painel fica fechado se a
    /// seleção mistura frentes ou tem uma peça que não é folha).
    pub fn correr_da_selecao(&self) -> Option<CorrerRef> {
        let Contexto::Movel(movel) = self.selecao.contexto() else {
            return None;
        };
        let mut achado: Option<CorrerRef> = None;
        for item in self.selecao.itens() {
            let ItemSelecionado::Chapa(id) = item else {
                continue;
            };
            let c = self.projeto.obter(id).filter(|c| c.movel == movel)?;
            let Some(chave) = c.chave() else { continue };
            let r = self.correr_da_chave(movel, chave)?;
            if achado.is_some_and(|a| a != r) {
                return None;
            }
            achado = Some(r);
        }
        achado
    }

    /// Seleciona as folhas geradas da frente de correr (substitui a seleção): é o que o botão
    /// "Portas…" do painel do móvel faz, já que o painel das portas de correr aparece quando a
    /// seleção são folhas. `false` (nada muda) se a frente não existe ou não gerou folhas.
    pub fn selecionar_folhas_da_correr(&mut self, c: CorrerRef) -> bool {
        if self.correr_da_frente(c.movel, c.frente).is_none() {
            return false;
        }
        let folhas: Vec<Id<Chapa>> = self
            .projeto
            .chapas_do_movel(c.movel)
            .filter(|(_, ch)| {
                ch.chave()
                    .is_some_and(|k| k.no == c.frente && k.papel == Papel::PortaCorrer)
            })
            .map(|(id, _)| id)
            .collect();
        if folhas.is_empty() {
            return false;
        }
        self.selecionar_chapas(c.movel, &folhas, crate::selecao::ModoSelecao::Substituir);
        true
    }

    /// O que o painel das portas de correr mostra (`None` se o móvel ou a frente não existem
    /// mais, ou o móvel é livre). Lê o motor uma vez por mudança do projeto.
    pub fn painel_das_portas_de_correr(&mut self, c: CorrerRef) -> Option<PainelDasPortasDeCorrer> {
        let chave = (self.versao_do_projeto, c.movel, c.frente);
        if let Some((k, painel)) = &self.correr_em_cache
            && *k == chave
        {
            return Some(painel.clone());
        }
        let painel = self.montar_painel_das_portas(c)?;
        self.correr_em_cache = Some((chave, painel.clone()));
        Some(painel)
    }

    fn itens_do_projeto(&self, serve: fn(&RegraFuracao) -> bool) -> Vec<ItemDoPainel> {
        let mut v: Vec<ItemDoPainel> = self
            .projeto
            .itens_ferragem()
            .iter()
            .filter(|(_, i)| serve(&i.regra))
            .map(|(id, i)| ItemDoPainel {
                id,
                nome: i.nome.clone(),
            })
            .collect();
        v.sort_by_cached_key(|i| (i.nome.to_lowercase(), i.id));
        v
    }

    fn regra_do_trilho(&self, item: Option<Id<ItemFerragem>>) -> Option<RegraTrilho> {
        match &self.projeto.obter(item?)?.regra {
            RegraFuracao::Trilho(r) => Some(*r),
            _ => None,
        }
    }

    fn montar_painel_das_portas(&self, c: CorrerRef) -> Option<PainelDasPortasDeCorrer> {
        let movel = self.projeto.obter(c.movel)?;
        let receita = movel.receita.as_ref()?;
        let (trecho, frente) = localizar(receita, c.frente)?;
        let cor = frente.correr.as_ref()?;
        let trecho_u8 = u8::try_from(trecho).ok()?;
        let regra = self.regra_do_trilho(cor.trilho);

        // As larguras vêm das folhas que estão no projeto (com os ajustes manuais, se houver).
        let larguras: Vec<(u16, Medida)> = self
            .projeto
            .chapas_do_movel(c.movel)
            .filter_map(|(_, ch)| {
                let k = ch.chave()?;
                (k.no == c.frente && k.trecho == trecho_u8 && k.papel == Papel::PortaCorrer)
                    .then_some(())?;
                // A largura da folha é a do sistema reto do trecho (o trecho B de um L é girado).
                let do_trecho = receita.transformacao_do_trecho(trecho);
                let caixa =
                    caixa_envolvente(&crate::peca::chapa_no_sistema_do_trecho(ch, &do_trecho))
                        .ok()?;
                Some((k.indice, caixa.max[0] - caixa.min[0]))
            })
            .collect();
        let planos = regra.unwrap_or_default();
        let folhas = cor
            .larguras
            .iter()
            .enumerate()
            .map(|(i, t)| FolhaNoPainel {
                indice: i,
                tamanho: *t,
                largura_efetiva: u16::try_from(i)
                    .ok()
                    .and_then(|i| larguras.iter().find(|(k, _)| *k == i).map(|(_, w)| *w)),
                plano: planos.plano_da_folha(i),
            })
            .collect();
        let comprimento_trilho = self.projeto.ferragens_do_movel(c.movel).find_map(|(_, f)| {
            let k = f.chave()?;
            let e_deste = k.tipo == TipoFerragem::Trilho
                && k.chapas.segunda.as_ref().is_some_and(|s| s.no == c.frente);
            e_deste.then_some(f.comprimento_nominal).flatten()
        });
        let espaco_do_trilho = regra.map(|r| {
            let folga = match cor.montagem {
                MontagemCorrer::Interna => receita.padrao.correr.folga_interior,
                // Por fora o interior não recua: o espaço é o avanço do tampo e da base.
                MontagemCorrer::Externa => Medida::ZERO,
            };
            (r.recuo_frontal + r.largura + folga).arredondar_decimo()
        });
        let avisos = self
            .simular(c.movel, movel)
            .map(|g| {
                g.pendencias
                    .iter()
                    .filter(|p| e_da_frente(p, c.frente))
                    .map(|p| p.mensagem.clone())
                    .collect()
            })
            .unwrap_or_default();
        let n = cor.larguras.len();
        let onde = if receita.trechos.len() > 1 {
            format!(", trecho {}", nome_do_trecho(trecho))
        } else {
            String::new()
        };
        Some(PainelDasPortasDeCorrer {
            movel: c.movel,
            trecho,
            frente: c.frente,
            titulo: format!("Portas de correr, {n} folhas{onde}"),
            montagem: cor.montagem,
            folhas,
            trilho: cor.trilho,
            roldanas: cor.roldanas,
            puxador: frente.puxador,
            trilhos_do_projeto: self.itens_do_projeto(|r| matches!(r, RegraFuracao::Trilho(_))),
            roldanas_do_projeto: self.itens_do_projeto(|r| matches!(r, RegraFuracao::SemUsinagem)),
            puxadores_do_projeto: self.itens_do_projeto(|r| matches!(r, RegraFuracao::Puxador(_))),
            comprimento_trilho,
            espaco_do_trilho,
            avisos,
        })
    }

    /// As folhas de agora da frente (para editar), ou o porquê de não dar.
    fn folhas_para_editar(&self, c: CorrerRef) -> Result<FolhasDeCorrer, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let movel = self
            .projeto
            .obter(c.movel)
            .ok_or(ErroEdicao::MovelInexistente)?;
        let receita = movel.receita.as_ref().ok_or(ErroEdicao::MovelLivre)?;
        let (_, f) = localizar(receita, c.frente).ok_or(ErroEdicao::FrenteInexistente(c.frente))?;
        f.correr
            .clone()
            .ok_or(ErroEdicao::FrenteInexistente(c.frente))
    }

    /// Grava as folhas `novas` (um passo de desfazer); sem mudança, não grava nada.
    fn gravar_folhas(
        &mut self,
        c: CorrerRef,
        atuais: &FolhasDeCorrer,
        novas: FolhasDeCorrer,
    ) -> Result<ResultadoDoCorrer, ErroEdicao> {
        if &novas == atuais {
            return Ok(ResultadoDoCorrer::default());
        }
        let resultado = self.editar_movel(
            c.movel,
            EdicaoDoMovel::FolhasDeCorrer {
                frente: c.frente,
                folhas: novas,
            },
        )?;
        Ok(ResultadoDoCorrer {
            resultado,
            mudou: true,
        })
    }

    /// Muda a quantidade de folhas (de 2 a 6): as larguras viram proporções iguais (as larguras
    /// fixas que a pessoa tinha pedido se perdem); o trilho e as roldanas ficam. A mesma
    /// quantidade não grava nada, mesmo com larguras fixas (elas ficam como estão). Recusado
    /// (nada muda): fora de 2 a 6 e a quantidade cujas folhas não cabem no vão.
    pub fn quantidade_de_folhas(
        &mut self,
        c: CorrerRef,
        folhas: usize,
    ) -> Result<ResultadoDoCorrer, ErroEdicao> {
        let atuais = self.folhas_para_editar(c)?;
        if atuais.larguras.len() == folhas {
            return Ok(ResultadoDoCorrer::default());
        }
        let mut novas = atuais.clone();
        novas.larguras = larguras_iguais(folhas);
        self.gravar_folhas(c, &atuais, novas)
    }

    /// Enter no campo de largura da folha `indice` (de 0): lê o texto ("72cm", "0,72m", "720")
    /// e a deixa **fixa** nessa largura; as folhas proporcionais dividem o resto. Recusado
    /// (nada muda): texto que não é medida, medida que não é positiva, folha que não existe e
    /// a largura que deixaria uma folha estreita demais ou não caberia no vão.
    pub fn largura_da_folha(
        &mut self,
        c: CorrerRef,
        indice: usize,
        texto: &str,
    ) -> Result<ResultadoDoCorrer, ErroEdicao> {
        let atuais = self.folhas_para_editar(c)?;
        let largura = match ler_largura_da_folha(texto) {
            Ok(l) => l,
            Err(e) => {
                self.mensagem = format!("Não foi possível mudar as portas de correr: {e}");
                return Err(e);
            }
        };
        let mut novas = atuais.clone();
        let t = novas.larguras.get_mut(indice).ok_or_else(|| {
            ErroEdicao::PortasDeCorrer(format!("a folha {} não existe", indice + 1))
        })?;
        *t = Tamanho::Fixo(largura);
        self.gravar_folhas(c, &atuais, novas)
    }

    /// Solta a largura da folha `indice`: ela volta a ser proporcional (divide o resto com as
    /// outras proporcionais).
    pub fn soltar_largura(
        &mut self,
        c: CorrerRef,
        indice: usize,
    ) -> Result<ResultadoDoCorrer, ErroEdicao> {
        let atuais = self.folhas_para_editar(c)?;
        let mut novas = atuais.clone();
        let t = novas.larguras.get_mut(indice).ok_or_else(|| {
            ErroEdicao::PortasDeCorrer(format!("a folha {} não existe", indice + 1))
        })?;
        *t = Tamanho::Proporcao(1);
        self.gravar_folhas(c, &atuais, novas)
    }

    /// Troca o trilho por outro do projeto. Recusado (nada muda): item que não existe ou que não
    /// tem regra de trilho.
    pub fn trocar_trilho(
        &mut self,
        c: CorrerRef,
        trilho: Id<ItemFerragem>,
    ) -> Result<ResultadoDoCorrer, ErroEdicao> {
        let atuais = self.folhas_para_editar(c)?;
        let mut novas = atuais.clone();
        novas.trilho = Some(trilho);
        self.gravar_folhas(c, &atuais, novas)
    }

    /// Troca a montagem: por dentro (o trilho entre o tampo e a base, o interior recua) ou por
    /// fora (as folhas na frente da caixa, o tampo e a base avançam). Um passo de desfazer, que
    /// leva junto o avanço (ou o recuo) do que a montagem muda. Recusado (nada muda): a montagem
    /// por fora num vão que não vai da base ao tampo, ou com outra frente do trecho (porta de
    /// abrir, gaveteiro sem frente que o cubra) que bateria no tampo e na base avançados, e
    /// qualquer outra pendência nova da frente.
    pub fn trocar_montagem(
        &mut self,
        c: CorrerRef,
        montagem: MontagemCorrer,
    ) -> Result<ResultadoDoCorrer, ErroEdicao> {
        let atuais = self.folhas_para_editar(c)?;
        let mut novas = atuais.clone();
        novas.montagem = montagem;
        self.gravar_folhas(c, &atuais, novas)
    }

    /// Troca as roldanas por outro kit do projeto (`None` = folhas sem roldanas). Recusado (nada
    /// muda): item que não existe ou que não é sem usinagem.
    pub fn trocar_roldanas(
        &mut self,
        c: CorrerRef,
        roldanas: Option<Id<ItemFerragem>>,
    ) -> Result<ResultadoDoCorrer, ErroEdicao> {
        let atuais = self.folhas_para_editar(c)?;
        let mut novas = atuais.clone();
        novas.roldanas = roldanas;
        self.gravar_folhas(c, &atuais, novas)
    }

    /// Troca o puxador das folhas (`None` = sem puxador): vale para cada folha. Recusado (nada
    /// muda): item que não existe ou que não é puxador.
    pub fn trocar_puxador_das_folhas(
        &mut self,
        c: CorrerRef,
        puxador: Option<Id<ItemFerragem>>,
    ) -> Result<ResultadoDoCorrer, ErroEdicao> {
        let atuais = self.folhas_para_editar(c)?;
        let _ = atuais;
        if let Some(id) = puxador {
            self.conferir_regra_do_item(id, "o puxador", |r| {
                matches!(r, RegraFuracao::Puxador(_))
            })?;
        }
        let ja_esta = self
            .projeto
            .obter(c.movel)
            .and_then(|m| m.receita.as_ref())
            .and_then(|r| localizar(r, c.frente))
            .is_some_and(|(_, f)| f.puxador == puxador);
        if ja_esta {
            return Ok(ResultadoDoCorrer::default());
        }
        let resultado = self.editar_movel(
            c.movel,
            EdicaoDoMovel::Frente {
                no: c.frente,
                alteracao: AlteracaoDeFrente::Puxador(puxador),
            },
        )?;
        Ok(ResultadoDoCorrer {
            resultado,
            mudou: true,
        })
    }

    /// O item existe no projeto e a regra dele serve ao que se pede.
    pub(super) fn conferir_regra_do_item(
        &self,
        item: Id<ItemFerragem>,
        para: &str,
        serve: fn(&RegraFuracao) -> bool,
    ) -> Result<(), ErroEdicao> {
        match self.projeto.obter(item) {
            None => Err(ErroEdicao::PortasDeCorrer(format!(
                "{para} não existe no projeto"
            ))),
            Some(i) if !serve(&i.regra) => Err(ErroEdicao::PortasDeCorrer(format!(
                "\"{}\" não serve como {para}: a regra de furação dele é de outro modelo",
                i.nome
            ))),
            Some(_) => Ok(()),
        }
    }

    /// A conferência das folhas de uma edição `FolhasDeCorrer` que depende do projeto: o trilho
    /// tem regra de trilho, e as roldanas, de item sem usinagem.
    pub(super) fn conferir_itens_das_folhas(
        &self,
        folhas: &FolhasDeCorrer,
    ) -> Result<(), ErroEdicao> {
        if let Some(t) = folhas.trilho {
            self.conferir_regra_do_item(t, "o trilho", |r| matches!(r, RegraFuracao::Trilho(_)))?;
        }
        if let Some(r) = folhas.roldanas {
            self.conferir_regra_do_item(r, "as roldanas", |r| {
                matches!(r, RegraFuracao::SemUsinagem)
            })?;
        }
        Ok(())
    }

    /// A frente de correr que **nasce** com a edição (a troca do tipo para `Correr` ou a frente
    /// nova do tipo `Correr`) leva o primeiro trilho e o primeiro kit de roldanas do projeto.
    /// `receita` já tem a edição aplicada; `nasceu` é o nó da frente que nasceu como correr.
    pub(super) fn completar_folhas_novas(&self, receita: &mut Receita, nasceu: u32) {
        let primeiro = |serve: fn(&RegraFuracao) -> bool| {
            self.projeto
                .itens_ferragem()
                .iter()
                .find(|(_, i)| serve(&i.regra))
                .map(|(id, _)| id)
        };
        let trilho = primeiro(|r| matches!(r, RegraFuracao::Trilho(_)));
        let roldanas = primeiro(|r| matches!(r, RegraFuracao::SemUsinagem));
        for t in &mut receita.trechos {
            for f in &mut t.frentes {
                if f.no == nasceu
                    && let Some(c) = f.correr.as_mut()
                {
                    c.trilho = c.trilho.or(trilho);
                    c.roldanas = c.roldanas.or(roldanas);
                }
            }
        }
    }

    /// Recusa a edição que faria surgir uma pendência nova em alguma frente de correr do móvel
    /// (as folhas, o trilho, a montagem, mas também uma frente de abrir ou um gaveteiro que
    /// passa a bater no tampo e na base avançados): compara as pendências de antes e de depois
    /// pelo código, pela folha e pela frase sem os números (cada uma conta; a frase muda com as
    /// medidas e não conta), e recusa também a edição depois da qual uma frente gera menos
    /// folhas do que antes (as folhas somem). O que já estava errado antes continua só como
    /// aviso no painel. `antes` e `depois` são o móvel antes e depois; o projeto não muda.
    pub(super) fn conferir_pendencia_nova_do_correr(
        &self,
        movel: Id<Movel>,
        antes: &Movel,
        depois: &Movel,
    ) -> Result<(), ErroEdicao> {
        // As frentes de correr que já eram de correr: a que nasce com a edição (troca do tipo,
        // frente nova) leva as pendências dela como aviso no painel, como sempre.
        let eram: BTreeSet<u32> = correr_de(antes).map(|f| f.no).collect();
        let frentes: Vec<(u32, usize)> = correr_de(depois)
            .filter(|f| eram.contains(&f.no))
            .map(|f| (f.no, f.correr.as_ref().map_or(0, |c| c.larguras.len())))
            .collect();
        if frentes.is_empty() {
            return Ok(());
        }
        let (Some(g_antes), Some(g_depois)) =
            (self.simular(movel, antes), self.simular(movel, depois))
        else {
            return Ok(());
        };
        let folhas_de = |g: &chapas::motor::Geracao, frente: u32| {
            g.chapas
                .iter()
                .filter(|c| {
                    c.chapa
                        .chave()
                        .is_some_and(|k| k.no == frente && k.papel == Papel::PortaCorrer)
                })
                .count()
        };
        for (frente, n) in frentes {
            let impedimentos = |g: &chapas::motor::Geracao| -> Vec<(Identidade, String)> {
                g.pendencias
                    .iter()
                    .filter(|p| e_impedimento(p.codigo) && e_da_frente(p, frente))
                    .map(|p| (identidade(p), p.mensagem.clone()))
                    .collect()
            };
            let mut tinha: BTreeMap<Identidade, usize> = BTreeMap::new();
            for (i, _) in impedimentos(&g_antes) {
                *tinha.entry(i).or_default() += 1;
            }
            let mut agora: BTreeMap<Identidade, usize> = BTreeMap::new();
            for (i, motivo) in impedimentos(&g_depois) {
                let vistas = agora.entry(i.clone()).or_default();
                *vistas += 1;
                if *vistas > tinha.get(&i).copied().unwrap_or(0) {
                    return Err(ErroEdicao::PortasDeCorrer(format!(
                        "essa edição deixaria as portas de correr sem sair direito: {motivo}"
                    )));
                }
            }
            let (f_antes, f_depois) = (folhas_de(&g_antes, frente), folhas_de(&g_depois, frente));
            if f_depois < n && f_depois < f_antes {
                return Err(ErroEdicao::PortasDeCorrer(format!(
                    "essa edição faria as portas de correr do nó {frente} saírem com \
                     {f_depois} folha(s) em vez de {n}: as folhas não seriam geradas"
                )));
            }
        }
        Ok(())
    }
}

/// As frentes de correr do móvel.
fn correr_de(m: &Movel) -> impl Iterator<Item = &Frente> {
    m.receita
        .iter()
        .flat_map(|r| r.trechos.iter())
        .flat_map(|t| t.frentes.iter())
        .filter(|f| f.tipo == TipoFrente::Correr)
}

/// O que identifica uma pendência (ver [`identidade`]).
type Identidade = (CodigoPendencia, Option<u16>, String);
