//! Da prancha montada e do [`QuadroDaPrancha`] às primitivas do renderizador 2D
//! (`vista3d::desenho2d`): o que a aba Prancha desenha, sem GPU e sem janela, e por isso testável.
//!
//! # O que sai
//!
//! - As camadas **estáticas**: o papel (a folha branca sobre a mesa) e a prancha montada
//!   (`MontadaDaPrancha.exibicao`: moldura, carimbo, entidades da folha e o conteúdo das vistas
//!   nas janelas), ligada em segmentos e triângulos. Só são refeitas quando muda o que as define:
//!   a prancha montada (o `Arc`), o nível de tolerância das curvas, a escala da tela, "mostrar
//!   espessuras" e, **só com as espessuras ligadas**, o zoom (a largura do traço em pixels depende
//!   dele). **Pan, mouse, seleção e arrasto não as refazem.**
//! - As camadas **dinâmicas**, a cada quadro: grade, realce da seleção do que se desenhou, janela
//!   selecionada com as alças, retângulo do arrasto, janela travada (o cadeado), janela desligada,
//!   a moldura da vista em que se está desenhando (o resto da folha esmaece) e o retorno visual da
//!   linha de comando (prévia, elástico, caixa, alças, marcador da captura), que já chegam em
//!   coordenadas do alvo e aqui vão ao papel.
//!
//! # Decisões
//!
//! - **Recorte de janela.** O renderizador não corta: cada segmento e triângulo de dentro de uma
//!   janela é cortado aqui contra o retângulo do recorte (Liang-Barsky e Sutherland-Hodgman). O
//!   polígono do recorte (par-ímpar), que só vem de DXF importado, vale pelo ponto do meio do pedaço
//!   (o PDF é exato; a tela, aproximada).
//! - **Espessuras desligadas** (o padrão): todo traço sai com 1 pixel lógico (o "fio de cabelo"), na
//!   cor do desenho, como o modelo. **Ligadas** (como o LWT do AutoCAD): a tela mostra o que sai
//!   no papel: a cor, a espessura em mm (que cresce com o zoom: a 100% é a do papel), a
//!   intensidade e a invisibilidade da pena da tabela da prancha, com o mínimo de 1 pixel.
//! - **Cores.** As do desenho passam por [`cor_no_papel`] (o branco vira tinta). As da pena não: a
//!   tabela já decide a cor que sai no papel.

use std::collections::HashSet;
use std::sync::Arc;

use cad2d::exibicao::{Desenho, Exibicao, Recorte};
use cad2d::penas::{TabelaDePenas, misturar_com_branco};
use modelo::{Entidade2D, Id, Ponto2D};
use vista3d::desenho2d::{Camada2D, Cena2D, FUNDO_PAPEL, Janela2D};

use super::estado::{MontadaDaPrancha, QuadroDaPrancha};
use super::janela::Retangulo;
use crate::planta::desenho2d::{
    ALCA_QUENTE, AZUL_DA_SELECAO, LATAO, PETROLEO, Pincel, TINTA, cor_no_papel, grade,
    nivel_de_tolerancia, proxima_geracao, realce, retorno_visual, tolerancia_do_nivel,
};
use crate::planta::quadro::{AlcaVisivel, CaixaDeSelecao, MarcadorDeCaptura};

/// A cor da mesa em volta da folha.
pub const COR_DA_MESA: [u8; 4] = [0xe4, 0xde, 0xd0, 0xff];
/// O cinza da borda do papel sobre a mesa.
pub const BORDA_DO_PAPEL: [u8; 4] = [0xa8, 0x9f, 0x8c, 0xff];

/// O que muda a conversão além do quadro.
#[derive(Clone, Debug, PartialEq)]
pub struct OpcoesDaFolha {
    /// Pixels físicos por pixel lógico (`scale_factor` do Slint). Vale 1 se não é finita e positiva.
    pub escala_da_tela: f64,
}

impl Default for OpcoesDaFolha {
    fn default() -> Self {
        OpcoesDaFolha {
            escala_da_tela: 1.0,
        }
    }
}

impl OpcoesDaFolha {
    fn escala(&self) -> f64 {
        if self.escala_da_tela.is_finite() && self.escala_da_tela > 0.0 {
            self.escala_da_tela
        } else {
            1.0
        }
    }
}

// ---------------------------------------------------------------------------------------
// Recorte
// ---------------------------------------------------------------------------------------

