//! Passo 3: as ferragens são colocadas pelas regras, sobre a geometria final das chapas
//! (depois dos ajustes manuais de chapa), na ordem de prioridade: junções da caixa,
//! dobradiças, corrediças, suportes de prateleira, puxadores.
//!
//! **Desvio de colisão.** Cada ferragem é calculada na posição da regra e conferida contra o
//! que já ocupa as chapas (os rasgos do fundo e as ferragens de prioridade maior ou já
//! colocadas): se algum furo dela colide com outro, ou sai da peça, ela desliza ao longo da
//! junção pelo passo de 32 mm (+32, −32, +64, −64... até [`MAX_PASSOS_DESVIO`] passos). Sem
//! solução, a ferragem não é colocada e o motor relata a pendência (decisão do programador:
//! assim nunca sai furo sobreposto nem fora da peça; a verificação acusa a falta, por
//! exemplo "porta com menos dobradiças que a tabela pede").
//!
//! **Posições** (propostas do programador onde a especificação não diz):
//!
//! - minifix: quantidade pela tabela da regra conforme o comprimento da junção, primeira e
//!   última a `distancia_extremas` das pontas; junção curta demais para duas leva uma no
//!   meio;
//! - cavilha: uma por minifix, a `distancia_do_minifix` dele, do lado do meio da junção;
//!   junção só de cavilha ou só de parafuso usa as posições do minifix (da regra do minifix
//!   do padrão, ou a regra de valores iniciais);
//! - dobradiça: quantidade pela tabela de altura da porta, extremas a 100 das pontas;
//! - corrediça: primeiro furo a 37 da frente da lateral da gaveta;
//! - suporte: coluna da frente a `distancia_frente` da frente da lateral, coluna do fundo a
//!   `distancia_fundo` do fundo da prateleira;
//! - puxador da porta: no canto oposto às dobradiças, a `distancia_da_borda` (50) da borda de
//!   abertura e da borda de cima (do móvel suspenso: da borda de baixo); puxador da gaveta:
//!   no centro.

use std::collections::BTreeMap;

use modelo::{
    Chave, Id, ItemFerragem, JuncaoCaixa, Medida, OrigemUsinagem, PadraoConstrutivo, RegraFuracao,
    RegraMinifix, Usinagem,
};

use crate::catalogo::Catalogo;
use crate::geometria::{ChapaNoEspaco, Eixo};
use crate::medidas::{arredondar, distribuir, metade};
use crate::motor::chaves::{TipoFerragem, chave_ferragem, indice};
use crate::motor::intencao::{AlvoPuxador, Intencao, LadoDobradica};
use crate::pendencia::{CodigoPendencia, Pendencia};
use crate::regras::colisao::{colidem, dentro_da_peca};
use crate::regras::{self, Calculo, PASSO_SISTEMA_32, juncao_borda_face};

/// Quantos passos de 32 mm, para cada lado, o desvio de colisão tenta.
pub const MAX_PASSOS_DESVIO: i32 = 8;

/// Uma ferragem planejada (ainda sem identificador).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plano {
    pub chave: Chave,
    pub item: Id<ItemFerragem>,
    /// Chaves das chapas, na ordem da regra.
    pub chapas: Vec<Chave>,
    pub posicao: Medida,
    pub afastamento: Option<Medida>,
    /// Altura do vão (suporte de prateleira).
    pub faixa: Option<(Medida, Medida)>,
    /// Eixo da posição, conhecido depois que a regra foi calculada.
    pub eixo: Option<Eixo>,
}

pub(crate) struct Planejador<'a> {
    pub catalogo: &'a dyn Catalogo,
    pub padrao: &'a PadraoConstrutivo,
    pub geos: &'a BTreeMap<Chave, ChapaNoEspaco>,
    pub ocupacao: BTreeMap<Chave, Vec<Usinagem>>,
    pub planos: Vec<Plano>,
    pub pendencias: Vec<Pendencia>,
}

/// As posições candidatas do desvio, a começar pela da regra.
fn candidatos(p0: Medida) -> Vec<Medida> {
    let mut v = vec![p0];
    for k in 1..=MAX_PASSOS_DESVIO {
        v.push(p0 + PASSO_SISTEMA_32 * k);
        v.push(p0 - PASSO_SISTEMA_32 * k);
    }
    v
}

