//! As **peças** da captura: o documento percorrido uma vez, com os blocos e as inserções
//! expandidos (matriz, base, escala negativa que espelha), e cada entidade que tem ponto de
//! captura virando uma ou mais peças geométricas, sempre em coordenadas do desenho e sempre com
//! a **entidade de topo** de onde vieram (a inserção, a cota, a linha).
//!
//! # O que vira peça
//!
//! | Entidade | Peças |
//! |---|---|
//! | linha | um segmento |
//! | polilinha | um segmento ou arco por trecho (o bojo), e, se fechada, o centro geométrico |
//! | círculo e arco | um arco (o círculo é um arco de volta inteira) e o centro dele |
//! | ponto | um nó |
//! | sólido | os cantos (só ponta) |
//! | texto, MTEXT | o ponto de inserção |
//! | inserção | o ponto de inserção e tudo o que o bloco tem, expandido |
//! | cota | os pontos de definição (nós) e o bloco `*D` da cota (linhas, setas, texto) |
//! | chamada (LEADER) | um segmento por trecho |
//!
//! Hachura, janela do papel, definição de atributo e entidade guardada sem interpretar não têm
//! ponto de captura.
//!
//! # Camadas (a mesma regra da exibição)
//!
//! Camada **congelada** não captura. Camada **desligada** não captura, menos a inserção, a cota
//! e a janela (que a exibição desenha, e cujo conteúdo na camada `0` do bloco herda a camada e
//! some). Camada **travada** captura (é o caso S4 da especificação: não seleciona, mas os pontos
//! continuam). A entidade na camada `0` dentro de um bloco assume a camada de quem insere.
//! `invisivel` e extrusão diferente de (0, 0, 1) também não capturam (a exibição não as
//! desenha).
//!
//! # Limites contra entrada ruim
//!
//! Blocos aninhados só até [`NIVEL_MAXIMO`](crate::exibicao::NIVEL_MAXIMO); bloco que se insere
//! a si mesmo é cortado; o total de peças passa de [`TETO_DE_PECAS`] e o resto é descartado,
//! com aviso; as visitas de entidade têm o teto de quatro por peça possível. Número não finito
//! (NaN, infinito) nunca vira peça. Arco ou círculo dentro de uma inserção com escala diferente
//! nos dois eixos (que o transformaria numa elipse) não vira peça, com aviso.

use std::collections::HashMap;
use std::f64::consts::TAU;

use modelo::{
    Bloco, Cota, Documento2D, Entidade2D, Forma2D, Id, Polilinha, Ponto2D, Propriedades, TipoCota,
    Vetor3D,
};

use super::geometria::{Arco, Caixa, EPS, dist, finito, meio, normalizar, pt};
use crate::exibicao::{Matriz2D, NIVEL_MAXIMO};

/// Máximo de peças de uma fonte (uma peça tem 72 bytes: 72 MB no teto). Passando disso o resto do
/// documento não entra, com aviso.
pub const TETO_DE_PECAS: usize = 1_000_000;

/// Visitas de entidade por peça do teto (defesa contra blocos que inserem blocos vazios).
const VISITAS_POR_PECA: usize = 4;

/// A forma de uma peça.
#[derive(Clone, Copy, Debug)]
pub(super) enum Forma {
    /// Ponto solto (nó).
    No(Ponto2D),
    /// Ponto de inserção de bloco ou de texto.
    Insercao(Ponto2D),
    /// Só ponta (canto de sólido).
    Vertice(Ponto2D),
    /// Centro de arco ou círculo (uma peça à parte, para o índice achá-lo mesmo quando o cursor
    /// está longe da curva).
    Centro(Ponto2D),
    /// Centro geométrico de polilinha fechada.
    CentroGeometrico(Ponto2D),
    /// Segmento; `livre_*`: a ponta é de verdade a ponta de um caminho aberto (a extensão só
    /// parte dela).
    Segmento {
        a: Ponto2D,
        b: Ponto2D,
        livre_a: bool,
        livre_b: bool,
    },
    Arco(Arco),
}