/// Corta o segmento `a`-`b` contra o retângulo `min..max` (Liang-Barsky). `None` se não sobra nada.
pub fn recortar_segmento(
    a: Ponto2D,
    b: Ponto2D,
    min: Ponto2D,
    max: Ponto2D,
) -> Option<(Ponto2D, Ponto2D)> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, a.x - min.x),
        (dx, max.x - a.x),
        (-dy, a.y - min.y),
        (dy, max.y - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return None;
                }
                t1 = t1.min(r);
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    Some((
        Ponto2D::novo(a.x + dx * t0, a.y + dy * t0),
        Ponto2D::novo(a.x + dx * t1, a.y + dy * t1),
    ))
}

/// Corta o polígono convexo ou não (Sutherland-Hodgman) contra o retângulo.
fn recortar_poligono(pontos: &[Ponto2D], min: Ponto2D, max: Ponto2D) -> Vec<Ponto2D> {
    type Dentro = fn(Ponto2D, Ponto2D, Ponto2D) -> bool;
    let lados: [(Dentro, bool, f64); 4] = [
        (|p, mn, _| p.x >= mn.x, true, min.x),
        (|p, _, mx| p.x <= mx.x, true, max.x),
        (|p, mn, _| p.y >= mn.y, false, min.y),
        (|p, _, mx| p.y <= mx.y, false, max.y),
    ];
    let mut atual = pontos.to_vec();
    for (dentro, vertical, valor) in lados {
        if atual.is_empty() {
            break;
        }
        let entrada = std::mem::take(&mut atual);
        let n = entrada.len();
        for i in 0..n {
            let (p, q) = (entrada[i], entrada[(i + 1) % n]);
            let (p_in, q_in) = (dentro(p, min, max), dentro(q, min, max));
            let cruza = || {
                if vertical {
                    let t = (valor - p.x) / (q.x - p.x);
                    Ponto2D::novo(valor, p.y + (q.y - p.y) * t)
                } else {
                    let t = (valor - p.y) / (q.y - p.y);
                    Ponto2D::novo(p.x + (q.x - p.x) * t, valor)
                }
            };
            match (p_in, q_in) {
                (true, true) => atual.push(q),
                (true, false) => atual.push(cruza()),
                (false, true) => {
                    atual.push(cruza());
                    atual.push(q);
                }
                (false, false) => {}
            }
        }
    }
    atual
}

/// O ponto está dentro do polígono, pela regra par-ímpar?
fn dentro_do_poligono(p: Ponto2D, poligono: &[Ponto2D]) -> bool {
    let mut dentro = false;
    let n = poligono.len();
    if n < 3 {
        return true;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poligono[i], poligono[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            dentro = !dentro;
        }
        j = i;
    }
    dentro
}

fn polonio_ok(r: &Recorte, p: Ponto2D) -> bool {
    match &r.poligono {
        Some(poli) => dentro_do_poligono(p, poli),
        None => true,
    }
}

