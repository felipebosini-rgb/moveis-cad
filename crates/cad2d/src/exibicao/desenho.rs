//! A exibição em segmentos e triângulos: o que uma tela que só desenha linhas e triângulos
//! cheios (wgpu, Slint, PDF) precisa.
//!
//! - **Curvas** (arcos, círculos) viram segmentos pela tolerância dada (a flecha máxima, na
//!   unidade do desenho).
//! - **Polígonos cheios** (hachura sólida, polilinha larga, sólido, seta) viram triângulos pela
//!   regra par-ímpar, por trapézios entre os vértices (serve para furos e ilhas); o polígono
//!   que se cruza é cortado como o par-ímpar o pinta.
//! - **Texto** vira os contornos das letras (Liberation Sans, medidas do AutoCAD) esticados na
//!   largura do trecho, em segmentos (borda das letras) e triângulos (preenchimento).
//!
//! Cada segmento e triângulo leva a camada, a cor, a espessura, a entidade de origem e o
//! recorte da primitiva de que veio: o recorte de janela do papel **não é aplicado** aqui, quem
//! desenha corta com [`dentro_do_recorte`](super::dentro_do_recorte) ou o `scissor` da tela.

use std::sync::Arc;

use modelo::{Entidade2D, Id, Ponto2D};

use super::geometria::lados_do_arco;
use super::{CorExibicao, Exibicao, FormaPrimitiva, Primitiva, Recorte, TextoDesenhado};
use crate::fonte::{Fonte, ModoDeMedida};

/// Máximo de operações (aresta x faixa) por polígono na triangulação; acima disso o polígono é
/// descartado com aviso (entrada ruim, para não travar).
const TETO_DE_TRABALHO: usize = 100_000_000;
/// Máximo de triângulos e segmentos de um desenho: no teto o [`Desenho`] ocupa pouco mais de
/// 140 MB (um triângulo tem 144 bytes). Passando disso o desenho para, com aviso.
pub const TETO_DE_SAIDA: usize = 1_000_000;
/// Máximo de pontos de contorno de letras de um trecho de texto (3,2 MB): as letras que faltam
/// não são desenhadas, com aviso.
pub const TETO_DE_PONTOS_DE_TEXTO: usize = 200_000;
/// Máximo de letras de um trecho de texto.
pub(crate) const MAXIMO_DE_LETRAS: usize = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentoDesenhado {
    pub a: Ponto2D,
    pub b: Ponto2D,
    pub camada: Arc<str>,
    pub cor: CorExibicao,
    pub espessura: i32,
    pub origem: Option<Id<Entidade2D>>,
    pub recorte: Option<Recorte>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrianguloDesenhado {
    pub pontos: [Ponto2D; 3],
    pub camada: Arc<str>,
    pub cor: CorExibicao,
    pub origem: Option<Id<Entidade2D>>,
    pub recorte: Option<Recorte>,
}

/// A exibição ligada em segmentos e triângulos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desenho {
    pub segmentos: Vec<SegmentoDesenhado>,
    pub triangulos: Vec<TrianguloDesenhado>,
    pub avisos: Vec<String>,
    /// Teto de segmentos e triângulos desta montagem.
    teto: usize,
}

impl Desenho {
    /// Liga as primitivas. `tolerancia` é a flecha máxima das curvas, na unidade do desenho.
    pub fn montar(x: &Exibicao, tolerancia: f64) -> Desenho {
        Self::montar_com_teto(x, tolerancia, TETO_DE_SAIDA)
    }

    /// [`Desenho::montar`] com outro teto de segmentos e triângulos (o padrão é
    /// [`TETO_DE_SAIDA`]): passando dele o desenho para, com aviso.
    pub fn montar_com_teto(x: &Exibicao, tolerancia: f64, teto: usize) -> Desenho {
        let mut d = Desenho {
            avisos: x.avisos.clone(),
            teto,
            ..Desenho::default()
        };
        for p in &x.primitivas {
            if d.cheio() {
                d.avisar("Desenho cortado: segmentos e triângulos demais.");
                break;
            }
            d.primitiva(p, tolerancia);
        }
        d
    }

