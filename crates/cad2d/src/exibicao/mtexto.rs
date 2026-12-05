//! Texto: o TEXT de uma linha e o MTEXT (códigos de formato, quebra, anexos, empilhado) em
//! trechos de uma linha, no sistema do texto (origem na posição, X na direção do texto).
//!
//! # Medidas
//!
//! As constantes do empilhado e do espaçamento foram medidas no AutoCAD 2020 (arquivos
//! `autocad-2020-cad13` e `cad18`, MTEXT explodido) e valem com altura 10; em outra altura o
//! comportamento é proporcional (`[CONFERIR]` no AutoCAD, ver `docs/cad2d-rastreio.md`).
//!
//! - **Pena**: cada pedaço normal começa na pena e ela anda o avanço do texto; a linha começa
//!   com a tinta do primeiro caractere em 0 (a origem recua o recuo; recuo negativo, como o do
//!   A, não recua).
//! - **Empilhado** (`\Scima^baixo;`, `/` fração com traço, `#` fração diagonal): a altura é a
//!   do texto vezes [`FATOR_EMPILHADO`]; a de baixo fica na base da linha; o traço, uma folga
//!   acima do topo dela ([`TOPO_DO_ALGARISMO`] da altura); a de cima, uma folga acima do traço.
//!   A largura é a da parte maior (`/` e `^`) ou cima + 1/3 + baixo (`#`); depois a pena anda a
//!   largura mais [`FOLGA_DEPOIS_DA_PILHA`]. Com `^` (tolerância) as partes ficam alinhadas à
//!   esquerda pela tinta e não há traço.
//! - **Linhas**: entre a base de uma e o topo da seguinte ficam `(5/3 · fator − 1) · h`. O anexo
//!   (1 a 9) dá a coluna (esquerda, meio, direita) e a linha (cima, meio, baixo) da caixa.
//!
//! O texto desenhado ([`TextoDesenhado`]) é uma linha sem códigos: a base é o canto esquerdo da
//! linha de base, a largura é a da tinta e quem desenha estica a letra até ela.

use modelo::{Ponto2D, TextoMultilinha};

use crate::cotas::{avanco_do_texto, codigo_unicode_do_mtext, largura_do_texto, recuo_do_texto};

/// Altura do texto empilhado em relação à altura da linha (`\S` sem `\H` fica com a cheia).
pub const FATOR_EMPILHADO: f64 = 1.0;
/// Folga entre o traço da fração e cada parte, em múltiplos da altura.
pub const FOLGA_EMPILHADO: f64 = 1.0 / 6.0;
/// Topo dos algarismos acima da base, em múltiplos da altura (10,0409 com altura 10).
pub const TOPO_DO_ALGARISMO: f64 = 1.00409;
/// Vão da fração diagonal entre as partes, em múltiplos da altura.
pub const VAO_DIAGONAL: f64 = 1.0 / 3.0;
/// Depois do empilhado a pena anda a largura dele mais esta folga, em múltiplos da altura.
pub const FOLGA_DEPOIS_DA_PILHA: f64 = 0.066_848_5;
const COS_DIAGONAL: f64 = 0.573_576_436;
const SEN_DIAGONAL: f64 = 0.819_152_044;
/// Espaçamento entre as linhas do MTEXT: 5/3 da altura.
pub const ENTRE_LINHAS: f64 = 5.0 / 3.0;
/// Descida das letras abaixo da linha de base (texto alinhado embaixo), em múltiplos da altura.
pub const DESCIDA: f64 = 0.3;

/// Máximo de linhas de um MTEXT; passando disso o resto é descartado (aviso de quem chama).
pub const MAXIMO_DE_LINHAS: usize = 10_000;

/// Um trecho de texto de uma linha, sem códigos, pronto para desenhar.
#[derive(Clone, Debug, PartialEq)]
pub struct TextoDesenhado {
    pub texto: String,
    /// Canto esquerdo da linha de base.
    pub base: Ponto2D,
    /// Altura das maiúsculas.
    pub altura: f64,
    /// Comprimento da tinta ao longo da direção `rotacao`.
    pub largura: f64,
    /// Graus.
    pub rotacao: f64,
    /// O "para cima" do texto fica à direita da direção (bloco espelhado).
    pub espelhado: bool,
}

