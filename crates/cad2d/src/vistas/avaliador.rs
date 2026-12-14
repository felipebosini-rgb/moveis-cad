//! Onde está, **agora**, o ponto de um objeto do projeto que uma cota segue, e como esse ponto
//! cai no desenho de cada tipo de vista.
//!
//! A geração das cotas e [`religar_cotas`](super::religar_cotas) usam as mesmas funções daqui:
//! uma cota recém-gerada e uma cota religada depois de mudar o modelo ficam, por construção, nos
//! mesmos pontos.

use std::collections::HashMap;

use modelo::{
    Abertura, DirecaoCardeal, Id, LigacaoObjeto, Movel, Nivel, NomeTabela, Parede, PontoPlanta,
    Projeto, ReferenciaObjeto,
};

use super::geo::{P, TOL, dist, dot, sub};
use super::movel::{CaixaDoMovel, caixa_do_movel};
use super::parede::{ParedeGeo, Vao, paredes_do_nivel, vaos_por_parede};
use super::vertical::Olhar;
use super::{AvisoDaVista, ParametrosVista};

/// Como o espaço do projeto (em mm) vira o desenho de uma vista.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProjecaoDaVista {
    /// Planta: o desenho é o próprio plano `x, y` do ambiente.
    Planta,
    /// Elevação de uma parede: `h` ao longo do eixo (espelhado se `olhar` é `ParaDireita`) e a
    /// altura `z`.
    Elevacao { parede: Id<Parede>, olhar: Olhar },
    /// Corte pelo plano vertical que passa por `de` e `ate`.
    Corte {
        de: PontoPlanta,
        ate: PontoPlanta,
        olhar: Olhar,
    },
    /// Detalhe de móvel: frontal (vista 0), superior (1) e lateral esquerda (2), no sistema do
    /// próprio móvel.
    Detalhe,
    /// Fachada externa da edificação olhando para a direção cardeal.
    Fachada { olhando_para: DirecaoCardeal },
    /// Planta de cobertura (projeção horizontal `x, y`).
    Cobertura,
    /// Planta de situação / locação (projeção horizontal `x, y`).
    Situacao,
    /// Planta de forro (B5): projeção horizontal `x, y`, como a planta.
    PlantaDeForro,
    /// Paginação de piso (B5): projeção horizontal `x, y`, como a planta.
    PaginacaoDePiso,
}

/// Um ponto de objeto: no sistema do ambiente (`mundo`) e no do próprio objeto (`local`, que no
/// móvel é o sistema dele e, na parede e na abertura, é igual ao `mundo`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ponto3 {
    pub mundo: [f64; 3],
    pub local: [f64; 3],
}

/// O resultado de avaliar uma ligação num desenho.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum NoDesenho {
    /// O ponto no desenho.
    Ponto(P),
    /// O objeto não existe (mais), não tem corpo ou a referência não combina com ele.
    ObjetoSumiu,
    /// O objeto vale, mas a projeção não: parede da elevação inexistente, corte sem comprimento,
    /// desenho de outro tipo de vista, resultado fora do limite.
    ProjecaoInvalida,
}

/// Arredonda a 1e-6 mm: tira o ruído de ponto flutuante das contas de projeção sem mexer na
/// geometria, e dá números exatos nas vistas.
pub(crate) fn limpar(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// As paredes de um nível, com o índice delas por `Id` e (quando alguma ligação a abertura
/// pede) os vãos de todas, calculados **uma vez** por nível: sem isto cada ponta ligada a uma
/// abertura varria todas as aberturas do projeto e todas as paredes do nível (custo quadrático).
struct NivelAvaliado<'a> {
    paredes: Vec<ParedeGeo>,
    indice: HashMap<Id<Parede>, usize>,
    vaos: Option<HashMap<Id<Parede>, Vec<Vao<'a>>>>,
}

/// O avaliador: guarda a geometria das paredes de cada nível e a caixa de cada móvel, calculadas
/// sob demanda uma vez.
pub(crate) struct Avaliador<'a> {
    pub projeto: &'a Projeto,
    parametros: &'a ParametrosVista,
    niveis: HashMap<Option<Id<Nivel>>, NivelAvaliado<'a>>,
    caixas: HashMap<Id<Movel>, Option<CaixaDoMovel>>,
}

impl<'a> Avaliador<'a> {
    pub(crate) fn novo(projeto: &'a Projeto, parametros: &'a ParametrosVista) -> Self {
        Avaliador {
            projeto,
            parametros,
            niveis: HashMap::new(),
            caixas: HashMap::new(),
        }
    }