impl Forma {
    pub fn caixa(&self) -> Caixa {
        match self {
            Forma::No(p)
            | Forma::Insercao(p)
            | Forma::Vertice(p)
            | Forma::Centro(p)
            | Forma::CentroGeometrico(p) => Caixa::de_pontos(*p, *p),
            Forma::Segmento { a, b, .. } => Caixa::de_pontos(*a, *b),
            Forma::Arco(g) => g.caixa(),
        }
    }

    /// Distância de `q` à peça.
    pub fn distancia(&self, q: Ponto2D) -> f64 {
        match self {
            Forma::No(p)
            | Forma::Insercao(p)
            | Forma::Vertice(p)
            | Forma::Centro(p)
            | Forma::CentroGeometrico(p) => dist(q, *p),
            Forma::Segmento { a, b, .. } => super::geometria::distancia_ao_segmento(q, *a, *b),
            Forma::Arco(g) => g.distancia(q),
        }
    }

    fn finita(&self) -> bool {
        match self {
            Forma::No(p)
            | Forma::Insercao(p)
            | Forma::Vertice(p)
            | Forma::Centro(p)
            | Forma::CentroGeometrico(p) => finito(*p),
            Forma::Segmento { a, b, .. } => finito(*a) && finito(*b),
            Forma::Arco(g) => {
                finito(g.centro)
                    && g.raio.is_finite()
                    && g.raio > 0.0
                    && g.inicio.is_finite()
                    && g.varre.is_finite()
            }
        }
    }
}

/// Uma peça e a entidade de topo de onde veio.
#[derive(Clone, Copy, Debug)]
pub(super) struct Peca {
    pub forma: Forma,
    pub origem: Id<Entidade2D>,
}

/// O resultado de percorrer uma lista de entidades.
#[derive(Debug, Default)]
pub(super) struct Percurso {
    pub pecas: Vec<Peca>,
    pub avisos: Vec<String>,
}

/// Percorre `lista` (o modelo ou uma folha) e devolve as peças.
pub(super) fn percorrer(documento: &Documento2D, lista: &[Entidade2D], teto: usize) -> Percurso {
    let mut c = Construtor::novo(documento, teto);
    for e in lista {
        if c.cheio {
            break;
        }
        c.origem = Some(e.id);
        c.entidade(e, &Ctx::raiz());
    }
    Percurso {
        pecas: c.pecas,
        avisos: c.avisos,
    }
}

/// O que muda de uma inserção para o que ela contém.
#[derive(Clone, Copy)]
struct Ctx<'d> {
    m: Matriz2D,
    /// A camada de quem insere (para a camada `0` do bloco).
    camada_pai: Option<&'d str>,
    nivel: usize,
}

impl Ctx<'_> {
    fn raiz() -> Self {
        Ctx {
            m: Matriz2D::IDENTIDADE,
            camada_pai: None,
            nivel: 0,
        }
    }
}

struct Construtor<'d> {
    /// Blocos pelo nome em minúsculas.
    blocos: HashMap<String, &'d Bloco>,
    /// Camadas desligadas ou congeladas (nome em minúsculas) → congelada?
    ocultas: HashMap<String, bool>,
    /// Resposta já calculada por nome exato de camada: `None` = visível, `Some(congelada)`.
    memo: HashMap<&'d str, Option<bool>>,
    pecas: Vec<Peca>,
    avisos: Vec<String>,
    abertos: Vec<&'d Bloco>,
    origem: Option<Id<Entidade2D>>,
    teto: usize,
    visitas: usize,
    cheio: bool,
}

fn eh_de_cima(c: &Propriedades) -> bool {
    c.extrusao.x.abs() <= 1e-9 && c.extrusao.y.abs() <= 1e-9 && c.extrusao.z > 0.0
}

fn p2(v: Vetor3D) -> Ponto2D {
    pt(v.x, v.y)
}