impl TextoDesenhado {
    /// Os quatro cantos da caixa do texto: base esquerda, base direita, topo direito, topo
    /// esquerdo.
    pub fn cantos(&self) -> [Ponto2D; 4] {
        let (si, co) = self.rotacao.to_radians().sin_cos();
        let cima = if self.espelhado { -1.0 } else { 1.0 };
        let (ux, uy) = (co * self.largura, si * self.largura);
        let (vx, vy) = (-si * cima * self.altura, co * cima * self.altura);
        let b = self.base;
        [
            b,
            Ponto2D::novo(b.x + ux, b.y + uy),
            Ponto2D::novo(b.x + ux + vx, b.y + uy + vy),
            Ponto2D::novo(b.x + vx, b.y + vy),
        ]
    }

    /// Centro do retângulo do texto (meia largura, meia altura).
    pub fn centro(&self) -> Ponto2D {
        let (si, co) = self.rotacao.to_radians().sin_cos();
        let cima = if self.espelhado { -1.0 } else { 1.0 };
        Ponto2D::novo(
            self.base.x + co * self.largura / 2.0 - si * cima * self.altura / 2.0,
            self.base.y + si * self.largura / 2.0 + co * cima * self.altura / 2.0,
        )
    }
}

/// Troca `%%c`, `%%d`, `%%p` e `%%%` por Ø, °, ± e %, tira `%%u` e `%%o` e leva os três
/// caracteres de uso privado do AutoCAD (U+F8FC, U+F8FD, U+F8FE: Ø, ± e °, que ele grava ao
/// explodir um empilhado) para os comuns.
pub fn trocar_porcentos(texto: &str) -> String {
    let t: Vec<char> = texto.chars().collect();
    let mut r = String::with_capacity(texto.len());
    let mut i = 0;
    while i < t.len() {
        if t[i] == '%' && i + 2 < t.len() && t[i + 1] == '%' {
            match t[i + 2].to_ascii_uppercase() {
                'C' => {
                    r.push('Ø');
                    i += 3;
                    continue;
                }
                'D' => {
                    r.push('°');
                    i += 3;
                    continue;
                }
                'P' => {
                    r.push('±');
                    i += 3;
                    continue;
                }
                '%' => {
                    r.push('%');
                    i += 3;
                    continue;
                }
                'U' | 'O' => {
                    i += 3;
                    continue;
                }
                _ => {}
            }
        }
        match t[i] {
            '\u{F8FC}' => r.push('Ø'),
            '\u{F8FD}' => r.push('±'),
            '\u{F8FE}' => r.push('°'),
            c => r.push(c),
        }
        i += 1;
    }
    r
}

/// Texto sem códigos preparado para as funções de medida (que leem códigos de MTEXT).
fn para_largura(texto: &str) -> String {
    let mut r = String::with_capacity(texto.len() + 4);
    for c in texto.chars() {
        if matches!(c, '\\' | '{' | '}') {
            r.push('\\');
        }
        r.push(c);
    }
    r
}

fn largura(texto: &str, altura: f64) -> f64 {
    largura_do_texto(&para_largura(texto), altura)
}

fn avanco(texto: &str, altura: f64) -> f64 {
    avanco_do_texto(&para_largura(texto), altura)
}

fn recuo(texto: &str, altura: f64) -> f64 {
    recuo_do_texto(&para_largura(texto), altura)
}

/// Um pedaço de linha de MTEXT: texto normal ou pilha (empilhado).
#[derive(Clone, Debug, Default)]
struct Pedaco {
    empilhado: bool,
    texto: String,
    cima: String,
    baixo: String,
    /// `^`, `/` ou `#`.
    separador: char,
}

type Linha = Vec<Pedaco>;

/// Um trecho ou traço no sistema do MTEXT (origem na posição, X na direção do texto).
#[derive(Clone, Debug, PartialEq)]
pub enum TrechoLocal {
    /// `x` é o começo da tinta; o desenho estica o texto a partir dele.
    Texto {
        texto: String,
        x: f64,
        y: f64,
        altura: f64,
        largura: f64,
    },
    /// O traço da fração.
    Traco { x1: f64, y1: f64, x2: f64, y2: f64 },
}

fn por_texto(saida: &mut Vec<TrechoLocal>, t: &str, ax: f64, ay: f64, alt: f64, larg: f64) {
    if t.is_empty() {
        return;
    }
    saida.push(TrechoLocal::Texto {
        texto: t.to_owned(),
        x: ax + recuo(t, alt),
        y: ay,
        altura: alt,
        largura: larg,
    });
}

