//! O painel do gaveteiro na sessão (PR D): o que ele mostra e as ações dele, cada uma **um passo
//! de desfazer** por [`Sessao::editar_movel`] (`EdicaoDoMovel::ConstrucaoDoGaveteiro`). Os
//! tipos e as contas puras estão em [`crate::gaveteiro`].
//!
//! # Qual gaveteiro
//!
//! O painel abre quando a seleção tem peças de **um** gaveteiro ([`Sessao::gaveteiro_da_selecao`]):
//! a frente, a lateral, a contrafrente, a traseira ou o fundo de uma gaveta. Quem tem a chapa em
//! mãos usa [`Sessao::gaveteiro_da_chapa`] (ou [`Sessao::gaveteiro_da_chave`], com a chave da
//! peça). O gaveteiro é identificado por [`GaveteiroRef`] (móvel e nó do item).
//!
//! # As ações
//!
//! - Enter num campo de medida: [`Sessao::aplicar_campo_do_gaveteiro`].
//! - A lista de materiais da caixa ou do fundo: [`Sessao::trocar_material_da_gaveta`].
//! - O botão "padrão" de um campo, ou "Voltar tudo ao padrão":
//!   [`Sessao::voltar_ao_padrao_do_gaveteiro`].
//!
//! Se a medida nova faria uma gaveta que hoje sai deixar de sair (ou a corrediça deixar de
//! caber), a edição é recusada com a frase do motor e **nada muda**.

use std::collections::BTreeSet;

use chapas::geometria::caixa_envolvente;
use chapas::{CodigoPendencia, Pendencia};
use modelo::{
    Alvo, Chapa, Chave, ConstrucaoDoGaveteiro, Conteudo, Id, Item, ItemFerragem, Material, Medida,
    Movel, Papel, Receita, Tamanho, TipoFerragem, Vao, nome_do_trecho,
};

use super::Sessao;
use crate::gaveteiro::{
    GaveteiroRef, MaterialDaGaveta, MaterialDaGavetaNoPainel, MedidaDoGaveteiro, MedidasDaGaveta,
    PainelDoGaveteiro, QualSobrescrita, ResultadoDoGaveteiro, campos_do_painel, com_material,
    com_medida, ler_campo, sem_sobrescrita,
};
use crate::movel::{EdicaoDoMovel, ErroEdicao, MaterialDoMovel, material_do_movel};
use crate::selecao::{Contexto, Item as ItemSelecionado};

/// O gaveteiro achado na receita.
pub(crate) struct Achado<'a> {
    pub trecho: usize,
    pub vao: u32,
    pub frentes: &'a [Tamanho],
    pub corredica: Id<ItemFerragem>,
    pub puxador: Option<Id<ItemFerragem>>,
    pub construcao: &'a ConstrucaoDoGaveteiro,
}

/// O gaveteiro de nó `item` na receita (em qualquer vão livre de qualquer trecho).
pub(crate) fn localizar(receita: &Receita, item: u32) -> Option<Achado<'_>> {
    fn procurar(vao: &Vao, trecho: usize, item: u32) -> Option<Achado<'_>> {
        match &vao.conteudo {
            Conteudo::Livre(itens) => itens.iter().find_map(|i| match i {
                Item::Gaveteiro {
                    no,
                    frentes,
                    corredica,
                    puxador,
                    construcao,
                } if *no == item => Some(Achado {
                    trecho,
                    vao: vao.no,
                    frentes,
                    corredica: *corredica,
                    puxador: *puxador,
                    construcao,
                }),
                _ => None,
            }),
            Conteudo::Dividido { partes, .. } => {
                partes.iter().find_map(|p| procurar(&p.vao, trecho, item))
            }
        }
    }
    receita
        .trechos
        .iter()
        .enumerate()
        .find_map(|(i, t)| procurar(&t.interior, i, item))
}

/// A peça é de uma caixa de gaveta ou da frente dela?
fn e_peca_de_gaveta(papel: &Papel) -> bool {
    matches!(
        papel,
        Papel::FrenteGaveta
            | Papel::LateralGaveta
            | Papel::ContrafrenteGaveta
            | Papel::TraseiraGaveta
            | Papel::FundoGaveta
    )
}