impl<'d> Construtor<'d> {
    fn novo(doc: &'d Documento2D, teto: usize) -> Self {
        let mut blocos: HashMap<String, &'d Bloco> = HashMap::with_capacity(doc.blocos.len());
        for b in &doc.blocos {
            // O primeiro com o nome vale (a busca linear acharia o mesmo).
            blocos.entry(b.nome.to_lowercase()).or_insert(b);
        }
        let ocultas = doc
            .camadas
            .iter()
            .filter(|c| !c.ligada || c.congelada)
            .map(|c| (c.nome.to_lowercase(), c.congelada))
            .collect();
        Construtor {
            blocos,
            ocultas,
            memo: HashMap::new(),
            pecas: Vec::new(),
            avisos: Vec::new(),
            abertos: Vec::new(),
            origem: None,
            teto,
            visitas: 0,
            cheio: false,
        }
    }

    fn avisar(&mut self, texto: &str) {
        if !self.avisos.iter().any(|a| a == texto) {
            self.avisos.push(texto.to_owned());
        }
    }

    /// `Some(congelada)` se a camada está desligada ou congelada.
    fn oculta(&mut self, nome: &'d str) -> Option<bool> {
        if self.ocultas.is_empty() {
            return None;
        }
        if let Some(r) = self.memo.get(nome) {
            return *r;
        }
        let r = self.ocultas.get(&nome.to_lowercase()).copied();
        self.memo.insert(nome, r);
        r
    }

    fn empurrar(&mut self, forma: Forma) {
        let Some(origem) = self.origem else { return };
        if !forma.finita() {
            self.avisar("Entidade com número não finito sem captura de pontos.");
            return;
        }
        if self.pecas.len() >= self.teto {
            if !self.cheio {
                self.cheio = true;
                self.avisar("Captura cortada: peças demais (bloco que insere muitos blocos?).");
            }
            return;
        }
        self.pecas.push(Peca { forma, origem });
    }

    fn segmento(&mut self, a: Ponto2D, b: Ponto2D, livre_a: bool, livre_b: bool) {
        self.empurrar(Forma::Segmento {
            a,
            b,
            livre_a,
            livre_b,
        });
    }

    fn lista(&mut self, entidades: &'d [Entidade2D], ctx: &Ctx<'d>) {
        for e in entidades {
            if self.cheio {
                return;
            }
            self.entidade(e, ctx);
        }
    }

    fn bloco(&mut self, b: &'d Bloco, ctx: &Ctx<'d>) {
        if ctx.nivel >= NIVEL_MAXIMO {
            self.avisar("Blocos aninhados com mais de 16 níveis sem captura de pontos.");
            return;
        }
        if self.abertos.iter().any(|a| std::ptr::eq(*a, b)) {
            self.avisar("Bloco que insere a si mesmo sem captura de pontos.");
            return;
        }
        self.abertos.push(b);
        let filho = Ctx {
            nivel: ctx.nivel + 1,
            ..*ctx
        };
        self.lista(&b.entidades, &filho);
        self.abertos.pop();
    }

