//! Do [`Quadro`] às primitivas do renderizador 2D (`vista3d::desenho2d`): o que a tela da planta
//! desenha, sem GPU e sem janela, e por isso testável.
//!
//! # O que sai
//!
//! - As camadas **estáticas** ([`Cena2D::estatica`]): a vista gerada (atrás) e o desenho livre (na
//!   frente), cada um ligado em segmentos e triângulos pelo `cad2d::exibicao::Desenho`. Só são
//!   refeitas quando muda o que as define (o `Arc<Exibicao>` do quadro, o nível de tolerância
//!   das curvas, a escala da tela, as opções); a cada refeita a [`Cena2D::geracao`] muda (número
//!   único no processo) e o renderizador as reenvia à GPU. **Pan, zoom dentro do mesmo nível, mouse e seleção não as
//!   refazem.**
//! - As camadas **dinâmicas** ([`Cena2D::dinamica`]), refeitas a cada quadro (poucas dezenas de
//!   itens): grade, realce da seleção e do destaque, prévia do comando, elástico, caixa de
//!   seleção, alças e marcador da captura.
//! - A [`Janela2D`] com o centro, as unidades por pixel e o papel como fundo.
//!
//! # Decisões
//!
//! - **Cores no papel.** O fundo é o papel `#fffdf8`. A cor ACI 7 (branco, que no AutoCAD vira
//!   preto sobre fundo claro) e as cores muito claras (amarelo, ciano, verde puro) ficariam
//!   invisíveis: [`cor_no_papel`] leva o branco para a tinta `#1d2a2d` e escurece as claras
//!   mantendo o matiz.
//! - **Espessura.** A espessura das primitivas (centésimos de mm) vira pixels a 96 dpi
//!   (3,78 px/mm) vezes a escala da tela, com o mínimo de um pixel lógico: 0,25 mm dá cerca de
//!   1 px; a parede de 0,5 mm, 1,9 px. Não muda com o zoom (como o AutoCAD com as espessuras de
//!   linha ligadas).
//! - **Curvas.** O `Desenho` liga as curvas em retas pela tolerância dada; aqui ela é **meio pixel
//!   de flecha, quantizada em potências de dois** das unidades por pixel
//!   ([`nivel_de_tolerancia`]): o zoom que fica no mesmo nível não refaz nada; mudar de nível
//!   refaz as camadas estáticas.
//! - **Camadas esmaecidas.** As primitivas das camadas dadas em
//!   [`OpcoesDoDesenho::camadas_esmaecidas`] (e a vista gerada inteira, com
//!   [`OpcoesDoDesenho::esmaecer_fundo`]) saem com [`OPACIDADE_ESMAECIDA`].
//! - **Recorte de janela do papel** (`Primitiva::recorte`): a planta não mostra folhas, então não
//!   é aplicado aqui.

use std::collections::HashSet;
use std::sync::Arc;

use cad2d::captura::TipoCaptura;
use cad2d::exibicao::{Desenho, Exibicao};
use modelo::{Entidade2D, Id, Ponto2D};
use vista3d::desenho2d::{Camada2D, Cena2D, FUNDO_PAPEL, Janela2D};

use super::quadro::{AlcaVisivel, CaixaDeSelecao, GradeVisivel, MarcadorDeCaptura, Quadro};

/// A tinta do desenho (texto do design): `#1d2a2d`.
pub const TINTA: [u8; 4] = [0x1d, 0x2a, 0x2d, 0xff];
/// O petróleo do design: `#15434d`.
pub const PETROLEO: [u8; 4] = [0x15, 0x43, 0x4d, 0xff];
/// O latão do design: `#82601c` (o marcador da captura).
pub const LATAO: [u8; 4] = [0x82, 0x60, 0x1c, 0xff];
/// O azul da seleção (como a janela de seleção do AutoCAD).
pub const AZUL_DA_SELECAO: [u8; 4] = [0x2a, 0x7d, 0xe1, 0xff];
/// O verde da seleção por cruzamento.
pub const VERDE_DO_CRUZAMENTO: [u8; 4] = [0x2f, 0xa8, 0x4f, 0xff];
/// A alça quente (sob o cursor).
pub const ALCA_QUENTE: [u8; 4] = [0xe8, 0x59, 0x0c, 0xff];
/// Os pontos da grade.
pub const CINZA_DA_GRADE: [u8; 4] = [0x9a, 0x94, 0x86, 0xff];