/// A pendência é deste gaveteiro e é das que impedem uma gaveta de sair?
fn e_do_gaveteiro(p: &Pendencia, item: u32) -> Option<&Chave> {
    let Some(Alvo::Chapa(k)) = &p.alvo else {
        return None;
    };
    (k.no == item
        && matches!(
            p.codigo,
            CodigoPendencia::MedidaImpossivel
                | CodigoPendencia::CorredicaNaoCabe
                | CodigoPendencia::ItemAusente
                | CodigoPendencia::RegraErrada
        ))
    .then_some(k)
}

impl Sessao {
    /// O gaveteiro a que a chapa pertence (a frente ou uma peça da caixa da gaveta), se ela é
    /// gerada pela receita de um móvel que ainda tem esse gaveteiro.
    pub fn gaveteiro_da_chapa(&self, chapa: Id<Chapa>) -> Option<GaveteiroRef> {
        let c = self.projeto.obter(chapa)?;
        self.gaveteiro_da_chave(c.movel, c.chave()?)
    }

    /// O mesmo, pela chave da peça.
    pub fn gaveteiro_da_chave(&self, movel: Id<Movel>, chave: &Chave) -> Option<GaveteiroRef> {
        if !e_peca_de_gaveta(&chave.papel) {
            return None;
        }
        let receita = self.projeto.obter(movel)?.receita.as_ref()?;
        localizar(receita, chave.no)?;
        Some(GaveteiroRef {
            movel,
            item: chave.no,
        })
    }

    /// O gaveteiro das peças selecionadas, se todas as selecionadas **geradas pela receita** do
    /// móvel em contexto são de gaveta e do mesmo gaveteiro (o painel fica fechado se a
    /// seleção mistura gaveteiros ou tem uma peça que não é de gaveta).
    pub fn gaveteiro_da_selecao(&self) -> Option<GaveteiroRef> {
        let Contexto::Movel(movel) = self.selecao.contexto() else {
            return None;
        };
        let mut achado: Option<GaveteiroRef> = None;
        for item in self.selecao.itens() {
            let ItemSelecionado::Chapa(id) = item else {
                continue;
            };
            let c = self.projeto.obter(id).filter(|c| c.movel == movel)?;
            let Some(chave) = c.chave() else { continue };
            let g = self.gaveteiro_da_chave(movel, chave)?;
            if achado.is_some_and(|a| a != g) {
                return None;
            }
            achado = Some(g);
        }
        achado
    }

    /// O que o painel do gaveteiro mostra (`None` se o móvel ou o gaveteiro não existem mais, ou
    /// o móvel é livre). Lê o motor uma vez por mudança do projeto.
    pub fn painel_do_gaveteiro(&mut self, g: GaveteiroRef) -> Option<PainelDoGaveteiro> {
        let chave = (self.versao_do_projeto, g.movel, g.item);
        if let Some((c, painel)) = &self.gaveteiro_em_cache
            && *c == chave
        {
            return Some(painel.clone());
        }
        let painel = self.montar_painel_do_gaveteiro(g)?;
        self.gaveteiro_em_cache = Some((chave, painel.clone()));
        Some(painel)
    }

    fn material_para_mostrar(&self, id: Id<Material>) -> MaterialDoMovel {
        material_do_movel(&self.projeto, id).unwrap_or(MaterialDoMovel {
            id,
            nome: "material removido".to_owned(),
            espessura_mm: None,
            cor: None,
        })
    }

