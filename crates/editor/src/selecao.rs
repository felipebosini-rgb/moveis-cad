//! Seleção e a regra de hierarquia.
//!
//! - **Clique** seleciona o **móvel** da chapa clicada (decoração importada é um objeto só).
//! - **Duplo clique** numa chapa **entra no móvel** (o contexto vira o móvel) e seleciona a
//!   **chapa**. Dentro do contexto, o clique numa chapa daquele móvel seleciona a chapa.
//! - **Esc** sai do contexto (o móvel fica selecionado); sem contexto, limpa a seleção.
//! - **Caixa de seleção**: da esquerda para a direita pega só o que está **inteiro** dentro;
//!   da direita para a esquerda pega o que **toca**. Usa as caixas envolventes projetadas na
//!   tela.
//! - **Shift** alterna, **Ctrl** soma, **Ctrl+Shift** tira (como no SketchUp).

use std::collections::BTreeSet;

use modelo::{Chapa, Id, Movel, ObjetoMalha};
use vista3d::ReferenciaObjeto;

use crate::mouse::Modificadores;

/// Um item selecionado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    Movel(Id<Movel>),
    Chapa(Id<Chapa>),
    Decoracao(Id<ObjetoMalha>),
}

/// Em que nível da hierarquia a seleção está.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contexto {
    /// Nível dos móveis e decorações.
    Raiz,
    /// Dentro de um móvel: as chapas dele são selecionáveis.
    Movel(Id<Movel>),
}

/// Como uma nova seleção se combina com a anterior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModoSelecao {
    Substituir,
    Somar,
    Tirar,
    Alternar,
}

impl ModoSelecao {
    pub fn dos_modificadores(m: Modificadores) -> Self {
        match (m.ctrl, m.shift) {
            (true, true) => ModoSelecao::Tirar,
            (true, false) => ModoSelecao::Somar,
            (false, true) => ModoSelecao::Alternar,
            (false, false) => ModoSelecao::Substituir,
        }
    }
}

/// A seleção atual e o contexto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selecao {
    itens: BTreeSet<Item>,
    contexto: Contexto,
}

impl Default for Selecao {
    fn default() -> Self {
        Selecao {
            itens: BTreeSet::new(),
            contexto: Contexto::Raiz,
        }
    }
}

