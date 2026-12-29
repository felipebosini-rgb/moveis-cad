//! Seleção e a regra de hierarquia.
//!
//! - **Clique** seleciona o **móvel** da chapa clicada (decoração importada é um objeto só).
//! - **Duplo clique** numa chapa **entra no móvel** (o contexto vira o móvel) e seleciona a
//!   **chapa**. Dentro do contexto, o clique numa chapa daquele móvel seleciona a chapa.
//! - **Esc** sai do contexto (o móvel fica selecionado); sem contexto, limpa a seleção.
//! - **Caixa de seleção**: da esquerda para a direita pega só o que está **inteiro** dentro;
//!   da direita para a esquerda pega o que **toca**. "Dentro" usa os vértices reais da malha
//!   projetados; "toca" testa o retângulo contra os **triângulos** projetados (com recorte
//!   dos que passam para trás da câmera). Nada de caixa envolvente do mundo: ela é bem maior
//!   que a silhueta de uma chapa fina ou girada.
//! - **Shift** alterna, **Ctrl** soma, **Ctrl+Shift** tira (como no SketchUp).

use std::collections::BTreeSet;

use modelo::{
    Abertura, Chapa, Cobertura, Eletroduto, Escada, Id, Laje, Movel, ObjetoLivre, ObjetoMalha,
    Parede, Pilar, Ponto, Viga,
};
use vista3d::corte::recortar_triangulo_pelo_corte;
use vista3d::matematica::{Mat4, recortar};
use vista3d::{MalhaMundo, PlanoDeCorte, ReferenciaObjeto};

use crate::mouse::Modificadores;

/// Um item selecionado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    Movel(Id<Movel>),
    Chapa(Id<Chapa>),
    Decoracao(Id<ObjetoMalha>),
    /// Objeto de modelo livre (modelagem do usuário). Seleciona, move e gira como a decoração; nada de
    /// editar por dentro nesta etapa.
    ModeloLivre(Id<ObjetoLivre>),
    /// Luminária criada na sessão (por exemplo via "Pôr luminária aqui" do B14).
    Luminaria(modelo::Uuid),
    Pilar(Id<Pilar>),
    Viga(Id<Viga>),
    Laje(Id<Laje>),
    Parede(Id<Parede>),
    /// Abertura (porta, janela ou vão) de uma parede. A vista 3D seleciona a esquadria dela (a porta ou a
    /// janela no vão, PR 8); o vão sem folha não tem o que clicar. A planta seleciona e a apaga.
    Abertura(Id<Abertura>),
    Escada(Id<Escada>),
    Ponto(Id<Ponto>),
    /// Eletroduto da planta de instalações (E6a). Seleciona e apaga; a curva muda arrastando o meio.
    Eletroduto(Id<Eletroduto>),
    Cobertura(Id<Cobertura>),
}

impl Item {
    /// O `uuid` do objeto do modelo que este item é (o que as entidades geradas da planta levam),
    /// ou `None` para o que não é objeto do modelo gerado (chapa, luminária). A decoração entra pelo
    /// `uuid` da malha. A planta desenha decoração que tenha contorno (importado em quarentena inclusive),
    /// então quem filtra os comandos da planta tem de conferir se é eletrodoméstico (`parametrico`).
    pub fn uuid_do_modelo(&self) -> Option<modelo::Uuid> {
        match self {
            Item::Decoracao(d) => Some(d.uuid()),
            Item::Movel(m) => Some(m.uuid()),
            Item::Parede(p) => Some(p.uuid()),
            Item::Abertura(a) => Some(a.uuid()),
            Item::Pilar(p) => Some(p.uuid()),
            Item::Viga(v) => Some(v.uuid()),
            Item::Laje(l) => Some(l.uuid()),
            Item::Escada(e) => Some(e.uuid()),
            Item::Ponto(p) => Some(p.uuid()),
            Item::Eletroduto(e) => Some(e.uuid()),
            Item::Cobertura(c) => Some(c.uuid()),
            Item::Chapa(_) | Item::ModeloLivre(_) | Item::Luminaria(_) => None,
        }
    }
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