    /// Garante a geometria do nível da parede (calculada uma vez) e devolve o nível dela, se a
    /// parede e o ambiente dela existem.
    fn nivel_da_parede(&mut self, id: Id<Parede>) -> Option<Option<Id<Nivel>>> {
        let p = self.projeto.obter(id)?;
        // I3: o nível efetivo da parede (o próprio, ou o do ambiente).
        let nivel = self.projeto.vista().nivel_da_parede(p);
        let (projeto, limites) = (self.projeto, &self.parametros.limites);
        self.niveis.entry(nivel).or_insert_with(|| {
            // Os avisos da geometria já saem na vista que desenha; aqui só interessa o ponto.
            let mut descartados: Vec<AvisoDaVista> = Vec::new();
            let paredes = paredes_do_nivel(projeto, nivel, Some(&[]), limites, &mut descartados);
            let indice = paredes.iter().enumerate().map(|(i, g)| (g.id, i)).collect();
            NivelAvaliado {
                paredes,
                indice,
                vaos: None,
            }
        });
        Some(nivel)
    }

    /// A geometria da parede (com as junções do nível dela), se ela existe e tem corpo.
    pub(crate) fn parede(&mut self, id: Id<Parede>) -> Option<&ParedeGeo> {
        let nivel = self.nivel_da_parede(id)?;
        let n = self.niveis.get(&nivel)?;
        n.indice.get(&id).map(|&i| &n.paredes[i])
    }

    /// A parede e o vão da abertura (os vãos de todas as paredes do nível saem de uma vez só).
    fn vao_da_abertura(&mut self, id: Id<Abertura>) -> Option<(ParedeGeo, Vao<'a>)> {
        let projeto = self.projeto;
        let ab = projeto.obter(id)?;
        let nivel = self.nivel_da_parede(ab.parede)?;
        let NivelAvaliado {
            paredes,
            indice,
            vaos,
        } = self.niveis.get_mut(&nivel)?;
        let g = &paredes[*indice.get(&ab.parede)?];
        let vaos = vaos.get_or_insert_with(|| {
            let todas: Vec<&ParedeGeo> = paredes.iter().collect();
            let mut descartados: Vec<AvisoDaVista> = Vec::new();
            vaos_por_parede(projeto, &todas, &mut descartados)
        });
        let v = *vaos.get(&g.id)?.iter().find(|v| v.id == id)?;
        Some((g.clone(), v))
    }

    fn caixa(&mut self, id: Id<Movel>) -> Option<CaixaDoMovel> {
        let projeto = self.projeto;
        *self
            .caixas
            .entry(id)
            .or_insert_with(|| caixa_do_movel(projeto, id))
    }

    /// O ponto que a ligação segue, ou `None` se o objeto não existe mais (ou não tem corpo, ou a
    /// referência não combina com a tabela dele).
    pub(crate) fn ponto(&mut self, l: &LigacaoObjeto) -> Option<Ponto3> {
        let uuid = l.objeto.id;
        let ponto = match (l.referencia, l.objeto.tabela) {
            (ReferenciaObjeto::Parede { fim, face, topo }, NomeTabela::Paredes) => {
                let g = self.parede(Id::de_uuid(uuid))?;
                let (s, f) = ponta_da_parede(g, fim, face)?;
                let q = g.ponto(s, f);
                let z = if topo { g.altura } else { 0.0 };
                [q.0, q.1, z]
            }
            (ReferenciaObjeto::ParedeNoMeio { face }, NomeTabela::Paredes) => {
                let g = self.parede(Id::de_uuid(uuid))?;
                let k = usize::from(face);
                let f = *g.f.get(k)?;
                let q = g.ponto(g.comprimento / 2.0, f);
                [q.0, q.1, 0.0]
            }
            (ReferenciaObjeto::Abertura { fim, face, topo }, NomeTabela::Aberturas) => {
                let id: Id<Abertura> = Id::de_uuid(uuid);
                let (g, v) = self.vao_da_abertura(id)?;
                let (_, f) = ponta_da_parede(&g, false, face)?;
                let s = if fim { v.s1 } else { v.s0 };
                let q = g.ponto(s, f);
                [q.0, q.1, if topo { v.topo } else { v.base }]
            }
            (
                ReferenciaObjeto::Movel {
                    x_max,
                    y_max,
                    z_max,
                },
                NomeTabela::Moveis,
            ) => {
                let id: Id<Movel> = Id::de_uuid(uuid);
                let m = self.projeto.obter(id)?;
                let caixa = self.caixa(id)?;
                let local = caixa.canto([x_max, y_max, z_max]);
                let mundo = m.posicao.aplicar(local);
                return (mundo.iter().all(|v| v.is_finite())).then_some(Ponto3 { mundo, local });
            }
            _ => return None,
        };
        (ponto.iter().all(|v| v.is_finite())).then_some(Ponto3 {
            mundo: ponto,
            local: ponto,
        })
    }