    fn montar_painel_do_gaveteiro(&self, g: GaveteiroRef) -> Option<PainelDoGaveteiro> {
        let movel = self.projeto.obter(g.movel)?;
        let receita = movel.receita.as_ref()?;
        let a = localizar(receita, g.item)?;
        let caixa = &receita.trecho(a.trecho)?.caixa;
        let padrao = ConstrucaoDoGaveteiro::default().efetiva(&receita.padrao, caixa);
        let efetiva = a.construcao.efetiva(&receita.padrao, caixa);

        let materiais_da_gaveta = [MaterialDaGaveta::Caixa, MaterialDaGaveta::Fundo].map(|qual| {
            MaterialDaGavetaNoPainel {
                qual,
                efetivo: self.material_para_mostrar(qual.efetivo(&efetiva)),
                do_padrao: self.material_para_mostrar(qual.efetivo(&padrao)),
                sobrescrito: qual.sobrescrito(a.construcao).is_some(),
            }
        });
        let mut materiais: Vec<_> = self
            .projeto
            .materiais()
            .iter()
            .filter(|(_, m)| m.e_chapa())
            .filter_map(|(id, _)| material_do_movel(&self.projeto, id))
            .collect();
        materiais.sort_by_cached_key(|m| (m.nome.to_lowercase(), m.id));

        // As medidas vêm das peças que estão no projeto (com os ajustes manuais, se houver),
        // não de uma conta refeita aqui.
        let trecho = u8::try_from(a.trecho).ok()?;
        let pecas: Vec<(Papel, u16, [[Medida; 2]; 3])> = self
            .projeto
            .chapas_do_movel(g.movel)
            .filter_map(|(_, c)| {
                let k = c.chave()?;
                if k.no != g.item || k.trecho != trecho {
                    return None;
                }
                let caixa = caixa_envolvente(c).ok()?;
                let eixo = |e: usize| [caixa.min[e], caixa.max[e]];
                Some((k.papel.clone(), k.indice, [eixo(0), eixo(1), eixo(2)]))
            })
            .collect();
        let extensao = |e: [Medida; 2]| e[1] - e[0];
        let peca = |papel: Papel, indice: u16| {
            pecas
                .iter()
                .find(|(p, i, _)| *p == papel && *i == indice)
                .map(|(_, _, caixa)| caixa)
        };
        let gavetas = (0..a.frentes.len())
            .map(|i| {
                let i = u16::try_from(i).ok()?;
                let fundo = peca(Papel::FundoGaveta, i)?;
                let lateral = peca(Papel::LateralGaveta, 2 * i)?;
                Some(MedidasDaGaveta {
                    largura_externa: extensao(fundo[0]),
                    altura_lateral: extensao(lateral[2]),
                    comprimento: extensao(lateral[1]),
                    espessura_lateral: extensao(lateral[0]),
                    espessura_fundo: extensao(fundo[2]),
                })
            })
            .collect();
        let corredica_comprimento = self
            .projeto
            .ferragens_do_movel(g.movel)
            .filter(|(_, f)| f.item == a.corredica)
            .find_map(|(_, f)| {
                let k = f.chave()?;
                let e_do_gaveteiro = k.tipo == TipoFerragem::Corredica
                    && k.chapas.segunda.as_ref().is_some_and(|s| s.no == g.item);
                e_do_gaveteiro.then_some(f.comprimento_nominal).flatten()
            });

        let avisos = self
            .simular(g.movel, movel)
            .map(|geracao| {
                geracao
                    .pendencias
                    .iter()
                    .filter(|p| e_do_gaveteiro(p, g.item).is_some_and(|k| k.trecho == trecho))
                    .map(|p| p.mensagem.clone())
                    .collect()
            })
            .unwrap_or_default();

        let n = a.frentes.len();
        // Onde ele está, como o painel do móvel chama (vão N; com mais de um trecho, o trecho).
        let onde = if receita.trechos.len() > 1 {
            format!("trecho {}, vão {}", nome_do_trecho(a.trecho), a.vao)
        } else {
            format!("vão {}", a.vao)
        };
        Some(PainelDoGaveteiro {
            movel: g.movel,
            trecho: a.trecho,
            vao: a.vao,
            item: g.item,
            titulo: format!(
                "Gaveteiro de {n} {}, {onde}",
                if n == 1 { "gaveta" } else { "gavetas" }
            ),
            quantidade: n,
            alturas: a.frentes.to_vec(),
            corredica: a.corredica,
            puxador: a.puxador,
            campos: campos_do_painel(a.construcao, &efetiva, &padrao),
            materiais_da_gaveta,
            materiais,
            gavetas,
            corredica_comprimento,
            avisos,
            tem_sobrescrita: !a.construcao.vazia(),
        })
    }