    /// Seleciona só `item` e volta ao nível raiz (sai do contexto do móvel). É o que acontece
    /// depois de importar uma decoração: um Esc em seguida limpa a seleção em vez de
    /// trocá-la pelo móvel em que se estava.
    pub fn selecionar_so(&mut self, item: Item) {
        self.contexto = Contexto::Raiz;
        self.itens.clear();
        self.itens.insert(item);
    }

    /// Um clique numa entidade gerada da planta: o objeto do modelo entra na seleção (`Somar`), sai
    /// (`Tirar`) ou é o único (`Substituir`), e a seleção volta ao nível raiz (a planta não tem o
    /// contexto de móvel da vista 3D).
    pub fn clicar_objeto_do_modelo(&mut self, item: Item, modo: ModoSelecao) {
        self.contexto = Contexto::Raiz;
        self.combinar([item], modo);
    }

    /// Entra no contexto do móvel sem selecionar nada novo. Se já está nele, não muda nada (as
    /// chapas selecionadas ficam); se vem de fora, os itens de antes (de outro nível) saem.
    pub fn entrar_no_movel(&mut self, movel: Id<Movel>) {
        if self.contexto != Contexto::Movel(movel) {
            self.contexto = Contexto::Movel(movel);
            self.itens.clear();
        }
    }

    /// O item que um clique no objeto seleciona, no contexto atual.
    fn item_do_clique(&self, alvo: ReferenciaObjeto) -> Option<Item> {
        match (self.contexto, alvo) {
            (Contexto::Movel(atual), ReferenciaObjeto::Chapa { chapa, movel })
                if atual == movel =>
            {
                Some(Item::Chapa(chapa))
            }
            (_, ReferenciaObjeto::Chapa { movel, .. }) => Some(Item::Movel(movel)),
            // A ferragem (tubo do cabideiro ou desenho da ferragem) é do móvel: o clique seleciona o
            // móvel.
            (_, ReferenciaObjeto::Ferragem { movel, .. })
            | (_, ReferenciaObjeto::FerragemDesenhada { movel, .. })
            | (_, ReferenciaObjeto::Bancada { movel }) => Some(Item::Movel(movel)),
            (_, ReferenciaObjeto::Decoracao { malha }) => Some(Item::Decoracao(malha)),
            (_, ReferenciaObjeto::ModeloLivre { objeto }) => Some(Item::ModeloLivre(objeto)),
            (_, ReferenciaObjeto::Parede { parede }) => Some(Item::Parede(parede)),
            // A esquadria clicada seleciona a abertura (a mesma que a planta seleciona), nunca a parede.
            (_, ReferenciaObjeto::Abertura { abertura }) => Some(Item::Abertura(abertura)),
            (_, ReferenciaObjeto::Pilar { pilar }) => Some(Item::Pilar(pilar)),
            (_, ReferenciaObjeto::Viga { viga }) => Some(Item::Viga(viga)),
            (_, ReferenciaObjeto::Laje { laje }) => Some(Item::Laje(laje)),
            (_, ReferenciaObjeto::Cobertura { .. })
            | (_, ReferenciaObjeto::Escada { .. })
            | (_, ReferenciaObjeto::Piso { .. })
            | (_, ReferenciaObjeto::Forro { .. })
            | (_, ReferenciaObjeto::Ponto { .. }) => None,
        }
    }

    /// O objeto é a ferragem (tubo/bancada) do móvel do contexto em que se está.
    fn e_ferragem_do_contexto(&self, alvo: ReferenciaObjeto) -> bool {
        matches!(
            (self.contexto, alvo),
            (Contexto::Movel(atual), ReferenciaObjeto::Ferragem { movel, .. })
                | (Contexto::Movel(atual), ReferenciaObjeto::FerragemDesenhada { movel, .. })
                | (Contexto::Movel(atual), ReferenciaObjeto::Bancada { movel })
                if atual == movel
        )
    }

