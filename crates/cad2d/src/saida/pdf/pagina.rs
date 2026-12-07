//! O conteúdo de uma página: as primitivas da prancha montada viram operadores do PDF.
//!
//! # Como cada coisa sai
//!
//! | Primitiva | No PDF |
//! |---|---|
//! | segmento, polilinha de segmentos ligados, ponto (segmento de comprimento zero) | caminho `m l` e traço `S`, com ponta e canto redondos |
//! | arco e círculo | Béziers cúbicas (`c`), pedaços de até 90° e erro de até 0,01 mm (ver [`curvas`](super::curvas)) |
//! | hachura sólida, polilinha larga, sólido, seta | anéis fechados (`m l h`) e preenchimento par-ímpar `f*` |
//! | texto | cada letra é uma chamada (`Do`) da forma do caractere ([`glifos`](super::glifos): o contorno exato da fonte, preenchido com `f*`, **uma letra por vez**: letras que se tocam não furam umas às outras), mais a linha de texto invisível (ver [`texto`](super::texto)) |
//!
//! # Penas
//!
//! Cada primitiva passa por [`TabelaDePenas::aplicar`]: cor de saída (já misturada com o branco pela
//! intensidade), espessura em mm de papel (em pontos no arquivo) e visibilidade. Pena de
//! intensidade 0 não sai (nem o texto invisível dela). O preenchimento usa a cor da pena. Ponta e
//! canto redondos ([`PONTA_REDONDA`], [`CANTO_REDONDO`]) valem para a página inteira (`J` e `j`
//! no começo). O resultado de `aplicar` fica em cache por (cor, espessura): a cor verdadeira
//! procura o ACI mais próximo nos 255, e isso não se repete a cada traço.
//!
//! # Agrupamento
//!
//! A ordem de desenho é a das primitivas. Dentro dela:
//!
//! - **Traços seguidos com a mesma cor e espessura** viram **um** caminho e **um** `S` (os
//!   caminhos de ponta redonda não se influenciam, então o resultado é o mesmo de um `S` por
//!   traço). Um segmento que começa onde o anterior terminou continua o mesmo subcaminho. O
//!   caminho é fechado a cada 2 000 operadores.
//! - **`RG`, `rg` e `w` só saem quando mudam.** O `Q` devolve o estado que o `q` guardou, e o
//!   gerador sabe disso.
//! - **Recorte de janela**: o recorte vem como dado da primitiva (retângulo mais, às vezes, um
//!   polígono par-ímpar). A sequência de primitivas com o mesmo recorte fica dentro de um `q`,
//!   com `re W n` e, se há polígono, `m l ... h W* n`. É o `q` que fica **por fora** e a
//!   camada por dentro: o conteúdo de uma janela alterna muitas camadas e um só recorte.
//! - **Camada**: `/OC /OCn BDC ... EMC` (ver [`camadas`](super::camadas)), um por sequência de
//!   primitivas da mesma camada.
//!
//! # Entrada ruim
//!
//! Nada que não seja número finito chega ao arquivo. Primitiva com coordenada não finita ou
//! além de ±1 000 000 mm (1 km no papel), arco de raio zero ou recorte inválido (não finito, ou
//! sem área: `min >= max` em algum eixo) é descartada, e a página avisa **uma vez** com a
//! contagem. Os ângulos de um arco são levados a 0..360° antes da conta (ângulos finitos e
//! enormes, como `-1e308` e `1e308`, não viram `NaN`). Por defesa, **todo** número que vai ao
//! conteúdo passa por [`seguro`]: o que ainda assim não fosse finito sai como `0` e a página
//! avisa a contagem (nunca `NaN` nem `inf` no arquivo). Os números saem com
//! 0,001 pt (0,00035 mm) de resolução nas coordenadas, 0,0001 pt na espessura e 0,00001 nos
//! elementos das matrizes de texto, sempre em notação decimal (nunca `1e-5`).

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use modelo::Ponto2D;
use pdf_writer::types::{LineCapStyle, LineJoinStyle, TextRenderingMode};
use pdf_writer::{Content, Name, Str};