/// O segmento depois do recorte da primitiva de que veio (`None`: some).
pub fn segmento_recortado(
    a: Ponto2D,
    b: Ponto2D,
    recorte: Option<&Recorte>,
) -> Option<(Ponto2D, Ponto2D)> {
    let Some(r) = recorte else {
        return Some((a, b));
    };
    let (a, b) = recortar_segmento(a, b, r.min, r.max)?;
    let meio = Ponto2D::novo((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    polonio_ok(r, meio).then_some((a, b))
}

/// O triângulo depois do recorte: zero ou mais triângulos.
pub fn triangulo_recortado(pontos: [Ponto2D; 3], recorte: Option<&Recorte>) -> Vec<[Ponto2D; 3]> {
    let Some(r) = recorte else {
        return vec![pontos];
    };
    let corte = recortar_poligono(&pontos, r.min, r.max);
    if corte.len() < 3 {
        return Vec::new();
    }
    let n = corte.len();
    let centro = Ponto2D::novo(
        corte.iter().map(|p| p.x).sum::<f64>() / n as f64,
        corte.iter().map(|p| p.y).sum::<f64>() / n as f64,
    );
    if !polonio_ok(r, centro) {
        return Vec::new();
    }
    (1..n - 1)
        .map(|i| [corte[0], corte[i], corte[i + 1]])
        .collect()
}

// ---------------------------------------------------------------------------------------
// Traço (cor e largura) com as penas
// ---------------------------------------------------------------------------------------

/// Como a tela traça: fio de cabelo (padrão) ou as penas da tabela da prancha.
#[derive(Clone, Copy)]
struct Tracado<'a> {
    penas: Option<&'a TabelaDePenas>,
    k: f64,
    /// Milímetros de papel por pixel físico.
    mm_por_px: f64,
}

impl Tracado<'_> {
    /// A cor e a largura em pixels do traço de `cor` e `espessura` (centésimos de mm); `None` se a
    /// pena o torna invisível.
    fn do_traco(
        &self,
        cor: cad2d::exibicao::CorExibicao,
        espessura: i32,
    ) -> Option<([u8; 4], f32)> {
        match self.penas {
            None => Some((cor_no_papel(cor.rgb), self.k as f32)),
            Some(t) => {
                let s = t.aplicar(cor, espessura);
                if !s.visivel() {
                    return None;
                }
                let rgb = misturar_com_branco(s.rgb, s.intensidade);
                let largura = (s.espessura_mm / self.mm_por_px).max(self.k) as f32;
                Some((
                    [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 0xff],
                    largura,
                ))
            }
        }
    }

    fn do_preenchimento(&self, cor: cad2d::exibicao::CorExibicao) -> Option<[u8; 4]> {
        self.do_traco(cor, 0).map(|(c, _)| c)
    }
}

/// Liga o desenho (já em segmentos e triângulos) numa camada: recorta, aplica o traço.
fn camada_do_desenho(d: &Desenho, tr: &Tracado<'_>) -> Camada2D {
    let mut c = Camada2D::nova();
    c.triangulos.reserve(d.triangulos.len());
    c.segmentos.reserve(d.segmentos.len());
    for t in &d.triangulos {
        let Some(cor) = tr.do_preenchimento(t.cor) else {
            continue;
        };
        for p in triangulo_recortado(t.pontos, t.recorte.as_ref()) {
            c.triangulo(p.map(|q| [q.x, q.y]), cor);
        }
    }
    for s in &d.segmentos {
        let Some((cor, largura)) = tr.do_traco(s.cor, s.espessura) else {
            continue;
        };
        if let Some((a, b)) = segmento_recortado(s.a, s.b, s.recorte.as_ref()) {
            c.segmento([a.x, a.y], [b.x, b.y], cor, largura);
        }
    }
    c
}

// ---------------------------------------------------------------------------------------
// O conversor
// ---------------------------------------------------------------------------------------

#[derive(Clone)]
struct ChaveEstatica {
    montada: Arc<MontadaDaPrancha>,
    nivel: i32,
    escala_da_tela: u64,
    espessuras: bool,
    /// O zoom em 1/16 de oitava, só com as espessuras ligadas.
    zoom: Option<i32>,
}

impl ChaveEstatica {
    fn igual(&self, o: &ChaveEstatica) -> bool {
        Arc::ptr_eq(&self.montada, &o.montada)
            && self.nivel == o.nivel
            && self.escala_da_tela == o.escala_da_tela
            && self.espessuras == o.espessuras
            && self.zoom == o.zoom
    }
}

/// O desenho do `Exibicao` de quem se edita, ligado (para o realce da seleção).
struct Ligada {
    exibicao: Arc<Exibicao>,
    nivel: i32,
    desenho: Arc<Desenho>,
}

/// Converte a prancha e o quadro em cenas, guardando o que não precisa ser refeito.
#[derive(Default)]
pub struct ConversorDePrancha {
    geracao: u64,
    chave: Option<ChaveEstatica>,
    camadas: Arc<Vec<Camada2D>>,
    /// O desenho da prancha montada, ligado, por `(montada, nível)`.
    ligado: Option<(Arc<MontadaDaPrancha>, i32, Arc<Desenho>)>,
    livre: Option<Ligada>,
    refeitas: u64,
}

type P = Ponto2D;

fn p(x: f64, y: f64) -> [f64; 2] {
    [x, y]
}

/// Dois triângulos que enchem o retângulo.
fn retangulo_cheio(c: &mut Camada2D, r: &Retangulo, cor: [u8; 4]) {
    c.triangulo([p(r.x0, r.y0), p(r.x1, r.y0), p(r.x1, r.y1)], cor);
    c.triangulo([p(r.x0, r.y0), p(r.x1, r.y1), p(r.x0, r.y1)], cor);
}