    /// Se o objeto fica fora do contexto atual (clicar nele sai do contexto).
    fn fora_do_contexto(&self, alvo: ReferenciaObjeto) -> bool {
        match (self.contexto, alvo) {
            (Contexto::Raiz, _) => false,
            (Contexto::Movel(atual), ReferenciaObjeto::Chapa { movel, .. })
            | (Contexto::Movel(atual), ReferenciaObjeto::Ferragem { movel, .. })
            | (Contexto::Movel(atual), ReferenciaObjeto::FerragemDesenhada { movel, .. })
            | (Contexto::Movel(atual), ReferenciaObjeto::Bancada { movel }) => atual != movel,
            (
                Contexto::Movel(_),
                ReferenciaObjeto::Decoracao { .. }
                | ReferenciaObjeto::ModeloLivre { .. }
                | ReferenciaObjeto::Parede { .. }
                | ReferenciaObjeto::Abertura { .. }
                | ReferenciaObjeto::Pilar { .. }
                | ReferenciaObjeto::Viga { .. }
                | ReferenciaObjeto::Laje { .. }
                | ReferenciaObjeto::Cobertura { .. }
                | ReferenciaObjeto::Piso { .. }
                | ReferenciaObjeto::Forro { .. }
                | ReferenciaObjeto::Ponto { .. }
                | ReferenciaObjeto::Escada { .. },
            ) => true,
        }
    }

    /// Clique simples. `alvo` é o objeto sob o cursor (`None` = fundo). Dentro do próprio móvel
    /// (a edição aberta), o tubo do cabideiro não é um item selecionável: o clique nele é o clique
    /// no fundo.
    pub fn clicar(&mut self, alvo: Option<ReferenciaObjeto>, modo: ModoSelecao) {
        let alvo = alvo.filter(|a| !self.e_ferragem_do_contexto(*a));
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
        if let Some(item) = self.item_do_clique(alvo) {
            self.combinar([item], modo);
        } else if modo == ModoSelecao::Substituir {
            self.itens.clear();
        }
    }

    /// Duplo clique: numa chapa, entra no móvel e seleciona a chapa; numa decoração,
    /// seleciona-a; no fundo, sai do contexto e limpa.
    pub fn duplo_clique(&mut self, alvo: Option<ReferenciaObjeto>) {
        match alvo {
            // Dentro do próprio móvel, o tubo do cabideiro não é item: o duplo clique só fica no
            // móvel, sem item selecionado.
            Some(a) if self.e_ferragem_do_contexto(a) => self.itens.clear(),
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
            Some(ReferenciaObjeto::ModeloLivre { objeto }) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::ModeloLivre(objeto));
            }
            Some(ReferenciaObjeto::Pilar { pilar }) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::Pilar(pilar));
            }
            Some(ReferenciaObjeto::Viga { viga }) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::Viga(viga));
            }
            Some(ReferenciaObjeto::Laje { laje }) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::Laje(laje));
            }
            // A ferragem (tubo do cabideiro) não tem contexto próprio: seleciona o móvel dela.
            Some(ReferenciaObjeto::Ferragem { movel, .. })
            | Some(ReferenciaObjeto::FerragemDesenhada { movel, .. })
            | Some(ReferenciaObjeto::Bancada { movel }) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::Movel(movel));
            }
            Some(ReferenciaObjeto::Parede { parede }) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::Parede(parede));
            }
            Some(ReferenciaObjeto::Abertura { abertura }) => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
                self.itens.insert(Item::Abertura(abertura));
            }
            Some(ReferenciaObjeto::Cobertura { .. })
            | Some(ReferenciaObjeto::Piso { .. })
            | Some(ReferenciaObjeto::Forro { .. })
            | Some(ReferenciaObjeto::Ponto { .. })
            | Some(ReferenciaObjeto::Escada { .. })
            | None => {
                self.contexto = Contexto::Raiz;
                self.itens.clear();
            }
        }
    }

    /// Entra no móvel e seleciona só a chapa (o que "Ver peça" da exportação pede).
    pub fn selecionar_chapa(&mut self, movel: Id<Movel>, chapa: Id<Chapa>) {
        self.duplo_clique(Some(ReferenciaObjeto::Chapa { chapa, movel }));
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

/// Uma parte projetada na tela (uma chapa, uma decoração): o retângulo envolvente dos
/// vértices reais e os triângulos, em pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct ParteProjetada {
    /// Menor retângulo que contém os vértices reais projetados (e os pontos de recorte).
    pub envolvente: Retangulo,
    pub triangulos: Vec<[(f64, f64); 3]>,
}