    /// Chegou ao teto de segmentos e triângulos?
    fn cheio(&self) -> bool {
        self.segmentos.len() + self.triangulos.len() >= self.teto
    }

    fn restante(&self) -> usize {
        self.teto
            .saturating_sub(self.segmentos.len() + self.triangulos.len())
    }

    fn avisar(&mut self, t: &str) {
        if !self.avisos.iter().any(|a| a == t) {
            self.avisos.push(t.to_owned());
        }
    }

    fn segmento(&mut self, p: &Primitiva, a: Ponto2D, b: Ponto2D) {
        // Escala enorme pode estourar para infinito mesmo com a entrada finita.
        if !(ponto_finito(a) && ponto_finito(b)) {
            return;
        }
        self.segmentos.push(SegmentoDesenhado {
            a,
            b,
            camada: p.camada.clone(),
            cor: p.cor,
            espessura: p.espessura,
            origem: p.origem,
            recorte: p.recorte.clone(),
        });
    }

    fn triangulos_de(&mut self, p: &Primitiva, aneis: &[&[Ponto2D]]) {
        match triangular(aneis, self.restante()) {
            Ok(ts) => {
                for pontos in ts {
                    if !pontos.iter().all(|q| ponto_finito(*q)) {
                        continue;
                    }
                    self.triangulos.push(TrianguloDesenhado {
                        pontos,
                        camada: p.camada.clone(),
                        cor: p.cor,
                        origem: p.origem,
                        recorte: p.recorte.clone(),
                    });
                }
            }
            Err(Falha::Complexo) => {
                self.avisar("Polígono complexo demais para preencher: não desenhado.");
            }
            Err(Falha::Teto) => {
                self.avisar("Desenho cortado: segmentos e triângulos demais.");
            }
        }
    }

    fn primitiva(&mut self, p: &Primitiva, tol: f64) {
        match &p.forma {
            FormaPrimitiva::Segmento { a, b } => self.segmento(p, *a, *b),
            FormaPrimitiva::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                circulo,
            } => {
                let varre = if *circulo {
                    360.0
                } else {
                    let v = angulo_fim - angulo_inicio;
                    let v = v - 360.0 * (v / 360.0).floor();
                    if v == 0.0 { 360.0 } else { v }
                };
                let mut n = lados_do_arco(*raio, varre.to_radians(), tol);
                if n > self.restante() {
                    // Último arco que cabe: com os lados que sobram.
                    n = self.restante().max(1);
                    self.avisar("Desenho cortado: segmentos e triângulos demais.");
                }
                let ponto = |k: usize| {
                    let a = (angulo_inicio + varre * k as f64 / n as f64).to_radians();
                    Ponto2D::novo(centro.x + raio * a.cos(), centro.y + raio * a.sin())
                };
                let mut q0 = ponto(0);
                for k in 1..=n {
                    let q1 = ponto(k);
                    self.segmento(p, q0, q1);
                    q0 = q1;
                }
            }
            FormaPrimitiva::Poligono {
                pontos,
                inicio_aneis,
            } => {
                let aneis = separar_aneis(pontos, inicio_aneis);
                self.triangulos_de(p, &aneis);
            }
            FormaPrimitiva::Texto(t) => {
                // Uma triangulação por letra: as letras quase nunca se sobrepõem, e juntar todas
                // numa só multiplica os triângulos pelo número de letras.
                let (letras, cortado) = contornos_por_letra(t, tol);
                if cortado {
                    self.avisar("Texto longo demais: as letras além do teto não foram desenhadas.");
                }
                for letra in letras {
                    if self.cheio() {
                        break;
                    }
                    let refs: Vec<&[Ponto2D]> = letra.iter().map(Vec::as_slice).collect();
                    self.triangulos_de(p, &refs);
                }
            }
        }
    }
}