    /// Onde a ligação cai no desenho da `projecao` (na `vista` dela, que só importa no detalhe).
    pub(crate) fn no_desenho(
        &mut self,
        projecao: &ProjecaoDaVista,
        l: &LigacaoObjeto,
    ) -> Option<P> {
        match self.avaliar(projecao, l) {
            NoDesenho::Ponto(p) => Some(p),
            NoDesenho::ObjetoSumiu | NoDesenho::ProjecaoInvalida => None,
        }
    }

    /// Como [`no_desenho`](Self::no_desenho), mas distingue o objeto que sumiu (ou perdeu o
    /// corpo, ou não combina com a ligação) da projeção que não vale agora.
    pub(crate) fn avaliar(&mut self, projecao: &ProjecaoDaVista, l: &LigacaoObjeto) -> NoDesenho {
        let Some(p) = self.ponto(l) else {
            return NoDesenho::ObjetoSumiu;
        };
        match self.projetar(projecao, l, &p) {
            Some(r) => NoDesenho::Ponto(r),
            None => NoDesenho::ProjecaoInvalida,
        }
    }

    pub(crate) fn projetar(
        &mut self,
        projecao: &ProjecaoDaVista,
        l: &LigacaoObjeto,
        p: &Ponto3,
    ) -> Option<P> {
        let r = match *projecao {
            ProjecaoDaVista::Planta
            | ProjecaoDaVista::Cobertura
            | ProjecaoDaVista::Situacao
            | ProjecaoDaVista::PlantaDeForro
            | ProjecaoDaVista::PaginacaoDePiso => (p.mundo[0], p.mundo[1]),
            ProjecaoDaVista::Fachada { olhando_para } => {
                let h = match olhando_para {
                    DirecaoCardeal::Norte => p.mundo[0],
                    DirecaoCardeal::Sul => -p.mundo[0],
                    DirecaoCardeal::Leste => -p.mundo[1],
                    DirecaoCardeal::Oeste => p.mundo[1],
                };
                (h, p.mundo[2])
            }
            ProjecaoDaVista::Elevacao { parede, olhar } => {
                let g = self.parede(parede)?;
                let s = dot(sub((p.mundo[0], p.mundo[1]), g.inicio), g.u);
                (olhar.h(s, g.comprimento), p.mundo[2])
            }
            ProjecaoDaVista::Corte { de, ate, olhar } => {
                let (a, b) = ((de.x, de.y), (ate.x, ate.y));
                let comp = dist(a, b);
                if comp.is_nan() || comp <= TOL {
                    return None;
                }
                let u = ((b.0 - a.0) / comp, (b.1 - a.1) / comp);
                let s = dot(sub((p.mundo[0], p.mundo[1]), a), u);
                (olhar.h(s, comp), p.mundo[2])
            }
            ProjecaoDaVista::Detalhe => {
                let id: Id<Movel> = Id::de_uuid(l.objeto.id);
                let c = self.caixa(id)?;
                let (w, d) = (c.max[0] - c.min[0], c.max[1] - c.min[1]);
                let folga = 12.0 * self.parametros.escala_valida();
                let [x, y, z] = p.local;
                match l.vista {
                    0 => (x - c.min[0], z - c.min[2]),
                    1 => (x - c.min[0], (y - c.min[1]) - folga - d),
                    2 => (w + folga + (c.max[1] - y), z - c.min[2]),
                    _ => return None,
                }
            }
        };
        (r.0.is_finite() && r.1.is_finite()).then_some((limpar(r.0), limpar(r.1)))
    }
}

/// A posição (ao longo do eixo e na normal) da ponta `fim` da parede na face `face` (0 e 1: as
/// faces, já com a junção; 2: o eixo).
fn ponta_da_parede(g: &ParedeGeo, fim: bool, face: u8) -> Option<(f64, f64)> {
    match face {
        0 | 1 => {
            let k = usize::from(face);
            Some((if fim { g.s_fim[k] } else { g.s_ini[k] }, g.f[k]))
        }
        2 => Some((if fim { g.comprimento } else { 0.0 }, 0.0)),
        _ => None,
    }
}