/// Está do lado de dentro do plano próximo? No espaço de recorte do wgpu (profundidade 0..1)
/// o plano próximo é `z = 0`, tanto na perspectiva (onde ele é `w = perto`, sempre positivo)
/// quanto na paralela. Recortar aí, e não em `w ≈ 0`, mantém as coordenadas de tela de um
/// triângulo que cruza o plano da câmera limitadas (ordem de `tamanho / perto · pixels`, e não
/// 1e15), o que importa para a precisão do teste de eixos separadores; e é o que se vê na tela.
fn a_frente_do_plano_proximo(c: &[f64; 4]) -> bool {
    c[2] >= 0.0
}

impl ParteProjetada {
    /// Uma parte que é só um retângulo cheio (dois triângulos); útil em testes.
    pub fn de_retangulo(r: Retangulo) -> Self {
        let (a, b, c, d) = ((r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1));
        ParteProjetada {
            envolvente: r,
            triangulos: vec![[a, b, c], [a, c, d]],
        }
    }

    /// Projeta a malha (`vp` é projeção · visão, em `f64`) para uma imagem
    /// `largura × altura`. Triângulos que cruzam o plano próximo da câmera são recortados nele;
    /// os inteiros atrás dele somem. `None` se nada da malha fica à frente da câmera.
    pub fn de_malha(malha: &MalhaMundo, vp: &Mat4, largura: f64, altura: f64) -> Option<Self> {
        Self::de_malha_visivel(malha, vp, largura, altura, None)
    }