impl<'a> Planejador<'a> {
    fn pendencia(&mut self, codigo: CodigoPendencia, chave: Option<Chave>, msg: String) {
        let p = Pendencia::nova(codigo, chave, msg);
        if !self.pendencias.contains(&p) {
            self.pendencias.push(p);
        }
    }

    pub(crate) fn planejar(&mut self, intencoes: &[Intencao]) {
        let mut ordem: Vec<&Intencao> = intencoes.iter().collect();
        ordem.sort_by_key(|i| i.prioridade());
        for i in ordem {
            match i {
                Intencao::Juncao { a, b } => self.juncao(a, b),
                Intencao::Dobradica {
                    lateral,
                    porta,
                    item,
                    sobreposicao,
                } => self.dobradica(lateral, porta, *item, *sobreposicao),
                Intencao::Corredica {
                    lateral,
                    gaveta,
                    item,
                } => self.corredica(lateral, gaveta, *item),
                Intencao::Suporte {
                    lateral,
                    prateleira,
                    item,
                    fundo,
                    faixa,
                } => self.suporte(lateral, prateleira, *item, *fundo, *faixa),
                Intencao::Puxador { frente, item, alvo } => self.puxador(frente, *item, *alvo),
            }
        }
    }

    /// O item e a regra, se o item existir e for do modelo esperado; senão, pendência.
    fn regra_do_item(
        &mut self,
        item: Option<Id<ItemFerragem>>,
        nome: &str,
        modelo_certo: fn(&RegraFuracao) -> bool,
        chave: Option<&Chave>,
    ) -> Option<(Id<ItemFerragem>, RegraFuracao)> {
        let Some(id) = item else {
            self.pendencia(
                CodigoPendencia::ItemAusente,
                None,
                format!("o padrão construtivo não indica o item de {nome}; essa ferragem não foi colocada"),
            );
            return None;
        };
        let Some(it) = self.catalogo.item(id) else {
            self.pendencia(
                CodigoPendencia::ItemAusente,
                chave.cloned(),
                format!("o item de {nome} ({id}) não está no catálogo do projeto"),
            );
            return None;
        };
        if !modelo_certo(&it.regra) {
            self.pendencia(
                CodigoPendencia::RegraErrada,
                chave.cloned(),
                format!(
                    "o item \"{}\" usado como {nome} tem regra de {}",
                    it.nome,
                    regras::nome_do_modelo(&it.regra)
                ),
            );
            return None;
        }
        Some((id, it.regra.clone()))
    }

    fn pecas(&self, chapas: &[Chave]) -> Option<Vec<ChapaNoEspaco>> {
        chapas.iter().map(|c| self.geos.get(c).copied()).collect()
    }

    /// Coloca a ferragem na primeira posição candidata que cabe e não colide. Devolve a
    /// posição final.
    fn colocar(
        &mut self,
        mut plano: Plano,
        regra: &RegraFuracao,
        candidatos: Vec<Medida>,
    ) -> Option<Medida> {
        let pecas = self.pecas(&plano.chapas)?;
        let mut escolhido: Option<(Medida, Calculo)> = None;
        let mut calculou = false;
        for p in &candidatos {
            let Ok(calc) = regras::calcular(
                regra,
                &pecas,
                *p,
                plano.afastamento,
                plano.faixa,
                OrigemUsinagem::Manual,
            ) else {
                continue;
            };
            let cabe = calc.usinagens.iter().all(|(i, u)| {
                pecas
                    .get(*i)
                    .is_some_and(|g| dentro_da_peca(u, g.dimensoes))
            });
            let livre = calc.usinagens.iter().all(|(i, u)| {
                let (Some(chave), Some(g)) = (plano.chapas.get(*i), pecas.get(*i)) else {
                    return true;
                };
                self.ocupacao
                    .get(chave)
                    .is_none_or(|os| os.iter().all(|o| !colidem(u, o, g.dimensoes)))
            });
            calculou = true;
            if cabe && livre {
                escolhido = Some((*p, calc));
                break;
            }
        }
        let (p, calc) = match escolhido {
            Some(e) => e,
            None if calculou => {
                self.pendencia(
                    CodigoPendencia::ColisaoSemSolucao,
                    Some(plano.chave.clone()),
                    "a ferragem colide com outra ou sai da peça em todas as posições do passo \
                     de 32 mm; não foi colocada"
                        .into(),
                );
                return None;
            }
            None => {
                // A regra não pôde ser calculada: o passo 5 relata o motivo.
                plano.posicao = candidatos.first().copied().unwrap_or(plano.posicao);
                self.planos.push(plano);
                return None;
            }
        };
        for (i, u) in &calc.usinagens {
            if let Some(chave) = plano.chapas.get(*i) {
                self.ocupacao
                    .entry(chave.clone())
                    .or_default()
                    .push(u.clone());
            }
        }
        plano.posicao = p;
        plano.eixo = Some(calc.eixo);
        self.planos.push(plano);
        Some(p)
    }