impl ConversorDePrancha {
    pub fn novo() -> Self {
        Self::default()
    }

    /// Quantas vezes as camadas estáticas foram refeitas.
    pub fn estaticas_refeitas(&self) -> u64 {
        self.refeitas
    }

    /// A geração das camadas estáticas de agora.
    pub fn geracao(&self) -> u64 {
        self.geracao
    }

    fn ligar_montada(&mut self, montada: &Arc<MontadaDaPrancha>, nivel: i32) -> Arc<Desenho> {
        if let Some((m, n, d)) = &self.ligado
            && Arc::ptr_eq(m, montada)
            && *n == nivel
        {
            return Arc::clone(d);
        }
        let d = Arc::new(Desenho::montar(
            &montada.exibicao.exibicao,
            tolerancia_do_nivel(nivel),
        ));
        self.ligado = Some((Arc::clone(montada), nivel, Arc::clone(&d)));
        d
    }

    fn ligar_livre(&mut self, exibicao: &Arc<Exibicao>, nivel: i32) -> Arc<Desenho> {
        if let Some(l) = &self.livre
            && Arc::ptr_eq(&l.exibicao, exibicao)
            && l.nivel == nivel
        {
            return Arc::clone(&l.desenho);
        }
        let desenho = Arc::new(Desenho::montar(exibicao, tolerancia_do_nivel(nivel)));
        self.livre = Some(Ligada {
            exibicao: Arc::clone(exibicao),
            nivel,
            desenho: Arc::clone(&desenho),
        });
        desenho
    }

    /// Converte a prancha montada e o quadro na cena e na janela do renderizador.
    pub fn converter(
        &mut self,
        montada: &Arc<MontadaDaPrancha>,
        q: &QuadroDaPrancha,
        opcoes: &OpcoesDaFolha,
    ) -> (Cena2D, Janela2D) {
        let k = opcoes.escala();
        let u = q.visao.escala();
        let nivel = nivel_de_tolerancia(u);
        // 1. As estáticas.
        let chave = ChaveEstatica {
            montada: Arc::clone(montada),
            nivel,
            escala_da_tela: k.to_bits(),
            espessuras: q.espessuras_visiveis,
            zoom: q
                .espessuras_visiveis
                .then(|| (u.max(1e-12).log2() * 16.0).round() as i32),
        };
        let mudou = !self.chave.as_ref().is_some_and(|c| c.igual(&chave));
        if mudou {
            let desenho = self.ligar_montada(montada, nivel);
            let tr = Tracado {
                penas: q.espessuras_visiveis.then_some(&montada.tabela.tabela),
                k,
                mm_por_px: u,
            };
            let (l, a) = montada.exibicao.papel;
            let mut papel = Camada2D::nova();
            retangulo_cheio(
                &mut papel,
                &Retangulo {
                    x0: 0.0,
                    y0: 0.0,
                    x1: l,
                    y1: a,
                },
                FUNDO_PAPEL,
            );
            let borda = (1.0 * k) as f32;
            for (a, b) in [
                (p(0.0, 0.0), p(l, 0.0)),
                (p(l, 0.0), p(l, a)),
                (p(l, a), p(0.0, a)),
                (p(0.0, a), p(0.0, 0.0)),
            ] {
                papel.segmento(a, b, BORDA_DO_PAPEL, borda);
            }
            let mut camadas = vec![papel];
            let c = camada_do_desenho(&desenho, &tr);
            if !c.esta_vazia() {
                camadas.push(c);
            }
            self.camadas = Arc::new(camadas);
            self.geracao = proxima_geracao();
            self.refeitas += 1;
            self.chave = Some(chave);
        }

        // 2. As dinâmicas.
        let mapa = |pt: P| match q.dentro {
            Some(d) => d.transformacao.para_papel(pt),
            None => pt,
        };
        let mut dinamica = Vec::new();
        if let Some(g) = &q.planta.grade {
            let mut c = grade(&q.planta.visao, g, k);
            mapear(&mut c, &mapa);
            dinamica.push(c);
        }
        dinamica.extend(self.realce_da_selecao(q, nivel, k, &mapa));
        dinamica.push(janelas(q, k));
        dinamica.push(retorno_no_papel(q, k, &mapa));
        dinamica.retain(|c| !c.esta_vazia());

        let j = Janela2D {
            centro: [q.visao.centro.x, q.visao.centro.y],
            unidades_por_pixel: u,
            fundo: COR_DA_MESA,
        };
        (
            Cena2D {
                geracao: self.geracao,
                estatica: Arc::clone(&self.camadas),
                dinamica,
            },
            j,
        )
    }