    fn entidade(&mut self, e: &'d Entidade2D, ctx: &Ctx<'d>) {
        self.visitas += 1;
        if self.visitas > self.teto.saturating_mul(VISITAS_POR_PECA) {
            if !self.cheio {
                self.cheio = true;
                self.avisar("Captura cortada: blocos que inserem blocos demais.");
            }
            return;
        }
        if matches!(
            e.forma,
            Forma2D::DefinicaoAtributo(_)
                | Forma2D::Hachura(_)
                | Forma2D::Janela(_)
                | Forma2D::Guardada { .. }
        ) || e.comuns.invisivel
            || !eh_de_cima(&e.comuns)
        {
            return;
        }
        // Camada: a da entidade, ou a de quem insere se a dela é a `0`.
        let nome: &'d str = match ctx.camada_pai {
            Some(pai) if e.comuns.camada == "0" => pai,
            _ => e.comuns.camada.as_str(),
        };
        let atravessa = matches!(e.forma, Forma2D::Insercao(_) | Forma2D::Cota(_));
        match self.oculta(nome) {
            Some(true) => return,
            Some(false) if !atravessa => return,
            _ => {}
        }
        if matches!(e.forma, Forma2D::Ponto(_)) && nome.eq_ignore_ascii_case("Defpoints") {
            return;
        }
        let m = ctx.m;
        match &e.forma {
            Forma2D::Linha(l) => {
                self.segmento(m.aplicar(p2(l.inicio)), m.aplicar(p2(l.fim)), true, true);
            }
            Forma2D::Arco(a) => {
                let g = Arco::de_angulos(
                    p2(a.centro),
                    a.raio,
                    a.angulo_inicio.to_radians(),
                    a.angulo_fim.to_radians(),
                );
                self.arco(&m, g);
            }
            Forma2D::Circulo(c) => self.arco(&m, Arco::circulo(p2(c.centro), c.raio)),
            Forma2D::Polilinha(p) => self.polilinha(&m, p),
            Forma2D::Solido(s) => {
                let cantos = &s.cantos;
                for (i, c) in cantos.iter().enumerate() {
                    // Com 3 cantos o quarto repete o terceiro.
                    if i == 3 && cantos[3] == cantos[2] {
                        continue;
                    }
                    self.empurrar(Forma::Vertice(m.aplicar(p2(*c))));
                }
            }
            Forma2D::Ponto(p) => self.empurrar(Forma::No(m.aplicar(p2(p.posicao)))),
            Forma2D::Texto(t) => {
                let base = if t.usa_ponto_alinhamento() {
                    t.ponto_alinhamento
                } else {
                    t.posicao
                };
                self.empurrar(Forma::Insercao(m.aplicar(p2(base))));
            }
            Forma2D::TextoMultilinha(t) => {
                self.empurrar(Forma::Insercao(m.aplicar(p2(t.posicao))));
            }
            Forma2D::Insercao(ins) => {
                self.empurrar(Forma::Insercao(m.aplicar(p2(ins.posicao))));
                let Some(b) = self.blocos.get(&ins.nome_bloco.to_lowercase()).copied() else {
                    return;
                };
                let mi = Matriz2D::da_insercao(b.ponto_base, ins.posicao, ins.escala, ins.rotacao);
                let mf = m.compor(&mi);
                if mf.finita() {
                    let filho = Ctx {
                        m: mf,
                        camada_pai: Some(nome),
                        nivel: ctx.nivel,
                    };
                    self.bloco(b, &filho);
                } else {
                    self.avisar("Inserção com matriz não finita sem captura de pontos.");
                }
            }
            Forma2D::Cota(c) => {
                for p in pontos_de_definicao(c) {
                    self.empurrar(Forma::No(m.aplicar(p)));
                }
                if let Some(b) = self.blocos.get(&c.nome_bloco.to_lowercase()).copied() {
                    // O bloco `*D` já está nas coordenadas do desenho.
                    let filho = Ctx {
                        camada_pai: Some(nome),
                        ..*ctx
                    };
                    self.bloco(b, &filho);
                }
            }
            Forma2D::Chamada(c) => {
                let n = c.vertices.len();
                for (i, w) in c.vertices.windows(2).enumerate() {
                    self.segmento(m.aplicar(p2(w[0])), m.aplicar(p2(w[1])), i == 0, i + 2 == n);
                }
            }
            Forma2D::DefinicaoAtributo(_)
            | Forma2D::Hachura(_)
            | Forma2D::Janela(_)
            | Forma2D::Guardada { .. } => {}
        }
    }

    /// Arco ou círculo levado pela matriz. Só semelhança (mesma escala nos dois eixos e eixos
    /// perpendiculares) mantém o arco um arco; o espelho troca o sentido (as pontas trocam).
    fn arco(&mut self, m: &Matriz2D, g: Arco) {
        match arco_transformado(m, g) {
            Some(t) => {
                self.empurrar(Forma::Arco(t));
                self.empurrar(Forma::Centro(t.centro));
            }
            None => self.avisar("Arco ou círculo deformado por escala desigual sem captura."),
        }
    }

    fn polilinha(&mut self, m: &Matriz2D, p: &Polilinha) {
        let v = &p.vertices;
        let n = v.len();
        match n {
            0 => return,
            1 => {
                self.empurrar(Forma::Vertice(m.aplicar(pt(v[0].x, v[0].y))));
                return;
            }
            _ => {}
        }
        // Fechada com 2 vértices é a "rosca" (dois arcos): o trecho de volta também conta, como
        // no montador do desenho.
        let fechada = p.fechada && n >= 2;
        let trechos = if fechada { n } else { n - 1 };
        for i in 0..trechos {
            let (va, vb) = (v[i], v[(i + 1) % n]);
            let (a, b) = (pt(va.x, va.y), pt(vb.x, vb.y));
            let livre_a = !fechada && i == 0;
            let livre_b = !fechada && i + 1 == trechos;
            if va.bojo.abs() > 1e-12
                && let Some(mut g) = arco_do_bojo(a, b, va.bojo)
            {
                // `arco_do_bojo` dá o arco anti-horário; no sentido horário (bojo negativo) a
                // ponta de partida da polilinha é a final do arco.
                if va.bojo > 0.0 {
                    g.livre_inicio = livre_a;
                    g.livre_fim = livre_b;
                } else {
                    g.livre_inicio = livre_b;
                    g.livre_fim = livre_a;
                }
                self.arco(m, g);
            } else {
                self.segmento(m.aplicar(a), m.aplicar(b), livre_a, livre_b);
            }
        }
        if fechada && let Some(c) = centro_geometrico(p) {
            self.empurrar(Forma::CentroGeometrico(m.aplicar(c)));
        }
    }
}