    fn plano(&self, chave: Chave, item: Id<ItemFerragem>, chapas: Vec<Chave>) -> Plano {
        Plano {
            chave,
            item,
            chapas,
            posicao: Medida::ZERO,
            afastamento: None,
            faixa: None,
            eixo: None,
        }
    }

    fn juncao(&mut self, a: &Chave, b: &Chave) {
        let (Some(ga), Some(gb)) = (self.geos.get(a), self.geos.get(b)) else {
            return;
        };
        let j = match juncao_borda_face(ga, gb) {
            Ok(j) => j,
            Err(e) => {
                self.pendencia(
                    CodigoPendencia::SemContato,
                    Some(b.clone()),
                    format!("junção com {a}: {e}; a junção ficou sem ferragem"),
                );
                return;
            }
        };
        let comp = j.comprimento();
        let itens = self.padrao.itens;
        let e_minifix = |r: &RegraFuracao| matches!(r, RegraFuracao::Minifix(_));
        // Regra de distribuição: a do minifix do padrão, ou a de valores iniciais.
        let distribuicao = match itens.minifix.and_then(|id| self.catalogo.item(id)) {
            Some(it) => match &it.regra {
                RegraFuracao::Minifix(r) => r.clone(),
                _ => RegraMinifix::default(),
            },
            None => RegraMinifix::default(),
        };
        let posicoes = |r: &RegraMinifix| {
            distribuir(
                comp,
                r.quantidade.quantidade_para(comp).unwrap_or(0),
                r.distancia_extremas,
            )
        };
        match self.padrao.juncao {
            JuncaoCaixa::MinifixCavilha => {
                let Some((id_m, regra_m)) =
                    self.regra_do_item(itens.minifix, "minifix", e_minifix, Some(b))
                else {
                    return;
                };
                let RegraFuracao::Minifix(rm) = &regra_m else {
                    return;
                };
                let cavilha = self.regra_do_item(
                    itens.cavilha,
                    "cavilha",
                    |r| matches!(r, RegraFuracao::Cavilha(_)),
                    Some(b),
                );
                for (i, p) in posicoes(rm).into_iter().enumerate() {
                    let chave = chave_ferragem(TipoFerragem::Minifix, b, Some(a), indice(i));
                    let plano = self.plano(chave, id_m, vec![a.clone(), b.clone()]);
                    let final_ = self.colocar(plano, &regra_m, candidatos(p));
                    let (Some(pf), Some((id_c, regra_c))) = (final_, &cavilha) else {
                        continue;
                    };
                    let RegraFuracao::Cavilha(rc) = regra_c else {
                        continue;
                    };
                    let d = rc.distancia_do_minifix;
                    // Para o lado do meio da junção.
                    let sinal = if pf * 2 <= comp { 1 } else { -1 };
                    let base = pf + d * sinal;
                    let mut cands = vec![base, pf - d * sinal];
                    cands.extend(candidatos(base).into_iter().skip(1));
                    let chave = chave_ferragem(TipoFerragem::Cavilha, b, Some(a), indice(i));
                    let plano = self.plano(chave, *id_c, vec![a.clone(), b.clone()]);
                    let regra_c = regra_c.clone();
                    self.colocar(plano, &regra_c, cands);
                }
            }
            JuncaoCaixa::Cavilha | JuncaoCaixa::Parafuso => {
                let (tipo, item, nome, certo): (_, _, _, fn(&RegraFuracao) -> bool) =
                    if self.padrao.juncao == JuncaoCaixa::Cavilha {
                        (TipoFerragem::Cavilha, itens.cavilha, "cavilha", |r| {
                            matches!(r, RegraFuracao::Cavilha(_))
                        })
                    } else {
                        (TipoFerragem::Parafuso, itens.parafuso, "parafuso", |r| {
                            matches!(r, RegraFuracao::ParafusoMontagem(_))
                        })
                    };
                let Some((id, regra)) = self.regra_do_item(item, nome, certo, Some(b)) else {
                    return;
                };
                for (i, p) in posicoes(&distribuicao).into_iter().enumerate() {
                    let chave = chave_ferragem(tipo, b, Some(a), indice(i));
                    let plano = self.plano(chave, id, vec![a.clone(), b.clone()]);
                    self.colocar(plano, &regra, candidatos(p));
                }
            }
        }
    }