/// Pixels por milímetro de papel a 96 dpi.
pub const PIXELS_POR_MM: f64 = 96.0 / 25.4;
/// A opacidade das camadas esmaecidas.
pub const OPACIDADE_ESMAECIDA: f32 = 0.35;
/// O tamanho do marcador da captura, em pixels lógicos (o raio).
pub const RAIO_DO_MARCADOR_PX: f64 = 7.0;
/// O lado de uma alça, em pixels lógicos.
pub const LADO_DA_ALCA_PX: f64 = 8.0;
/// Espaçamento mínimo entre pontos da grade (abaixo disso a grade não é desenhada).
pub const GRADE_MINIMA_PX: f64 = 6.0;
/// Máximo de pontos da grade num quadro.
pub const GRADE_MAXIMA_DE_PONTOS: f64 = 40_000.0;

/// O que muda a conversão além do quadro.
#[derive(Clone, Debug, PartialEq)]
pub struct OpcoesDoDesenho {
    /// Pixels físicos por pixel lógico da tela (`scale_factor` do Slint). As espessuras e os
    /// tamanhos dos marcadores crescem com ela. Vale 1 se não é finita e positiva.
    pub escala_da_tela: f64,
    /// Desenha a vista gerada esmaecida (o desenho livre em primeiro plano).
    pub esmaecer_fundo: bool,
    /// Nomes das camadas que saem esmaecidas.
    pub camadas_esmaecidas: Vec<String>,
}

impl Default for OpcoesDoDesenho {
    fn default() -> Self {
        OpcoesDoDesenho {
            escala_da_tela: 1.0,
            esmaecer_fundo: false,
            camadas_esmaecidas: Vec::new(),
        }
    }
}

impl OpcoesDoDesenho {
    fn escala(&self) -> f64 {
        if self.escala_da_tela.is_finite() && self.escala_da_tela > 0.0 {
            self.escala_da_tela
        } else {
            1.0
        }
    }
}

/// Cor RGBA para desenhar sobre o papel: o branco vira a tinta e as cores claras escurecem
/// (mantendo o matiz) até uma luminância legível. As escuras ficam como estão.
pub fn cor_no_papel(rgb: u32) -> [u8; 4] {
    let (r, g, b) = (
        ((rgb >> 16) & 0xff) as f64,
        ((rgb >> 8) & 0xff) as f64,
        (rgb & 0xff) as f64,
    );
    if r >= 240.0 && g >= 240.0 && b >= 240.0 {
        return TINTA;
    }
    // Luminância relativa (aproximada, no espaço da própria cor).
    let l = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
    const LIMITE: f64 = 0.60;
    const ALVO: f64 = 0.42;
    if l > LIMITE {
        let k = ALVO / l;
        return [(r * k) as u8, (g * k) as u8, (b * k) as u8, 0xff];
    }
    [r as u8, g as u8, b as u8, 0xff]
}

/// A espessura de `espessura` (centésimos de mm de papel) em pixels do alvo, com o mínimo de um
/// pixel lógico.
pub fn largura_em_pixels(espessura: i32, escala_da_tela: f64) -> f32 {
    let mm = f64::from(espessura.max(0)) / 100.0;
    (mm * PIXELS_POR_MM * escala_da_tela).max(escala_da_tela) as f32
}

/// O nível de tolerância das curvas para uma escala (unidades por pixel): o expoente de dois mais
/// perto do log2 da escala. A tolerância do `Desenho` é `2^nivel / 4` (a flecha fica entre 0,18 e
/// 0,35 pixel).
pub fn nivel_de_tolerancia(unidades_por_pixel: f64) -> i32 {
    if !(unidades_por_pixel.is_finite() && unidades_por_pixel > 0.0) {
        return 0;
    }
    (unidades_por_pixel.log2().round() as i32).clamp(-24, 30)
}