fn ponto_finito(p: Ponto2D) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn separar_aneis<'a>(pontos: &'a [Ponto2D], inicio: &[usize]) -> Vec<&'a [Ponto2D]> {
    if inicio.is_empty() {
        return vec![pontos];
    }
    let mut r = Vec::with_capacity(inicio.len());
    for (i, &a) in inicio.iter().enumerate() {
        let b = inicio.get(i + 1).copied().unwrap_or(pontos.len());
        if a <= b && b <= pontos.len() {
            r.push(&pontos[a..b]);
        }
    }
    r
}

/// Os contornos fechados das letras do trecho, nas coordenadas do desenho. A letra é esticada na
/// largura do trecho (a tinta vai de `base` até `base + largura`) e tem a altura do trecho;
/// `tolerancia` define em quantas retas cada curva da letra é partida (a flecha máxima da
/// curva). No máximo 10 000 letras e [`TETO_DE_PONTOS_DE_TEXTO`] pontos por trecho.
pub fn contornos_do_texto(t: &TextoDesenhado, tolerancia: f64) -> Vec<Vec<Ponto2D>> {
    contornos_por_letra(t, tolerancia)
        .0
        .into_iter()
        .flatten()
        .collect()
}

/// Onde cada letra de um trecho de texto vai, em múltiplos da altura do texto: o que a tela
/// ([`contornos_por_letra`]) e o PDF (letras como formas reaproveitadas) compartilham, para as
/// letras saírem no mesmo lugar nos dois.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DisposicaoDoTexto {
    /// A escala horizontal da letra: a tinta do trecho é esticada até a largura do trecho (`1` se
    /// a tinta é nula). A letra tem `altura` de altura e `altura * sx` de escala em x.
    pub sx: f64,
    /// Cada letra do trecho (até [`MAXIMO_DE_LETRAS`]) e a posição `x` da origem dela em
    /// múltiplos da altura, **antes** do `sx`, contada do começo da tinta (a primeira letra com
    /// tinta começa em `x_min`, não em 0). Letras sem contorno (espaço) também estão, para a conta
    /// dos avanços fechar.
    pub letras: Vec<(char, f64)>,
    /// O trecho passou de [`MAXIMO_DE_LETRAS`] letras.
    pub cortado: bool,
}

/// A disposição das letras do trecho. Vazia (sem letras) se a altura não é um número positivo, a
/// largura não é finita, o texto é vazio ou nenhuma letra tem tinta.
pub(crate) fn disposicao_do_texto(t: &TextoDesenhado) -> DisposicaoDoTexto {
    let mut saida = DisposicaoDoTexto {
        sx: 1.0,
        ..DisposicaoDoTexto::default()
    };
    let fonte = Fonte::padrao();
    let modo = ModoDeMedida::default();
    if !(t.altura.is_finite() && t.largura.is_finite() && t.altura > 0.0) || t.texto.is_empty() {
        return saida;
    }
    // Medidas naturais (altura 1): a origem da primeira letra, o avanço de cada uma e a tinta.
    let letras: Vec<char> = t.texto.chars().take(MAXIMO_DE_LETRAS).collect();
    saida.cortado = t.texto.chars().nth(MAXIMO_DE_LETRAS).is_some();
    let medidas: Vec<_> = letras
        .iter()
        .map(|&c| fonte.medidas_no_modo(c, modo))
        .collect();
    let mut pena = 0.0;
    let mut fim_da_tinta = 0.0_f64;
    let mut inicio_da_tinta = f64::INFINITY;
    for m in &medidas {
        if m.tem_tinta {
            inicio_da_tinta = inicio_da_tinta.min(pena + m.x_min);
            fim_da_tinta = fim_da_tinta.max(pena + m.x_max);
        }
        pena += m.avanco;
    }
    if !inicio_da_tinta.is_finite() {
        return saida;
    }
    let tinta = fim_da_tinta - inicio_da_tinta;
    saida.sx = if tinta > 0.0 {
        t.largura / (tinta * t.altura)
    } else {
        1.0
    };
    let mut pena = 0.0;
    for (c, m) in letras.iter().zip(&medidas) {
        saida.letras.push((*c, pena - inicio_da_tinta));
        pena += m.avanco;
    }
    saida
}