    fn dobradica(
        &mut self,
        lateral: &Chave,
        porta: &Chave,
        item: Id<ItemFerragem>,
        sobreposicao: modelo::Sobreposicao,
    ) {
        let Some((id, regra)) = self.regra_do_item(
            Some(item),
            "dobradiça",
            |r| matches!(r, RegraFuracao::DobradicaCaneco(_)),
            Some(porta),
        ) else {
            return;
        };
        let RegraFuracao::DobradicaCaneco(r) = &regra else {
            return;
        };
        if r.sobreposicao != sobreposicao {
            self.pendencia(
                CodigoPendencia::DobradicaSobreposicao,
                Some(porta.clone()),
                format!(
                    "a dobradiça serve à sobreposição {:?}, mas a porta é {:?}",
                    r.sobreposicao, sobreposicao
                ),
            );
        }
        let (Some(ga), Some(gb)) = (self.geos.get(lateral), self.geos.get(porta)) else {
            return;
        };
        let Some(u) = Eixo::terceiro(ga.orientacao.z.eixo, gb.orientacao.z.eixo) else {
            self.pendencia(
                CodigoPendencia::RegraNaoServe,
                Some(porta.clone()),
                "a porta está paralela à peça das dobradiças".into(),
            );
            return;
        };
        let altura = gb.caixa().extensao(u);
        let q = r.quantidade.quantidade_para(altura).unwrap_or(0);
        for (i, p) in distribuir(altura, q, r.distancia_extremas)
            .into_iter()
            .enumerate()
        {
            let chave = chave_ferragem(TipoFerragem::Dobradica, porta, Some(lateral), indice(i));
            let plano = self.plano(chave, id, vec![lateral.clone(), porta.clone()]);
            self.colocar(plano, &regra, candidatos(p));
        }
    }

    fn corredica(&mut self, lateral: &Chave, gaveta: &Chave, item: Id<ItemFerragem>) {
        let Some((id, regra)) = self.regra_do_item(
            Some(item),
            "corrediça",
            |r| matches!(r, RegraFuracao::CorredicaTelescopica(_)),
            Some(gaveta),
        ) else {
            return;
        };
        let RegraFuracao::CorredicaTelescopica(r) = &regra else {
            return;
        };
        let chave = chave_ferragem(TipoFerragem::Corredica, gaveta, Some(lateral), 0);
        let plano = self.plano(chave, id, vec![lateral.clone(), gaveta.clone()]);
        let p0 = r.distancia_linha_furos;
        self.colocar(plano, &regra, candidatos(p0));
    }