pub(crate) fn tolerancia_do_nivel(nivel: i32) -> f64 {
    2f64.powi(nivel) / 4.0
}

/// A próxima geração das camadas estáticas. **Única no processo**: dois conversores (ou um
/// conversor novo) nunca dão o mesmo número, então um renderizador que recebe cenas de vários
/// nunca confunde a cena de um com a do outro.
pub(crate) fn proxima_geracao() -> u64 {
    static CONTADOR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    CONTADOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Uma exibição ligada em segmentos e triângulos, com a identidade dela (o `Arc`) e o nível.
#[derive(Clone)]
struct Ligada {
    exibicao: Arc<Exibicao>,
    nivel: i32,
    desenho: Arc<Desenho>,
}

fn ligar(exibicao: &Arc<Exibicao>, nivel: i32, antiga: Option<&Ligada>) -> Ligada {
    if let Some(a) = antiga
        && Arc::ptr_eq(&a.exibicao, exibicao)
        && a.nivel == nivel
    {
        return a.clone();
    }
    Ligada {
        exibicao: Arc::clone(exibicao),
        nivel,
        desenho: Arc::new(Desenho::montar(exibicao, tolerancia_do_nivel(nivel))),
    }
}

/// O que identifica as camadas estáticas.
#[derive(Clone, PartialEq)]
struct ChaveEstatica {
    escala_da_tela: u64,
    esmaecer_fundo: bool,
    esmaecidas: Vec<String>,
    tem_fundo: bool,
    tem_referencia: bool,
}

/// O que identifica o realce da seleção.
#[derive(Clone, PartialEq)]
struct ChaveDoRealce {
    selecionadas: Vec<Id<Entidade2D>>,
    destacadas_do_modelo: Vec<Id<Entidade2D>>,
    destaque: Option<Id<Entidade2D>>,
    nivel: i32,
    escala_da_tela: u64,
}

/// Converte quadros em cenas, guardando o que não precisa ser refeito.
#[derive(Default)]
pub struct ConversorDeQuadro {
    geracao: u64,
    chave: Option<ChaveEstatica>,
    fundo: Option<Ligada>,
    referencia: Option<Ligada>,
    livre: Option<Ligada>,
    camadas: Arc<Vec<Camada2D>>,
    realce: Option<(ChaveDoRealce, Vec<Camada2D>)>,
    /// Quantas vezes as camadas estáticas foram refeitas (para os testes e as medidas).
    refeitas: u64,
}

impl ConversorDeQuadro {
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

    /// Converte o quadro na cena e na janela do renderizador.
    pub fn converter(&mut self, q: &Quadro, opcoes: &OpcoesDoDesenho) -> (Cena2D, Janela2D) {
        let k = opcoes.escala();
        let u = q.visao.escala();
        let nivel = nivel_de_tolerancia(u);
        // 1. As estáticas: refeitas só se algo que as define mudou.
        let fundo_novo = q
            .fundo
            .as_ref()
            .map(|f| ligar(f, nivel, self.fundo.as_ref()));
        let referencia_novo = q
            .referencia
            .as_ref()
            .map(|r| ligar(r, nivel, self.referencia.as_ref()));
        let livre_novo = ligar(&q.desenho, nivel, self.livre.as_ref());
        let chave = ChaveEstatica {
            escala_da_tela: k.to_bits(),
            esmaecer_fundo: opcoes.esmaecer_fundo,
            esmaecidas: opcoes.camadas_esmaecidas.clone(),
            tem_fundo: fundo_novo.is_some(),
            tem_referencia: referencia_novo.is_some(),
        };
        let mudou = self.chave.as_ref() != Some(&chave)
            || !mesma(&self.fundo, &fundo_novo)
            || !mesma(&self.referencia, &referencia_novo)
            || !mesma(&self.livre, &Some(livre_novo.clone()));
        if mudou {
            let mut camadas = Vec::new();
            // A referência fica por trás do fundo, sempre esmaecida (é só para se orientar).
            if let Some(r) = &referencia_novo {
                camadas.extend(camadas_do_desenho(
                    &r.desenho,
                    k,
                    OPACIDADE_ESMAECIDA,
                    &opcoes.camadas_esmaecidas,
                ));
            }
            if let Some(f) = &fundo_novo {
                let base = if opcoes.esmaecer_fundo {
                    OPACIDADE_ESMAECIDA
                } else {
                    1.0
                };
                camadas.extend(camadas_do_desenho(
                    &f.desenho,
                    k,
                    base,
                    &opcoes.camadas_esmaecidas,
                ));
            }
            camadas.extend(camadas_do_desenho(
                &livre_novo.desenho,
                k,
                1.0,
                &opcoes.camadas_esmaecidas,
            ));
            self.camadas = Arc::new(camadas);
            self.geracao = proxima_geracao();
            self.refeitas += 1;
            self.chave = Some(chave);
            self.realce = None;
        }
        self.fundo = fundo_novo;
        self.referencia = referencia_novo;
        self.livre = Some(livre_novo);

        // 2. As dinâmicas.
        let mut dinamica = Vec::new();
        if let Some(g) = &q.grade {
            dinamica.push(grade(&q.visao, g, k));
        }
        dinamica.extend(self.realce_da_selecao(q, nivel, k));
        dinamica.push(retorno_visual(q, k));
        dinamica.retain(|c| !c.esta_vazia());

        let j = Janela2D {
            centro: [q.visao.centro.x, q.visao.centro.y],
            unidades_por_pixel: u,
            fundo: FUNDO_PAPEL,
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

    fn realce_da_selecao(&mut self, q: &Quadro, nivel: i32, k: f64) -> Vec<Camada2D> {
        if q.selecionadas.is_empty() && q.destaque.is_none() && q.destacadas_do_modelo.is_empty() {
            return Vec::new();
        }
        let chave = ChaveDoRealce {
            selecionadas: q.selecionadas.clone(),
            destacadas_do_modelo: q.destacadas_do_modelo.clone(),
            destaque: q.destaque,
            nivel,
            escala_da_tela: k.to_bits(),
        };
        if let Some((c, camadas)) = &self.realce
            && *c == chave
        {
            return camadas.clone();
        }
        let mut camadas = Vec::new();
        // O objeto do modelo selecionado, no fundo da vista gerada (a seleção da sessão).
        if let Some(fundo) = &self.fundo
            && !q.destacadas_do_modelo.is_empty()
        {
            let do_modelo: HashSet<Id<Entidade2D>> =
                q.destacadas_do_modelo.iter().copied().collect();
            camadas.extend(realce(&fundo.desenho, k, &do_modelo, AZUL_DA_SELECAO));
        }
        let Some(livre) = &self.livre else {
            self.realce = Some((chave, camadas.clone()));
            return camadas;
        };
        let sel: HashSet<Id<Entidade2D>> = q.selecionadas.iter().copied().collect();
        if !sel.is_empty() {
            camadas.extend(realce(&livre.desenho, k, &sel, AZUL_DA_SELECAO));
        }
        if let Some(d) = q.destaque
            && !sel.contains(&d)
        {
            let so_ele: HashSet<_> = [d].into_iter().collect();
            camadas.extend(realce(&livre.desenho, k, &so_ele, [0x59, 0xa0, 0xff, 0xff]));
        }
        self.realce = Some((chave, camadas.clone()));
        camadas
    }
}

fn mesma(a: &Option<Ligada>, b: &Option<Ligada>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(&a.exibicao, &b.exibicao) && a.nivel == b.nivel,
        _ => false,
    }
}

/// O que o desenho tem de realce: as primitivas das entidades de `ids`, mais grossas e na cor.
pub(crate) fn realce(
    d: &Desenho,
    k: f64,
    ids: &HashSet<Id<Entidade2D>>,
    cor: [u8; 4],
) -> Vec<Camada2D> {
    let mut c = Camada2D::nova();
    for t in &d.triangulos {
        if t.origem.is_some_and(|o| ids.contains(&o)) {
            let mut cor = cor;
            cor[3] = 0x70;
            c.triangulo(t.pontos.map(|p| [p.x, p.y]), cor);
        }
    }
    for s in &d.segmentos {
        if s.origem.is_some_and(|o| ids.contains(&o)) {
            c.segmento(
                [s.a.x, s.a.y],
                [s.b.x, s.b.y],
                cor,
                largura_em_pixels(s.espessura, k) + (2.0 * k) as f32,
            );
        }
    }
    vec![c]
}

/// Liga um `Desenho` em camadas: os triângulos e os segmentos normais, e as camadas esmaecidas
/// (em outra `Camada2D`, mais transparente).
pub(crate) fn camadas_do_desenho(
    d: &Desenho,
    k: f64,
    opacidade: f32,
    esmaecidas: &[String],
) -> Vec<Camada2D> {
    let mut normal = Camada2D::nova();
    normal.opacidade = opacidade;
    let mut fraca = Camada2D::nova();
    fraca.opacidade = opacidade * OPACIDADE_ESMAECIDA;
    let esmaece = |camada: &str| esmaecidas.iter().any(|e| e == camada);
    normal.triangulos.reserve(d.triangulos.len());
    normal.segmentos.reserve(d.segmentos.len());
    for t in &d.triangulos {
        let alvo = if esmaece(&t.camada) {
            &mut fraca
        } else {
            &mut normal
        };
        alvo.triangulo(t.pontos.map(|p| [p.x, p.y]), cor_no_papel(t.cor.rgb));
    }
    for s in &d.segmentos {
        let alvo = if esmaece(&s.camada) {
            &mut fraca
        } else {
            &mut normal
        };
        alvo.segmento(
            [s.a.x, s.a.y],
            [s.b.x, s.b.y],
            cor_no_papel(s.cor.rgb),
            largura_em_pixels(s.espessura, k),
        );
    }
    [normal, fraca]
        .into_iter()
        .filter(|c| !c.esta_vazia())
        .collect()
}

// ------------------------------------------------------------------ dinâmicas

/// A grade (F7): um ponto a cada `passo` unidades a partir da origem, só os visíveis, e só se o
/// espaçamento passa de [`GRADE_MINIMA_PX`] pixels (e a conta não passa de
/// [`GRADE_MAXIMA_DE_PONTOS`]).
pub(crate) fn grade(v: &super::visao::Visao, g: &GradeVisivel, k: f64) -> Camada2D {
    let mut c = Camada2D::nova();
    let passo = g.passo;
    if !(passo.is_finite() && passo > 0.0) || v.em_unidades(GRADE_MINIMA_PX) > passo {
        return c;
    }
    let (mn, mx) = v.caixa_visivel();
    let (x0, x1) = (mn.x.min(mx.x), mn.x.max(mx.x));
    let (y0, y1) = (mn.y.min(mx.y), mn.y.max(mx.y));
    let nx = ((x1 - x0) / passo).ceil() + 1.0;
    let ny = ((y1 - y0) / passo).ceil() + 1.0;
    if !(nx.is_finite() && ny.is_finite()) || nx * ny > GRADE_MAXIMA_DE_PONTOS {
        return c;
    }
    let i0 = ((x0 - g.origem.x) / passo).ceil();
    let j0 = ((y0 - g.origem.y) / passo).ceil();
    let (nx, ny) = (nx as i64, ny as i64);
    for j in 0..ny {
        let y = g.origem.y + (j0 + j as f64) * passo;
        if y > y1 {
            break;
        }
        for i in 0..nx {
            let x = g.origem.x + (i0 + i as f64) * passo;
            if x > x1 {
                break;
            }
            c.segmento([x, y], [x, y], CINZA_DA_GRADE, (2.0 * k) as f32);
        }
    }
    c
}

/// Tudo o que o retorno visual desenha por cima: a prévia, o elástico, a caixa de seleção, as
/// alças e o marcador da captura, nesta ordem (o marcador por cima de tudo).
pub(crate) fn retorno_visual(q: &Quadro, k: f64) -> Camada2D {
    let mut c = Camada2D::nova();
    let u = q.visao.escala() * k;
    let mut pincel = Pincel { c: &mut c, u, k };
    // A prévia do comando (azul-petróleo, cheia) e o elástico (fino, tracejado).
    for (a, b) in &q.previa {
        pincel.linha(*a, *b, PETROLEO, 1.5);
    }
    if let Some((a, b)) = &q.elastico {
        pincel.tracejada(*a, *b, PETROLEO, 1.0, 6.0, 4.0);
    }
    if let Some(caixa) = &q.caixa {
        pincel.caixa(caixa);
    }
    for a in &q.alcas {
        pincel.alca(a);
    }
    if let Some(m) = &q.marcador {
        pincel.marcador(m);
    }
    c
}

/// Desenha em unidades do desenho com tamanhos em pixels lógicos (`u` = unidades por pixel
/// físico... multiplicado pela escala da tela, para o tamanho lógico).
pub(crate) struct Pincel<'a> {
    pub(crate) c: &'a mut Camada2D,
    /// Unidades do desenho por pixel **lógico** (unidades por pixel físico vezes a escala).
    pub(crate) u: f64,
    /// Pixels físicos por lógico.
    pub(crate) k: f64,
}

type P = Ponto2D;

impl Pincel<'_> {
    fn px(&self, pixels: f64) -> f64 {
        pixels * self.u
    }

    pub(crate) fn linha(&mut self, a: P, b: P, cor: [u8; 4], largura_logica: f64) {
        self.c.segmento(
            [a.x, a.y],
            [b.x, b.y],
            cor,
            (largura_logica * self.k) as f32,
        );
    }

    /// Uma linha tracejada com traço e vão em pixels lógicos.
    pub(crate) fn tracejada(
        &mut self,
        a: P,
        b: P,
        cor: [u8; 4],
        largura: f64,
        traco_px: f64,
        vao_px: f64,
    ) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let comp = dx.hypot(dy);
        let (traco, vao) = (self.px(traco_px), self.px(vao_px));
        let periodo = traco + vao;
        if !(comp.is_finite() && periodo > 0.0) || comp / periodo > 5_000.0 {
            self.linha(a, b, cor, largura);
            return;
        }
        let (ux, uy) = (dx / comp, dy / comp);
        let mut t = 0.0;
        while t < comp {
            let fim = (t + traco).min(comp);
            self.linha(
                P::novo(a.x + ux * t, a.y + uy * t),
                P::novo(a.x + ux * fim, a.y + uy * fim),
                cor,
                largura,
            );
            t += periodo;
        }
    }

    pub(crate) fn quadrado(&mut self, centro: P, lado_px: f64, cor: [u8; 4], largura: f64) {
        let m = self.px(lado_px) / 2.0;
        let q = [
            P::novo(centro.x - m, centro.y - m),
            P::novo(centro.x + m, centro.y - m),
            P::novo(centro.x + m, centro.y + m),
            P::novo(centro.x - m, centro.y + m),
        ];
        for i in 0..4 {
            self.linha(q[i], q[(i + 1) % 4], cor, largura);
        }
    }

    pub(crate) fn quadrado_cheio(
        &mut self,
        centro: P,
        lado_px: f64,
        cor: [u8; 4],
        contorno: [u8; 4],
    ) {
        let m = self.px(lado_px) / 2.0;
        let (a, b, c, d) = (
            [centro.x - m, centro.y - m],
            [centro.x + m, centro.y - m],
            [centro.x + m, centro.y + m],
            [centro.x - m, centro.y + m],
        );
        self.c.triangulo([a, b, c], cor);
        self.c.triangulo([a, c, d], cor);
        self.quadrado(centro, lado_px, contorno, 1.0);
    }

    pub(crate) fn circulo(&mut self, centro: P, raio_px: f64, cor: [u8; 4], largura: f64) {
        let r = self.px(raio_px);
        const LADOS: usize = 20;
        for i in 0..LADOS {
            let (a0, a1) = (
                i as f64 / LADOS as f64 * std::f64::consts::TAU,
                (i + 1) as f64 / LADOS as f64 * std::f64::consts::TAU,
            );
            self.linha(
                P::novo(centro.x + r * a0.cos(), centro.y + r * a0.sin()),
                P::novo(centro.x + r * a1.cos(), centro.y + r * a1.sin()),
                cor,
                largura,
            );
        }
    }

    pub(crate) fn poligono(&mut self, pontos: &[P], cor: [u8; 4], largura: f64) {
        for i in 0..pontos.len() {
            self.linha(pontos[i], pontos[(i + 1) % pontos.len()], cor, largura);
        }
    }

    fn caixa(&mut self, caixa: &CaixaDeSelecao) {
        let (a, b) = (caixa.a, caixa.b);
        let cor = if caixa.cruzada {
            VERDE_DO_CRUZAMENTO
        } else {
            AZUL_DA_SELECAO
        };
        let mut fundo = cor;
        fundo[3] = 0x26;
        let (p1, p2, p3, p4) = (a, P::novo(b.x, a.y), b, P::novo(a.x, b.y));
        self.c
            .triangulo([[p1.x, p1.y], [p2.x, p2.y], [p3.x, p3.y]], fundo);
        self.c
            .triangulo([[p1.x, p1.y], [p3.x, p3.y], [p4.x, p4.y]], fundo);
        let lados = [(p1, p2), (p2, p3), (p3, p4), (p4, p1)];
        for (x, y) in lados {
            if caixa.cruzada {
                self.tracejada(x, y, cor, 1.0, 6.0, 4.0);
            } else {
                self.linha(x, y, cor, 1.0);
            }
        }
    }

    fn alca(&mut self, a: &AlcaVisivel) {
        let cor = if a.quente {
            ALCA_QUENTE
        } else {
            AZUL_DA_SELECAO
        };
        self.quadrado_cheio(a.ponto, LADO_DA_ALCA_PX, cor, TINTA);
    }

    /// O marcador da captura, uma forma por tipo (como o AutoCAD).
    fn marcador(&mut self, m: &MarcadorDeCaptura) {
        let c = m.ponto;
        let r = RAIO_DO_MARCADOR_PX;
        let l = 2.0;
        let rr = self.px(r);
        let ponto = |dx: f64, dy: f64| P::novo(c.x + dx * rr, c.y + dy * rr);
        match m.tipo {
            TipoCaptura::Ponta => self.quadrado(c, 2.0 * r, LATAO, l),
            TipoCaptura::Meio => {
                self.poligono(
                    &[ponto(-1.0, -1.0), ponto(1.0, -1.0), ponto(0.0, 1.0)],
                    LATAO,
                    l,
                );
            }
            TipoCaptura::Centro | TipoCaptura::CentroGeometrico => {
                self.circulo(c, r, LATAO, l);
            }
            TipoCaptura::No => {
                self.circulo(c, r, LATAO, l);
                self.linha(ponto(-0.7, -0.7), ponto(0.7, 0.7), LATAO, l);
                self.linha(ponto(-0.7, 0.7), ponto(0.7, -0.7), LATAO, l);
            }
            TipoCaptura::Quadrante => {
                self.poligono(
                    &[
                        ponto(0.0, -1.2),
                        ponto(1.2, 0.0),
                        ponto(0.0, 1.2),
                        ponto(-1.2, 0.0),
                    ],
                    LATAO,
                    l,
                );
            }
            TipoCaptura::Intersecao | TipoCaptura::IntersecaoAparente => {
                self.linha(ponto(-1.0, -1.0), ponto(1.0, 1.0), LATAO, l);
                self.linha(ponto(-1.0, 1.0), ponto(1.0, -1.0), LATAO, l);
                if m.tipo == TipoCaptura::IntersecaoAparente {
                    self.quadrado(c, 2.0 * r, LATAO, 1.0);
                }
            }
            TipoCaptura::Extensao => {
                self.linha(ponto(-1.0, 0.0), ponto(-0.4, 0.0), LATAO, l);
                self.linha(ponto(0.0, 0.0), ponto(0.0, 0.0), LATAO, l + 1.0);
                self.linha(ponto(0.4, 0.0), ponto(1.0, 0.0), LATAO, l);
            }
            TipoCaptura::Insercao => {
                self.quadrado(c, 1.6 * r, LATAO, l);
                self.quadrado(P::novo(c.x + 0.4 * rr, c.y + 0.4 * rr), 1.6 * r, LATAO, l);
            }
            TipoCaptura::Perpendicular => {
                self.linha(ponto(-1.0, -1.0), ponto(-1.0, 1.0), LATAO, l);
                self.linha(ponto(-1.0, -1.0), ponto(1.0, -1.0), LATAO, l);
                self.linha(ponto(-1.0, 0.0), ponto(0.0, 0.0), LATAO, l);
                self.linha(ponto(0.0, 0.0), ponto(0.0, -1.0), LATAO, l);
            }
            TipoCaptura::Tangente => {
                self.circulo(c, 0.7 * r, LATAO, l);
                self.linha(ponto(-1.1, 0.7), ponto(1.1, 0.7), LATAO, l);
            }
            TipoCaptura::MaisProximo => {
                self.poligono(
                    &[
                        ponto(-1.0, 1.0),
                        ponto(1.0, 1.0),
                        ponto(-1.0, -1.0),
                        ponto(1.0, -1.0),
                    ],
                    LATAO,
                    l,
                );
            }
            TipoCaptura::Paralelo => {
                self.linha(ponto(-1.0, -0.3), ponto(0.3, 1.0), LATAO, l);
                self.linha(ponto(-0.3, -1.0), ponto(1.0, 0.3), LATAO, l);
            }
            TipoCaptura::Grade => {
                self.linha(ponto(-1.0, 0.0), ponto(1.0, 0.0), LATAO, l);
                self.linha(ponto(0.0, -1.0), ponto(0.0, 1.0), LATAO, l);
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_branco_vira_tinta_e_as_cores_claras_escurecem() {
        assert_eq!(cor_no_papel(0xFFFFFF), TINTA);
        // Amarelo puro: escurece mantendo o matiz (R = G, B = 0).
        let a = cor_no_papel(0xFFFF00);
        assert!(a[0] == a[1] && a[2] == 0 && a[0] < 200, "{a:?}");
        // Escuras ficam como estão.
        assert_eq!(cor_no_papel(0x414141), [0x41, 0x41, 0x41, 0xff]);
        assert_eq!(cor_no_papel(0xFF0000), [0xff, 0x00, 0x00, 0xff]);
        assert_eq!(cor_no_papel(0x0000FF), [0x00, 0x00, 0xff, 0xff]);
    }

    #[test]
    fn a_espessura_tem_minimo_e_cresce_com_a_escala_da_tela() {
        // 0,25 mm de papel é um pouco menos de 1 pixel: vale o mínimo.
        assert_eq!(largura_em_pixels(25, 1.0), 1.0);
        assert!((largura_em_pixels(50, 1.0) - 1.89).abs() < 0.01);
        assert!((largura_em_pixels(70, 2.0) - 5.29).abs() < 0.01);
        assert_eq!(largura_em_pixels(0, 2.0), 2.0);
        assert_eq!(largura_em_pixels(-5, 1.0), 1.0);
    }

    #[test]
    fn o_nivel_de_tolerancia_so_muda_ao_dobrar_o_zoom() {
        assert_eq!(nivel_de_tolerancia(5.0), nivel_de_tolerancia(5.5));
        assert_eq!(nivel_de_tolerancia(4.0), 2);
        assert_eq!(nivel_de_tolerancia(8.0), 3);
        assert_ne!(nivel_de_tolerancia(5.0), nivel_de_tolerancia(12.0));
        assert_eq!(nivel_de_tolerancia(f64::NAN), 0);
        assert_eq!(nivel_de_tolerancia(-1.0), 0);
        assert_eq!(nivel_de_tolerancia(1e-300), -24);
    }
}