    /// As medidas de construção do gaveteiro e as do padrão do móvel (para os valores iguais ao
    /// padrão voltarem a segui-lo).
    fn construcao_para_editar(
        &self,
        g: GaveteiroRef,
    ) -> Result<(ConstrucaoDoGaveteiro, modelo::ConstrucaoEfetiva), ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let movel = self
            .projeto
            .obter(g.movel)
            .ok_or(ErroEdicao::MovelInexistente)?;
        let receita = movel.receita.as_ref().ok_or(ErroEdicao::MovelLivre)?;
        let a = localizar(receita, g.item).ok_or(ErroEdicao::ItemInexistente(g.item))?;
        let caixa = &receita
            .trecho(a.trecho)
            .ok_or(ErroEdicao::TrechoInexistente(a.trecho))?
            .caixa;
        Ok((
            *a.construcao,
            ConstrucaoDoGaveteiro::default().efetiva(&receita.padrao, caixa),
        ))
    }

    /// Grava a construção `nova` (um passo de desfazer); sem mudança, não grava nada.
    fn gravar_construcao(
        &mut self,
        g: GaveteiroRef,
        atual: ConstrucaoDoGaveteiro,
        nova: ConstrucaoDoGaveteiro,
    ) -> Result<ResultadoDoGaveteiro, ErroEdicao> {
        if nova == atual {
            return Ok(ResultadoDoGaveteiro::default());
        }
        let resultado = self.editar_movel(
            g.movel,
            EdicaoDoMovel::ConstrucaoDoGaveteiro {
                item: g.item,
                construcao: nova,
            },
        )?;
        Ok(ResultadoDoGaveteiro {
            resultado,
            mudou: true,
        })
    }

    /// Enter num campo de medida do painel do gaveteiro: lê o texto ("20", "2cm", "0,02m") e
    /// grava. Um valor igual ao do padrão do móvel tira a sobrescrita. Recusado (nada muda,
    /// a frase vai para a mensagem): texto que não é medida, medida negativa ou acima do
    /// máximo, altura mínima zero, e a medida que faria uma gaveta deixar de sair.
    pub fn aplicar_campo_do_gaveteiro(
        &mut self,
        g: GaveteiroRef,
        qual: MedidaDoGaveteiro,
        texto: &str,
    ) -> Result<ResultadoDoGaveteiro, ErroEdicao> {
        let (atual, padrao) = self.construcao_para_editar(g)?;
        let valor = match ler_campo(qual, texto) {
            Ok(v) => v,
            Err(e) => {
                self.mensagem = format!("Não foi possível mudar o gaveteiro: {e}");
                return Err(e);
            }
        };
        let nova = com_medida(&atual, qual, valor, &padrao);
        self.gravar_construcao(g, atual, nova)
    }

    /// Troca o material da caixa ou do fundo da gaveta. O material do trecho tira a
    /// sobrescrita. Material que não é chapa ou não existe é recusado.
    pub fn trocar_material_da_gaveta(
        &mut self,
        g: GaveteiroRef,
        qual: MaterialDaGaveta,
        material: Id<Material>,
    ) -> Result<ResultadoDoGaveteiro, ErroEdicao> {
        let (atual, padrao) = self.construcao_para_editar(g)?;
        let nova = com_material(&atual, qual, material, &padrao);
        self.gravar_construcao(g, atual, nova)
    }

    /// O botão "padrão" de um campo (`Some`) ou "Voltar tudo ao padrão" (`None`): tira a
    /// sobrescrita e a gaveta volta a seguir o padrão do móvel.
    pub fn voltar_ao_padrao_do_gaveteiro(
        &mut self,
        g: GaveteiroRef,
        qual: Option<QualSobrescrita>,
    ) -> Result<ResultadoDoGaveteiro, ErroEdicao> {
        let (atual, _) = self.construcao_para_editar(g)?;
        let nova = sem_sobrescrita(&atual, qual);
        self.gravar_construcao(g, atual, nova)
    }

    /// Muda a quantidade de gavetas do gaveteiro (1 a 12): as frentes viram proporções iguais.
    /// Recusado (nada muda): fora de 1 a 12 e a quantidade que não cabe no vão (a frase diz
    /// até quantas cabem). A **mesma quantidade** não grava nada, mesmo com alturas
    /// personalizadas (elas ficam como estão).
    ///
    /// Se o painel estava aberto pela seleção e a redução apagou a peça selecionada (a frente
    /// de baixo), a seleção passa para a frente da última gaveta que sobrou, para o painel
    /// continuar no mesmo gaveteiro.
    pub fn mudar_quantidade_do_gaveteiro(
        &mut self,
        g: GaveteiroRef,
        gavetas: u8,
    ) -> Result<ResultadoDoGaveteiro, ErroEdicao> {
        let seguia_a_selecao = self.gaveteiro_da_selecao() == Some(g);
        let resultado = self.edicao_de_gaveteiro(
            g,
            |a| a.frentes.len() == usize::from(gavetas),
            EdicaoDoMovel::QuantidadeDeGavetas {
                item: g.item,
                gavetas,
            },
        )?;
        if resultado.mudou && seguia_a_selecao && self.gaveteiro_da_selecao() != Some(g) {
            let ultima = u16::from(gavetas).saturating_sub(1);
            let frente = self
                .projeto
                .chapas_do_movel(g.movel)
                .find(|(_, c)| {
                    c.chave().is_some_and(|k| {
                        k.no == g.item && k.papel == Papel::FrenteGaveta && k.indice == ultima
                    })
                })
                .map(|(id, _)| id);
            if let Some(frente) = frente {
                self.selecionar_chapa(g.movel, frente);
            }
        }
        Ok(resultado)
    }

    /// Troca a corrediça do gaveteiro por outra do projeto. Recusado (nada muda): item que
    /// não existe, que não é corrediça telescópica ou que não cabe nas gavetas.
    pub fn trocar_corredica_do_gaveteiro(
        &mut self,
        g: GaveteiroRef,
        corredica: Id<ItemFerragem>,
    ) -> Result<ResultadoDoGaveteiro, ErroEdicao> {
        self.edicao_de_gaveteiro(
            g,
            |a| a.corredica == corredica,
            EdicaoDoMovel::CorredicaDoGaveteiro {
                item: g.item,
                corredica,
            },
        )
    }

    /// Troca o puxador das frentes de gaveta do gaveteiro (`None` = sem puxador). Recusado
    /// (nada muda): item que não existe ou que não é puxador.
    pub fn trocar_puxador_do_gaveteiro(
        &mut self,
        g: GaveteiroRef,
        puxador: Option<Id<ItemFerragem>>,
    ) -> Result<ResultadoDoGaveteiro, ErroEdicao> {
        self.edicao_de_gaveteiro(
            g,
            |a| a.puxador == puxador,
            EdicaoDoMovel::PuxadorDoGaveteiro {
                item: g.item,
                puxador,
            },
        )
    }

    /// Aplica a `edicao` ao móvel do gaveteiro, a menos que `ja_esta` diga que ele já está
    /// assim (então não grava nada).
    fn edicao_de_gaveteiro(
        &mut self,
        g: GaveteiroRef,
        ja_esta: impl Fn(&Achado<'_>) -> bool,
        edicao: EdicaoDoMovel,
    ) -> Result<ResultadoDoGaveteiro, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let movel = self
            .projeto
            .obter(g.movel)
            .ok_or(ErroEdicao::MovelInexistente)?;
        let receita = movel.receita.as_ref().ok_or(ErroEdicao::MovelLivre)?;
        let a = localizar(receita, g.item).ok_or(ErroEdicao::ItemInexistente(g.item))?;
        if ja_esta(&a) {
            return Ok(ResultadoDoGaveteiro::default());
        }
        let resultado = self.editar_movel(g.movel, edicao)?;
        Ok(ResultadoDoGaveteiro {
            resultado,
            mudou: true,
        })
    }

    /// Confere a edição de construção do gaveteiro antes de gravar: o material tem de ser
    /// chapa do projeto, e a medida nova não pode fazer uma gaveta que hoje sai (ou a
    /// corrediça) deixar de sair. `antes` e `depois` são o móvel antes e depois da edição; o
    /// projeto não muda. O que já estava sem sair antes continua sendo só pendência no painel.
    pub(super) fn conferir_construcao_do_gaveteiro(
        &self,
        movel: Id<Movel>,
        antes: &Movel,
        depois: &Movel,
        item: u32,
        construcao: &ConstrucaoDoGaveteiro,
    ) -> Result<(), ErroEdicao> {
        for qual in [MaterialDaGaveta::Caixa, MaterialDaGaveta::Fundo] {
            let Some(id) = qual.sobrescrito(construcao) else {
                continue;
            };
            match self.projeto.obter(id) {
                None => {
                    return Err(ErroEdicao::ConstrucaoInvalida(format!(
                        "o {} não existe no projeto",
                        qual.nome()
                    )));
                }
                Some(m) if !m.e_chapa() => {
                    return Err(ErroEdicao::ConstrucaoInvalida(format!(
                        "o {} precisa ser uma chapa; \"{}\" não é",
                        qual.nome(),
                        m.nome
                    )));
                }
                Some(_) => {}
            }
        }
        self.conferir_pendencia_nova_do_gaveteiro(movel, antes, depois, item, None)
    }

    /// As chaves das peças de gaveta (frentes e caixas) que o motor gera para o gaveteiro
    /// `item` (`None` se nem gerar o móvel dá).
    fn pecas_geradas_do_gaveteiro(
        &self,
        movel: Id<Movel>,
        m: &Movel,
        item: u32,
    ) -> Option<BTreeSet<Chave>> {
        let geracao = self.simular(movel, m)?;
        Some(
            geracao
                .chapas
                .iter()
                .filter_map(|c| c.chapa.chave())
                .filter(|k| k.no == item && e_peca_de_gaveta(&k.papel))
                .cloned()
                .collect(),
        )
    }

    /// Recusa a edição que faria uma gaveta (ou a corrediça) que hoje sai deixar de sair. Dois
    /// conferires, os dois sobre o que o motor gera para o gaveteiro `item`:
    ///
    /// 1. as **peças** que saíam antes (frentes e caixas) têm de continuar saindo depois. É a
    ///    conta que vale: uma pendência nova pode ter a mesma chave de uma que já existia (por
    ///    exemplo "as frentes não cabem no vão" cai em cima de "a frente é baixa demais") e
    ///    passar despercebida. Com `gavetas` (a quantidade pedida), só contam as peças das
    ///    gavetas que continuam (índice abaixo da quantidade; as laterais são duas por gaveta);
    /// 2. as pendências do gaveteiro que existem depois e não existiam antes (código, peça e
    ///    índice), para o que não tira peça mas é erro novo (item que não serve, regra errada).
    ///
    /// A gaveta que não saía antes continua só como aviso no painel. O projeto não muda.
    pub(super) fn conferir_pendencia_nova_do_gaveteiro(
        &self,
        movel: Id<Movel>,
        antes: &Movel,
        depois: &Movel,
        item: u32,
        gavetas: Option<u8>,
    ) -> Result<(), ErroEdicao> {
        let impedimentos = |m: &Movel| -> Vec<((CodigoPendencia, Papel, u16), String)> {
            self.simular(movel, m)
                .map(|geracao| {
                    geracao
                        .pendencias
                        .iter()
                        .filter_map(|p| {
                            let k = e_do_gaveteiro(p, item)?;
                            Some(((p.codigo, k.papel.clone(), k.indice), p.mensagem.clone()))
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let ja_tinha = impedimentos(antes);
        let agora = impedimentos(depois);

        if let Some(saiam) = self.pecas_geradas_do_gaveteiro(movel, antes, item) {
            let saem = self
                .pecas_geradas_do_gaveteiro(movel, depois, item)
                .unwrap_or_default();
            let continua = |k: &Chave| match gavetas {
                None => true,
                Some(n) => {
                    let n = u16::from(n);
                    if k.papel == Papel::LateralGaveta {
                        k.indice < 2 * n
                    } else {
                        k.indice < n
                    }
                }
            };
            if let Some(perdida) = saiam.iter().find(|k| continua(k) && !saem.contains(k)) {
                let gaveta = if perdida.papel == Papel::LateralGaveta {
                    perdida.indice / 2
                } else {
                    perdida.indice
                } + 1;
                let o_que = if perdida.papel == Papel::FrenteGaveta {
                    "a frente"
                } else {
                    "a caixa"
                };
                // A frase do motor, se ele deu uma (a primeira pendência nova, senão a primeira).
                let motivo = agora
                    .iter()
                    .find(|(c, _)| !ja_tinha.iter().any(|(a, _)| a == c))
                    .or_else(|| agora.first())
                    .map_or(String::new(), |(_, m)| format!(": {m}"));
                return Err(ErroEdicao::GaveteiroNaoCabe(format!(
                    "essa edição deixaria o gaveteiro sem gerar {o_que} da gaveta {gaveta}{motivo}"
                )));
            }
        }

        if let Some((_, motivo)) = agora
            .iter()
            .find(|(chave, _)| !ja_tinha.iter().any(|(c, _)| c == chave))
        {
            return Err(ErroEdicao::GaveteiroNaoCabe(format!(
                "essa edição deixaria o gaveteiro sem gerar: {motivo}"
            )));
        }
        Ok(())
    }
}
