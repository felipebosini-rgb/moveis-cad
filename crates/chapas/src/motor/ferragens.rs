//! Passo 3: as ferragens são colocadas pelas regras, sobre a geometria final das chapas
//! (depois dos ajustes manuais de chapa), na ordem de prioridade: junções da caixa,
//! dobradiças, corrediças, suportes de prateleira, puxadores.
//!
//! **Desvio de colisão.** Cada ferragem é calculada na posição da regra e conferida contra o
//! que já ocupa as chapas (os rasgos do fundo e as ferragens de prioridade maior ou já
//! colocadas): se algum furo dela colide com outro (a mesma conta de sobreposição da
//! verificação `CH003`), ou sai da peça, ela desliza ao longo da junção pelo passo de 32 mm
//! (+32, −32, +64, −64... até [`MAX_PASSOS_DESVIO`] passos), primeiro para o lado do meio da
//! peça: a dobradiça de cima e a coluna de suporte do fundo tentam antes recuar (−32, +32...),
//! para não irem parar rente à borda. Sem
//! solução, a ferragem não é colocada e o motor relata a pendência (decisão do programador:
//! assim nunca sai furo sobreposto nem fora da peça; a verificação acusa a falta, por
//! exemplo "porta com menos dobradiças que a tabela pede").
//!
//! **Posições** (propostas do programador onde a especificação não diz):
//!
//! - minifix e cavilha: quantidade e posição conforme o comprimento da junção, pela regra
//!   descrita no [módulo arranjo](crate::motor::arranjo) (a da especificação na junção comprida;
//!   par centralizado ou só um minifix na junção curta); junção só de cavilha ou só de
//!   parafuso usa a quantidade e as extremas da regra do minifix do padrão (ou a de valores
//!   iniciais). O desvio de colisão só tenta posições que respeitam as margens da junção;
//! - dobradiça: quantidade pela tabela de altura da porta, extremas a 100 das pontas;
//! - corrediça: primeiro furo a 37 da frente da lateral da gaveta;
//! - suporte: coluna da frente a `distancia_frente` da frente da lateral, mas nunca à frente
//!   da prateleira: no mínimo a `limites.distancia_minima_furo_borda` atrás da frente dela
//!   (prateleira recuada 60 mm: coluna a 68); coluna do fundo a `distancia_fundo` do fundo da
//!   prateleira. O desvio de colisão só tenta colunas sob a prateleira, com essa mesma
//!   distância das bordas dela;
//! - puxador da porta: no canto oposto às dobradiças, a `distancia_da_borda` (50) da borda de
//!   abertura e da borda de cima (do móvel suspenso: da borda de baixo). Na porta alta o
//!   centro do puxador não sobe acima de `puxador.altura_maxima_porta` (de fábrica 1000 mm),
//!   medida do chão (o z = 0 do móvel apoiado); se a porta toda fica acima disso, o puxador vai
//!   para a posição de baixo. No móvel suspenso o puxador já fica embaixo e o limite não se
//!   aplica (o motor não sabe a que altura o móvel vai na parede);
//! - puxador da gaveta: no centro da frente (o do gaveteiro, ou o da frente que cobre o vão).
//!   Os furos passantes atravessam só a frente; a contrafrente da caixa da gaveta não recebe
//!   furo (o parafuso do puxador é escolhido pelo montador). Decisão a levar ao dono do
//!   produto: furar também a contrafrente, alinhada.
//!
//! **Tabela de quantidade sem faixa** para a medida (minifix pela junção, dobradiça pela
//! altura da porta): a ferragem não é colocada e o motor relata
//! [`TabelaNaoCobre`](CodigoPendencia::TabelaNaoCobre); a verificação acusa a junção ou a
//! porta sem ferragem (`CH020`, `CH021`).

use std::collections::BTreeMap;

use modelo::{
    Alvo, Chave, ChaveFerragem, FixacaoDeCanto, Id, ItemFerragem, JuncaoCaixa, LadoDeReferencia,
    Medida, OrigemUsinagem, PadraoConstrutivo, ReferenciaDeProfundidade, RegraFuracao,
    RegraMinifix, RegraSuporteCabideiro, TabelaQuantidade, Usinagem,
};

use crate::catalogo::Catalogo;
use crate::geometria::{ChapaNoEspaco, Eixo};
use crate::medidas::{arredondar, distribuir, metade};
use crate::motor::arranjo;
use crate::motor::chaves::{TipoFerragem, chave_ferragem, indice};
use crate::motor::intencao::{AlvoPuxador, Intencao, LadoDobradica};
use crate::motor::interior::VaoGeo;
use crate::pendencia::{CodigoPendencia, Pendencia};
use crate::regras::colisao::{colidem, dentro_da_peca};
use crate::regras::{self, Calculo, PASSO_SISTEMA_32, juncao_borda_face};

/// Quantos passos de 32 mm, para cada lado, o desvio de colisão tenta.
pub const MAX_PASSOS_DESVIO: i32 = 8;