use super::camadas::Camadas;
use super::curvas::{bezieres_do_arco, pedacos_do_arco};
use super::glifos::Glifos;
use super::texto::{ALTURA_DA_MAIUSCULA, largura_da_linha, para_win_ansi, sem_espacos_das_pontas};
use super::{LIMITE_DE_COORDENADA_MM, NOME_DA_FONTE, PONTOS_POR_MM};
use crate::exibicao::{
    CorExibicao, FormaPrimitiva, MAXIMO_DE_LETRAS, Primitiva, Recorte, TextoDesenhado,
    disposicao_do_texto,
};
use crate::penas::{CANTO_REDONDO, PONTA_REDONDA, TabelaDePenas, TracoDeSaida};
use crate::prancha::ExibicaoDaPrancha;

/// Operadores num caminho de traços antes de fechá-lo com `S`.
const OPERADORES_POR_CAMINHO: usize = 2_000;

/// O que a geração de uma página devolveu.
pub(super) struct PaginaGerada {
    /// O fluxo de conteúdo, sem compressão.
    pub conteudo: Vec<u8>,
    /// Os OCGs (índices de [`Camadas`]) que a página usa.
    pub camadas: BTreeSet<usize>,
    /// As formas de letra (índices de [`Glifos`]) que a página usa.
    pub glifos: BTreeSet<usize>,
    /// Os avisos desta página.
    pub avisos: Vec<String>,
    /// O primeiro caractere do texto que não existe na `WinAnsiEncoding` (virou `?`).
    pub caractere_trocado: Option<char>,
}

/// Gera o conteúdo da página.
pub(super) fn gerar(
    prancha: &ExibicaoDaPrancha,
    tabela: &TabelaDePenas,
    camadas: &mut Camadas,
    glifos: &mut Glifos,
) -> PaginaGerada {
    NUMEROS_TROCADOS.with(|c| c.set(0));
    let mut g = Gerador {
        c: Content::new(),
        tabela,
        penas: HashMap::new(),
        camadas,
        glifos,
        usadas: BTreeSet::new(),
        glifos_usados: BTreeSet::new(),
        estado: Estado::default(),
        salvo: Estado::default(),
        q_aberto: false,
        recorte: None,
        rejeitado: None,
        camada_aberta: None,
        ultima_camada: None,
        lote: None,
        invalidas: 0,
        recortes_invalidos: 0,
        caractere_trocado: None,
    };
    g.c.set_line_cap(if PONTA_REDONDA {
        LineCapStyle::RoundCap
    } else {
        LineCapStyle::ButtCap
    });
    g.c.set_line_join(if CANTO_REDONDO {
        LineJoinStyle::RoundJoin
    } else {
        LineJoinStyle::MiterJoin
    });
    for p in &prancha.exibicao.primitivas {
        g.primitiva(p);
    }
    g.encerrar()
}

/// O que o PDF guarda do estado gráfico e o gerador acompanha, para não repetir operadores.
#[derive(Clone, Copy, Default, PartialEq)]
struct Estado {
    /// Cor do traço (`RG`), `0xRRGGBB`.
    traco: Option<u32>,
    /// Cor do preenchimento (`rg`).
    preenchimento: Option<u32>,
    /// Espessura (`w`) em décimos de milésimo de ponto.
    largura: Option<i64>,
}

/// O caminho de traços aberto (ainda sem o `S`).
struct Lote {
    /// A cor e a espessura do caminho.
    chave: (u32, i64),
    operacoes: usize,
    /// Onde o caminho está agora (para continuar o subcaminho em vez de um novo `m`).
    fim: Option<(f32, f32)>,
}