/// Como [`contornos_do_texto`], mas separado por letra (cada letra tem os anéis dela), e dizendo
/// se o trecho foi cortado por passar do teto de letras ou de pontos.
fn contornos_por_letra(t: &TextoDesenhado, tolerancia: f64) -> (Vec<Vec<Vec<Ponto2D>>>, bool) {
    let mut saida: Vec<Vec<Vec<Ponto2D>>> = Vec::new();
    let disposicao = disposicao_do_texto(t);
    let mut cortado = disposicao.cortado;
    if disposicao.letras.is_empty() {
        return (saida, cortado);
    }
    let fonte = Fonte::padrao();
    let sx = disposicao.sx;
    let (si, co) = t.rotacao.to_radians().sin_cos();
    let cima = if t.espelhado { -1.0 } else { 1.0 };
    // Curvas: a flecha de cada curva da letra (em múltiplos da altura) é a tolerância dividida
    // pela maior escala da letra (altura e largura esticada). Cada curva tem as retas de que
    // precisa: um contorno de letra de 2,5 mm com 0,01 mm de flecha tem cerca de 4 retas por
    // curva forte e 1 por curva quase reta (antes, 16 em todas, e cerca de 600 triângulos por
    // letra).
    let flecha = tolerancia / (t.altura * sx.max(1.0));
    let mut pontos = 0usize;
    for &(c, dx) in &disposicao.letras {
        if let Some(ct) = fonte.contorno(c) {
            let mut aneis_da_letra: Vec<Vec<Ponto2D>> = Vec::new();
            for pol in ct.poligonos_com_flecha(flecha, 1.0, 0.0, 0.0) {
                let anel: Vec<Ponto2D> = pol
                    .iter()
                    .map(|&(x, y)| {
                        let u = (dx + x) * t.altura * sx;
                        let v = y * t.altura * cima;
                        Ponto2D::novo(t.base.x + co * u - si * v, t.base.y + si * u + co * v)
                    })
                    .collect();
                if anel.len() >= 3 {
                    pontos += anel.len();
                    aneis_da_letra.push(anel);
                }
            }
            if !aneis_da_letra.is_empty() {
                saida.push(aneis_da_letra);
            }
            if pontos > TETO_DE_PONTOS_DE_TEXTO {
                // A letra que passou do teto fica; as seguintes não.
                cortado = true;
                return (saida, cortado);
            }
        }
    }
    (saida, cortado)
}

/// Por que a triangulação não saiu.
#[derive(Debug, PartialEq, Eq)]
enum Falha {
    /// Não finito, ou trabalho demais.
    Complexo,
    /// Mais de `maximo` triângulos.
    Teto,
}