    /// Como [`de_malha`](Self::de_malha), mas com o plano de corte da vista 3D: triângulos que
    /// estão inteiros do lado retirado não entram (não se seleciona o que está escondido).
    /// Triângulo que cruza o plano conta, pelo lado que fica.
    pub fn de_malha_visivel(
        malha: &MalhaMundo,
        vp: &Mat4,
        largura: f64,
        altura: f64,
        corte: Option<&PlanoDeCorte>,
    ) -> Option<Self> {
        let tela = |c: &[f64; 4]| {
            (
                (c[0] / c[3] * 0.5 + 0.5) * largura,
                (0.5 - c[1] / c[3] * 0.5) * altura,
            )
        };
        let mut triangulos = Vec::with_capacity(malha.triangulos.len());
        let mut pontos: Vec<(f64, f64)> = Vec::new();
        match corte {
            None => {
                let clip: Vec<[f64; 4]> = malha.posicoes.iter().map(|p| recortar(vp, *p)).collect();
                let pixels: Vec<Option<(f64, f64)>> = clip
                    .iter()
                    .map(|c| a_frente_do_plano_proximo(c).then(|| tela(c)))
                    .collect();
                for t in &malha.triangulos {
                    let idx = t.map(|i| i as usize);
                    if let [Some(a), Some(b), Some(c)] = idx.map(|i| pixels[i]) {
                        triangulos.push([a, b, c]);
                        continue;
                    }
                    // Recorte contra o plano próximo (Sutherland–Hodgman, um plano só).
                    let poligono = recortar_poligono(&[clip[idx[0]], clip[idx[1]], clip[idx[2]]]);
                    let pts: Vec<(f64, f64)> = poligono.iter().map(tela).collect();
                    for k in 1..pts.len().saturating_sub(1) {
                        triangulos.push([pts[0], pts[k], pts[k + 1]]);
                    }
                    pontos.extend(pts);
                }
                pontos.extend(pixels.iter().flatten().copied());
            }
            Some(plano) => {
                // Com o corte, só conta o que fica: cada triângulo é cortado no plano antes de
                // projetar, e a envolvente só leva os pontos desse pedaço.
                for t in &malha.triangulos {
                    let tri = t.map(|i| malha.posicoes[i as usize]);
                    for parte in recortar_triangulo_pelo_corte(tri, plano) {
                        let clip: [[f64; 4]; 3] = parte.map(|p| recortar(vp, p));
                        let poligono = recortar_poligono(&clip);
                        let pts: Vec<(f64, f64)> = poligono.iter().map(tela).collect();
                        for k in 1..pts.len().saturating_sub(1) {
                            triangulos.push([pts[0], pts[k], pts[k + 1]]);
                        }
                        pontos.extend(pts);
                    }
                }
            }
        }
        let envolvente = Retangulo::de_pontos(pontos)?;
        Some(ParteProjetada {
            envolvente,
            triangulos,
        })
    }

    /// Se a parte está inteira dentro da caixa.
    pub fn dentro_de(&self, caixa: &Retangulo) -> bool {
        caixa.contem(&self.envolvente)
    }

    /// Se a caixa toca a parte (encostar conta): o retângulo cruza algum triângulo.
    pub fn tocada_por(&self, caixa: &Retangulo) -> bool {
        caixa.cruza(&self.envolvente)
            && self
                .triangulos
                .iter()
                .any(|t| triangulo_toca_retangulo(t, caixa))
    }
}

/// Recorta um triângulo em espaço de recorte contra o plano próximo (`z >= 0`).
fn recortar_poligono(tri: &[[f64; 4]; 3]) -> Vec<[f64; 4]> {
    let mut saida = Vec::with_capacity(4);
    for k in 0..3 {
        let (a, b) = (tri[k], tri[(k + 1) % 3]);
        let (a_dentro, b_dentro) = (a_frente_do_plano_proximo(&a), a_frente_do_plano_proximo(&b));
        if a_dentro {
            saida.push(a);
        }
        if a_dentro != b_dentro {
            let t = -a[2] / (b[2] - a[2]);
            let mut p = [0.0; 4];
            for (i, v) in p.iter_mut().enumerate() {
                *v = a[i] + (b[i] - a[i]) * t;
            }
            p[2] = 0.0;
            saida.push(p);
        }
    }
    saida
}

/// Teste dos eixos separadores entre um triângulo e um retângulo (inclui encostar).
fn triangulo_toca_retangulo(t: &[(f64, f64); 3], r: &Retangulo) -> bool {
    let min_x = t.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let max_x = t.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let min_y = t.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let max_y = t.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    if max_x < r.x0 || min_x > r.x1 || max_y < r.y0 || min_y > r.y1 {
        return false;
    }
    let cantos = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        let n = (b.1 - a.1, a.0 - b.0);
        if n.0 == 0.0 && n.1 == 0.0 {
            continue;
        }
        let faixa = |pts: &[(f64, f64)]| {
            pts.iter()
                .map(|p| n.0 * p.0 + n.1 * p.1)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                })
        };
        let (t_lo, t_hi) = faixa(t);
        let (r_lo, r_hi) = faixa(&cantos);
        if t_hi < r_lo || r_hi < t_lo {
            return false;
        }
    }
    true
}