    fn realce_da_selecao(
        &mut self,
        q: &QuadroDaPrancha,
        nivel: i32,
        k: f64,
        mapa: &impl Fn(P) -> P,
    ) -> Vec<Camada2D> {
        let sel: HashSet<Id<Entidade2D>> = q.planta.selecionadas.iter().copied().collect();
        let destaque = q.planta.destaque.filter(|d| !sel.contains(d));
        if sel.is_empty() && destaque.is_none() {
            return Vec::new();
        }
        let desenho = self.ligar_livre(&q.planta.desenho, nivel);
        let mut camadas = Vec::new();
        if !sel.is_empty() {
            camadas.extend(realce(&desenho, k, &sel, AZUL_DA_SELECAO));
        }
        if let Some(d) = destaque {
            let so_ele: HashSet<_> = [d].into_iter().collect();
            camadas.extend(realce(&desenho, k, &so_ele, [0x59, 0xa0, 0xff, 0xff]));
        }
        for c in &mut camadas {
            mapear(c, mapa);
        }
        camadas
    }
}

/// Leva todos os pontos da camada pelo mapa (a largura em pixels não muda).
fn mapear(c: &mut Camada2D, mapa: &impl Fn(P) -> P) {
    let f = |q: [f64; 2]| {
        let m = mapa(P::novo(q[0], q[1]));
        [m.x, m.y]
    };
    for s in &mut c.segmentos {
        s.a = f(s.a);
        s.b = f(s.b);
    }
    for t in &mut c.triangulos {
        t.pontos = t.pontos.map(f);
    }
}

/// O retorno visual da linha de comando (já em coordenadas do alvo) levado ao papel.
fn retorno_no_papel(q: &QuadroDaPrancha, k: f64, mapa: &impl Fn(P) -> P) -> Camada2D {
    let mut p2 = q.planta.clone();
    p2.visao = q.visao;
    for (a, b) in &mut p2.previa {
        *a = mapa(*a);
        *b = mapa(*b);
    }
    if let Some((a, b)) = &mut p2.elastico {
        *a = mapa(*a);
        *b = mapa(*b);
    }
    if let Some(CaixaDeSelecao { a, b, .. }) = &mut p2.caixa {
        *a = mapa(*a);
        *b = mapa(*b);
    }
    for AlcaVisivel { ponto, .. } in &mut p2.alcas {
        *ponto = mapa(*ponto);
    }
    if let Some(MarcadorDeCaptura { ponto, .. }) = &mut p2.marcador {
        *ponto = mapa(*ponto);
    }
    retorno_visual(&p2, k)
}

/// O retângulo tracejado, em pixels lógicos de traço e vão.
fn tracejado(pincel: &mut Pincel<'_>, r: &Retangulo, cor: [u8; 4], largura: f64) {
    let q = [
        P::novo(r.x0, r.y0),
        P::novo(r.x1, r.y0),
        P::novo(r.x1, r.y1),
        P::novo(r.x0, r.y1),
    ];
    for i in 0..4 {
        pincel.tracejada(q[i], q[(i + 1) % 4], cor, largura, 6.0, 4.0);
    }
}

fn contorno(pincel: &mut Pincel<'_>, r: &Retangulo, cor: [u8; 4], largura: f64) {
    let q = [
        P::novo(r.x0, r.y0),
        P::novo(r.x1, r.y0),
        P::novo(r.x1, r.y1),
        P::novo(r.x0, r.y1),
    ];
    for i in 0..4 {
        pincel.linha(q[i], q[(i + 1) % 4], cor, largura);
    }
}