/// Triangula os anéis pela regra par-ímpar (o ponto dentro de um número ímpar deles é pintado),
/// por trapézios entre as alturas dos vértices. Erro se o trabalho passa do teto de trabalho
/// ([`Falha::Complexo`]) ou se saem mais de `maximo` triângulos ([`Falha::Teto`]).
fn triangular(aneis: &[&[Ponto2D]], maximo: usize) -> Result<Vec<[Ponto2D; 3]>, Falha> {
    struct Aresta {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    }
    // Arestas de baixo para cima; as horizontais e as não finitas não entram.
    let mut arestas: Vec<Aresta> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for anel in aneis {
        let n = anel.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let (a, b) = (anel[i], anel[(i + 1) % n]);
            if !(a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite()) {
                return Err(Falha::Complexo);
            }
            if a.y == b.y {
                continue;
            }
            let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
            arestas.push(Aresta {
                x0: a.x,
                y0: a.y,
                x1: b.x,
                y1: b.y,
            });
            ys.push(a.y);
            ys.push(b.y);
        }
    }
    if arestas.is_empty() {
        return Ok(Vec::new());
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    arestas.sort_by(|p, q| p.y0.total_cmp(&q.y0));
    let mut saida: Vec<[Ponto2D; 3]> = Vec::new();
    let mut ativas: Vec<usize> = Vec::new();
    let mut proxima = 0usize;
    let mut trabalho = 0usize;
    let mut cruzamentos: Vec<(f64, f64, f64)> = Vec::new();
    for w in ys.windows(2) {
        let (y0, y1) = (w[0], w[1]);
        while proxima < arestas.len() && arestas[proxima].y0 <= y0 {
            ativas.push(proxima);
            proxima += 1;
        }
        ativas.retain(|&i| arestas[i].y1 >= y1);
        trabalho += ativas.len() + 1;
        if trabalho > TETO_DE_TRABALHO {
            return Err(Falha::Complexo);
        }
        if ativas.len() < 2 {
            continue;
        }
        let ym = (y0 + y1) / 2.0;
        cruzamentos.clear();
        for &i in &ativas {
            let a = &arestas[i];
            let dy = a.y1 - a.y0;
            let em = |y: f64| a.x0 + (a.x1 - a.x0) * (y - a.y0) / dy;
            cruzamentos.push((em(ym), em(y0), em(y1)));
        }
        cruzamentos.sort_by(|p, q| p.0.total_cmp(&q.0));
        for par in cruzamentos.as_chunks::<2>().0 {
            let (e, d) = (par[0], par[1]);
            let (a, b) = (Ponto2D::novo(e.1, y0), Ponto2D::novo(d.1, y0));
            let (c, f) = (Ponto2D::novo(d.2, y1), Ponto2D::novo(e.2, y1));
            saida.push([a, b, c]);
            saida.push([a, c, f]);
            if saida.len() > maximo {
                return Err(Falha::Teto);
            }
        }
    }
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn quadrado(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Ponto2D> {
        vec![
            Ponto2D::novo(x0, y0),
            Ponto2D::novo(x1, y0),
            Ponto2D::novo(x1, y1),
            Ponto2D::novo(x0, y1),
        ]
    }

    fn area(ts: &[[Ponto2D; 3]]) -> f64 {
        ts.iter()
            .map(|t| {
                ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y))
                    .abs()
                    / 2.0
            })
            .sum()
    }

    #[test]
    fn quadrado_vira_dois_triangulos() {
        let q = quadrado(0.0, 0.0, 10.0, 10.0);
        let ts = triangular(&[&q], TETO_DE_SAIDA).unwrap_or_default();
        assert_eq!(ts.len(), 2);
        assert!((area(&ts) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn furo_nao_e_pintado() {
        let (fora, furo) = (quadrado(0.0, 0.0, 10.0, 10.0), quadrado(2.0, 2.0, 5.0, 5.0));
        let ts = triangular(&[&fora, &furo], TETO_DE_SAIDA).unwrap_or_default();
        assert!((area(&ts) - (100.0 - 9.0)).abs() < 1e-9, "{}", area(&ts));
    }

    #[test]
    fn nao_finito_nao_triangula() {
        let mut q = quadrado(0.0, 0.0, 10.0, 10.0);
        q[2].x = f64::NAN;
        assert_eq!(triangular(&[&q], TETO_DE_SAIDA), Err(Falha::Complexo));
    }

    #[test]
    fn triangulos_alem_do_maximo_dao_falha_de_teto() {
        let q = quadrado(0.0, 0.0, 10.0, 10.0);
        assert_eq!(triangular(&[&q], 1), Err(Falha::Teto));
        assert_eq!(triangular(&[&q], 2).map(|t| t.len()), Ok(2));
    }

    #[test]
    fn letras_dentro_da_caixa_do_texto() {
        let t = TextoDesenhado {
            texto: "Axiordos".into(),
            base: Ponto2D::novo(100.0, 50.0),
            altura: 10.0,
            largura: 50.0,
            rotacao: 0.0,
            espelhado: false,
        };
        let aneis = contornos_do_texto(&t, 0.01);
        assert!(!aneis.is_empty());
        let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
        for a in &aneis {
            for p in a {
                x0 = x0.min(p.x);
                x1 = x1.max(p.x);
            }
        }
        assert!((x0 - 100.0).abs() < 0.5, "x0 {x0}");
        assert!((x1 - 150.0).abs() < 0.5, "x1 {x1}");
    }
}