/// Os pontos de definição da cota (os que o AutoCAD captura como nó).
fn pontos_de_definicao(c: &Cota) -> Vec<Ponto2D> {
    let v = match c.tipo {
        TipoCota::Linear | TipoCota::Alinhada | TipoCota::Ordenada => {
            vec![c.ponto_definicao, c.ponto13, c.ponto14]
        }
        TipoCota::Diametro | TipoCota::Raio => vec![c.ponto_definicao, c.ponto15],
        TipoCota::Angular2Linhas => vec![
            c.ponto_definicao,
            c.ponto13,
            c.ponto14,
            c.ponto15,
            c.ponto16,
        ],
        TipoCota::Angular3Pontos => vec![c.ponto_definicao, c.ponto13, c.ponto14, c.ponto15],
    };
    v.into_iter().map(p2).collect()
}

/// Leva o arco pela matriz. `None` se ela não é uma semelhança (o arco viraria elipse) ou a
/// conta não é finita.
fn arco_transformado(m: &Matriz2D, g: Arco) -> Option<Arco> {
    if *m == Matriz2D::IDENTIDADE {
        return Some(g);
    }
    let (escala, semelhante) = m.escala_e_semelhanca();
    if !(semelhante && escala.is_finite() && escala > 0.0) {
        return None;
    }
    let c = m.aplicar(g.centro);
    let (p0, p1) = (m.aplicar(g.ponto_inicial()), m.aplicar(g.ponto_final()));
    let a0 = (p0.y - c.y).atan2(p0.x - c.x);
    let a1 = (p1.y - c.y).atan2(p1.x - c.x);
    let espelhado = m.determinante() < 0.0;
    let (inicio, livre_inicio, livre_fim) = if espelhado {
        // O sentido anti-horário vira horário: a final de antes é a inicial de agora.
        (a1, g.livre_fim, g.livre_inicio)
    } else {
        (a0, g.livre_inicio, g.livre_fim)
    };
    let t = Arco {
        centro: c,
        raio: g.raio * escala,
        inicio: normalizar(inicio),
        varre: g.varre,
        livre_inicio,
        livre_fim,
    };
    (finito(t.centro) && t.raio.is_finite() && t.inicio.is_finite()).then_some(t)
}