/// O cadeado da janela travada, no canto de cima à direita, dentro dela.
fn cadeado(pincel: &mut Pincel<'_>, r: &Retangulo) {
    let (lado, raio) = (11.0, 4.5);
    let m = pincel.u * 10.0;
    let centro = P::novo(r.x1 - m, r.y1 - m - pincel.u * 3.0);
    pincel.quadrado_cheio(
        centro,
        lado,
        [0x82, 0x60, 0x1c, 0xff],
        [0x4a, 0x36, 0x08, 0xff],
    );
    // A haste: meia-volta acima do corpo.
    let base = P::novo(centro.x, centro.y + pincel.u * lado / 2.0);
    let rr = pincel.u * raio;
    let passos = 10;
    let mut anterior = P::novo(base.x + rr, base.y);
    for i in 1..=passos {
        let a = std::f64::consts::PI * f64::from(i) / f64::from(passos);
        let atual = P::novo(base.x + rr * a.cos(), base.y + rr * a.sin());
        pincel.linha(anterior, atual, [0x4a, 0x36, 0x08, 0xff], 1.6);
        anterior = atual;
    }
}

/// As janelas da folha: selecionada, em arrasto, travada, desligada; a vista aberta.
fn janelas(q: &QuadroDaPrancha, k: f64) -> Camada2D {
    let mut c = Camada2D::nova();
    let u = q.visao.escala() * k;
    let papel = q.papel;
    let retangulo_de = |id, original: Retangulo| match q.retangulo_em_gesto {
        Some((j, r)) if j == id => r,
        _ => original,
    };
    {
        let mut pincel = Pincel { c: &mut c, u, k };
        for i in &q.janelas {
            let r = retangulo_de(i.id, i.retangulo);
            if !i.ligada {
                tracejado(&mut pincel, &r, [0x8a, 0x84, 0x76, 0xff], 1.0);
            }
            if i.travada {
                cadeado(&mut pincel, &r);
            }
        }
    }
    // Janela selecionada: contorno azul e uma película.
    if let Some(sel) = q.janela_selecionada
        && let Some(i) = q.janelas.iter().find(|i| i.id == sel)
    {
        let r = retangulo_de(sel, i.retangulo);
        if q.dentro.is_none() {
            let mut pelicula = AZUL_DA_SELECAO;
            pelicula[3] = 0x14;
            retangulo_cheio(&mut c, &r, pelicula);
            let mut pincel = Pincel { c: &mut c, u, k };
            contorno(&mut pincel, &r, AZUL_DA_SELECAO, 2.0);
            for a in &q.alcas {
                let cor = if a.quente {
                    ALCA_QUENTE
                } else {
                    AZUL_DA_SELECAO
                };
                pincel.quadrado_cheio(a.ponto, 9.0, cor, TINTA);
            }
        }
    }
    // O arrasto: o retângulo de como a janela vai ficar.
    if let Some((_, r)) = q.retangulo_em_gesto {
        let mut pelicula = PETROLEO;
        pelicula[3] = 0x22;
        retangulo_cheio(&mut c, &r, pelicula);
        let mut pincel = Pincel { c: &mut c, u, k };
        tracejado(&mut pincel, &r, PETROLEO, 1.5);
    }
    // Dentro da vista: o resto da folha esmaece e a janela ganha a moldura grossa.
    if let Some(d) = q.dentro
        && let Some(i) = q.janelas.iter().find(|i| i.id == d.janela)
    {
        let r = i.retangulo;
        let (l, a) = papel;
        let mut veu = COR_DA_MESA;
        veu[3] = 0x9c;
        for fatia in [
            Retangulo {
                x0: 0.0,
                y0: r.y1,
                x1: l,
                y1: a,
            },
            Retangulo {
                x0: 0.0,
                y0: 0.0,
                x1: l,
                y1: r.y0,
            },
            Retangulo {
                x0: 0.0,
                y0: r.y0,
                x1: r.x0,
                y1: r.y1,
            },
            Retangulo {
                x0: r.x1,
                y0: r.y0,
                x1: l,
                y1: r.y1,
            },
        ] {
            if fatia.largura() > 0.0 && fatia.altura() > 0.0 {
                retangulo_cheio(&mut c, &fatia, veu);
            }
        }
        let mut pincel = Pincel { c: &mut c, u, k };
        contorno(&mut pincel, &r, PETROLEO, 3.0);
        // Os quatro cantos, para a moldura não parecer um traço qualquer.
        for canto in [
            P::novo(r.x0, r.y0),
            P::novo(r.x1, r.y0),
            P::novo(r.x1, r.y1),
            P::novo(r.x0, r.y1),
        ] {
            pincel.quadrado(canto, 6.0, LATAO, 1.5);
        }
    }
    c
}