/// Um item candidato à caixa de seleção, com as partes projetadas (um móvel tem uma por
/// chapa).
#[derive(Clone, Debug, PartialEq)]
pub struct Candidato {
    pub item: Item,
    pub partes: Vec<ParteProjetada>,
}

/// Aplica a regra da caixa: `da_esquerda_para_a_direita` pede os itens **inteiros** dentro
/// da caixa (todas as partes); caso contrário, os que **tocam** (alguma parte). Candidato sem
/// partes (fora da tela) nunca é pego.
pub fn selecionar_por_caixa(
    caixa: &Retangulo,
    da_esquerda_para_a_direita: bool,
    candidatos: &[Candidato],
) -> Vec<Item> {
    candidatos
        .iter()
        .filter(|c| !c.partes.is_empty())
        .filter(|c| {
            if da_esquerda_para_a_direita {
                c.partes.iter().all(|p| p.dentro_de(caixa))
            } else {
                c.partes.iter().any(|p| p.tocada_por(caixa))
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

    /// PR 8: clicar na esquadria seleciona a abertura (a que a planta seleciona), nunca a parede; o duplo
    /// clique também, na raiz.
    #[test]
    fn clique_na_esquadria_seleciona_a_abertura_nao_a_parede() {
        let ab: Id<modelo::Abertura> = Id::novo();
        let alvo = ReferenciaObjeto::Abertura { abertura: ab };
        let mut s = Selecao::default();
        s.clicar(Some(alvo), ModoSelecao::Substituir);
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Abertura(ab)]);
        s.duplo_clique(Some(alvo));
        assert_eq!(s.itens().collect::<Vec<_>>(), vec![Item::Abertura(ab)]);
        assert_eq!(s.contexto(), Contexto::Raiz);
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

    fn parte(x0: f64, y0: f64, x1: f64, y1: f64) -> ParteProjetada {
        ParteProjetada::de_retangulo(rect(x0, y0, x1, y1))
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
                partes: vec![parte(10.0, 10.0, 20.0, 20.0)],
            },
            Candidato {
                item: metade,
                partes: vec![parte(40.0, 40.0, 70.0, 70.0)],
            },
            Candidato {
                item: fora,
                partes: vec![parte(200.0, 200.0, 210.0, 210.0)],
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
                partes: vec![parte(10.0, 10.0, 20.0, 20.0)],
            },
            Candidato {
                item: metade,
                partes: vec![parte(40.0, 40.0, 70.0, 70.0)],
            },
            Candidato {
                item: fora,
                partes: vec![parte(200.0, 200.0, 210.0, 210.0)],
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
            partes: vec![parte(10.0, 10.0, 20.0, 20.0), parte(40.0, 10.0, 60.0, 20.0)],
        }];
        let caixa = rect(0.0, 0.0, 50.0, 50.0);
        assert!(selecionar_por_caixa(&caixa, true, &c).is_empty());
        assert_eq!(selecionar_por_caixa(&caixa, false, &c), vec![m]);
    }

    #[test]
    fn candidato_sem_retangulo_nunca_e_pego() {
        let c = vec![Candidato {
            item: Item::Movel(movel()),
            partes: vec![],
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

    #[test]
    fn triangulo_fino_na_diagonal_nao_toca_o_canto_vazio_da_envolvente() {
        // Faixa estreita de (0,0) a (100,100): a envolvente é o quadrado todo.
        let faixa = ParteProjetada {
            envolvente: rect(0.0, 0.0, 100.0, 100.0),
            triangulos: vec![[(0.0, 0.0), (100.0, 100.0), (100.0, 96.0)]],
        };
        // Caixa no canto superior direito (x alto, y baixo): vazio, mas dentro da envolvente.
        let vazio = rect(80.0, 0.0, 100.0, 20.0);
        assert!(vazio.cruza(&faixa.envolvente));
        assert!(!faixa.tocada_por(&vazio));
        // Sobre a diagonal, toca.
        assert!(faixa.tocada_por(&rect(48.0, 48.0, 52.0, 52.0)));
        // Encostar num vértice conta.
        assert!(faixa.tocada_por(&rect(100.0, 100.0, 120.0, 120.0)));
        // Retângulo pequeno inteiro dentro de um triângulo grande: toca.
        let grande = ParteProjetada {
            envolvente: rect(0.0, 0.0, 200.0, 200.0),
            triangulos: vec![[(0.0, 0.0), (200.0, 0.0), (0.0, 200.0)]],
        };
        assert!(grande.tocada_por(&rect(10.0, 10.0, 12.0, 12.0)));
        assert!(!grande.tocada_por(&rect(150.0, 150.0, 160.0, 160.0)));
    }

    #[test]
    fn triangulo_de_perfil_sem_area_ainda_toca_quando_atravessa() {
        let linha = ParteProjetada {
            envolvente: rect(0.0, 0.0, 100.0, 100.0),
            triangulos: vec![[(0.0, 0.0), (50.0, 50.0), (100.0, 100.0)]],
        };
        assert!(linha.tocada_por(&rect(40.0, 40.0, 60.0, 60.0)));
        assert!(!linha.tocada_por(&rect(70.0, 0.0, 100.0, 30.0)));
    }

    #[test]
    fn recorte_e_no_plano_proximo_e_as_coordenadas_de_tela_ficam_limitadas() {
        use vista3d::{CameraVista, Projecao};
        // Câmera na origem olhando para +Y, plano próximo em y = 100. Uma chapa de 200 × 200
        // que vai de y = 50 (antes do plano) a y = 1000.
        for projecao in [
            Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            Projecao::Ortogonal { altura: 400.0 },
        ] {
            let perspectiva = matches!(projecao, Projecao::Perspectiva { .. });
            let cam = CameraVista {
                olho: [0.0, 0.0, 0.0],
                alvo: [0.0, 1000.0, 0.0],
                cima: [0.0, 0.0, 1.0],
                projecao,
                perto: 100.0,
                longe: 10_000.0,
            };
            let vp = cam.matriz_visao_projecao(1.0);
            let m = MalhaMundo::caixa_orientada(
                &modelo::Transformacao::translacao(-100.0, 50.0, -100.0),
                200.0,
                950.0,
                200.0,
                [0; 4],
            );
            let parte = ParteProjetada::de_malha(&m, &vp, 800.0, 800.0).expect("parte à frente");
            // A seção no plano próximo (y = 100) é de ±100 mm: na perspectiva, a 100 mm do olho
            // com 60° de campo vertical, vai a ±√3 · 400 px do centro; na paralela (altura 400),
            // a ±200 px.
            let esperado = if perspectiva {
                3f64.sqrt() * 400.0
            } else {
                200.0
            };
            assert!(
                (parte.envolvente.x0 - (400.0 - esperado)).abs() < 1e-6
                    && (parte.envolvente.x1 - (400.0 + esperado)).abs() < 1e-6,
                "{projecao:?}: {:?}",
                parte.envolvente
            );
        }
        // Piso de 100 m × 100 m um metro abaixo da câmera, que está dentro da obra: o recorte
        // em w = 1e-9 daria coordenadas de ordem 1e15; no plano próximo ficam em ~1e6.
        let cam = CameraVista {
            olho: [0.0, 0.0, 0.0],
            alvo: [0.0, 1000.0, 0.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            perto: 10.0,
            longe: 1.0e6,
        };
        let vp = cam.matriz_visao_projecao(1.0);
        let piso = MalhaMundo::caixa_orientada(
            &modelo::Transformacao::translacao(-50_000.0, -50_000.0, -1000.0),
            100_000.0,
            100_000.0,
            18.0,
            [0; 4],
        );
        let parte = ParteProjetada::de_malha(&piso, &vp, 800.0, 800.0).expect("piso à frente");
        let maior = parte
            .triangulos
            .iter()
            .flatten()
            .flat_map(|p| [p.0.abs(), p.1.abs()])
            .fold(0.0, f64::max);
        assert!(maior.is_finite() && maior < 1.0e8, "{maior}");
        assert!(parte.tocada_por(&rect(0.0, 700.0, 800.0, 800.0)));
    }

    #[test]
    fn corte_tira_da_selecao_o_que_esta_inteiro_do_lado_retirado() {
        use vista3d::{CameraVista, PlanoDeCorte, Projecao};
        // Câmera em z = 0 olhando para +Y; uma caixa de z = 0 a 500 (toda acima do corte a -100).
        let cam = CameraVista {
            olho: [0.0, -2000.0, 0.0],
            alvo: [0.0, 0.0, 0.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            perto: 10.0,
            longe: 10_000.0,
        };
        let vp = cam.matriz_visao_projecao(1.0);
        let m = MalhaMundo::caixa_orientada(
            &modelo::Transformacao::translacao(-100.0, -100.0, 0.0),
            200.0,
            200.0,
            500.0,
            [0; 4],
        );
        assert!(ParteProjetada::de_malha(&m, &vp, 800.0, 800.0).is_some());
        // Corte que deixa só o que está abaixo de z = -100: a caixa (toda acima) some.
        let corte = PlanoDeCorte::horizontal(-100.0);
        assert!(ParteProjetada::de_malha_visivel(&m, &vp, 800.0, 800.0, Some(&corte)).is_none());
        // Corte em z = 250 (fica z <= 250): a parte de baixo ainda conta, mas a envolvente é menor.
        let meio = PlanoDeCorte::horizontal(250.0);
        let inteira = ParteProjetada::de_malha(&m, &vp, 800.0, 800.0).unwrap();
        let parcial = ParteProjetada::de_malha_visivel(&m, &vp, 800.0, 800.0, Some(&meio)).unwrap();
        assert!(parcial.envolvente.altura() < inteira.envolvente.altura());
    }

    #[test]
    fn projetar_malha_recorta_o_que_passa_para_tras_da_camera() {
        use vista3d::{CameraVista, Projecao};
        // Câmera em z = 0 olhando para +Y; uma chapa que vai de y = -500 (atrás) a y = 1000.
        let cam = CameraVista {
            olho: [0.0, 0.0, 0.0],
            alvo: [0.0, 1000.0, 0.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            perto: 10.0,
            longe: 10_000.0,
        };
        let vp = cam.matriz_visao_projecao(1.0);
        let m = MalhaMundo::caixa_orientada(
            &modelo::Transformacao::translacao(-100.0, -500.0, -100.0),
            200.0,
            1500.0,
            200.0,
            [0; 4],
        );
        let parte = ParteProjetada::de_malha(&m, &vp, 800.0, 800.0).expect("parte à frente");
        assert!(!parte.triangulos.is_empty());
        assert!(parte.envolvente.x0.is_finite() && parte.envolvente.x1.is_finite());
        // Uma caixa na tela toda toca; uma caixa de 1 px em cima do ponto de fuga (centro)
        // também toca (a chapa vai até o infinito à frente).
        assert!(parte.tocada_por(&rect(0.0, 0.0, 800.0, 800.0)));
        assert!(parte.tocada_por(&rect(399.0, 399.0, 401.0, 401.0)));
        // Tudo atrás da câmera: sem parte.
        let atras = MalhaMundo::caixa_orientada(
            &modelo::Transformacao::translacao(-100.0, -900.0, -100.0),
            200.0,
            100.0,
            200.0,
            [0; 4],
        );
        assert!(ParteProjetada::de_malha(&atras, &vp, 800.0, 800.0).is_none());
    }
}