struct Gerador<'a> {
    c: Content,
    tabela: &'a TabelaDePenas,
    penas: HashMap<(i32, u32, i32), TracoDeSaida>,
    camadas: &'a mut Camadas,
    glifos: &'a mut Glifos,
    usadas: BTreeSet<usize>,
    glifos_usados: BTreeSet<usize>,
    estado: Estado,
    /// O estado no último `q` (o que o `Q` devolve).
    salvo: Estado,
    q_aberto: bool,
    recorte: Option<Recorte>,
    /// O último recorte recusado (para não validá-lo de novo a cada primitiva).
    rejeitado: Option<Recorte>,
    camada_aberta: Option<usize>,
    ultima_camada: Option<(Arc<str>, usize)>,
    lote: Option<Lote>,
    invalidas: usize,
    recortes_invalidos: usize,
    caractere_trocado: Option<char>,
}

// ---------------------------------------------------------------------------------------
// Números
// ---------------------------------------------------------------------------------------

thread_local! {
    /// Quantos números não finitos [`seguro`] trocou por 0 na página que está sendo gerada.
    static NUMEROS_TROCADOS: Cell<usize> = const { Cell::new(0) };
}

/// O guarda central dos números do conteúdo: todo número que chega ao arquivo passa por aqui.
/// Um valor que não é finito (ou que estoura o `f32`) sai como `0` e entra na contagem que a
/// página avisa (o `pdf-writer` gravaria `NaN` ou `inf` literalmente, e o PDF ficaria inválido).
fn seguro(x: f64) -> f32 {
    let v = x as f32;
    if v.is_finite() {
        v
    } else {
        NUMEROS_TROCADOS.with(|c| c.set(c.get() + 1));
        0.0
    }
}

/// mm de papel em pontos, com 0,001 pt de resolução.
fn coord(mm: f64) -> f32 {
    seguro((mm * PONTOS_POR_MM * 1000.0).round() / 1000.0)
}

/// Um elemento de matriz (de -1 a 1) com 5 casas.
fn cinco_casas(x: f64) -> f32 {
    seguro((x * 1e5).round() / 1e5)
}

fn tres_casas(x: f64) -> f32 {
    seguro((x * 1e3).round() / 1e3)
}

/// Um canal de cor (0 a 255) em 0 a 1, com 3 casas (erro menor que 0,13 de um nível).
fn canal(c: u32) -> f32 {
    seguro((f64::from(c) / 255.0 * 1000.0).round() / 1000.0)
}

fn finito_no_limite(x: f64) -> bool {
    x.is_finite() && x.abs() <= LIMITE_DE_COORDENADA_MM
}

fn ponto_ok(p: Ponto2D) -> bool {
    finito_no_limite(p.x) && finito_no_limite(p.y)
}

fn par(p: Ponto2D) -> (f32, f32) {
    (coord(p.x), coord(p.y))
}

/// O recorte pode ser aplicado? (Números finitos, com área.)
fn recorte_serve(r: &Recorte) -> bool {
    if !(ponto_ok(r.min) && ponto_ok(r.max)) || r.min.x >= r.max.x || r.min.y >= r.max.y {
        return false;
    }
    match &r.poligono {
        None => true,
        Some(pol) => pol.len() >= 3 && pol.iter().all(|&q| ponto_ok(q)),
    }
}