/// Tira as barras de escape (barra antes de qualquer caractere) e troca os `%%`.
fn limpar_parte(s: &str) -> String {
    let t: Vec<char> = s.chars().collect();
    let mut r = String::new();
    let mut i = 0;
    while i < t.len() {
        if t[i] == '\\' && i + 1 < t.len() {
            r.push(t[i + 1]);
            i += 2;
            continue;
        }
        r.push(t[i]);
        i += 1;
    }
    trocar_porcentos(&r)
}

/// O MTEXT em linhas de pedaços. Linhas além de [`MAXIMO_DE_LINHAS`] são descartadas.
fn ler_linhas(valor: &str) -> (Vec<Linha>, bool) {
    let v: Vec<char> = valor.chars().collect();
    let n = v.len();
    let mut linhas: Vec<Linha> = vec![Vec::new()];
    let mut atual = String::new();
    let mut cortado = false;
    let mut i = 0;

    fn fechar(atual: &mut String, linhas: &mut [Linha]) {
        if atual.is_empty() {
            return;
        }
        let p = Pedaco {
            texto: trocar_porcentos(atual),
            ..Pedaco::default()
        };
        if let Some(ultima) = linhas.last_mut() {
            ultima.push(p);
        }
        atual.clear();
    }

    while i < n {
        let c = v[i];
        if c == '\\' && i + 1 < n {
            let c = v[i + 1];
            i += 2;
            match c {
                'P' | 'N' | 'X' => {
                    fechar(&mut atual, &mut linhas);
                    if linhas.len() < MAXIMO_DE_LINHAS {
                        linhas.push(Vec::new());
                    } else {
                        cortado = true;
                    }
                }
                '~' => atual.push(' '),
                '\\' | '{' | '}' => atual.push(c),
                'L' | 'l' | 'O' | 'o' | 'K' | 'k' => {}
                'U' | 'u' => {
                    let codigo = if i + 4 < n && v[i] == '+' {
                        let quatro: String = v[i + 1..i + 5].iter().collect();
                        codigo_unicode_do_mtext(&quatro)
                    } else {
                        None
                    };
                    match codigo {
                        Some(ch) => {
                            atual.push(ch);
                            i += 5;
                        }
                        None => {
                            atual.push('\\');
                            atual.push(c);
                        }
                    }
                }
                'S' => {
                    // Empilhado: \Scima^baixo; \Scima/baixo; \Scima#baixo;
                    fechar(&mut atual, &mut linhas);
                    let mut pilha: Vec<char> = Vec::new();
                    while i < n && v[i] != ';' {
                        if v[i] == '\\' && i + 1 < n {
                            pilha.push(v[i]);
                            pilha.push(v[i + 1]);
                            i += 2;
                            continue;
                        }
                        pilha.push(v[i]);
                        i += 1;
                    }
                    i += 1;
                    let mut p = Pedaco {
                        empilhado: true,
                        separador: '^',
                        ..Pedaco::default()
                    };
                    let mut j = 0;
                    while j < pilha.len() {
                        if pilha[j] == '\\' {
                            j += 2;
                            continue;
                        }
                        if matches!(pilha[j], '^' | '/' | '#') {
                            break;
                        }
                        j += 1;
                    }
                    if j < pilha.len() {
                        p.separador = pilha[j];
                        let cima: String = pilha[..j].iter().collect();
                        let baixo: String = pilha[j + 1..].iter().collect();
                        p.cima = limpar_parte(&cima);
                        p.baixo = limpar_parte(&baixo);
                        // O AutoCAD grava \S1^ 2; (com espaço) e desenha as partes à esquerda.
                        if p.separador == '^' {
                            p.baixo = p.baixo.trim_start().to_owned();
                        }
                    } else {
                        let tudo: String = pilha.iter().collect();
                        p.cima = limpar_parte(&tudo);
                    }
                    if let Some(ultima) = linhas.last_mut() {
                        ultima.push(p);
                    }
                }
                _ => {
                    // \A1; \H2.5; \f...; \C1; e parecidos: até o ';'.
                    while i < n && v[i] != ';' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            continue;
        }
        if c == '{' || c == '}' {
            i += 1;
            continue;
        }
        atual.push(c);
        i += 1;
    }
    fechar(&mut atual, &mut linhas);
    (linhas, cortado)
}

/// Os trechos do MTEXT no sistema do texto. O segundo valor diz que havia linhas demais.
pub fn trechos_do_mtext(m: &TextoMultilinha) -> (Vec<TrechoLocal>, bool) {
    let h = m.altura;
    if !h.is_finite() || h <= 0.0 {
        return (Vec::new(), false);
    }
    let hs = h * FATOR_EMPILHADO;
    let folga = FOLGA_EMPILHADO * h;
    let asc = TOPO_DO_ALGARISMO * hs;
    let (linhas, cortado) = ler_linhas(&m.valor);

    let largura_pilha = |q: &Pedaco| -> f64 {
        if q.separador == '#' {
            largura(&q.cima, hs) + VAO_DIAGONAL * h + largura(&q.baixo, hs)
        } else {
            largura(&q.cima, hs).max(largura(&q.baixo, hs))
        }
    };
    let pena_inicial = |l: &Linha| -> f64 {
        match l.first() {
            Some(p) if !p.empilhado => -recuo(&p.texto, h).max(0.0),
            _ => 0.0,
        }
    };
    let inicio_da_tinta = |l: &Linha| -> f64 {
        match l.first() {
            Some(p) if !p.empilhado && !p.texto.is_empty() => {
                (pena_inicial(l) + recuo(&p.texto, h)).min(0.0)
            }
            _ => 0.0,
        }
    };
    let largura_da_linha = |l: &Linha| -> f64 {
        let mut r = 0.0;
        let mut pena = pena_inicial(l);
        for q in l {
            if q.empilhado {
                r = pena + largura_pilha(q);
                pena = r + FOLGA_DEPOIS_DA_PILHA * hs;
            } else {
                if !q.texto.is_empty() {
                    r = pena + recuo(&q.texto, h) + largura(&q.texto, h);
                }
                pena += avanco(&q.texto, h);
            }
        }
        r - inicio_da_tinta(l)
    };

    let mut larguras = Vec::with_capacity(linhas.len());
    let mut alturas = Vec::with_capacity(linhas.len());
    let mut maior = 0.0_f64;
    for l in &linhas {
        // Altura da linha (topo até a base): h; com empilhado, as duas partes e as folgas.
        let mut alt = h;
        for p in l {
            if p.empilhado {
                alt = alt.max(if p.separador == '#' {
                    2.0 * asc
                } else {
                    2.0 * asc + 2.0 * folga
                });
            }
        }
        alturas.push(alt);
        let w = largura_da_linha(l);
        larguras.push(w);
        maior = maior.max(w);
    }
    if m.largura_caixa > 0.0 {
        maior = m.largura_caixa;
    }
    let fator = if m.fator_espacamento > 0.0 && m.fator_espacamento.is_finite() {
        m.fator_espacamento
    } else {
        1.0
    };
    // Do topo à base da última linha.
    let mut alt_total = 0.0;
    for (k, a) in alturas.iter().enumerate() {
        if k > 0 {
            alt_total += (ENTRE_LINHAS * fator - 1.0) * h;
        }
        alt_total += a;
    }
    let anexo = (m.anexo.clamp(1, 9) - 1) as usize;
    let coluna = (anexo % 3) as f64;
    let linha_do_anexo = (anexo / 3) as f64;
    let mut y = linha_do_anexo * alt_total / 2.0;
    let mut saida: Vec<TrechoLocal> = Vec::new();
    for (k, l) in linhas.iter().enumerate() {
        // Cada linha se alinha dentro da caixa pelo lado do anexo. X é a pena.
        let mut x = -coluna * maior / 2.0 + coluna * (maior - larguras[k]) / 2.0 + pena_inicial(l);
        if coluna > 0.0 {
            x -= inicio_da_tinta(l);
        }
        if k > 0 {
            y -= (ENTRE_LINHAS * fator - 1.0) * h;
        }
        let base = y - alturas[k];
        y = base;
        for p in l {
            if !p.empilhado {
                por_texto(&mut saida, &p.texto, x, base, h, largura(&p.texto, h));
                x += avanco(&p.texto, h);
                continue;
            }
            let l_cima = largura(&p.cima, hs);
            let l_baixo = largura(&p.baixo, hs);
            let l_pilha = largura_pilha(p);
            if p.separador == '#' {
                // Diagonal: a de cima no alto à esquerda, a de baixo na base à direita.
                por_texto(
                    &mut saida,
                    &p.cima,
                    x - recuo(&p.cima, hs),
                    base + asc,
                    hs,
                    l_cima,
                );
                por_texto(
                    &mut saida,
                    &p.baixo,
                    x + l_cima + VAO_DIAGONAL * h - recuo(&p.baixo, hs),
                    base,
                    hs,
                    l_baixo,
                );
                let cx = x + l_cima + VAO_DIAGONAL * h / 2.0;
                let cy = base + asc;
                saida.push(TrechoLocal::Traco {
                    x1: cx - COS_DIAGONAL * h,
                    y1: cy - SEN_DIAGONAL * h,
                    x2: cx + COS_DIAGONAL * h,
                    y2: cy + SEN_DIAGONAL * h,
                });
            } else {
                let traco0 = base + asc + folga;
                if p.separador == '^' {
                    // Tolerância: as duas partes à esquerda (pela tinta), sem traço.
                    por_texto(
                        &mut saida,
                        &p.cima,
                        x - recuo(&p.cima, hs),
                        traco0 + folga,
                        hs,
                        l_cima,
                    );
                    por_texto(
                        &mut saida,
                        &p.baixo,
                        x - recuo(&p.baixo, hs),
                        base,
                        hs,
                        l_baixo,
                    );
                } else {
                    let d = (l_pilha - l_cima) / 2.0 - recuo(&p.cima, hs);
                    por_texto(&mut saida, &p.cima, x + d, traco0 + folga, hs, l_cima);
                    let d = (l_pilha - l_baixo) / 2.0 - recuo(&p.baixo, hs);
                    por_texto(&mut saida, &p.baixo, x + d, base, hs, l_baixo);
                    saida.push(TrechoLocal::Traco {
                        x1: x,
                        y1: traco0,
                        x2: x + l_pilha,
                        y2: traco0,
                    });
                }
            }
            x += l_pilha + FOLGA_DEPOIS_DA_PILHA * hs;
        }
    }
    (saida, cortado)
}

/// Um trecho de texto simples no sistema do desenho (antes da matriz da inserção).
#[derive(Clone, Debug, PartialEq)]
pub struct TrechoSimples {
    pub valor: String,
    pub base: Ponto2D,
    /// Graus.
    pub rotacao: f64,
    pub altura: f64,
    pub largura: f64,
}

/// Onde e com que tamanho o TEXT é desenhado: alinhamentos (esquerda, centro, direita, meio),
/// alinhado (a altura acompanha a largura entre os dois pontos) e ajustado (a altura fica).
/// A largura é a da fonte vezes o fator de largura. Inclinação e geração (espelho do estilo)
/// não são aplicadas (diferença registrada em `docs/cad2d-rastreio.md`).
pub fn trecho_do_texto_simples(t: &modelo::Texto) -> TrechoSimples {
    let valor = trocar_porcentos(&t.valor);
    let mut w = largura(&valor, t.altura) * t.fator_largura;
    let mut rot = t.rotacao;
    let mut alt = t.altura;
    if matches!(t.alinhamento_h, 3 | 5) {
        // Alinhado e ajustado: o texto vai da posição ao ponto de alinhamento.
        let dx = t.ponto_alinhamento.x - t.posicao.x;
        let dy = t.ponto_alinhamento.y - t.posicao.y;
        let d = dx.hypot(dy);
        if d > 0.0 {
            rot = dy.atan2(dx).to_degrees();
            if t.alinhamento_h == 3 && w > 0.0 {
                alt = t.altura * d / w;
            }
            w = d;
        }
        return TrechoSimples {
            valor,
            base: Ponto2D::novo(t.posicao.x, t.posicao.y),
            rotacao: rot,
            altura: alt,
            largura: w,
        };
    }
    let ancora = if t.usa_ponto_alinhamento() {
        t.ponto_alinhamento
    } else {
        t.posicao
    };
    let hx = match t.alinhamento_h {
        1 | 4 => w / 2.0,
        2 => w,
        _ => 0.0,
    };
    let vy = if t.alinhamento_h == 4 {
        t.altura / 2.0
    } else {
        match t.alinhamento_v {
            1 => -DESCIDA * t.altura,
            2 => t.altura / 2.0,
            3 => t.altura,
            _ => 0.0,
        }
    };
    let (si, co) = rot.to_radians().sin_cos();
    TrechoSimples {
        valor,
        base: Ponto2D::novo(ancora.x - hx * co + vy * si, ancora.y - hx * si - vy * co),
        rotacao: rot,
        altura: t.altura,
        largura: w,
    }
}