impl Selecao {
    pub fn itens(&self) -> impl Iterator<Item = Item> + '_ {
        self.itens.iter().copied()
    }

    pub fn contem(&self, item: Item) -> bool {
        self.itens.contains(&item)
    }

    pub fn e_vazia(&self) -> bool {
        self.itens.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.e_vazia()
    }

    pub fn len(&self) -> usize {
        self.itens.len()
    }

    pub fn contexto(&self) -> Contexto {
        self.contexto
    }

    pub fn limpar(&mut self) {
        self.itens.clear();
    }

    /// O item que um clique no objeto seleciona, no contexto atual.
    fn item_do_clique(&self, alvo: ReferenciaObjeto) -> Item {
        match (self.contexto, alvo) {
            (Contexto::Movel(atual), ReferenciaObjeto::Chapa { chapa, movel })
                if atual == movel =>
            {
                Item::Chapa(chapa)
            }
            (_, ReferenciaObjeto::Chapa { movel, .. }) => Item::Movel(movel),
            (_, ReferenciaObjeto::Decoracao { malha }) => Item::Decoracao(malha),
        }
    }

    /// Se o objeto fica fora do contexto atual (clicar nele sai do contexto).
    fn fora_do_contexto(&self, alvo: ReferenciaObjeto) -> bool {
        match (self.contexto, alvo) {
            (Contexto::Raiz, _) => false,
            (Contexto::Movel(atual), ReferenciaObjeto::Chapa { movel, .. }) => atual != movel,
            (Contexto::Movel(_), ReferenciaObjeto::Decoracao { .. }) => true,
        }
    }

    /// Clique simples. `alvo` é o objeto sob o cursor (`None` = fundo).
    pub fn clicar(&mut self, alvo: Option<ReferenciaObjeto>, modo: ModoSelecao) {
        let Some(alvo) = alvo else {
            if modo == ModoSelecao::Substituir {
                self.itens.clear();
            }
            return;
        };
        if self.fora_do_contexto(alvo) {
            self.contexto = Contexto::Raiz;
            if modo == ModoSelecao::Substituir {
                self.itens.clear();
            }
        }
        let item = self.item_do_clique(alvo);
        self.combinar([item], modo);
    }

    /// Duplo clique: numa chapa, entra no móvel e seleciona a chapa; numa decoração,
    /// seleciona-a; no fundo, sai do contexto e limpa.
    pub fn duplo_clique(&mut self, alvo: Option<ReferenciaObjeto>) {
        match alvo {
            Some(ReferenciaObjeto::Chapa { chapa, movel }) => {
                self.contexto = Contexto::Movel(movel);
                self.itens.clear();
                self.itens.insert(Item::Chapa(chapa));
            }
            Some(ReferenciaObjeto::Decoracao { malha }) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::Decoracao(malha));
            }
            None => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
            }
        }
    }

    /// Esc: dentro de um móvel, sai e deixa o móvel selecionado; fora, limpa a seleção.
    pub fn esc(&mut self) {
        match self.contexto {
            Contexto::Movel(m) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::Movel(m));
            }
            Contexto::Raiz => self.itens.clear(),
        }
    }

    /// Combina itens (resultado de uma caixa de seleção, por exemplo) com a seleção.
    pub fn combinar(&mut self, itens: impl IntoIterator<Item = Item>, modo: ModoSelecao) {
        if modo == ModoSelecao::Substituir {
            self.itens.clear();
        }
        for item in itens {
            match modo {
                ModoSelecao::Substituir | ModoSelecao::Somar => {
                    self.itens.insert(item);
                }
                ModoSelecao::Tirar => {
                    self.itens.remove(&item);
                }
                ModoSelecao::Alternar => {
                    if !self.itens.remove(&item) {
                        self.itens.insert(item);
                    }
                }
            }
        }
    }

    /// Tira o que deixou de existir (depois de desfazer, por exemplo). `existe` diz se o item
    /// ainda está no projeto; contexto de móvel que sumiu volta à raiz.
    pub fn manter_so(&mut self, existe: impl Fn(Item) -> bool) {
        self.itens.retain(|i| existe(*i));
        if let Contexto::Movel(m) = self.contexto
            && !existe(Item::Movel(m))
        {
            self.contexto = Contexto::Raiz;
        }
    }
}

/// Retângulo na tela, em pixels (`x0 <= x1`, `y0 <= y1`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Retangulo {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Retangulo {
    /// Retângulo entre dois cantos quaisquer.
    pub fn de_cantos(a: (f64, f64), b: (f64, f64)) -> Self {
        Retangulo {
            x0: a.0.min(b.0),
            y0: a.1.min(b.1),
            x1: a.0.max(b.0),
            y1: a.1.max(b.1),
        }
    }

    /// Menor retângulo que contém os pontos; `None` se não há pontos.
    pub fn de_pontos(pontos: impl IntoIterator<Item = (f64, f64)>) -> Option<Self> {
        let mut r: Option<Retangulo> = None;
        for p in pontos {
            r = Some(match r {
                None => Retangulo::de_cantos(p, p),
                Some(r) => Retangulo {
                    x0: r.x0.min(p.0),
                    y0: r.y0.min(p.1),
                    x1: r.x1.max(p.0),
                    y1: r.y1.max(p.1),
                },
            });
        }
        r
    }

    /// Se `outro` está inteiro dentro deste.
    pub fn contem(&self, outro: &Retangulo) -> bool {
        outro.x0 >= self.x0 && outro.x1 <= self.x1 && outro.y0 >= self.y0 && outro.y1 <= self.y1
    }

    /// Se os dois se tocam (inclui encostar na borda).
    pub fn cruza(&self, outro: &Retangulo) -> bool {
        self.x0 <= outro.x1 && outro.x0 <= self.x1 && self.y0 <= outro.y1 && outro.y0 <= self.y1
    }

    pub fn largura(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn altura(&self) -> f64 {
        self.y1 - self.y0
    }
}