fn mesmo_recorte(a: &Option<Recorte>, b: &Option<Recorte>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            x.min == y.min
                && x.max == y.max
                && match (&x.poligono, &y.poligono) {
                    (None, None) => true,
                    (Some(p), Some(q)) => Arc::ptr_eq(p, q) || p == q,
                    _ => false,
                }
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------
// O gerador
// ---------------------------------------------------------------------------------------

impl Gerador<'_> {
    fn primitiva(&mut self, p: &Primitiva) {
        match &p.forma {
            FormaPrimitiva::Segmento { a, b } => {
                if !(ponto_ok(*a) && ponto_ok(*b)) {
                    self.invalidas += 1;
                    return;
                }
                let Some(traco) = self.abrir(p) else { return };
                self.comecar_traco(&traco);
                self.reta(par(*a), par(*b));
            }
            FormaPrimitiva::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                circulo,
            } => self.arco(p, *centro, *raio, *angulo_inicio, *angulo_fim, *circulo),
            FormaPrimitiva::Poligono {
                pontos,
                inicio_aneis,
            } => self.poligono(p, pontos, inicio_aneis),
            FormaPrimitiva::Texto(t) => self.texto(p, t),
        }
    }

    fn arco(
        &mut self,
        p: &Primitiva,
        centro: Ponto2D,
        raio: f64,
        angulo_inicio: f64,
        angulo_fim: f64,
        circulo: bool,
    ) {
        if !(ponto_ok(centro)
            && finito_no_limite(raio)
            && raio > 0.0
            && angulo_inicio.is_finite()
            && angulo_fim.is_finite()
            && finito_no_limite(centro.x + raio)
            && finito_no_limite(centro.y + raio)
            && finito_no_limite(centro.x - raio)
            && finito_no_limite(centro.y - raio))
        {
            self.invalidas += 1;
            return;
        }
        // O mesmo percurso do `Desenho`: do início ao fim no sentido anti-horário; início igual
        // ao fim é a volta inteira. Os ângulos entram em 0..360° antes da subtração: com
        // `-1e308` e `1e308` a diferença estouraria para `inf` e a conta viraria `NaN`.
        let inicio_graus = angulo_inicio.rem_euclid(360.0);
        let varre_graus = if circulo {
            360.0
        } else {
            let v = (angulo_fim.rem_euclid(360.0) - inicio_graus).rem_euclid(360.0);
            if v == 0.0 { 360.0 } else { v }
        };
        if !(inicio_graus.is_finite() && varre_graus.is_finite()) {
            self.invalidas += 1;
            return;
        }
        let varre = varre_graus.to_radians();
        let n = pedacos_do_arco(raio, varre);
        let (inicio, curvas) = bezieres_do_arco(
            (centro.x, centro.y),
            raio,
            inicio_graus.to_radians(),
            varre,
            n,
        );
        let Some(traco) = self.abrir(p) else { return };
        self.comecar_traco(&traco);
        self.ir_para((coord(inicio.0), coord(inicio.1)));
        let mut fim = (coord(inicio.0), coord(inicio.1));
        for [c1, c2, p3] in curvas {
            fim = (coord(p3.0), coord(p3.1));
            self.c.cubic_to(
                coord(c1.0),
                coord(c1.1),
                coord(c2.0),
                coord(c2.1),
                fim.0,
                fim.1,
            );
        }
        if let Some(l) = self.lote.as_mut() {
            l.fim = Some(fim);
            l.operacoes += n;
        }
    }

    fn poligono(&mut self, p: &Primitiva, pontos: &[Ponto2D], inicio_aneis: &[usize]) {
        if !pontos.iter().all(|&q| ponto_ok(q)) {
            self.invalidas += 1;
            return;
        }
        let aneis = separar_aneis(pontos, inicio_aneis);
        if aneis.iter().all(|a| a.len() < 3) {
            return;
        }
        let Some(traco) = self.abrir(p) else { return };
        self.preencher(traco.rgb_com_intensidade());
        for anel in aneis.iter().filter(|a| a.len() >= 3) {
            self.anel(anel);
        }
        self.c.fill_even_odd();
    }

    fn texto(&mut self, p: &Primitiva, t: &TextoDesenhado) {
        if !(ponto_ok(t.base)
            && finito_no_limite(t.altura)
            && finito_no_limite(t.largura)
            && t.rotacao.is_finite())
        {
            self.invalidas += 1;
            return;
        }
        // Largura zero (ou negativa): a matriz do trecho seria singular e não há tinta para ver
        // nem para buscar; a tela também não desenha nada.
        if t.largura <= 0.0 {
            return;
        }
        let Some(traco) = self.abrir(p) else { return };
        self.preencher(traco.rgb_com_intensidade());
        self.letras(t);
        self.texto_invisivel(t);
    }

    /// As letras do trecho: a matriz do trecho (escala da altura e da largura esticada, giro e
    /// base) vai uma vez só, e cada letra é a forma do caractere deslocada em `x`. Mesma conta de
    /// posição da tela (`disposicao_do_texto`).
    fn letras(&mut self, t: &TextoDesenhado) {
        let disposicao = disposicao_do_texto(t);
        let (si, co) = t.rotacao.to_radians().sin_cos();
        let cima = if t.espelhado { -1.0 } else { 1.0 };
        let sx = disposicao.sx;
        let em_pontos = t.altura * PONTOS_POR_MM;
        // Os números do trecho: x e y da forma (milésimos da altura, `/Matrix` da forma os leva
        // a múltiplos da altura) em pontos do papel.
        let a = co * em_pontos * sx;
        let b = si * em_pontos * sx;
        let c = -si * em_pontos * cima;
        let d = co * em_pontos * cima;
        if !(a.is_finite() && b.is_finite() && c.is_finite() && d.is_finite()) {
            return;
        }
        let mut aberto = false;
        for &(letra, dx) in &disposicao.letras {
            let Some(g) = self.glifos.indice(letra) else {
                continue;
            };
            if !aberto {
                let (e, f) = par(t.base);
                self.c.save_state();
                self.c.transform([
                    cinco_casas(a),
                    cinco_casas(b),
                    cinco_casas(c),
                    cinco_casas(d),
                    e,
                    f,
                ]);
                aberto = true;
            }
            self.glifos_usados.insert(g);
            let nome = format!("G{g}");
            self.c.save_state();
            self.c.transform([1.0, 0.0, 0.0, 1.0, cinco_casas(dx), 0.0]);
            self.c.x_object(Name(nome.as_bytes()));
            self.c.restore_state();
        }
        if aberto {
            self.c.restore_state();
        }
    }

    /// A linha de texto invisível por cima das letras (ver [`super::texto`]).
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // `!(x >= y)` vale também para NaN, de propósito
    fn texto_invisivel(&mut self, t: &TextoDesenhado) {
        let (bytes, trocado) = para_win_ansi(&t.texto, MAXIMO_DE_LETRAS);
        if let Some(c) = trocado {
            self.caractere_trocado.get_or_insert(c);
        }
        // Sem os espaços das pontas: a tinta (e o `Tz`) começa na primeira letra com tinta.
        let bytes = sem_espacos_das_pontas(&bytes);
        if bytes.is_empty() {
            return;
        }
        let tamanho = t.altura * PONTOS_POR_MM / ALTURA_DA_MAIUSCULA;
        if !(tamanho >= 0.01) {
            return;
        }
        let natural = largura_da_linha(bytes) as f64 * tamanho / 1000.0;
        let alvo = t.largura * PONTOS_POR_MM;
        let tz = if natural > 0.0 && alvo > 0.0 {
            (alvo / natural * 100.0).clamp(1.0, 20_000.0)
        } else {
            100.0
        };
        let (si, co) = t.rotacao.to_radians().sin_cos();
        let cima = if t.espelhado { -1.0 } else { 1.0 };
        let (x, y) = par(t.base);
        self.c.begin_text();
        self.c.set_text_rendering_mode(TextRenderingMode::Invisible);
        self.c.set_font(Name(NOME_DA_FONTE), tres_casas(tamanho));
        self.c
            .set_horizontal_scaling(seguro((tz * 100.0).round() / 100.0));
        self.c.set_text_matrix([
            cinco_casas(co),
            cinco_casas(si),
            cinco_casas(-si * cima),
            cinco_casas(co * cima),
            x,
            y,
        ]);
        self.c.show(Str(bytes));
        self.c.end_text();
    }

    // ---- caminhos -----------------------------------------------------------------------

    /// Um anel fechado (`m l ... h`).
    fn anel(&mut self, anel: &[Ponto2D]) {
        let mut primeiro = true;
        for &q in anel {
            let (x, y) = par(q);
            if primeiro {
                self.c.move_to(x, y);
                primeiro = false;
            } else {
                self.c.line_to(x, y);
            }
        }
        self.c.close_path();
    }

    fn ir_para(&mut self, a: (f32, f32)) {
        let continua = self.lote.as_ref().is_some_and(|l| l.fim == Some(a));
        if !continua {
            self.c.move_to(a.0, a.1);
        }
        if let Some(l) = self.lote.as_mut() {
            l.fim = Some(a);
            l.operacoes += 1;
        }
    }

    fn reta(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.ir_para(a);
        self.c.line_to(b.0, b.1);
        if let Some(l) = self.lote.as_mut() {
            l.fim = Some(b);
            l.operacoes += 1;
        }
    }

    // ---- estado, recorte e camada -------------------------------------------------------

    fn traco_de(&mut self, cor: CorExibicao, espessura: i32) -> TracoDeSaida {
        let chave = (cor.aci, cor.rgb, espessura);
        let tabela = self.tabela;
        *self
            .penas
            .entry(chave)
            .or_insert_with(|| tabela.aplicar(cor, espessura))
    }

    /// O que toda primitiva faz antes de escrever: aplica a pena (invisível não sai), confere o
    /// recorte e põe o PDF no recorte e na camada dela.
    fn abrir(&mut self, p: &Primitiva) -> Option<TracoDeSaida> {
        let traco = self.traco_de(p.cor, p.espessura);
        if !traco.visivel() {
            return None;
        }
        if !mesmo_recorte(&self.recorte, &p.recorte) {
            if mesmo_recorte(&self.rejeitado, &p.recorte) && p.recorte.is_some() {
                self.recortes_invalidos += 1;
                return None;
            }
            if let Some(r) = &p.recorte
                && !recorte_serve(r)
            {
                self.rejeitado = Some(r.clone());
                self.recortes_invalidos += 1;
                return None;
            }
        }
        let camada = match &self.ultima_camada {
            Some((nome, i)) if Arc::ptr_eq(nome, &p.camada) => *i,
            _ => {
                let i = self.camadas.indice(&p.camada);
                self.ultima_camada = Some((Arc::clone(&p.camada), i));
                i
            }
        };
        self.usadas.insert(camada);
        self.contexto(&p.recorte, camada);
        Some(traco)
    }

    fn contexto(&mut self, recorte: &Option<Recorte>, camada: usize) {
        let mudou_recorte = !mesmo_recorte(&self.recorte, recorte);
        if mudou_recorte || self.camada_aberta != Some(camada) {
            self.encerrar_lote();
        }
        if mudou_recorte {
            self.fechar_camada();
            if self.q_aberto {
                self.c.restore_state();
                self.estado = self.salvo;
                self.q_aberto = false;
            }
            if let Some(r) = recorte {
                self.c.save_state();
                self.salvo = self.estado;
                self.q_aberto = true;
                self.recortar(r);
            }
            self.recorte = recorte.clone();
        }
        if self.camada_aberta != Some(camada) {
            self.fechar_camada();
            let nome = format!("OC{camada}");
            self.c
                .begin_marked_content_with_properties(Name(b"OC"))
                .properties_named(Name(nome.as_bytes()));
            self.camada_aberta = Some(camada);
        }
    }

    fn fechar_camada(&mut self) {
        if self.camada_aberta.take().is_some() {
            self.c.end_marked_content();
        }
    }

    /// `re W n` e, com polígono, `m l ... h W* n`.
    fn recortar(&mut self, r: &Recorte) {
        let (x0, y0) = par(r.min);
        let (x1, y1) = par(r.max);
        self.c.rect(x0, y0, x1 - x0, y1 - y0);
        self.c.clip_nonzero();
        self.c.end_path();
        if let Some(pol) = &r.poligono {
            self.anel(pol);
            self.c.clip_even_odd();
            self.c.end_path();
        }
    }

    fn comecar_traco(&mut self, t: &TracoDeSaida) {
        let rgb = t.rgb_com_intensidade();
        let largura = (t.espessura_mm * PONTOS_POR_MM * 10_000.0).round() as i64;
        let chave = (rgb, largura);
        let cheio = self
            .lote
            .as_ref()
            .is_some_and(|l| l.chave != chave || l.operacoes >= OPERADORES_POR_CAMINHO);
        if cheio {
            self.encerrar_lote();
        }
        if self.lote.is_none() {
            if self.estado.traco != Some(rgb) {
                self.c.set_stroke_rgb(
                    canal((rgb >> 16) & 0xFF),
                    canal((rgb >> 8) & 0xFF),
                    canal(rgb & 0xFF),
                );
                self.estado.traco = Some(rgb);
            }
            if self.estado.largura != Some(largura) {
                self.c.set_line_width(seguro(largura as f64 / 10_000.0));
                self.estado.largura = Some(largura);
            }
            self.lote = Some(Lote {
                chave,
                operacoes: 0,
                fim: None,
            });
        }
    }

    fn encerrar_lote(&mut self) {
        if self.lote.take().is_some() {
            self.c.stroke();
        }
    }

    fn preencher(&mut self, rgb: u32) {
        self.encerrar_lote();
        if self.estado.preenchimento != Some(rgb) {
            self.c.set_fill_rgb(
                canal((rgb >> 16) & 0xFF),
                canal((rgb >> 8) & 0xFF),
                canal(rgb & 0xFF),
            );
            self.estado.preenchimento = Some(rgb);
        }
    }

    /// Fecha tudo o que está aberto e entrega a página.
    fn encerrar(mut self) -> PaginaGerada {
        self.encerrar_lote();
        self.fechar_camada();
        if self.q_aberto {
            self.c.restore_state();
        }
        let mut avisos = Vec::new();
        if self.invalidas > 0 {
            avisos.push(format!(
                "{} primitiva(s) descartada(s): coordenada não finita ou além de \
                 {LIMITE_DE_COORDENADA_MM} mm, ou arco sem raio.",
                self.invalidas
            ));
        }
        if self.recortes_invalidos > 0 {
            avisos.push(format!(
                "{} primitiva(s) de janela descartada(s): recorte não finito ou sem área.",
                self.recortes_invalidos
            ));
        }
        let trocados = NUMEROS_TROCADOS.with(Cell::take);
        if trocados > 0 {
            avisos.push(format!(
                "{trocados} número(s) não finito(s) trocado(s) por 0 no conteúdo da página \
                 (defesa; a geometria dessa parte pode estar errada)."
            ));
        }
        PaginaGerada {
            conteudo: self.c.finish().to_vec(),
            camadas: self.usadas,
            glifos: self.glifos_usados,
            avisos,
            caractere_trocado: self.caractere_trocado,
        }
    }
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

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_guarda_central_troca_numero_nao_finito_por_zero_e_conta() {
        NUMEROS_TROCADOS.with(|c| c.set(0));
        assert_eq!(coord(f64::NAN), 0.0);
        assert_eq!(coord(f64::INFINITY), 0.0);
        assert_eq!(cinco_casas(f64::NEG_INFINITY), 0.0);
        assert_eq!(tres_casas(f64::NAN), 0.0);
        // Estoura o `f32` sem ser `inf` em `f64`.
        assert_eq!(seguro(1e300), 0.0);
        assert_eq!(NUMEROS_TROCADOS.with(Cell::take), 5);
        // Número comum passa, sem contar.
        assert_eq!(coord(10.0), 28.346);
        assert_eq!(NUMEROS_TROCADOS.with(Cell::take), 0);
    }

    #[test]
    fn recorte_com_min_igual_a_max_nao_serve() {
        let r = |a: (f64, f64), b: (f64, f64)| Recorte {
            min: Ponto2D::novo(a.0, a.1),
            max: Ponto2D::novo(b.0, b.1),
            poligono: None,
        };
        assert!(recorte_serve(&r((0.0, 0.0), (1.0, 1.0))));
        assert!(!recorte_serve(&r((1.0, 0.0), (1.0, 1.0))));
        assert!(!recorte_serve(&r((0.0, 1.0), (1.0, 1.0))));
        assert!(!recorte_serve(&r((2.0, 0.0), (1.0, 1.0))));
    }
}