/// A largura em pixels de um traço de `espessura` centésimos de mm quando as espessuras estão
/// ligadas (para os testes e a documentação): o mínimo é um pixel lógico.
pub fn largura_do_traco_em_pixels(
    espessura_mm: f64,
    mm_por_pixel: f64,
    escala_da_tela: f64,
) -> f32 {
    (espessura_mm / mm_por_pixel).max(escala_da_tela) as f32
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pt(x: f64, y: f64) -> Ponto2D {
        Ponto2D::novo(x, y)
    }

    #[test]
    fn o_segmento_e_cortado_pelo_retangulo() {
        let (mn, mx) = (pt(0.0, 0.0), pt(10.0, 10.0));
        // Inteiro dentro: igual.
        assert_eq!(
            recortar_segmento(pt(1.0, 1.0), pt(9.0, 9.0), mn, mx),
            Some((pt(1.0, 1.0), pt(9.0, 9.0)))
        );
        // Atravessa: fica a parte de dentro.
        let (a, b) = recortar_segmento(pt(-5.0, 5.0), pt(15.0, 5.0), mn, mx).unwrap();
        assert_eq!((a.x, a.y, b.x, b.y), (0.0, 5.0, 10.0, 5.0));
        // Fora: some. Paralelo e fora: some.
        assert_eq!(
            recortar_segmento(pt(-5.0, -5.0), pt(-1.0, -1.0), mn, mx),
            None
        );
        assert_eq!(
            recortar_segmento(pt(-5.0, 12.0), pt(15.0, 12.0), mn, mx),
            None
        );
        // Na diagonal, só um canto.
        let (a, b) = recortar_segmento(pt(-2.0, 8.0), pt(8.0, -2.0), mn, mx).unwrap();
        assert!(
            (a.x - 0.0).abs() < 1e-9 && (a.y - 6.0).abs() < 1e-9,
            "{a:?}"
        );
        assert!(
            (b.x - 6.0).abs() < 1e-9 && (b.y - 0.0).abs() < 1e-9,
            "{b:?}"
        );
    }

    #[test]
    fn o_triangulo_e_cortado_e_o_de_fora_some() {
        let r = Recorte {
            min: pt(0.0, 0.0),
            max: pt(10.0, 10.0),
            poligono: None,
        };
        let dentro = triangulo_recortado([pt(1.0, 1.0), pt(5.0, 1.0), pt(1.0, 5.0)], Some(&r));
        assert_eq!(dentro.len(), 1);
        let fora = triangulo_recortado([pt(20.0, 20.0), pt(25.0, 20.0), pt(20.0, 25.0)], Some(&r));
        assert!(fora.is_empty());
        // Metade dentro: a área que sobra é a de dentro (um triângulo de base 10 cortado em x = 10).
        let metade = triangulo_recortado([pt(0.0, 0.0), pt(20.0, 0.0), pt(0.0, 20.0)], Some(&r));
        let area: f64 = metade
            .iter()
            .map(|t| {
                ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y))
                    .abs()
                    / 2.0
            })
            .sum();
        // O quadrado 10 x 10 cabe inteiro sob a hipotenusa x + y = 20 no canto (10, 10).
        assert!((area - 100.0).abs() < 1e-9, "área {area}");
    }

    #[test]
    fn o_poligono_do_recorte_vale_pelo_meio() {
        let tri = Arc::new(vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(5.0, 10.0)]);
        let r = Recorte {
            min: pt(0.0, 0.0),
            max: pt(10.0, 10.0),
            poligono: Some(tri),
        };
        // O canto de cima à esquerda está fora do triângulo do recorte.
        assert_eq!(
            segmento_recortado(pt(0.5, 9.0), pt(1.5, 9.5), Some(&r)),
            None
        );
        assert!(segmento_recortado(pt(4.0, 4.0), pt(6.0, 4.0), Some(&r)).is_some());
    }

    #[test]
    fn a_largura_com_as_espessuras_ligadas_tem_o_minimo_de_um_pixel() {
        // 0,5 mm a 0,2 mm por pixel: 2,5 pixels.
        assert!((largura_do_traco_em_pixels(0.5, 0.2, 1.0) - 2.5).abs() < 1e-6);
        // Longe (2 mm por pixel): o fio de 1 pixel.
        assert_eq!(largura_do_traco_em_pixels(0.5, 2.0, 1.0), 1.0);
        assert_eq!(largura_do_traco_em_pixels(0.5, 2.0, 2.0), 2.0);
    }
}