/// Um item candidato à caixa de seleção, com os retângulos projetados das suas partes (um
/// móvel tem um por chapa).
#[derive(Clone, Debug, PartialEq)]
pub struct Candidato {
    pub item: Item,
    pub retangulos: Vec<Retangulo>,
}

/// Aplica a regra da caixa: `da_esquerda_para_a_direita` pede os itens **inteiros** dentro
/// da caixa (todas as partes); caso contrário, os que **tocam** (alguma parte). Candidato sem
/// retângulo (fora da tela) nunca é pego.
pub fn selecionar_por_caixa(
    caixa: &Retangulo,
    da_esquerda_para_a_direita: bool,
    candidatos: &[Candidato],
) -> Vec<Item> {
    candidatos
        .iter()
        .filter(|c| !c.retangulos.is_empty())
        .filter(|c| {
            if da_esquerda_para_a_direita {
                c.retangulos.iter().all(|r| caixa.contem(r))
            } else {
                c.retangulos.iter().any(|r| caixa.cruza(r))
            }
        })
        .map(|c| c.item)
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn movel() -> Id<Movel> {
        Id::novo()
    }
    fn chapa_de(m: Id<Movel>) -> (Id<Chapa>, ReferenciaObjeto) {
        let c = Id::novo();
        (c, ReferenciaObjeto::Chapa { chapa: c, movel: m })
    }

    #[test]
    fn clique_em_chapa_seleciona_o_movel() {
        let m = movel();
        let (_, r) = chapa_de(m);
        let mut s = Selecao::default();
        s.clicar(Some(r), ModoSelecao::Substituir);
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Movel(m)]);
        assert_eq!(s.contexto(), Contexto::Raiz);
    }

    #[test]
    fn clique_em_chapas_do_mesmo_movel_nao_duplica() {
        let m = movel();
        let (_, a) = chapa_de(m);
        let (_, b) = chapa_de(m);
        let mut s = Selecao::default();
        s.clicar(Some(a), ModoSelecao::Somar);
        s.clicar(Some(b), ModoSelecao::Somar);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn clique_em_decoracao_seleciona_a_decoracao() {
        let d = Id::novo();
        let mut s = Selecao::default();
        s.clicar(
            Some(ReferenciaObjeto::Decoracao { malha: d }),
            ModoSelecao::Substituir,
        );
        assert!(s.contem(Item::Decoracao(d)));
    }

    #[test]
    fn duplo_clique_entra_no_movel_e_seleciona_a_chapa() {
        let m = movel();
        let (c, r) = chapa_de(m);
        let mut s = Selecao::default();
        s.clicar(Some(r), ModoSelecao::Substituir);
        s.duplo_clique(Some(r));
        assert_eq!(s.contexto(), Contexto::Movel(m));
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Chapa(c)]);
    }

    #[test]
    fn dentro_do_movel_o_clique_seleciona_chapas() {
        let m = movel();
        let (c1, r1) = chapa_de(m);
        let (c2, r2) = chapa_de(m);
        let mut s = Selecao::default();
        s.duplo_clique(Some(r1));
        s.clicar(Some(r2), ModoSelecao::Substituir);
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Chapa(c2)]);
        s.clicar(Some(r1), ModoSelecao::Somar);
        assert!(s.contem(Item::Chapa(c1)) && s.contem(Item::Chapa(c2)));
        assert_eq!(s.contexto(), Contexto::Movel(m));
    }

    #[test]
    fn clique_em_outro_movel_sai_do_contexto() {
        let m1 = movel();
        let m2 = movel();
        let (_, r1) = chapa_de(m1);
        let (_, r2) = chapa_de(m2);
        let mut s = Selecao::default();
        s.duplo_clique(Some(r1));
        s.clicar(Some(r2), ModoSelecao::Substituir);
        assert_eq!(s.contexto(), Contexto::Raiz);
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Movel(m2)]);
    }

    #[test]
    fn clique_em_decoracao_de_dentro_do_movel_sai_do_contexto() {
        let m = movel();
        let (_, r) = chapa_de(m);
        let d = Id::novo();
        let mut s = Selecao::default();
        s.duplo_clique(Some(r));
        s.clicar(
            Some(ReferenciaObjeto::Decoracao { malha: d }),
            ModoSelecao::Substituir,
        );
        assert_eq!(s.contexto(), Contexto::Raiz);
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Decoracao(d)]);
    }

    #[test]
    fn esc_sai_do_contexto_deixando_o_movel_e_depois_limpa() {
        let m = movel();
        let (_, r) = chapa_de(m);
        let mut s = Selecao::default();
        s.duplo_clique(Some(r));
        s.esc();
        assert_eq!(s.contexto(), Contexto::Raiz);
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Movel(m)]);
        s.esc();
        assert!(s.e_vazia());
    }

    #[test]
    fn clique_no_fundo_limpa_so_sem_modificador() {
        let m = movel();
        let (_, r) = chapa_de(m);
        let mut s = Selecao::default();
        s.clicar(Some(r), ModoSelecao::Substituir);
        s.clicar(None, ModoSelecao::Somar);
        assert_eq!(s.len(), 1);
        s.clicar(None, ModoSelecao::Alternar);
        assert_eq!(s.len(), 1);
        s.clicar(None, ModoSelecao::Substituir);
        assert!(s.e_vazia());
    }

    #[test]
    fn duplo_clique_no_fundo_sai_do_contexto_e_limpa() {
        let m = movel();
        let (_, r) = chapa_de(m);
        let mut s = Selecao::default();
        s.duplo_clique(Some(r));
        s.duplo_clique(None);
        assert_eq!(s.contexto(), Contexto::Raiz);
        assert!(s.e_vazia());
    }

    #[test]
    fn modificadores_somam_tiram_e_alternam() {
        assert_eq!(
            ModoSelecao::dos_modificadores(Modificadores::NENHUM),
            ModoSelecao::Substituir
        );
        assert_eq!(
            ModoSelecao::dos_modificadores(Modificadores::CTRL),
            ModoSelecao::Somar
        );
        assert_eq!(
            ModoSelecao::dos_modificadores(Modificadores::SHIFT),
            ModoSelecao::Alternar
        );
        assert_eq!(
            ModoSelecao::dos_modificadores(Modificadores {
                shift: true,
                ctrl: true,
                alt: false
            }),
            ModoSelecao::Tirar
        );
        let (m1, m2) = (movel(), movel());
        let (_, r1) = chapa_de(m1);
        let (_, r2) = chapa_de(m2);
        let mut s = Selecao::default();
        s.clicar(Some(r1), ModoSelecao::Substituir);
        s.clicar(Some(r2), ModoSelecao::Somar);
        assert_eq!(s.len(), 2);
        s.clicar(Some(r1), ModoSelecao::Alternar);
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Movel(m2)]);
        s.clicar(Some(r2), ModoSelecao::Tirar);
        assert!(s.e_vazia());
    }

    #[test]
    fn manter_so_tira_o_que_sumiu_e_o_contexto() {
        let m = movel();
        let (c, r) = chapa_de(m);
        let mut s = Selecao::default();
        s.duplo_clique(Some(r));
        s.manter_so(|i| i != Item::Movel(m));
        assert_eq!(s.contexto(), Contexto::Raiz);
        assert!(s.contem(Item::Chapa(c)));
        s.manter_so(|_| false);
        assert!(s.e_vazia());
    }

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Retangulo {
        Retangulo { x0, y0, x1, y1 }
    }

    #[test]
    fn caixa_esquerda_para_direita_pega_so_o_que_esta_inteiro() {
        let (dentro, metade, fora) = (
            Item::Movel(movel()),
            Item::Movel(movel()),
            Item::Movel(movel()),
        );
        let candidatos = vec![
            Candidato {
                item: dentro,
                retangulos: vec![rect(10.0, 10.0, 20.0, 20.0)],
            },
            Candidato {
                item: metade,
                retangulos: vec![rect(40.0, 40.0, 70.0, 70.0)],
            },
            Candidato {
                item: fora,
                retangulos: vec![rect(200.0, 200.0, 210.0, 210.0)],
            },
        ];
        let caixa = rect(0.0, 0.0, 50.0, 50.0);
        assert_eq!(
            selecionar_por_caixa(&caixa, true, &candidatos),
            vec![dentro]
        );
    }

    #[test]
    fn caixa_direita_para_esquerda_pega_o_que_toca() {
        let (dentro, metade, fora) = (
            Item::Movel(movel()),
            Item::Movel(movel()),
            Item::Movel(movel()),
        );
        let candidatos = vec![
            Candidato {
                item: dentro,
                retangulos: vec![rect(10.0, 10.0, 20.0, 20.0)],
            },
            Candidato {
                item: metade,
                retangulos: vec![rect(40.0, 40.0, 70.0, 70.0)],
            },
            Candidato {
                item: fora,
                retangulos: vec![rect(200.0, 200.0, 210.0, 210.0)],
            },
        ];
        let caixa = rect(0.0, 0.0, 50.0, 50.0);
        assert_eq!(
            selecionar_por_caixa(&caixa, false, &candidatos),
            vec![dentro, metade]
        );
    }

    #[test]
    fn movel_com_varias_chapas_so_entra_inteiro_se_todas_estao_dentro() {
        let m = Item::Movel(movel());
        let c = vec![Candidato {
            item: m,
            retangulos: vec![rect(10.0, 10.0, 20.0, 20.0), rect(40.0, 10.0, 60.0, 20.0)],
        }];
        let caixa = rect(0.0, 0.0, 50.0, 50.0);
        assert!(selecionar_por_caixa(&caixa, true, &c).is_empty());
        assert_eq!(selecionar_por_caixa(&caixa, false, &c), vec![m]);
    }

    #[test]
    fn candidato_sem_retangulo_nunca_e_pego() {
        let c = vec![Candidato {
            item: Item::Movel(movel()),
            retangulos: vec![],
        }];
        let caixa = rect(-1e9, -1e9, 1e9, 1e9);
        assert!(selecionar_por_caixa(&caixa, true, &c).is_empty());
        assert!(selecionar_por_caixa(&caixa, false, &c).is_empty());
    }

    #[test]
    fn retangulo_de_cantos_normaliza_e_encostar_conta_como_tocar() {
        let r = Retangulo::de_cantos((50.0, 60.0), (10.0, 20.0));
        assert_eq!(r, rect(10.0, 20.0, 50.0, 60.0));
        assert!(r.cruza(&rect(50.0, 60.0, 70.0, 80.0)));
        assert!(!r.cruza(&rect(51.0, 60.0, 70.0, 80.0)));
        assert!(r.contem(&r));
        assert_eq!((r.largura(), r.altura()), (40.0, 40.0));
        assert_eq!(Retangulo::de_pontos([]), None);
        assert_eq!(
            Retangulo::de_pontos([(1.0, 5.0), (3.0, 2.0)]),
            Some(rect(1.0, 2.0, 3.0, 5.0))
        );
    }
}