    fn suporte(
        &mut self,
        lateral: &Chave,
        prateleira: &Chave,
        item: Id<ItemFerragem>,
        fundo: bool,
        faixa: (Medida, Medida),
    ) {
        let Some((id, regra)) = self.regra_do_item(
            Some(item),
            "suporte de prateleira",
            |r| matches!(r, RegraFuracao::SuportePrateleira(_)),
            Some(prateleira),
        ) else {
            return;
        };
        let RegraFuracao::SuportePrateleira(r) = &regra else {
            return;
        };
        let (Some(ga), Some(gb)) = (self.geos.get(lateral), self.geos.get(prateleira)) else {
            return;
        };
        let Some(u) = Eixo::terceiro(ga.orientacao.z.eixo, Eixo::Z) else {
            return;
        };
        let p0 = if fundo {
            gb.caixa().max_em(u) - r.distancia_fundo - ga.caixa().min_em(u)
        } else {
            r.distancia_frente
        };
        let chave = chave_ferragem(
            TipoFerragem::Suporte,
            prateleira,
            Some(lateral),
            u16::from(fundo),
        );
        let mut plano = self.plano(chave, id, vec![lateral.clone(), prateleira.clone()]);
        plano.faixa = Some(faixa);
        self.colocar(plano, &regra, candidatos(p0));
    }

    fn puxador(&mut self, frente: &Chave, item: Id<ItemFerragem>, alvo: AlvoPuxador) {
        let Some((id, regra)) = self.regra_do_item(
            Some(item),
            "puxador",
            |r| matches!(r, RegraFuracao::Puxador(_)),
            Some(frente),
        ) else {
            return;
        };
        let RegraFuracao::Puxador(r) = &regra else {
            return;
        };
        let Some(g) = self.geos.get(frente).copied() else {
            return;
        };
        let (posicao, afastamento) = posicao_puxador(
            &g,
            alvo,
            r.entre_furos,
            self.padrao.puxador.distancia_da_borda,
        );
        let chave = chave_ferragem(TipoFerragem::Puxador, frente, None, 0);
        let mut plano = self.plano(chave, id, vec![frente.clone()]);
        plano.afastamento = Some(afastamento);
        self.colocar(plano, &regra, candidatos(posicao));
    }
}

/// Posição (no lado maior) e afastamento (no lado menor) do centro do puxador, nas
/// coordenadas da face principal da frente.
fn posicao_puxador(
    g: &ChapaNoEspaco,
    alvo: AlvoPuxador,
    entre: Medida,
    dist: Medida,
) -> (Medida, Medida) {
    let d = g.dimensoes;
    let longo_em_x = d.comprimento >= d.largura;
    let (jx, px) = g.orientacao.local_no_eixo(Eixo::X);
    let (jz, pz) = g.orientacao.local_no_eixo(Eixo::Z);
    let caixa = g.caixa();
    let (largura, altura) = (caixa.extensao(Eixo::X), caixa.extensao(Eixo::Z));
    let meia = metade(entre);
    // O puxador corre na vertical se o lado maior da frente for a altura.
    let vertical = {
        let longo = if longo_em_x { 0 } else { 1 };
        jz == longo
    };
    // Centro no móvel, medido da esquerda (cx) e de baixo (cz) da frente.
    let (cx, cz) = match alvo {
        AlvoPuxador::Centro => (metade(largura), metade(altura)),
        AlvoPuxador::Porta {
            dobradica,
            em_baixo,
        } => {
            let ao_longo = |perto_do_fim: bool, total: Medida, corre: bool| {
                let folga = if corre { dist + meia } else { dist };
                if perto_do_fim { total - folga } else { folga }
            };
            match dobradica {
                LadoDobradica::Esquerda | LadoDobradica::Direita => (
                    ao_longo(dobradica == LadoDobradica::Esquerda, largura, !vertical),
                    ao_longo(!em_baixo, altura, vertical),
                ),
                LadoDobradica::Cima => (metade(largura), ao_longo(false, altura, vertical)),
            }
        }
    };
    // Para as coordenadas locais.
    let local = |j: usize, positivo: bool, v: Medida, total: Medida| {
        (j, if positivo { v } else { total - v })
    };
    let mut lx = Medida::ZERO;
    let mut ly = Medida::ZERO;
    for (j, v) in [local(jx, px, cx, largura), local(jz, pz, cz, altura)] {
        match j {
            0 => lx = v,
            1 => ly = v,
            _ => {}
        }
    }
    let (lx, ly) = (arredondar(lx), arredondar(ly));
    if longo_em_x { (lx, ly) } else { (ly, lx) }
}