/// Uma ferragem planejada (ainda sem identificador).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plano {
    pub chave: ChaveFerragem,
    pub item: Id<ItemFerragem>,
    /// Chaves das chapas, na ordem da regra.
    pub chapas: Vec<Chave>,
    pub posicao: Medida,
    pub afastamento: Option<Medida>,
    /// Altura do vão (suporte de prateleira).
    pub faixa: Option<(Medida, Medida)>,
    /// Eixo da posição, conhecido depois que a regra foi calculada.
    pub eixo: Option<Eixo>,
    /// Comprimento nominal (corrediça), gravado na ferragem aplicada.
    pub comprimento_nominal: Option<Medida>,
    /// Profundidade interna em que a corrediça foi escolhida (para recalcular o comprimento
    /// nominal numa troca de item).
    pub profundidade: Option<Medida>,
}

pub(crate) struct Planejador<'a> {
    pub catalogo: &'a dyn Catalogo,
    pub padrao: &'a PadraoConstrutivo,
    pub geos: &'a BTreeMap<Chave, ChapaNoEspaco>,
    pub ocupacao: BTreeMap<Chave, Vec<Usinagem>>,
    pub planos: Vec<Plano>,
    pub pendencias: Vec<Pendencia>,
}

/// Uma junção borda-face em planejamento: as chapas (A recebe, B chega), o comprimento do
/// contato e a distância da cavilha ao minifix.
struct JuncaoPlanejada<'c> {
    a: &'c Chave,
    b: &'c Chave,
    comprimento: Medida,
    distancia: Medida,
}

/// Só as posições candidatas que respeitam a margem nas duas pontas da junção (ver
/// [`arranjo`]).
fn nas_margens(cands: Vec<Medida>, comprimento: Medida, margem: Medida) -> Vec<Medida> {
    cands
        .into_iter()
        .filter(|p| arranjo::dentro_das_margens(*p, comprimento, margem))
        .collect()
}

/// As posições candidatas do desvio, a começar pela da regra.
fn candidatos(p0: Medida) -> Vec<Medida> {
    candidatos_rumo(p0, true)
}

/// As posições candidatas do desvio, tentando primeiro o sentido dado (`true` = posição
/// maior) em cada passo.
fn candidatos_rumo(p0: Medida, primeiro_para_mais: bool) -> Vec<Medida> {
    let s = if primeiro_para_mais { 1 } else { -1 };
    let mut v = vec![p0];
    for k in 1..=MAX_PASSOS_DESVIO {
        v.push(p0 + PASSO_SISTEMA_32 * (k * s));
        v.push(p0 - PASSO_SISTEMA_32 * (k * s));
    }
    v
}

/// As candidatas que deslizam primeiro para o meio de um comprimento: a ferragem perto do
/// fim tenta antes recuar, para não ir parar rente à borda.
fn candidatos_ao_meio(p0: Medida, comprimento: Medida) -> Vec<Medida> {
    candidatos_rumo(p0, p0 * 2 <= comprimento)
}

impl<'a> Planejador<'a> {
    fn pendencia(&mut self, codigo: CodigoPendencia, chave: Option<impl Into<Alvo>>, msg: String) {
        let p = Pendencia::nova(codigo, chave, msg);
        if !self.pendencias.contains(&p) {
            self.pendencias.push(p);
        }
    }