/// O arco anti-horário que o bojo `b` (tangente de 1/4 do ângulo) desenha entre `a` e `p`. Bojo
/// positivo é anti-horário de `a` para `p`; negativo, horário (o arco anti-horário vai de `p` a
/// `a`).
fn arco_do_bojo(a: Ponto2D, p: Ponto2D, bojo: f64) -> Option<Arco> {
    let corda = dist(a, p);
    if !(corda > 0.0 && corda.is_finite() && bojo.is_finite()) {
        return None;
    }
    let teta = 4.0 * bojo.abs().atan(); // (0, 2π)
    let raio = corda / (2.0 * (teta / 2.0).sin());
    if !(raio.is_finite() && raio > 0.0) {
        return None;
    }
    let m = meio(a, p);
    // Normal à esquerda de a→p; o centro fica à esquerda quando o arco é anti-horário e menor
    // que meia volta.
    let (nx, ny) = (-(p.y - a.y) / corda, (p.x - a.x) / corda);
    let desloc = raio * (teta / 2.0).cos() * if bojo > 0.0 { 1.0 } else { -1.0 };
    let centro = pt(m.x + nx * desloc, m.y + ny * desloc);
    let ang = |q: Ponto2D| (q.y - centro.y).atan2(q.x - centro.x);
    let inicio = if bojo > 0.0 { ang(a) } else { ang(p) };
    Some(Arco {
        centro,
        raio,
        inicio: normalizar(inicio),
        varre: teta.clamp(1e-12, TAU),
        livre_inicio: true,
        livre_fim: true,
    })
}

/// O centroide da área da polilinha fechada, com os trechos em arco (cada um soma ou tira o
/// segmento circular entre a corda e o arco). `None` se a área é nula.
pub(super) fn centro_geometrico(p: &Polilinha) -> Option<Ponto2D> {
    let v = &p.vertices;
    let n = v.len();
    if n < 3 {
        return None;
    }
    // Polígono pelas cordas (fórmula do cadarço, com o primeiro vértice na origem para não
    // perder precisão longe dela).
    let (ox, oy) = (v[0].x, v[0].y);
    let (mut area, mut mx, mut my) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (a, b) = (v[i], v[(i + 1) % n]);
        let (ax, ay, bx, by) = (a.x - ox, a.y - oy, b.x - ox, b.y - oy);
        let cruz = ax * by - bx * ay;
        area += cruz / 2.0;
        mx += (ax + bx) * cruz / 6.0;
        my += (ay + by) * cruz / 6.0;
    }
    // Segmentos circulares: positivo (anti-horário) sai para a direita da corda.
    for i in 0..n {
        let (a, b) = (v[i], v[(i + 1) % n]);
        if a.bojo.abs() <= 1e-12 {
            continue;
        }
        let (pa, pb) = (pt(a.x - ox, a.y - oy), pt(b.x - ox, b.y - oy));
        let Some(g) = arco_do_bojo(pa, pb, a.bojo) else {
            continue;
        };
        let teta = g.varre;
        let area_seg = g.raio * g.raio / 2.0 * (teta - teta.sin());
        if !(area_seg > 0.0) {
            continue;
        }
        let sinal = a.bojo.signum();
        let d = 4.0 * g.raio * (teta / 2.0).sin().powi(3) / (3.0 * (teta - teta.sin()));
        // O centroide do segmento fica no raio do meio do arco, a `d` do centro.
        let mid = g.ponto_do_meio();
        let (ux, uy) = (mid.x - g.centro.x, mid.y - g.centro.y);
        let u = ux.hypot(uy);
        if !(u > 0.0) {
            continue;
        }
        let (cx, cy) = (g.centro.x + ux / u * d, g.centro.y + uy / u * d);
        let a_assinada = sinal * area_seg;
        area += a_assinada;
        mx += a_assinada * cx;
        my += a_assinada * cy;
    }
    let escala = v
        .iter()
        .map(|q| (q.x - ox).abs().max((q.y - oy).abs()))
        .fold(0.0_f64, f64::max);
    if !(area.abs() > EPS * escala * escala && area.is_finite()) {
        return None;
    }
    let c = pt(ox + mx / area, oy + my / area);
    finito(c).then_some(c)
}