    /// A quantidade da tabela para a medida; sem faixa que sirva, pendência e `None` (nunca
    /// zero em silêncio).
    fn quantidade_da_tabela(
        &mut self,
        tabela: &TabelaQuantidade,
        medida: Medida,
        chega: &Chave,
        recebe: &Chave,
        nome: &str,
    ) -> Option<u8> {
        let q = tabela.quantidade_para(medida);
        if q.is_none() {
            self.pendencia(
                CodigoPendencia::TabelaNaoCobre,
                Some(chega.clone()),
                format!(
                    "a tabela de quantidade do {nome} não tem faixa para {medida} (junção com \
                     {recebe}); a ferragem não foi colocada: acrescente uma faixa aberta no \
                     cadastro do item"
                ),
            );
        }
        q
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
                Intencao::Pistao {
                    lateral,
                    frente,
                    item,
                } => self.pistao(lateral, frente, *item),
                Intencao::Corredica {
                    lateral,
                    gaveta,
                    item,
                    comprimento,
                    profundidade,
                } => self.corredica(lateral, gaveta, *item, (*comprimento, *profundidade)),
                Intencao::Suporte {
                    lateral,
                    prateleira,
                    item,
                    fundo,
                    faixa,
                } => self.suporte(lateral, prateleira, *item, *fundo, *faixa),
                Intencao::Puxador { frente, item, alvo } => self.puxador(frente, *item, *alvo),
                Intencao::Trilho {
                    peca,
                    folha,
                    item,
                    x,
                    indice,
                } => self.trilho(peca, folha, *item, *x, *indice),
                Intencao::Roldana { folha, item } => self.roldana(folha, *item),
                Intencao::Ligacao {
                    folha_p,
                    folha_s,
                    item,
                } => self.ligacao(folha_p, folha_s, *item),
                Intencao::FerragemDeCanto {
                    vao,
                    item,
                    pecas,
                    geo,
                    canto_x1,
                } => self.ferragem_de_canto(*vao, *item, pecas, geo, *canto_x1),
                Intencao::Cabideiro {
                    vao,
                    tubo,
                    suporte,
                    esq,
                    dir,
                    x,
                    y_centro,
                    z_eixo,
                } => self.cabideiro(esq, dir, *tubo, *suporte, *x, (*vao, *y_centro, *z_eixo)),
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
                None::<Alvo>,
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
            None if calculou || candidatos.is_empty() => {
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

    fn plano(&self, chave: ChaveFerragem, item: Id<ItemFerragem>, chapas: Vec<Chave>) -> Plano {
        Plano {
            chave,
            item,
            chapas,
            posicao: Medida::ZERO,
            afastamento: None,
            faixa: None,
            eixo: None,
            comprimento_nominal: None,
            profundidade: None,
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
        let dist_min = self.padrao.limites.distancia_minima_furo_borda;
        let e_minifix = |r: &RegraFuracao| matches!(r, RegraFuracao::Minifix(_));
        // Regra de distribuição: a do minifix do padrão, ou a de valores iniciais.
        let distribuicao = match itens.minifix.and_then(|id| self.catalogo.item(id)) {
            Some(it) => match &it.regra {
                RegraFuracao::Minifix(r) => r.clone(),
                _ => RegraMinifix::default(),
            },
            None => RegraMinifix::default(),
        };
        let curta = |s: &mut Self| {
            s.pendencia(
                CodigoPendencia::JuncaoCurta,
                Some(b.clone()),
                format!(
                    "a junção com {a} tem {comp}, curta demais para uma ferragem longe das \
                     pontas; a junção ficou sem ferragem"
                ),
            );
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
                let margem_m = arranjo::margem(dist_min, arranjo::maior_diametro(&regra_m));
                let margem_c = cavilha
                    .as_ref()
                    .map(|(_, r)| arranjo::margem(dist_min, arranjo::maior_diametro(r)));
                let distancia = match &cavilha {
                    Some((_, RegraFuracao::Cavilha(rc))) => rc.distancia_do_minifix,
                    _ => PASSO_SISTEMA_32,
                };
                let Some(quantidade) =
                    self.quantidade_da_tabela(&rm.quantidade, comp, b, a, "minifix")
                else {
                    return;
                };
                let opcoes = arranjo::minifix_cavilha(
                    comp,
                    quantidade,
                    rm.distancia_extremas,
                    distancia,
                    margem_m,
                    margem_c,
                );
                let juncao = JuncaoPlanejada {
                    a,
                    b,
                    comprimento: comp,
                    distancia,
                };
                let minifix = (id_m, &regra_m, margem_m);
                let cavilha = cavilha
                    .as_ref()
                    .zip(margem_c)
                    .map(|((id, r), m)| (*id, r, m));
                self.melhor_arranjo(&opcoes, curta, |s, opcao| {
                    s.colocar_minifix_cavilha(&juncao, opcao, minifix, cavilha)
                });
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
                let margem = arranjo::margem(dist_min, arranjo::maior_diametro(&regra));
                let distancia = match &regra {
                    RegraFuracao::Cavilha(rc) => rc.distancia_do_minifix,
                    _ => PASSO_SISTEMA_32,
                };
                let Some(quantidade) =
                    self.quantidade_da_tabela(&distribuicao.quantidade, comp, b, a, "minifix")
                else {
                    return;
                };
                let opcoes = arranjo::uma_ferragem(
                    comp,
                    quantidade,
                    distribuicao.distancia_extremas,
                    distancia,
                    margem,
                );
                self.melhor_arranjo(&opcoes, curta, |s, opcao| {
                    let mut todas = true;
                    for (i, p) in opcao.iter().enumerate() {
                        let chave = chave_ferragem(tipo, b, Some(a), indice(i));
                        let plano = s.plano(chave, id, vec![a.clone(), b.clone()]);
                        let cands = nas_margens(candidatos(*p), comp, margem);
                        todas &= s.colocar(plano, &regra, cands).is_some();
                    }
                    todas
                });
            }
        }
    }

    /// Tenta os arranjos na ordem e fica com o primeiro em que todas as ferragens acham lugar;
    /// se nenhum acha, refaz o primeiro (com as pendências dele). Sem arranjo, `curta`.
    fn melhor_arranjo<T>(
        &mut self,
        opcoes: &[T],
        curta: impl FnOnce(&mut Self),
        mut colocar: impl FnMut(&mut Self, &T) -> bool,
    ) {
        let Some(primeira) = opcoes.first() else {
            curta(self);
            return;
        };
        for opcao in opcoes {
            let (planos, ocupacao, pendencias) = (
                self.planos.len(),
                self.ocupacao.clone(),
                self.pendencias.len(),
            );
            if colocar(self, opcao) {
                return;
            }
            self.planos.truncate(planos);
            self.ocupacao = ocupacao;
            self.pendencias.truncate(pendencias);
        }
        colocar(self, primeira);
    }

    /// Coloca os minifix de um arranjo e a cavilha de cada um. Devolve se todos acharam lugar.
    fn colocar_minifix_cavilha(
        &mut self,
        j: &JuncaoPlanejada<'_>,
        opcao: &[arranjo::MinifixComCavilha],
        (id_m, regra_m, margem_m): (Id<ItemFerragem>, &RegraFuracao, Medida),
        cavilha: Option<(Id<ItemFerragem>, &RegraFuracao, Medida)>,
    ) -> bool {
        let (a, b) = (j.a, j.b);
        let mut todas = true;
        for (i, (p, sinal)) in opcao.iter().enumerate() {
            let chave = chave_ferragem(TipoFerragem::Minifix, b, Some(a), indice(i));
            let plano = self.plano(chave, id_m, vec![a.clone(), b.clone()]);
            let cands = nas_margens(candidatos(*p), j.comprimento, margem_m);
            let final_ = self.colocar(plano, regra_m, cands);
            let Some(pf) = final_ else {
                todas = false;
                continue;
            };
            let (Some(sinal), Some((id_c, regra_c, mc))) = (sinal, cavilha) else {
                continue;
            };
            let base = pf + j.distancia * *sinal;
            let mut cands = vec![base, pf - j.distancia * *sinal];
            cands.extend(candidatos(base).into_iter().skip(1));
            let cands = nas_margens(cands, j.comprimento, mc);
            let chave = chave_ferragem(TipoFerragem::Cavilha, b, Some(a), indice(i));
            let plano = self.plano(chave, id_c, vec![a.clone(), b.clone()]);
            todas &= self.colocar(plano, regra_c, cands).is_some();
        }
        todas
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
            self.levou_junto(lateral, porta, "a dobradiça");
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
        let Some(q) = self.quantidade_da_tabela(&r.quantidade, altura, porta, lateral, "dobradiça")
        else {
            return;
        };
        for (i, p) in distribuir(altura, q, r.distancia_extremas)
            .into_iter()
            .enumerate()
        {
            let chave = chave_ferragem(TipoFerragem::Dobradica, porta, Some(lateral), indice(i));
            let plano = self.plano(chave, id, vec![lateral.clone(), porta.clone()]);
            self.colocar(plano, &regra, candidatos_ao_meio(p, altura));
        }
    }

    /// Pistão da frente basculante em uma lateral: dois furos na lateral e dois na frente,
    /// na altura que a regra pede a partir da borda de cima da frente.
    fn pistao(&mut self, lateral: &Chave, frente: &Chave, item: Id<ItemFerragem>) {
        let Some((id, regra)) = self.regra_do_item(
            Some(item),
            "pistão",
            |r| matches!(r, RegraFuracao::Pistao(_)),
            Some(frente),
        ) else {
            return;
        };
        let RegraFuracao::Pistao(r) = &regra else {
            return;
        };
        let (Some(ga), Some(gb)) = (self.geos.get(lateral), self.geos.get(frente)) else {
            self.levou_junto(lateral, frente, "o pistão");
            return;
        };
        let Some(u) = Eixo::terceiro(ga.orientacao.z.eixo, gb.orientacao.z.eixo) else {
            self.pendencia(
                CodigoPendencia::RegraNaoServe,
                Some(frente.clone()),
                "a frente está paralela à peça do pistão".into(),
            );
            return;
        };
        let altura = gb.caixa().extensao(u);
        let chave = chave_ferragem(TipoFerragem::Pistao, frente, Some(lateral), 0);
        let plano = self.plano(chave, id, vec![lateral.clone(), frente.clone()]);
        // A busca de posição é da fixação da frente; a da lateral a acompanha, na diferença
        // entre as duas distâncias do topo (ver `regras::pistao`).
        let p0 = altura - r.distancia_topo_frente;
        self.colocar(plano, &regra, candidatos_ao_meio(p0, altura));
    }

    /// Uma metade do trilho da porta de correr: uma ferragem de duas chapas (a peça que a
    /// recebe e a folha 0), com o comprimento do trilho. **Sem desvio de colisão** (decisão do
    /// programador, a levar ao dono do produto): o trilho fica onde a regra manda e os furos
    /// que colidirem com outros aparecem na verificação (`CH003`); a posição não desliza
    /// porque o trilho tem comprimento e eixo fixos.
    fn trilho(
        &mut self,
        peca: &Chave,
        folha: &Chave,
        item: Id<ItemFerragem>,
        x: (Medida, Medida),
        indice: u16,
    ) {
        let Some((id, regra)) = self.regra_do_item(
            Some(item),
            "trilho",
            |r| matches!(r, RegraFuracao::Trilho(_)),
            Some(folha),
        ) else {
            return;
        };
        let (Some(_), Some(_)) = (self.geos.get(peca), self.geos.get(folha)) else {
            // A peça (tampo, base...) ou a folha 0 saiu por ajuste: o trilho não é colocado.
            for (falta, fica) in [(peca, folha), (folha, peca)] {
                if !self.geos.contains_key(falta) && self.geos.contains_key(fica) {
                    self.pendencia(
                        CodigoPendencia::SuprimidaLevouFerragem,
                        Some(fica.clone()),
                        format!(
                            "{falta} não está no projeto (suprimida por ajuste); o trilho de \
                             {fica} não foi colocado"
                        ),
                    );
                }
            }
            return;
        };
        let chave = chave_ferragem(TipoFerragem::Trilho, folha, Some(peca), indice);
        let mut plano = self.plano(chave, id, vec![peca.clone(), folha.clone()]);
        plano.faixa = Some(x);
        plano.comprimento_nominal = Some(x.1 - x.0);
        let Some(pecas) = self.pecas(&plano.chapas) else {
            return;
        };
        if let Ok(calc) = regras::calcular(
            &regra,
            &pecas,
            Medida::ZERO,
            None,
            plano.faixa,
            OrigemUsinagem::Manual,
        ) {
            // O trilho não tem eixo de ajuste: "deslocar" não vale para ele.
            for (i, u) in &calc.usinagens {
                if let Some(chave) = plano.chapas.get(*i) {
                    self.ocupacao
                        .entry(chave.clone())
                        .or_default()
                        .push(u.clone());
                }
            }
        }
        // Se a regra não pôde ser calculada, o passo 5 relata o motivo.
        self.planos.push(plano);
    }

    /// As roldanas de uma folha: uma ferragem de uma chapa só, sem usinagem.
    fn roldana(&mut self, folha: &Chave, item: Id<ItemFerragem>) {
        let Some((id, _)) = self.regra_do_item(
            Some(item),
            "roldanas",
            |r| matches!(r, RegraFuracao::SemUsinagem),
            Some(folha),
        ) else {
            return;
        };
        if !self.geos.contains_key(folha) {
            return;
        }
        let chave = chave_ferragem(TipoFerragem::Roldana, folha, None, 0);
        let plano = self.plano(chave, id, vec![folha.clone()]);
        self.planos.push(plano);
    }

    /// A dobradiça de ligação da porta de canto em L: como a dobradiça de caneco, com a quantidade
    /// pela altura da folha de S e as posições pela distribuição das extremas.
    fn ligacao(&mut self, folha_p: &Chave, folha_s: &Chave, item: Id<ItemFerragem>) {
        let Some((id, regra)) = self.regra_do_item(
            Some(item),
            "dobradiça de ligação",
            |r| matches!(r, RegraFuracao::DobradicaDeLigacao(_)),
            Some(folha_s),
        ) else {
            return;
        };
        let RegraFuracao::DobradicaDeLigacao(r) = &regra else {
            return;
        };
        let (Some(ga), Some(gb)) = (self.geos.get(folha_p), self.geos.get(folha_s)) else {
            self.levou_junto(folha_p, folha_s, "a dobradiça de ligação");
            return;
        };
        let Some(u) = Eixo::terceiro(ga.orientacao.z.eixo, gb.orientacao.z.eixo) else {
            self.pendencia(
                CodigoPendencia::RegraNaoServe,
                Some(folha_s.clone()),
                "as folhas do canto estão paralelas; a dobradiça de ligação não cabe".into(),
            );
            return;
        };
        let altura = gb.caixa().extensao(u);
        let Some(q) = self.quantidade_da_tabela(
            &r.quantidade,
            altura,
            folha_s,
            folha_p,
            "dobradiça de ligação",
        ) else {
            return;
        };
        for (i, p) in distribuir(altura, q, r.distancia_extremas)
            .into_iter()
            .enumerate()
        {
            let chave = chave_ferragem(
                TipoFerragem::DobradicaDeLigacao,
                folha_s,
                Some(folha_p),
                indice(i),
            );
            let plano = self.plano(chave, id, vec![folha_p.clone(), folha_s.clone()]);
            self.colocar(plano, &regra, candidatos_ao_meio(p, altura));
        }
    }

    /// A ferragem de canto no vão livre (F-PR1, 3.3). Posição e profundidade vêm do vão e da
    /// regra (ver [`regras::ferragem_de_canto`](crate::regras)). Antes de gravar, cada furo é
    /// conferido contra a ocupação da peça: se algum cai sobre usinagem já planejada (a dobradiça
    /// do lado da abertura, por exemplo), a linha da lateral sobe um passo de
    /// `distancia_entre_furos`, até 3 vezes; base e tampo não sobem (a linha é horizontal). Sem
    /// saída, ou furo que sai da peça em todas as tentativas: pendência `RegraNaoServe`, e a
    /// ferragem não é colocada.
    fn ferragem_de_canto(
        &mut self,
        vao: u32,
        item: Id<ItemFerragem>,
        pecas: &[Chave],
        geo: &VaoGeo,
        canto_x1: bool,
    ) {
        let Some(chave_ref) = pecas.first() else {
            return;
        };
        let Some((id, regra)) = self.regra_do_item(
            Some(item),
            "ferragem de canto",
            |r| matches!(r, RegraFuracao::FerragemDeCanto(_)),
            Some(chave_ref),
        ) else {
            return;
        };
        let RegraFuracao::FerragemDeCanto(r) = &regra else {
            return;
        };
        // Lado do canto e lado da abertura, em X (o canto está no de maior X se `canto_x1`).
        let (face_canto, face_abertura) = if canto_x1 {
            (geo.x.1, geo.x.0)
        } else {
            (geo.x.0, geo.x.1)
        };
        let profundidade = match r.profundidade {
            ReferenciaDeProfundidade::Frente => geo.y.0 + r.distancia_profundidade,
            ReferenciaDeProfundidade::Fundo => geo.y.1 - r.distancia_profundidade,
        };
        let posicao = match r.fixacao {
            FixacaoDeCanto::BaseETampo => {
                let lado = match r.lado {
                    LadoDeReferencia::Canto => face_canto,
                    LadoDeReferencia::Abertura => face_abertura,
                };
                // Para dentro do vão: a face do lado de maior X recua, a do lado de menor X avança.
                let para_dentro = if lado - geo.x.0 > geo.x.1 - lado {
                    -r.distancia_lado
                } else {
                    r.distancia_lado
                };
                let primeiro_centro = lado + para_dentro;
                primeiro_centro - metade(r.distancia_entre_furos * (i32::from(r.furos) - 1))
            }
            FixacaoDeCanto::LateralDaAbertura => geo.z.0 + r.altura_primeiro_furo,
        };
        let chapas = pecas.to_vec();
        let Some(geos) = self.pecas(&chapas) else {
            return;
        };
        let faixa = Some((geo.x.0, geo.x.1));
        // Chave única por item: o número do item (a mesma base pode receber duas ferragens de
        // canto, uma em cada vão, como no U).
        let chave = chave_ferragem(
            TipoFerragem::FerragemDeCanto,
            chave_ref,
            None,
            indice(usize::try_from(vao).unwrap_or(usize::MAX)),
        );
        // A lateral sobe a linha de furos um passo por vez (até 3 tentativas) se um furo cai
        // sobre usinagem já planejada na mesma peça (a dobradiça do lado da abertura, por
        // exemplo). Base e tampo não sobem: a linha é horizontal.
        let tentativas: Vec<Medida> = match r.fixacao {
            FixacaoDeCanto::LateralDaAbertura => (0..=3)
                .map(|k| posicao + r.distancia_entre_furos * k)
                .collect(),
            FixacaoDeCanto::BaseETampo => vec![posicao],
        };
        let mut escolhida = None;
        let mut motivo = "saem da peça";
        for p in tentativas {
            let calc = match regras::calcular(
                &regra,
                &geos,
                p,
                Some(profundidade),
                faixa,
                OrigemUsinagem::Manual,
            ) {
                Ok(c) => c,
                Err(e) => {
                    self.pendencia(
                        CodigoPendencia::RegraNaoServe,
                        Some(chave.clone()),
                        format!(
                            "a ferragem de canto (nó {vao}) não cabe nas peças: {e}; ela \
                             não foi colocada"
                        ),
                    );
                    return;
                }
            };
            let cabe = calc
                .usinagens
                .iter()
                .all(|(i, u)| geos.get(*i).is_some_and(|g| dentro_da_peca(u, g.dimensoes)));
            let livre = calc.usinagens.iter().all(|(i, u)| {
                let (Some(k), Some(g)) = (chapas.get(*i), geos.get(*i)) else {
                    return true;
                };
                self.ocupacao
                    .get(k)
                    .is_none_or(|os| os.iter().all(|o| !colidem(u, o, g.dimensoes)))
            });
            if cabe && livre {
                escolhida = Some((p, calc));
                break;
            }
            if cabe {
                motivo = "colidem com usinagem de outra ferragem na mesma peça, mesmo deslocada \
                          de até 3 passos";
            }
        }
        let Some((posicao, calc)) = escolhida else {
            self.pendencia(
                CodigoPendencia::RegraNaoServe,
                Some(chave),
                format!(
                    "os furos da ferragem de canto (nó {vao}) {motivo}; ela não foi \
                     colocada"
                ),
            );
            return;
        };
        for (i, u) in &calc.usinagens {
            if let Some(k) = chapas.get(*i) {
                self.ocupacao.entry(k.clone()).or_default().push(u.clone());
            }
        }
        let mut plano = self.plano(chave, id, chapas);
        plano.posicao = posicao;
        plano.afastamento = Some(profundidade);
        plano.faixa = faixa;
        plano.eixo = Some(calc.eixo);
        self.planos.push(plano);
    }

    /// O cabideiro do vão: o tubo entre as duas peças (`x` é o trecho de X dele) e, se o item
    /// tem suporte, um suporte em cada peça, com os furos na altura do eixo do tubo. As chaves
    /// levam o nó do vão (`vao`), então dois cabideiros que dividem a mesma peça não se
    /// confundem. O tubo não desvia (comprimento e eixo fixos).
    ///
    /// Divisória entre dois vãos: os dois suportes caem nela, cada um numa face. Quando os furos
    /// de um encontram os do outro (ver [`Planejador::furos_do_suporte`]), desliza o suporte do
    /// vão da direita (a peça é o lado esquerdo dele), um passo de `distancia_entre_furos` no
    /// fundo. Isso depende de o vão da esquerda vir antes na lista de intenções, que é a ordem
    /// da árvore do interior (o `planejar` ordena só por prioridade, estável).
    fn cabideiro(
        &mut self,
        esq: &Chave,
        dir: &Chave,
        tubo: Id<ItemFerragem>,
        suporte: Option<Id<ItemFerragem>>,
        x: (Medida, Medida),
        (vao, y_centro, z_eixo): (u32, Medida, Medida),
    ) {
        // A chave leva o nó do vão em u16: um nó maior que isso não tem chave, e nada sai.
        let Ok(indice_vao) = u16::try_from(vao) else {
            self.pendencia(
                CodigoPendencia::RegraNaoServe,
                None::<Alvo>,
                format!(
                    "o nó do vão ({vao}) não cabe no índice das chaves de ferragem; o cabideiro \
                     não foi colocado"
                ),
            );
            return;
        };
        let Some((id, _)) = self.regra_do_item(
            Some(tubo),
            "tubo de cabideiro",
            |r| matches!(r, RegraFuracao::TuboCabideiro(_)),
            Some(dir),
        ) else {
            return;
        };
        let (tem_esq, tem_dir) = (self.geos.contains_key(esq), self.geos.contains_key(dir));
        if !tem_esq || !tem_dir {
            // Uma peça do vão (ou as duas) saiu por ajuste: o cabideiro não é colocado.
            if !tem_esq && !tem_dir {
                self.pendencia(
                    CodigoPendencia::SuprimidaLevouFerragem,
                    None::<Alvo>,
                    format!(
                        "as duas peças do vão {vao} ({esq} e {dir}) foram suprimidas por ajuste; \
                         o cabideiro do vão não foi colocado"
                    ),
                );
            }
            for (falta, fica) in [(esq, dir), (dir, esq)] {
                if !self.geos.contains_key(falta) && self.geos.contains_key(fica) {
                    self.pendencia(
                        CodigoPendencia::SuprimidaLevouFerragem,
                        Some(fica.clone()),
                        format!(
                            "{falta} não está no projeto (suprimida por ajuste); o cabideiro de \
                             {fica} não foi colocado"
                        ),
                    );
                }
            }
            return;
        }
        let chave = chave_ferragem(TipoFerragem::TuboCabideiro, esq, Some(dir), indice_vao);
        let mut plano = self.plano(chave, id, vec![esq.clone(), dir.clone()]);
        plano.faixa = Some(x);
        plano.comprimento_nominal = Some(x.1 - x.0);
        // O tubo não fura nada: só entra na lista de compras e na ficha das peças.
        self.planos.push(plano);
        let Some(suporte) = suporte else {
            return;
        };
        let Some((sid, RegraFuracao::SuporteCabideiro(sregra))) = self.regra_do_item(
            Some(suporte),
            "suporte de cabideiro",
            |r| matches!(r, RegraFuracao::SuporteCabideiro(_)),
            Some(esq),
        ) else {
            return;
        };
        for peca in [esq, dir] {
            let chave = chave_ferragem(TipoFerragem::SuporteCabideiro, peca, None, indice_vao);
            let mut plano = self.plano(chave.clone(), sid, vec![peca.clone()]);
            plano.posicao = z_eixo;
            plano.faixa = Some(x);
            let Some(g) = self.geos.get(peca).copied() else {
                continue;
            };
            // A peça `esq` está à esquerda do vão: o suporte dela é o do vão da direita, o que
            // desliza quando encontra os furos do outro vão na divisória.
            let desliza = peca == esq;
            match self.furos_do_suporte(sregra, g, peca, (z_eixo, y_centro, x), desliza) {
                Ok((y, deslizou, calc)) => {
                    if deslizou {
                        self.pendencia(
                            CodigoPendencia::ReceitaAdaptada,
                            Some(chave.clone()),
                            format!(
                                "o suporte do cabideiro do vão {vao} na peça {peca} foi deslocado \
                                 {} no fundo: os furos dele encontrariam os do suporte do outro \
                                 vão nessa peça",
                                sregra.distancia_entre_furos
                            ),
                        );
                    }
                    for (i, u) in &calc.usinagens {
                        if let Some(c) = plano.chapas.get(*i) {
                            self.ocupacao.entry(c.clone()).or_default().push(u.clone());
                        }
                    }
                    plano.afastamento = Some(y);
                    plano.eixo = Some(calc.eixo);
                    self.planos.push(plano);
                }
                Err(motivo) => self.pendencia(
                    CodigoPendencia::RegraNaoServe,
                    Some(chave),
                    format!(
                        "o suporte do cabideiro não cabe na peça {peca}: {motivo}; ele não foi \
                         colocado"
                    ),
                ),
            }
        }
    }

    /// Os furos de um suporte do cabideiro na peça `peca`, na altura `z_eixo`, no Y do meio do
    /// vão. Se `desliza` e esses furos colidem com os já planejados na peça, tenta um passo de
    /// `distancia_entre_furos` mais no fundo (Y crescente). Devolve o Y usado, se deslizou e o
    /// cálculo; ou o motivo de não caber.
    fn furos_do_suporte(
        &self,
        r: RegraSuporteCabideiro,
        g: ChapaNoEspaco,
        peca: &Chave,
        (z_eixo, y_centro, x): (Medida, Medida, (Medida, Medida)),
        desliza: bool,
    ) -> Result<(Medida, bool, Calculo), String> {
        let regra = RegraFuracao::SuporteCabideiro(r);
        let ys = if desliza {
            vec![y_centro, y_centro + r.distancia_entre_furos]
        } else {
            vec![y_centro]
        };
        for (k, y) in ys.into_iter().enumerate() {
            let calc = match regras::calcular(
                &regra,
                std::slice::from_ref(&g),
                z_eixo,
                Some(y),
                Some(x),
                OrigemUsinagem::Manual,
            ) {
                Ok(c) => c,
                Err(e) if k == 0 => return Err(e.to_string()),
                Err(e) => return Err(format!("nem deslocado no fundo cabe ({e})")),
            };
            let livre = calc.usinagens.iter().all(|(_, u)| {
                self.ocupacao
                    .get(peca)
                    .is_none_or(|os| os.iter().all(|o| !colidem(u, o, g.dimensoes)))
            });
            if livre {
                return Ok((y, k > 0, calc));
            }
        }
        Err("os furos colidem com os de outra ferragem nessa peça, mesmo deslocados".into())
    }

    fn corredica(
        &mut self,
        lateral: &Chave,
        gaveta: &Chave,
        item: Id<ItemFerragem>,
        (comprimento, profundidade): (Medida, Medida),
    ) {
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
        let mut plano = self.plano(chave, id, vec![lateral.clone(), gaveta.clone()]);
        plano.comprimento_nominal = Some(comprimento);
        plano.profundidade = Some(profundidade);
        let p0 = r.distancia_linha_furos;
        if !self.geos.contains_key(lateral) {
            self.levou_junto(lateral, gaveta, "a corrediça");
            return;
        }
        self.colocar(plano, &regra, candidatos(p0));
    }

    /// A peça que recebe a ferragem (`recebe`) saiu por ajuste e a outra (`fica`) continua:
    /// a ferragem não é colocada e a pendência explica o erro que a verificação dá por isso
    /// (porta sem dobradiça `CH021`, gaveta sem corrediça `CH022`).
    fn levou_junto(&mut self, recebe: &Chave, fica: &Chave, oque: &str) {
        if self.geos.contains_key(recebe) || !self.geos.contains_key(fica) {
            return;
        }
        self.pendencia(
            CodigoPendencia::SuprimidaLevouFerragem,
            Some(fica.clone()),
            format!(
                "{recebe} não está no projeto (suprimida por ajuste); {oque} de {fica} não foi \
                 colocada"
            ),
        );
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
        // Medidas a partir da frente da lateral: a prateleira vai de `frente` a `tras`; cada
        // coluna fica dentro dela, a pelo menos `apoio` das bordas dela.
        let inicio = ga.caixa().min_em(u);
        let (frente, tras) = (gb.caixa().min_em(u) - inicio, gb.caixa().max_em(u) - inicio);
        let apoio = self.padrao.limites.distancia_minima_furo_borda;
        let p0 = if fundo {
            tras - r.distancia_fundo
        } else {
            r.distancia_frente.max(frente + apoio)
        };
        let chave = chave_ferragem(
            TipoFerragem::Suporte,
            prateleira,
            Some(lateral),
            u16::from(fundo),
        );
        let mut plano = self.plano(chave, id, vec![lateral.clone(), prateleira.clone()]);
        plano.faixa = Some(faixa);
        // A coluna do fundo desliza primeiro para a frente, a da frente para o fundo; e só
        // até a distância mínima de furo à borda da lateral (a mesma do aviso `CH010`).
        let margem = arranjo::margem(self.padrao.limites.distancia_minima_furo_borda, r.diametro);
        let cands: Vec<Medida> =
            nas_margens(candidatos_rumo(p0, !fundo), ga.caixa().extensao(u), margem)
                .into_iter()
                .filter(|p| *p >= frente + apoio && *p <= tras - apoio)
                .collect();
        self.colocar(plano, &regra, cands);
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
            self.padrao.puxador.altura_maxima_porta,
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
    altura_maxima: Option<Medida>,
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
                LadoDobradica::Esquerda | LadoDobradica::Direita => {
                    let mut cz = ao_longo(!em_baixo, altura, vertical);
                    // Porta alta: o centro não passa de `altura_maxima` do chão (z = 0 do
                    // móvel), nem desce abaixo da posição de baixo.
                    if !em_baixo && let Some(maxima) = altura_maxima {
                        let base = caixa.min_em(Eixo::Z);
                        if base + cz > maxima {
                            cz = (maxima - base).max(ao_longo(false, altura, vertical));
                        }
                    }
                    (
                        ao_longo(dobradica == LadoDobradica::Esquerda, largura, !vertical),
                        cz,
                    )
                }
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
