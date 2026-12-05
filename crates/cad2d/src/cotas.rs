//! Cotas lineares e alinhadas criadas e redesenhadas pelo programa.
//!
//! O desenho da cota vai num bloco anônimo `*Dn`, como o AutoCAD faz: duas linhas de chamada, a
//! linha de cota, duas setas, o texto (MTEXT) e os pontos de definição na camada `Defpoints`.
//! Seta cheia = SOLID; as outras = INSERT do bloco da seta ([`crate::setas`]), com escala
//! DIMASZ x DIMSCALE. A linha de cota para antes da seta, salvo nos tiques. Convenção do
//! programa (NBR 10126 / ISO 129): texto acima da linha de cota, alinhado com ela.
//!
//! As regras vêm de medidas feitas no AutoCAD 2020 (os arquivos `cad7`, `cad8`, `cad10`, `cad11`,
//! `cad15`, `cad16`, `cad18` e `cad19` de `tests/dxf`); os comentários citam o arquivo e o grupo
//! de medidas de cada regra. Numeração: "manifesto N" é o índice do `cadX-manifesto.json`, que
//! começa em 0; "cota N do teste" é o número das mensagens dos testes, que começa em 1 (cota N =
//! manifesto N - 1).
//!
//! # Variáveis do estilo
//!
//! Variável que falta no ajuste da cota e no estilo vale o padrão do AutoCAD 2020 (medido em
//! `cad9`; entre parênteses): DIMSCALE 40 (1), DIMASZ 41 (0,18), DIMEXO 42 (0,0625), DIMEXE 44
//! (0,18), DIMLFAC 144 (1), DIMTXT 140 (0,18), DIMGAP 147 (0,09), DIMSAH 173 (0), DIMBLK 342,
//! DIMBLK1 343 e DIMBLK2 344 (`""` = seta cheia). O estilo `Standard` que o programa cria leva os
//! seus valores em mm (2,5; 0,625; 1,25; 2,5; 0,625) explícitos. O ajuste da própria cota
//! ([`Cota::ajuste`]) vale mais que o estilo.
//!
//! # Número da cota
//!
//! Padrões do AutoCAD 2020 quando a variável falta: DIMDEC 271 (4), DIMDSEP 278 (`.`), DIMZIN 78
//! (0; só valem os bits 4 e 8), DIMRND 45 (0), DIMPOST 3 (vazio; `<>` vira o número, sem `<>` é
//! sufixo) e DIMLFAC 144 (1; negativo = 1). A medida da cota ([`Cota::medida`]) é **sem** o
//! DIMLFAC; o grupo 42 do DXF vem multiplicado (o leitor divide, o gravador multiplica).
//!
//! # Posição do texto
//!
//! DIMTAD 77 (0; 0 = no meio da linha, que é quebrada; 4 = abaixo; outros = acima), DIMJUST 280
//! (0 a 4), DIMTIH 73 (1), DIMTOH 74 (1), DIMATFIT 289 (3), DIMTIX 174 (0), DIMSOXD 175 (0),
//! DIMTMOVE 279 (0), DIMTOFL 172 (0). O ângulo do MTEXT vai no vetor 11/21.
//!
//! Fora: DIMTOL, DIMLIM, DIMALT, DIMLUNIT diferente de decimal, cota angular, de raio, de
//! diâmetro e ordenada (precisam do bloco do AutoCAD).

use std::collections::HashMap;
use std::fmt;

use crate::documento::{
    Bloco, COR_POR_BLOCO, Cota, Documento2D, Entidade2D, EstiloCota, Forma2D, Ganchos, Id,
    Insercao, LigacaoCota, Linha, PontoCad, Propriedades, ResultadoDoGancho, Solido,
    TextoMultilinha, TipoCota, Vetor3D, cota_por_id, cota_por_id_mut,
};
use crate::fonte::Fonte;
pub use crate::fonte::ModoDeMedida;
use crate::indice::{IndiceEntidades, UsoDeBlocos};
use crate::setas::{garantir_bloco_de_seta, nome_da_seta, seta_encurta_linha};

// ---------------------------------------------------------------------------------------
// Erros e resultado
// ---------------------------------------------------------------------------------------

/// Por que uma cota não foi desenhada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErroCota {
    /// O programa só desenha a cota linear e a alinhada; as outras precisam do bloco do AutoCAD.
    TipoNaoDesenhado(TipoCota),
    /// Cota alinhada com os dois pontos iguais.
    PontosIguais,
    /// A cota pedida não existe no documento.
    CotaNaoEncontrada,
    /// Ponto, rotação ou medida que não é finito (NaN ou infinito), ou desenho que sairia com
    /// número assim: uma cota assim impediria o documento de gravar em DXF.
    NumeroInvalido,
}

impl fmt::Display for ErroCota {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroCota::TipoNaoDesenhado(t) => write!(
                f,
                "O programa só desenha a cota linear e a alinhada ({t:?} não)."
            ),
            ErroCota::PontosIguais => f.write_str("Cota alinhada com os dois pontos iguais."),
            ErroCota::CotaNaoEncontrada => f.write_str("A cota não existe no documento."),
            ErroCota::NumeroInvalido => {
                f.write_str("A cota tem número que não é finito (NaN ou infinito).")
            }
        }
    }
}

impl std::error::Error for ErroCota {}

/// O bloco `*D` que [`gerar_bloco_cota`] e [`redesenhar_bloco_cota`] desenharam.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlocoGerado {
    /// Nome do bloco da cota (também em [`Cota::nome_bloco`]).
    pub nome: String,
    /// O que foi ajustado (seta que não existe virou a cheia), sem repetição.
    pub avisos: Vec<String>,
}

/// Uma cota nova do programa, já no modelo do documento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CotaNova {
    pub id: Id<Entidade2D>,
    pub bloco: BlocoGerado,
}

// ---------------------------------------------------------------------------------------
// Variáveis
// ---------------------------------------------------------------------------------------

pub(crate) const PADRAO_DIMASZ: f64 = 0.18;
const PADRAO_DIMEXO: f64 = 0.0625;
const PADRAO_DIMEXE: f64 = 0.18;
const PADRAO_DIMTXT: f64 = 0.18;
const PADRAO_DIMGAP: f64 = 0.09;

/// O estilo de cota da cota; se não existe, o `Standard`.
fn estilo_da_cota<'a>(documento: &'a Documento2D, cota: &Cota) -> Option<&'a EstiloCota> {
    documento
        .estilo_cota(&cota.estilo)
        .or_else(|| documento.estilo_cota("Standard"))
}

/// Valor da variável para esta cota: o ajuste, senão o estilo, senão o padrão.
fn variavel(documento: &Documento2D, cota: &Cota, codigo: i32, padrao: f64) -> f64 {
    if let Some(v) = cota
        .ajuste(codigo)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
    {
        return v;
    }
    estilo_da_cota(documento, cota).map_or(padrao, |e| e.numero(codigo, padrao))
}

/// Texto da variável (nome de bloco de seta etc.): o ajuste, senão o estilo, senão vazio.
fn variavel_texto(documento: &Documento2D, cota: &Cota, codigo: i32) -> String {
    if let Some(v) = cota.ajuste(codigo) {
        return v.to_owned();
    }
    estilo_da_cota(documento, cota)
        .and_then(|e| e.valor(codigo))
        .unwrap_or_default()
        .to_owned()
}

/// A variável como inteiro (arredondamento do Pascal: meio para o par).
pub(crate) fn variavel_inteira(
    documento: &Documento2D,
    cota: &Cota,
    codigo: i32,
    padrao: i32,
) -> i32 {
    arredondar(variavel(documento, cota, codigo, f64::from(padrao)))
}

fn arredondar(x: f64) -> i32 {
    // `as` satura: sem pânico com número enorme.
    x.round_ties_even() as i32
}

/// DIMLFAC que vale para a cota (ajuste, senão estilo, senão 1). Zero ou negativo vale 1 (o
/// AutoCAD só usa o fator negativo no espaço do papel).
pub fn fator_de_escala(documento: &Documento2D, cota: &Cota) -> f64 {
    let f = variavel(documento, cota, 144, 1.0);
    if f <= 0.0 { 1.0 } else { f }
}

// ---------------------------------------------------------------------------------------
// Número da cota
// ---------------------------------------------------------------------------------------

/// Produto exato de `a` x `b` em dois `f64` (Veltkamp/Dekker): `hi + lo = a x b`, sem erro.
fn produto_exato(a: f64, b: f64) -> (f64, f64) {
    const CORTE: f64 = 134_217_729.0; // 2^27 + 1
    let hi = a * b;
    let t = CORTE * a;
    let ah = t - (t - a);
    let al = a - ah;
    let t = CORTE * b;
    let bh = t - (t - b);
    let bl = b - bh;
    let lo = ((ah * bh - hi) + ah * bl + al * bh) + al * bl;
    (hi, lo)
}

/// Número de passos (inteiro) mais próximo de `v / passo`; no meio exato vai para o lado par. É
/// o que o AutoCAD faz com DIMRND (4,5 -> 4; 1,5 -> 2). O resto `v - n x passo` é calculado SEM
/// erro ([`produto_exato`]) e comparado com a metade do passo; só o desvio de até 1e-12 passos (o
/// erro do binário de 0,15 / 0,1) conta como meio exato. Medido no AutoCAD 2020 (cad9):
/// 123456789,15 com passo 0,1 dá 123456789.1000, ou seja, o AutoCAD NÃO vê meio exato ali (o
/// resto exato é 9e-9 passos abaixo do meio); com 0,15 dá 0.2000 (1,4e-16 abaixo, é meio). Uma
/// folga relativa ao número (como a do DIMDEC) erraria o primeiro; a folga é absoluta, em passos.
fn passos_arredondados(v: f64, passo: f64) -> f64 {
    const FOLGA_PASSOS: f64 = 1e-12;
    let q = v / passo;
    if !q.is_finite() || q.abs() >= 4.5e15 {
        return q; // sem parte fracionária: nada a arredondar
    }
    let mut n = q.trunc();
    if n > q {
        n -= 1.0; // piso, também para q negativo
    }
    let (hi, lo) = produto_exato(n, passo);
    let mut r = (v - hi) - lo;
    if r < 0.0 {
        n -= 1.0;
        r += passo;
    } else if r >= passo {
        n += 1.0;
        r -= passo;
    }
    let d = (r - passo / 2.0) / passo;
    if d.abs() <= FOLGA_PASSOS {
        if (n / 2.0).fract() == 0.0 { n } else { n + 1.0 }
    } else if d < 0.0 {
        n
    } else {
        n + 1.0
    }
}

/// Número formatado como o AutoCAD: DIMDEC casas (meio para cima, com folga para o erro do
/// binário), DIMDSEP no lugar do ponto e DIMZIN (bit 4 tira o 0 inteiro; bit 8 tira os zeros do
/// fim).
///
/// Folga (sobre `q = |v| x 10^DIMDEC`): `3e-8 + 4e-15 x q`, no máximo 0,4 (com 0,49 a soma
/// arredonda para cima em `q` perto de 2e14 e o número exato sobe). Medida no AutoCAD 2020 (cad9,
/// DIMDEC 2), com o valor digitado a uma distância D de x,xx5: `q` perto de 100 (1,00499...): D de
/// 1e-10 arredonda para cima e 1e-9 não; 1000000,004999999 (D 1e-9) sobe e 1000000,00499999 (D
/// 1e-8) não; 123456789,1349999 (D 1e-7) sobe e 123456789,134999 (D 1e-6) não. A folga fixa cobre
/// o primeiro caso e a parte relativa os outros dois; as duas constantes são pontos dentro das
/// faixas medidas (DIMDEC diferente de 2 e D entre as faixas não foram medidos).
fn numero_formatado(v: f64, casas: i32, separador: char, zin: i32) -> String {
    let casas = casas.clamp(0, 8) as usize;
    let q = v.abs() * 10f64.powi(casas as i32);
    let n = (q + 0.5 + (3e-8 + 4e-15 * q).min(0.4)).trunc();
    if !n.is_finite() {
        return format!("{v}");
    }
    let mut digitos = format!("{n:.0}");
    if digitos.len() <= casas {
        digitos = "0".repeat(casas + 1 - digitos.len()) + &digitos;
    }
    let corte = digitos.len() - casas;
    let mut inteira = digitos[..corte].to_owned();
    let mut decimal = digitos[corte..].to_owned();
    if zin & 8 != 0 {
        while decimal.ends_with('0') {
            decimal.pop();
        }
    }
    if zin & 4 != 0 && inteira == "0" && !decimal.is_empty() {
        inteira.clear();
    }
    let mut r = if decimal.is_empty() {
        inteira
    } else {
        format!("{inteira}{separador}{decimal}")
    };
    if v < 0.0 && n > 0.0 {
        r.insert(0, '-'); // o sinal vai na frente, depois do formato
    }
    r
}

/// Troca só o primeiro `<>` (o AutoCAD deixa os outros como estão).
fn troca_primeiro(texto: &str, valor: &str) -> String {
    match texto.find("<>") {
        Some(p) => format!("{}{valor}{}", &texto[..p], &texto[p + 2..]),
        None => texto.to_owned(),
    }
}

/// O texto que a cota mostra: a medida formatada pelo estilo, ou o texto digitado (com `<>`
/// trocado pela medida).
pub fn texto_da_cota(documento: &Documento2D, cota: &Cota) -> String {
    // Variáveis ausentes valem o padrão do AutoCAD 2020: DIMDEC 4, DIMZIN 0, DIMRND 0, DIMDSEP
    // '.', DIMLFAC 1, DIMPOST vazio. (O estilo criado pelo programa leva os seus valores.)
    let casas = variavel_inteira(documento, cota, 271, 4).clamp(0, 8);
    let zin = variavel_inteira(documento, cota, 78, 0);
    let sep =
        char::from(variavel_inteira(documento, cota, 278, i32::from(b'.')).clamp(32, 126) as u8);
    let fator = fator_de_escala(documento, cota);
    let passo = variavel(documento, cota, 45, 0.0);
    let mut v = cota.medida * fator;
    if passo > 0.0 {
        // DIMRND minúsculo (1e-310): `v / passo` estoura e o texto sairia "inf". Nesse caso o
        // arredondamento é ignorado.
        let arredondado = passos_arredondados(v, passo) * passo;
        if arredondado.is_finite() {
            v = arredondado;
        }
    }
    let mut medida = numero_formatado(v, casas, sep, zin);
    let post = variavel_texto(documento, cota, 3);
    if !post.is_empty() {
        medida = if post.contains("<>") {
            troca_primeiro(&post, &medida)
        } else {
            medida + &post
        };
    }
    if cota.texto.is_empty() {
        medida
    } else {
        troca_primeiro(&cota.texto, &medida)
    }
}

// ---------------------------------------------------------------------------------------
// Medidas do texto
// ---------------------------------------------------------------------------------------

/// Metade da altura da caixa do texto vazio, em múltiplos da altura: a caixa de `100.00` na
/// fonte do AutoCAD (1497 / 1466 / 2). Medida no conjunto D do `cad7` (DIMGAP 0, DIMTAD 1, texto
/// paralelo, DIMTXT 2,5 e 5): distância do centro do texto à linha / DIMTXT = 0,5105729877 nas
/// duas alturas; com DIMGAP > 0 a distância é DIMGAP + 0,5105729877 x DIMTXT, e os outros casos
/// de DIMTAD 1 e 4 do arquivo (mais de 190 cotas) conferem em 0,001 mm.
const METADE_CAIXA_VAZIA: f64 = 0.510_572_987_7;

/// `\U+XXXX` do MTEXT: quatro algarismos hexadecimais, código diferente de zero e fora de D800 a
/// DFFF (U+0000 e substituto não viram caractere: ficam como texto, literal, porque o visor não
/// desenha metade de um par). Compartilhado com o visor para a largura e o desenho concordarem.
pub fn codigo_unicode_do_mtext(quatro: &str) -> Option<char> {
    if quatro.chars().count() != 4 || !quatro.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let codigo = u32::from_str_radix(quatro, 16).ok()?;
    if codigo == 0 || (0xD800..=0xDFFF).contains(&codigo) {
        return None;
    }
    char::from_u32(codigo)
}

/// Tira os códigos de formatação do MTEXT e devolve só os caracteres que aparecem: `\A1;`,
/// `\f...;`, `\H...;`, `\C...;` e iguais (até o `;`), `\P` (quebra), `{` e `}`, `\S a^b;` (contam
/// `a`, `^`, `b` e `;` como caracteres: aproximação), `\U+XXXX` (um caractere), `\\`, `\{` e
/// `\}`, `%%c`, `%%d`, `%%p` e `%%%` (Ø, °, ± e %), `%%u` e `%%o` (sublinhado e sobrelinha:
/// nenhum).
pub fn caracteres_visiveis(texto: &str) -> Vec<char> {
    let t: Vec<char> = texto.chars().collect();
    let n = t.len();
    let mut r = Vec::with_capacity(n);
    let mut k = 0;
    while k < n {
        let ch = t[k];
        if ch == '\\' && k + 1 < n {
            k += 1;
            match t[k] {
                '\\' | '{' | '}' => r.push(t[k]),
                'P' | 'p' | 'L' | 'l' | 'O' | 'o' | 'K' | 'k' | 'N' | 'n' | 'S' | 's' => {}
                'U' | 'u' => {
                    // Código válido: um caractere. Senão (\U sozinho, \U+ curto, não hexadecimal
                    // ou U+0000) o texto aparece literal, como o visor o desenha.
                    let quatro: String = t.get(k + 2..k + 6).unwrap_or_default().iter().collect();
                    let c = if t.get(k + 1) == Some(&'+') {
                        codigo_unicode_do_mtext(&quatro)
                    } else {
                        None
                    };
                    match c {
                        Some(c) => {
                            r.push(c);
                            k += 5;
                        }
                        None => {
                            r.push('\\');
                            r.push(t[k]);
                        }
                    }
                }
                _ => {
                    // \f..; \H..; \C..; \A1; e parecidos: vão até o ';'
                    while k + 1 < n && t[k] != ';' {
                        k += 1;
                    }
                }
            }
        } else if ch == '%' && k + 2 < n && t[k + 1] == '%' {
            match t[k + 2] {
                'c' | 'C' => r.push('\u{00D8}'),
                'd' | 'D' => r.push('\u{00B0}'),
                'p' | 'P' => r.push('\u{00B1}'),
                '%' => r.push('%'),
                'u' | 'U' | 'o' | 'O' => {}
                _ => {
                    // "%%x" que não é código: o primeiro '%' é texto e o resto segue.
                    r.push('%');
                    k += 1;
                    continue;
                }
            }
            k += 2;
        } else if ch != '{' && ch != '}' {
            r.push(ch);
        }
        k += 1;
    }
    r
}

/// As medidas do texto, no modo de medida dado.
struct Medidor {
    fonte: &'static Fonte,
    modo: ModoDeMedida,
}

impl Medidor {
    fn novo(modo: ModoDeMedida) -> Self {
        Medidor {
            fonte: Fonte::padrao(),
            modo,
        }
    }

    fn letra(&self, c: char) -> crate::fonte::MedidasDaLetra {
        self.fonte.medidas_no_modo(c, self.modo)
    }

    /// Largura do texto (com códigos de MTEXT) na altura dada: da tinta da primeira letra à da
    /// última.
    fn largura(&self, texto: &str, altura: f64) -> f64 {
        let t = caracteres_visiveis(texto);
        let n = t.len();
        if n == 0 {
            return 0.0;
        }
        let mut soma = 0.0;
        for (k, &c) in t.iter().enumerate() {
            let m = self.letra(c);
            let f = m.avanco - m.x_min;
            let e = m.x_max;
            soma += if n == 1 {
                f + e - m.avanco
            } else if k == 0 {
                f
            } else if k == n - 1 {
                e
            } else {
                m.avanco
            };
        }
        soma * altura
    }

    fn avanco(&self, texto: &str, altura: f64) -> f64 {
        caracteres_visiveis(texto)
            .iter()
            .map(|&c| self.letra(c).avanco)
            .sum::<f64>()
            * altura
    }

    fn recuo(&self, texto: &str, altura: f64) -> f64 {
        caracteres_visiveis(texto)
            .first()
            .map_or(0.0, |&c| self.letra(c).x_min * altura)
    }

    /// Metade da altura da caixa do texto, em múltiplos da altura: a caixa vai do topo (o maior
    /// entre a altura do texto e o topo da tinta) à base (o menor entre a linha de base e a base
    /// da tinta). Com `100.00` (topo 1472, base -25) dá 1497 / 2 / 1466 = 0,5105729877; com `5`
    /// (topo 1446 < 1466, base -25) dá 1491 / 2 / 1466 = 0,508527 (cad10 324 a 334). Texto vazio:
    /// 0,5105729877.
    fn metade_da_caixa(&self, texto: &str) -> f64 {
        let t = caracteres_visiveis(texto);
        if t.is_empty() {
            return METADE_CAIXA_VAZIA;
        }
        let mut topo = 1.0_f64;
        let mut base = 0.0_f64;
        for c in t {
            // O ° (topo 1491 na Arial) não sobe a caixa: cad19 G1 e G2 (cotas 13, 35, 57, 79,
            // 101, 123 e 145) deram 0,5 com '%%d'. O Ø (topo 1520) e o 1 (topo 1472) sobem.
            if c == '\u{00B0}' || c == '\u{F8FE}' {
                continue;
            }
            let m = self.letra(c);
            if m.tem_tinta {
                topo = topo.max(m.y_max);
                base = base.min(m.y_min);
            }
        }
        (topo - base) / 2.0
    }
}

/// Largura do texto (com códigos de MTEXT) na altura dada, pela fonte do estilo `Standard` do
/// AutoCAD. Exposta para a tela esticar o texto na mesma largura que a cota usa.
pub fn largura_do_texto(texto: &str, altura: f64) -> f64 {
    largura_do_texto_no_modo(texto, altura, ModoDeMedida::default())
}

/// [`largura_do_texto`] no modo de medida dado.
pub fn largura_do_texto_no_modo(texto: &str, altura: f64, modo: ModoDeMedida) -> f64 {
    Medidor::novo(modo).largura(texto, altura)
}

/// Avanço da pena pelo texto (soma dos avanços), da origem do primeiro caractere à do que viria
/// depois. Usado no MTEXT para pôr um pedaço depois do outro.
pub fn avanco_do_texto(texto: &str, altura: f64) -> f64 {
    Medidor::novo(ModoDeMedida::default()).avanco(texto, altura)
}

/// Distância da origem do texto ao começo da tinta do primeiro caractere (x do canto de baixo à
/// esquerda do TEXTBOX do AutoCAD). Pode ser negativa (letra A). Texto vazio: 0.
pub fn recuo_do_texto(texto: &str, altura: f64) -> f64 {
    Medidor::novo(ModoDeMedida::default()).recuo(texto, altura)
}

/// Metade da altura da caixa do texto em múltiplos da altura (1466 unidades por altura): da base
/// mais baixa (0 ou a da tinta) ao topo mais alto (1 ou o da tinta). Texto vazio: 0,5105729877.
pub fn metade_da_caixa_do_texto(texto: &str) -> f64 {
    metade_da_caixa_do_texto_no_modo(texto, ModoDeMedida::default())
}

/// [`metade_da_caixa_do_texto`] no modo de medida dado.
pub fn metade_da_caixa_do_texto_no_modo(texto: &str, modo: ModoDeMedida) -> f64 {
    Medidor::novo(modo).metade_da_caixa(texto)
}

// ---------------------------------------------------------------------------------------
// Criar cotas
// ---------------------------------------------------------------------------------------

/// Primeiro nome `*Dn` que nenhum bloco do documento usa.
pub fn nome_livre(documento: &Documento2D) -> String {
    let usados: std::collections::HashSet<u64> = documento
        .blocos
        .iter()
        .filter_map(|b| numero_de_bloco_de_cota(&b.nome))
        .collect();
    let mut k = 1;
    while usados.contains(&k) {
        k += 1;
    }
    format!("*D{k}")
}

/// O `n` de um bloco `*Dn` escrito como `nome_livre` o escreve (sem zero à frente).
fn numero_de_bloco_de_cota(nome: &str) -> Option<u64> {
    let n = nome
        .strip_prefix("*D")
        .or_else(|| nome.strip_prefix("*d"))?;
    if n.starts_with('0') {
        return None;
    }
    n.parse::<u64>().ok()
}

fn ponto3(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

fn nova_cota(
    documento: &mut Documento2D,
    tipo: TipoCota,
    p1: (f64, f64),
    p2: (f64, f64),
    linha: (f64, f64),
    rotacao: f64,
    estilo: &str,
) -> Result<CotaNova, ErroCota> {
    let numeros = [p1.0, p1.1, p2.0, p2.1, linha.0, linha.1, rotacao];
    if !numeros.iter().all(|n| n.is_finite()) {
        return Err(ErroCota::NumeroInvalido);
    }
    // Documento lido sem o Standard: a cota nova do programa usa o Standard do programa (em mm).
    if estilo.eq_ignore_ascii_case("Standard") && documento.estilo_cota("Standard").is_none() {
        documento
            .estilos_cota
            .insert(0, EstiloCota::padrao("Standard"));
    }
    let mut c = Cota {
        tipo,
        estilo: estilo.to_owned(),
        ponto13: ponto3(p1.0, p1.1),
        ponto14: ponto3(p2.0, p2.1),
        ponto_definicao: ponto3(linha.0, linha.1),
        rotacao,
        ..Cota::default()
    };
    let bloco = gerar_bloco_cota(documento, &mut c)?;
    let e = Entidade2D::nova(Forma2D::Cota(c));
    let id = e.id;
    documento.modelo.push(e);
    Ok(CotaNova { id, bloco })
}

/// Cota linear: mede a distância entre `p1` e `p2` na direção `rotacao` (graus; 0 = horizontal).
/// A linha de cota passa por `linha`. A cota é acrescentada ao modelo do documento.
pub fn nova_cota_linear(
    documento: &mut Documento2D,
    p1: (f64, f64),
    p2: (f64, f64),
    linha: (f64, f64),
    rotacao: f64,
    estilo: &str,
) -> Result<CotaNova, ErroCota> {
    nova_cota(documento, TipoCota::Linear, p1, p2, linha, rotacao, estilo)
}

/// Cota alinhada: mede de `p1` a `p2` na direção dos dois; a linha de cota passa por `linha`.
pub fn nova_cota_alinhada(
    documento: &mut Documento2D,
    p1: (f64, f64),
    p2: (f64, f64),
    linha: (f64, f64),
    estilo: &str,
) -> Result<CotaNova, ErroCota> {
    if p1 == p2 {
        return Err(ErroCota::PontosIguais);
    }
    nova_cota(documento, TipoCota::Alinhada, p1, p2, linha, 0.0, estilo)
}

// ---------------------------------------------------------------------------------------
// Desenhar a cota
// ---------------------------------------------------------------------------------------

/// Todos os números da cota (pontos, medida, rotações, comprimento da guia) são finitos?
fn cota_finita(cota: &Cota) -> bool {
    Entidade2D::nova(Forma2D::Cota(cota.clone())).numeros_finitos()
}

/// A cota e o desenho dela só têm números finitos? Um NaN ou infinito no bloco impede o
/// documento de gravar em DXF.
fn desenho_finito(cota: &Cota, saida: &Saida) -> bool {
    cota_finita(cota) && saida.entidades.iter().all(Entidade2D::numeros_finitos)
}

/// Quem junta as entidades do bloco da cota.
struct Saida {
    entidades: Vec<Entidade2D>,
    avisos: Vec<String>,
}

fn por_bloco() -> Propriedades {
    Propriedades {
        camada: "0".into(),
        cor: COR_POR_BLOCO,
        ..Propriedades::default()
    }
}

impl Saida {
    fn por(&mut self, forma: Forma2D) {
        self.entidades
            .push(Entidade2D::com_propriedades(forma, por_bloco()));
    }

    fn linha(&mut self, ax: f64, ay: f64, bx: f64, by: f64) {
        self.por(Forma2D::Linha(Linha {
            inicio: ponto3(ax, ay),
            fim: ponto3(bx, by),
        }));
    }

    /// Linha de chamada de `p` (ponto definidor) até `f` (pé na linha de cota), `alem` além dela,
    /// começando `afasta` depois do ponto.
    fn chamada(&mut self, p: Vetor3D, f: (f64, f64), alem: f64, afasta: f64) {
        let mut dx = f.0 - p.x;
        let mut dy = f.1 - p.y;
        let d = dx.hypot(dy);
        if d <= afasta {
            return;
        }
        dx /= d;
        dy /= d;
        self.linha(
            p.x + dx * afasta,
            p.y + dy * afasta,
            f.0 + dx * alem,
            f.1 + dy * alem,
        );
    }

    /// Seta cheia com a ponta em `ponta`, apontando no sentido `(dx, dy)`.
    fn seta_cheia(&mut self, ponta: (f64, f64), dx: f64, dy: f64, seta: f64) {
        let bx = ponta.0 - dx * seta;
        let by = ponta.1 - dy * seta;
        let c2 = ponto3(ponta.0, ponta.1);
        self.por(Forma2D::Solido(Solido {
            cantos: [
                ponto3(bx - dy * seta / 6.0, by + dx * seta / 6.0),
                ponto3(bx + dy * seta / 6.0, by - dx * seta / 6.0),
                c2,
                c2,
            ],
        }));
    }

    /// Seta pelo nome: cheia (SOLID), nenhuma, ou INSERT do bloco. Bloco que não existe e não
    /// é do AutoCAD vira seta cheia, com aviso.
    fn seta(
        &mut self,
        documento: &mut Documento2D,
        nome: &str,
        ponta: (f64, f64),
        dx: f64,
        dy: f64,
        seta: f64,
    ) {
        let mut n = nome_da_seta(nome);
        if n == "_None" {
            return;
        }
        if !n.is_empty() && !garantir_bloco_de_seta(documento, &n) {
            let aviso = format!("Bloco de seta {n} não existe; usada a seta cheia.");
            if !self.avisos.contains(&aviso) {
                self.avisos.push(aviso);
            }
            n.clear();
        }
        let nome_do_bloco = if n.is_empty() {
            None
        } else {
            documento.bloco(&n).map(|b| b.nome.clone())
        };
        match nome_do_bloco {
            None => self.seta_cheia(ponta, dx, dy, seta),
            Some(nome_bloco) => {
                let mut rotacao = dy.atan2(dx).to_degrees();
                if rotacao < -1e-9 {
                    rotacao += 360.0;
                }
                self.por(Forma2D::Insercao(Insercao {
                    nome_bloco,
                    posicao: ponto3(ponta.0, ponta.1),
                    escala: Vetor3D::novo(seta, seta, seta),
                    rotacao,
                    atributos: Vec::new(),
                }));
            }
        }
    }

    fn ponto(&mut self, p: Vetor3D) {
        let mut comuns = por_bloco();
        comuns.camada = "Defpoints".into();
        self.entidades.push(Entidade2D::com_propriedades(
            Forma2D::Ponto(PontoCad { posicao: p }),
            comuns,
        ));
    }
}

/// Orientação do texto: ângulo, relação com a linha e meia caixa.
#[derive(Clone, Copy, Debug, Default)]
struct Orientacao {
    ang_texto: f64,
    fi: f64,
    paralelo: bool,
    meia_a: f64,
    meia_b: f64,
    cf: f64,
    sf: f64,
    meia: f64,
}

impl Orientacao {
    /// DIMTIH para dentro, DIMTOH para fora: `modo` diferente de zero = texto horizontal.
    fn de(modo: i32, ang_linha: f64, larg: f64, meia_cx: f64, altura: f64, folga: f64) -> Self {
        let mut o = Orientacao::default();
        if modo != 0 {
            o.ang_texto = 0.0;
        } else {
            o.ang_texto = ang_linha;
            if o.ang_texto > 90.0 + 1e-9 {
                o.ang_texto -= 180.0;
            } else if o.ang_texto <= -90.0 + 1e-9 {
                o.ang_texto += 180.0;
            }
        }
        o.fi = o.ang_texto - ang_linha;
        o.fi -= 180.0 * (o.fi / 180.0).round_ties_even();
        o.paralelo = o.fi.abs() < 1e-6;
        o.meia_a = larg / 2.0 + folga;
        o.meia_b = meia_cx * altura + folga;
        o.cf = o.fi.to_radians().cos().abs();
        o.sf = o.fi.to_radians().sin().abs();
        if o.paralelo {
            o.cf = 1.0;
            o.sf = 0.0;
            o.meia = o.meia_a;
        } else {
            o.meia = 1e99;
            if o.cf > 1e-12 {
                o.meia = o.meia_a / o.cf;
            }
            if o.sf > 1e-12 && o.meia_b / o.sf < o.meia {
                o.meia = o.meia_b / o.sf;
            }
        }
        o
    }
}

/// O tamanho das listas de camadas e de blocos antes de desenhar uma cota: o desenho só acrescenta
/// ao fim delas (a camada `Defpoints` e os blocos de seta que faltam), então, se ele é recusado,
/// cortar as listas de volta a esse tamanho desfaz tudo o que ele criou.
struct Marca {
    camadas: usize,
    blocos: usize,
}

impl Marca {
    fn de(documento: &Documento2D) -> Self {
        Marca {
            camadas: documento.camadas.len(),
            blocos: documento.blocos.len(),
        }
    }

    fn desfazer(&self, documento: &mut Documento2D) {
        documento.camadas.truncate(self.camadas);
        documento.blocos.truncate(self.blocos);
    }
}

/// Desenha a cota linear ou alinhada num bloco `*Dn` **novo** e põe o nome em
/// [`Cota::nome_bloco`]. Recalcula a medida, o ponto de definição e o ponto do texto. Mede o
/// texto no modo padrão ([`ModoDeMedida::CalibradoNoAutoCad`]).
pub fn gerar_bloco_cota(
    documento: &mut Documento2D,
    cota: &mut Cota,
) -> Result<BlocoGerado, ErroCota> {
    gerar_bloco_cota_no_modo(documento, cota, ModoDeMedida::default())
}

/// [`gerar_bloco_cota`] no modo de medida dado.
pub fn gerar_bloco_cota_no_modo(
    documento: &mut Documento2D,
    cota: &mut Cota,
    modo: ModoDeMedida,
) -> Result<BlocoGerado, ErroCota> {
    gerar_bloco_cota_com_nome(documento, cota, modo, None)
}

/// [`gerar_bloco_cota_no_modo`] com o nome do bloco já escolhido (o lote de cotas sabe o próximo
/// nome livre sem varrer os blocos); `None` escolhe com [`nome_livre`].
fn gerar_bloco_cota_com_nome(
    documento: &mut Documento2D,
    cota: &mut Cota,
    modo: ModoDeMedida,
    nome_pronto: Option<String>,
) -> Result<BlocoGerado, ErroCota> {
    if !matches!(cota.tipo, TipoCota::Linear | TipoCota::Alinhada) {
        return Err(ErroCota::TipoNaoDesenhado(cota.tipo));
    }
    if !cota_finita(cota) {
        return Err(ErroCota::NumeroInvalido);
    }
    // O bloco novo entra na lista antes das setas que o desenho possa criar.
    let marca = Marca::de(documento);
    let nome = nome_pronto.unwrap_or_else(|| nome_livre(documento));
    documento.blocos.push(Bloco::novo(nome.clone()));
    let indice = documento.blocos.len() - 1;
    let mut feita = cota.clone();
    let saida = desenhar(documento, &mut feita, modo);
    if !desenho_finito(&feita, &saida) {
        // O desenho sairia com NaN ou infinito (ajuste enorme, por exemplo): o bloco que acabou
        // de entrar sai, com o que o desenho criou (a camada `Defpoints`, as setas), e a cota
        // fica como estava.
        marca.desfazer(documento);
        return Err(ErroCota::NumeroInvalido);
    }
    documento.blocos[indice].entidades = saida.entidades;
    *cota = feita;
    cota.nome_bloco = nome.clone();
    Ok(BlocoGerado {
        nome,
        avisos: saida.avisos,
    })
}

/// Refaz o desenho da cota **no mesmo bloco** `*Dn` (mesmo nome e mesmo lugar na lista de
/// blocos); se a cota não tem o bloco, cria um novo. É o que o gancho de redesenho usa. O bloco só
/// é reaproveitado se é um `*D` que mais nenhuma cota nem inserção usa: um bloco de usuário
/// ("PORTA") ou um `*D` dividido nunca é tocado, e a cota ganha um bloco próprio (com aviso).
pub fn redesenhar_bloco_cota(
    documento: &mut Documento2D,
    cota: &mut Cota,
) -> Result<BlocoGerado, ErroCota> {
    redesenhar_bloco_cota_no_modo(documento, cota, ModoDeMedida::default())
}

/// O bloco `nome` é um `*D` (bloco de cota) que no máximo uma cota do documento usa, e que
/// nenhuma inserção usa, em qualquer lista (modelo, blocos e folhas)? Só nesse caso o redesenho
/// pode trocar o conteúdo dele. A cota que está sendo refeita conta como a única usuária.
fn bloco_exclusivo_da_cota(documento: &Documento2D, nome: &str) -> bool {
    if !nome.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("*D")) {
        return false;
    }
    let mut usos = 0usize;
    for lista in documento.listas() {
        for e in lista {
            let usa = match &e.forma {
                Forma2D::Cota(c) => c.nome_bloco.eq_ignore_ascii_case(nome),
                Forma2D::Insercao(i) => i.nome_bloco.eq_ignore_ascii_case(nome),
                _ => false,
            };
            if usa {
                usos += 1;
                if usos > 1 {
                    return false;
                }
            }
        }
    }
    true
}

/// [`redesenhar_bloco_cota`] no modo de medida dado.
pub fn redesenhar_bloco_cota_no_modo(
    documento: &mut Documento2D,
    cota: &mut Cota,
    modo: ModoDeMedida,
) -> Result<BlocoGerado, ErroCota> {
    redesenhar_bloco_cota_em_lote(documento, cota, modo, None)
}

/// O que o redesenho de **muitas** cotas monta uma vez e mantém em dia a cada cota: o índice
/// `Id` → posição (para achar a cota), a posição de cada bloco pelo nome e quantas entidades usam
/// cada bloco `*D` (para saber se o bloco é só da cota). Sem isso cada cota varre o documento
/// inteiro e o conjunto fica quadrático (M5 da revisão do PR 32).
///
/// O redesenho só troca o conteúdo de blocos `*D` (as entidades de lá ganham `Id` novos: as
/// posições delas ficam velhas, mas as cotas redesenhadas estão no modelo ou nas folhas) e
/// acrescenta blocos no fim; as contagens de uso e as posições dos blocos novos são atualizadas
/// aqui mesmo, nos pontos em que o redesenho muda o documento.
struct LoteDeCotas {
    indice: IndiceEntidades,
    usos: UsoDeBlocos,
    /// Nome do bloco (minúsculas ASCII) → posição do primeiro bloco com esse nome.
    blocos: HashMap<String, usize>,
    /// Os `n` dos blocos `*Dn` que existem, e o menor `n` que pode estar livre (só cresce: o lote
    /// só acrescenta blocos).
    numeros: std::collections::HashSet<u64>,
    proximo_numero: u64,
}

impl LoteDeCotas {
    fn novo(documento: &Documento2D) -> Self {
        let mut lote = LoteDeCotas {
            indice: IndiceEntidades::novo(documento),
            usos: UsoDeBlocos::novo(documento),
            blocos: HashMap::new(),
            numeros: std::collections::HashSet::new(),
            proximo_numero: 1,
        };
        lote.registrar_blocos(documento, 0);
        lote
    }

    /// Anota os blocos de `a_partir_de` em diante (o primeiro de cada nome vale).
    fn registrar_blocos(&mut self, documento: &Documento2D, a_partir_de: usize) {
        for (k, b) in documento.blocos.iter().enumerate().skip(a_partir_de) {
            self.blocos.entry(b.nome.to_ascii_lowercase()).or_insert(k);
            if let Some(n) = numero_de_bloco_de_cota(&b.nome) {
                self.numeros.insert(n);
            }
        }
    }

    /// O mesmo nome que [`nome_livre`] daria agora (os blocos novos entram por
    /// `registrar_blocos`), sem varrer os blocos.
    fn nome_livre(&mut self) -> String {
        while self.numeros.contains(&self.proximo_numero) {
            self.proximo_numero += 1;
        }
        format!("*D{}", self.proximo_numero)
    }

    /// A posição do bloco `nome` (o primeiro com esse nome, sem diferença de maiúsculas ASCII).
    /// A posição guardada é conferida: se o documento mudou (bloco cortado por um redesenho
    /// recusado, por exemplo) refaz a tabela.
    fn posicao_do_bloco(&mut self, documento: &Documento2D, nome: &str) -> Option<usize> {
        let chave = nome.to_ascii_lowercase();
        match self.blocos.get(&chave) {
            Some(&k)
                if documento
                    .blocos
                    .get(k)
                    .is_some_and(|b| b.nome.eq_ignore_ascii_case(nome)) =>
            {
                Some(k)
            }
            _ => {
                // Não está na tabela ou a tabela está velha: uma passada refaz tudo.
                self.blocos.clear();
                self.registrar_blocos(documento, 0);
                self.blocos.get(&chave).copied()
            }
        }
    }
}

/// O redesenho de [`redesenhar_bloco_cota_no_modo`], com o lote que acelera a busca do bloco e o
/// teste de bloco exclusivo (`None`: uma cota só, varrendo o documento).
fn redesenhar_bloco_cota_em_lote(
    documento: &mut Documento2D,
    cota: &mut Cota,
    modo: ModoDeMedida,
    mut lote: Option<&mut LoteDeCotas>,
) -> Result<BlocoGerado, ErroCota> {
    if !matches!(cota.tipo, TipoCota::Linear | TipoCota::Alinhada) {
        return Err(ErroCota::TipoNaoDesenhado(cota.tipo));
    }
    let achado = match lote.as_deref_mut() {
        Some(l) => l.posicao_do_bloco(documento, &cota.nome_bloco),
        None => documento
            .blocos
            .iter()
            .position(|b| b.nome.eq_ignore_ascii_case(&cota.nome_bloco)),
    };
    let Some(indice) = achado else {
        return gerar_bloco_em_lote(documento, cota, modo, lote);
    };
    let exclusivo = match lote.as_deref() {
        Some(l) => l.usos.exclusivo(&cota.nome_bloco),
        None => bloco_exclusivo_da_cota(documento, &cota.nome_bloco),
    };
    if !exclusivo {
        // Bloco de usuário ("PORTA") ou `*D` que outra cota (ou uma inserção) também usa:
        // refazer nele apagaria o desenho da outra. A cota ganha um bloco próprio.
        let antigo = documento.blocos[indice].nome.clone();
        let mut gerado = gerar_bloco_em_lote(documento, cota, modo, lote)?;
        gerado.avisos.push(format!(
            "Cota com o bloco {antigo}, que não é só dela (bloco que não é de cota, ou usado por \
             outra cota ou inserção): ganhou o bloco próprio {} e o {antigo} ficou como estava.",
            gerado.nome
        ));
        return Ok(gerado);
    }
    if !cota_finita(cota) {
        return Err(ErroCota::NumeroInvalido);
    }
    let marca = Marca::de(documento);
    let mut feita = cota.clone();
    let saida = desenhar(documento, &mut feita, modo);
    if !desenho_finito(&feita, &saida) {
        marca.desfazer(documento);
        return Err(ErroCota::NumeroInvalido);
    }
    *cota = feita;
    if let Some(l) = lote {
        // Os blocos que o desenho acrescentou (setas) e a troca do conteúdo do bloco da cota.
        l.registrar_blocos(documento, marca.blocos);
        for b in documento.blocos.iter().skip(marca.blocos) {
            l.usos.somar_entidades(&b.entidades);
        }
        l.usos.tirar_entidades(&documento.blocos[indice].entidades);
        l.usos.somar_entidades(&saida.entidades);
    }
    documento.blocos[indice].entidades = saida.entidades;
    Ok(BlocoGerado {
        nome: documento.blocos[indice].nome.clone(),
        avisos: saida.avisos,
    })
}

/// [`gerar_bloco_cota_no_modo`] mantendo em dia o lote: os blocos que entraram no fim da lista.
/// O uso que a própria cota faz do bloco novo (a troca de `nome_bloco`) é do chamador, que é
/// quem grava a cota no documento.
fn gerar_bloco_em_lote(
    documento: &mut Documento2D,
    cota: &mut Cota,
    modo: ModoDeMedida,
    mut lote: Option<&mut LoteDeCotas>,
) -> Result<BlocoGerado, ErroCota> {
    let antes = documento.blocos.len();
    let nome = lote.as_deref_mut().map(LoteDeCotas::nome_livre);
    let r = gerar_bloco_cota_com_nome(documento, cota, modo, nome)?;
    if let Some(l) = lote {
        l.registrar_blocos(documento, antes);
        for b in documento.blocos.iter().skip(antes) {
            l.usos.somar_entidades(&b.entidades);
        }
    }
    Ok(r)
}

/// O desenho da cota (linear ou alinhada). Põe em `c` a medida, o ponto de definição, o ponto do
/// texto e o anexo; cria a camada `Defpoints` e os blocos de seta que faltam.
#[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
fn desenhar(doc: &mut Documento2D, c: &mut Cota, modo: ModoDeMedida) -> Saida {
    let medidor = Medidor::novo(modo);
    let mut s = Saida {
        entidades: Vec::new(),
        avisos: Vec::new(),
    };
    let escala = {
        let e = variavel(doc, c, 40, 1.0);
        if e <= 0.0 { 1.0 } else { e }
    };
    let seta = variavel(doc, c, 41, PADRAO_DIMASZ) * escala;
    let afasta = variavel(doc, c, 42, PADRAO_DIMEXO) * escala;
    let passa = variavel(doc, c, 44, PADRAO_DIMEXE) * escala;
    let altura = variavel(doc, c, 140, PADRAO_DIMTXT) * escala;
    let folga = variavel(doc, c, 147, PADRAO_DIMGAP).abs() * escala;

    let teta = if c.tipo == TipoCota::Linear {
        c.rotacao.to_radians()
    } else {
        (c.ponto14.y - c.ponto13.y).atan2(c.ponto14.x - c.ponto13.x)
    };
    let (ux, uy) = (teta.cos(), teta.sin());
    // Pés das linhas de chamada na linha de cota (que passa pelo ponto de definição).
    let t1 = (c.ponto13.x - c.ponto_definicao.x) * ux + (c.ponto13.y - c.ponto_definicao.y) * uy;
    let t2 = (c.ponto14.x - c.ponto_definicao.x) * ux + (c.ponto14.y - c.ponto_definicao.y) * uy;
    let f1 = (c.ponto_definicao.x + ux * t1, c.ponto_definicao.y + uy * t1);
    let f2 = (c.ponto_definicao.x + ux * t2, c.ponto_definicao.y + uy * t2);
    c.medida = (t2 - t1).abs();
    c.ponto_definicao = ponto3(f2.0, f2.1);
    let medida = c.medida;

    if doc.camada("Defpoints").is_none() {
        doc.garantir_camada("Defpoints").imprime = false;
    }

    let (nome_seta1, nome_seta2) = if variavel_inteira(doc, c, 173, 0) != 0 {
        (variavel_texto(doc, c, 343), variavel_texto(doc, c, 344))
    } else {
        let n = variavel_texto(doc, c, 342);
        (n.clone(), n)
    };

    let (vx, vy) = if medida > 0.0 {
        ((f2.0 - f1.0) / medida, (f2.1 - f1.1) / medida)
    } else {
        (ux, uy)
    };
    let mut corte1 = 0.0;
    let mut corte2 = 0.0;
    if medida > 0.0 {
        if seta_encurta_linha(&nome_seta1) {
            corte1 = seta;
        }
        if seta_encurta_linha(&nome_seta2) {
            corte2 = seta;
        }
        if corte1 + corte2 > medida + 1e-9 {
            corte1 = 0.0;
            corte2 = 0.0;
        }
    }

    // Posição do texto e o que cabe, como o AutoCAD 2020: DIMATFIT, DIMTIX, DIMSOXD, DIMTMOVE,
    // DIMTOFL, DIMTAD, DIMJUST, DIMTIH e DIMTOH.
    let tad = variavel_inteira(doc, c, 77, 0);
    let justif = variavel_inteira(doc, c, 280, 0);
    let tih = variavel_inteira(doc, c, 73, 1);
    let toh = variavel_inteira(doc, c, 74, 1);
    let atfit = variavel_inteira(doc, c, 289, 3);
    let tix = variavel_inteira(doc, c, 174, 0);
    let soxd = variavel_inteira(doc, c, 175, 0);
    let tmove = variavel_inteira(doc, c, 279, 0);
    let tofl = variavel_inteira(doc, c, 172, 0);
    let caixa = variavel(doc, c, 147, PADRAO_DIMGAP) < 0.0;
    let texto = texto_da_cota(doc, c);
    let larg = medidor.largura(&texto, altura);
    let meia_cx = medidor.metade_da_caixa(&texto);
    // DIMJUST 3 e 4 com DIMTAD <> 0: o texto fica ao lado da linha de chamada, que passa do texto
    // até o fim dele: DIMEXE + 2 DIMGAP + largura (cad8 C1 556-579 e 592-615, cad10 E4 165-176 e
    // 215-226: 12,634720 com 100.00; gap 1 13,384720). Com DIMTAD 0 o texto fica sobre a linha de
    // chamada, que para no DIMEXE.
    let alem1 = if justif == 3 && tad != 0 && texto != " " {
        passa + 2.0 * folga + larg
    } else {
        passa
    };
    s.chamada(c.ponto13, f1, alem1, afasta);
    let alem2 = if justif == 4 && tad != 0 && texto != " " {
        passa + 2.0 * folga + larg
    } else {
        passa
    };
    s.chamada(c.ponto14, f2, alem2, afasta);
    let ang_linha = vy.atan2(vx).to_degrees();
    // E = sentido das linhas de chamada (dos pontos definidores para a linha de cota). O =
    // direção da linha virada para ser lida (a do texto alinhado, como Orienta(0)).
    let mut ex = -vy;
    let mut ey = vx;
    let mut lado0 = (f1.0 - c.ponto13.x) * ex + (f1.1 - c.ponto13.y) * ey;
    if lado0.abs() < 1e-9 {
        lado0 = (f2.0 - c.ponto14.x) * ex + (f2.1 - c.ponto14.y) * ey;
    }
    if lado0 < 0.0 {
        ex = -ex;
        ey = -ey;
    }
    let mut ang_o = ang_linha;
    if ang_o > 90.0 + 1e-9 {
        ang_o -= 180.0;
    } else if ang_o <= -90.0 + 1e-9 {
        ang_o += 180.0;
    }
    let ox = ang_o.to_radians().cos();
    let oy = ang_o.to_radians().sin();
    // Texto ' ' (um espaço) é texto suprimido: sem MTEXT e sem quebra.
    let suprimido = texto == " ";
    let orienta = |m: i32| Orientacao::de(m, ang_linha, larg, meia_cx, altura, folga);
    let mut o = orienta(tih);
    // O que cabe: soma_setas = as duas setas, pt = o texto sozinho (projeção da caixa na linha),
    // pb = o texto na linha (corda da caixa); com texto paralelo, pt = pb = largura + 2 DIMGAP.
    // Altura da caixa: a do próprio texto (metade_da_caixa).
    let soma_setas = 2.0 * seta + 2.0 * folga;
    let meia_bf = meia_cx * altura + folga;
    let (pt, pb) = if suprimido {
        (0.0, 0.0)
    } else if o.paralelo {
        (2.0 * o.meia_a, 2.0 * o.meia_a)
    } else {
        let pt = 2.0 * (o.meia_a * o.cf + meia_bf * o.sf);
        let mut corda = 1e99;
        if o.cf > 1e-12 {
            corda = o.meia_a / o.cf;
        }
        if o.sf > 1e-12 && meia_bf / o.sf < corda {
            corda = meia_bf / o.sf;
        }
        (pt, 2.0 * corda)
    };
    let t_fit = medida >= pt - 1e-9;
    let a_fit = medida >= soma_setas - 1e-9;
    let b_fit_j = medida >= pb + soma_setas - 1e-9;
    // DIMTAD 2 e 3 com texto não paralelo também tiram o texto da linha (cad10 E5 244 e 265: L 13
    // a 30 graus, setas dentro).
    let b_fit = if (tad != 0 && o.paralelo)
        || ((tad == 2 || tad == 3) && !o.paralelo && !(justif == 3 || justif == 4))
    {
        t_fit && a_fit
    } else {
        b_fit_j
    };
    let mut texto_dentro = true;
    let mut setas_dentro = true;
    // Texto movido à mão (texto_movido): o texto não disputa lugar, as setas ficam dentro só se
    // cabem (mais abaixo).
    if !(c.texto_movido || medida <= 0.0 || b_fit) {
        texto_dentro = false;
        setas_dentro = false;
        match atfit {
            0 => {}
            1 => texto_dentro = t_fit,
            2 => setas_dentro = a_fit,
            _ => {
                if t_fit && a_fit {
                    // Empate pt = soma_setas: pt > soma_setas falha e ficam as setas dentro
                    // (texto fora). Nas cotas 318-321 do teste do cad10 (E6, manifesto 317-320,
                    // '123.45' no limite) o AutoCAD põe o texto dentro e as setas fora: a largura
                    // do texto do programa fica 0,00003 abaixo da do AutoCAD e o limite cai do
                    // outro lado. Sem margem: o certo é acertar a largura.
                    if pt > soma_setas {
                        texto_dentro = true;
                    } else {
                        setas_dentro = true;
                    }
                } else if t_fit {
                    texto_dentro = true;
                } else if a_fit {
                    setas_dentro = true;
                }
            }
        }
        if tix != 0 {
            texto_dentro = true;
            setas_dentro = false;
        }
    }
    // Texto movido em cota curta: as setas vão para fora quando não cabem (cad16 c10 e c11,
    // DIMTEDIT).
    if c.texto_movido && medida > 0.0 {
        setas_dentro = a_fit;
    }
    // DIMJUST 3 e 4: texto sobre a linha de chamada 1 ou 2, na direção dela; a linha de cota fica
    // inteira e as setas ficam dentro só se cabem (cad8 C1 543-614 e cad10 E4 127-226: L 6 fora,
    // L 8 dentro, com o DIMTIH 0 ou 1).
    let vertical = justif == 3 || justif == 4;
    if vertical {
        texto_dentro = false;
        setas_dentro = a_fit;
    }
    if !setas_dentro {
        corte1 = 0.0;
        corte2 = 0.0;
    }
    if vertical {
        // Ângulo do texto: o da linha de chamada, virado para ser lido (0 grau -> 90, 30 ->
        // -60; cad10 E4).
        o.ang_texto = ey.atan2(ex).to_degrees();
        if o.ang_texto > 90.0 + 1e-9 {
            o.ang_texto -= 180.0;
        } else if o.ang_texto <= -90.0 + 1e-9 {
            o.ang_texto += 180.0;
        }
        o.fi = 90.0;
        o.paralelo = false;
        o.cf = 0.0;
        o.sf = 1.0;
        o.meia_a = larg / 2.0 + folga;
        o.meia_b = meia_cx * altura + folga;
    } else if !texto_dentro {
        o = orienta(toh);
    }
    // DIMTMOVE 1 e 2 na linha inclinada (cad10 E1, E2, E3; cad11 F1 e F2).
    let mut movido = (tmove == 1 || tmove == 2) && !texto_dentro && !vertical;
    let mut com_chamada = false;
    let mut px = 1.0;
    let mut py = 0.0;
    let meio = ((f1.0 + f2.0) / 2.0, (f1.1 + f2.1) / 2.0);
    let mut lado = 1.0;
    if justif == 1 {
        lado = -1.0;
    }
    let ext = if setas_dentro { seta } else { 2.0 * seta };
    // Distância do centro do texto à linha com DIMTAD <> 0 (texto ao lado da linha). Meia caixa
    // do próprio texto.
    let k_caixa = meia_cx;
    let mut dist = if caixa {
        2.0 * folga + k_caixa * altura
    } else {
        folga + k_caixa * altura
    };
    if tad == 4 {
        dist = -dist;
    }
    // DIMTAD 2: o texto fica no lado oposto ao dos pontos definidores (medido com a linha
    // invertida, cad8).
    if tad == 2
        && ((meio.0 - (c.ponto13.x + c.ponto14.x) / 2.0) * (-o.ang_texto.to_radians().sin())
            + (meio.1 - (c.ponto13.y + c.ponto14.y) / 2.0) * o.ang_texto.to_radians().cos()
            < -1e-9)
    {
        dist = -dist;
    }
    // DIMTAD 2 e 3 com texto não paralelo: o texto sai da linha e ela não se quebra (cad8 C2
    // 615-638).
    let mut quebra = texto_dentro
        && (tad == 0 || (!o.paralelo && !(tad == 2 || tad == 3)))
        && !c.texto_movido
        && medida > 0.0
        && !suprimido;
    let (mut nx, mut ny): (f64, f64);
    let mut desloc = 0.0;
    let mut pouso = 0.0;
    let mut regime = 0;
    let mut qx = 0.0;
    let mut hx = 1.0;
    let mut cauda = meio;
    let mut dir_x = 1.0;
    let mut fim = meio;
    let mut ponto11 = meio;
    let folga_seta = if setas_dentro { seta } else { 0.0 };
    let sen_t = o.ang_texto.to_radians().sin();
    let cos_t = o.ang_texto.to_radians().cos();
    if texto_dentro {
        // Sem espaço para texto e setas lado a lado, o AutoCAD centraliza e ignora o DIMJUST.
        desloc = if medida <= 0.0 || !(setas_dentro && b_fit_j) {
            0.0
        } else if justif == 1 {
            -medida / 2.0 + folga_seta + folga + o.meia
        } else if justif == 2 {
            medida / 2.0 - folga_seta - folga - o.meia
        } else {
            0.0
        };
        nx = meio.0 + vx * desloc;
        ny = meio.1 + vy * desloc;
        if o.paralelo && tad != 0 {
            nx -= sen_t * dist;
            ny += cos_t * dist;
        } else if (tad == 2 || tad == 3) && !o.paralelo {
            // Afasta a caixa do texto da linha: meia_a x |sen Fi| + meia_b x |cos Fi| (cad8 C2:
            // 30 graus 4,492869; 90 graus 5,692360). DIMTAD 2 para o lado oposto ao dos pontos;
            // DIMTAD 3 para cima da linha lida (O girada +90 graus).
            let mut dv = o.meia_a * o.sf + o.meia_b * o.cf;
            // Caixa (DIMGAP < 0): mais um DIMGAP (cad10 E5 239, 240, 260 e 261: 5,117869).
            if caixa {
                dv += folga;
            }
            if tad == 2 {
                nx += ex * dv;
                ny += ey * dv;
            } else {
                nx -= oy * dv;
                ny += ox * dv;
            }
        }
    } else if vertical {
        // Centro do texto na linha de chamada, além da linha de cota: DIMEXE + DIMGAP + largura /
        // 2 (cad10 E4: 6,956003 com 123.45; txt 5 12,009720; gap 1 7,317360; escala 2 13,884720;
        // exe 3 8,692360; caixa igual ao gap +).
        fim = if justif == 3 { f1 } else { f2 };
        nx = fim.0 + ex * (passa + folga + larg / 2.0);
        ny = fim.1 + ey * (passa + folga + larg / 2.0);
        // DIMTAD: o texto anda ao longo da linha de cota DIMGAP + meia altura da caixa
        // (1,901432; gap 1 2,276432). DIMTAD 1 e 3 para trás na linha lida (-O); DIMTAD 2 para o
        // lado da linha de chamada 1 (-V), com a linha invertida também (cad10 E4 165-176 e
        // 215-226). DIMTAD 4 ao contrário do 1 (cad8 C1).
        let mut dv = folga + meia_cx * altura;
        if caixa {
            dv += folga; // caixa com DIMTAD e DIMJUST 3/4 não medida
        }
        match tad {
            1 | 3 => {
                nx -= ox * dv;
                ny -= oy * dv;
            }
            2 => {
                nx -= vx * dv;
                ny -= vy * dv;
            }
            4 => {
                nx += ox * dv;
                ny += oy * dv;
            }
            _ => {}
        }
    } else if movido {
        // Altura do texto movido, medida ao longo da linha de chamada (E) a partir do meio da
        // linha de cota: DIMTOH 1 (texto horizontal): DIMEXE + DIMGAP / 2 + caixa x altura (cad8
        // D3, cad10 E1 e E3: 4,117070); DIMTOH 0 (texto alinhado): DIMEXE + 1,5 DIMGAP + caixa x
        // altura / 2 (cad10 E2: 3,464785; txt 5 4,742070; gap 0 2,527285; gap 1 4,027285; escala
        // 2 6,929570; exe 3 5,214785). A caixa é a altura da caixa do texto (2 x metade da
        // caixa). Soma mais uma caixa quando E aponta para baixo do texto alinhado lido (O girada
        // +90 graus): cad10 E3 120, 210 e 270 graus (6,671641) e E2 150 graus. Nunca menos que
        // DIMASZ (cad10 E1 asz 6: 6,0; E2 asz 4: 4,0; E7 asz 3,5).
        let mut tt = if toh != 0 {
            passa + 2.0 * meia_cx * altura + folga / 2.0
        } else {
            passa + 1.5 * folga + 2.0 * meia_cx * altura / 2.0
        };
        if ex * (-oy) + ey * ox < -1e-9 {
            tt += 2.0 * meia_cx * altura;
        }
        if tt < seta {
            tt = seta;
        }
        // DIMTMOVE 1 só desenha a chamada se o texto sobe mais que DIMASZ + DIMGAP (cad10 E7: com
        // gap 0,625 o limite fica entre 0,567 e 0,667 acima do DIMASZ com asz 2, 2,5 e 3,5 e
        // texto horizontal, e entre 0,615 e 0,715 com texto alinhado; E1 gap 1,5: sem chamada a
        // 1,033, com chamada a 2,055). A cota 49 do cad10 (E2, gap 0, 30 graus) sobe 0,027 acima
        // do DIMASZ e o AutoCAD não desenha a chamada, mas desenha na 48 (0 grau): divergência
        // conhecida.
        com_chamada = tmove == 1 && tt > seta + folga + 1e-9;
        // Sentido do texto: horizontal para o lado de E (DIMTOH 1; +X se E é vertical) ou o do
        // texto alinhado (DIMTOH 0).
        let mut k_avanco;
        if toh != 0 {
            px = if ex < -1e-9 { -1.0 } else { 1.0 };
            py = 0.0;
            k_avanco = 0.0;
        } else {
            px = cos_t;
            py = sen_t;
            // DIMTMOVE 1 com texto alinhado: a ponta da chamada avança 0,3 x a altura no sentido
            // do texto (cad10 E2).
            k_avanco = 0.3;
        }
        if tmove == 2 {
            k_avanco = 0.0;
        }
        fim = (
            meio.0 + ex * tt + px * k_avanco * tt,
            meio.1 + ey * tt + py * k_avanco * tt,
        );
        if tmove == 2 {
            // DIMTMOVE 2: o texto e o grupo 11 ficam na ponta (cad10 E2 63-88 e E3 108-126).
            nx = fim.0;
            ny = fim.1;
            ponto11 = fim;
        } else if com_chamada || o.paralelo {
            // Pouso de 2 DIMGAP, grupo 11 a 3 DIMGAP da ponta e o texto a mais meia largura; sem
            // chamada, o texto fica no grupo 11 (cad10 E1 asz 4 e 6, E2 asz 4).
            let centro_s;
            if com_chamada {
                pouso = 2.0 * folga;
                // Com recuo negativo (letra A, XMin -3) a caixa começa na origem: cad19 G2 cotas
                // 124 e 146.
                centro_s = 3.0 * folga + (larg + medidor.recuo(&texto, altura).min(0.0)) / 2.0;
            } else {
                centro_s = 3.0 * folga;
            }
            ponto11 = (fim.0 + px * 3.0 * folga, fim.1 + py * 3.0 * folga);
            nx = fim.0 + px * centro_s;
            ny = fim.1 + py * centro_s;
        } else {
            // Sem chamada e texto horizontal numa linha inclinada: fica como o texto de fora do
            // DIMTMOVE 0, com o pouso para o lado de E (cad10 E3 106, 30 graus, asz 4: pouso de 4
            // para -X). A ponta usada é a do lado contrário ao pouso (V.X x PX < 0: F2; senão F1),
            // o que deixa o caso simétrico: cad11 F1 (asz 4, manifesto 2-4 e 20-22, 30 a 60 e 300
            // a 330 graus) e F2 (asz 6, txt 3,5, manifesto 26-29 e 43-46, 30 a 75 e 285 a 330
            // graus).
            movido = false;
            // Regra do ponto Q (DIMTMOVE 1 sem chamada; decisão do projeto: portada como está).
            // Q é o ponto em que a horizontal pelo ponto do texto (`fim`) corta a reta da linha de
            // cota; a regra foi conferida contra as medidas do cad19 (G4) e do cad11.
            // - Q entre as pontas: o texto fica encostado em `fim` + PX x 3 DIMGAP e a linha de
            //   cota é desenhada inteira, sem pouso (regime 2).
            // - Q fora das pontas e `fim` a pelo menos meia_a + DIMASZ de Q: o texto vai para além
            //   da cauda do lado de F2, na altura da cauda, a meia_a dela (mais DIMASZ se Q passa
            //   da sua cauda menos de DIMASZ). Se Q cai antes do fim da cauda, Q e `fim` são
            //   empurrados ao longo da linha até Q chegar à cauda, e o texto vai junto. Linhas: a
            //   horizontal de `fim` + meia_a até Q e a reta de Q até a cauda (regime 1).
            // - Senão, o texto de fora com pouso de DIMASZ (abaixo).
            // Medido só com DIMTAD 0 e texto horizontal; o resto segue o texto de fora.
            let mut pos_q = 0.0;
            if tad == 0 && toh != 0 && vy.abs() > 1e-9 && medida > 0.0 {
                pos_q = (fim.1 - meio.1) / vy;
                qx = meio.0 + vx * pos_q;
                if pos_q.abs() <= medida / 2.0 + 1e-9 {
                    regime = 2;
                } else if (qx - fim.0).abs() >= o.meia_a + seta - 1e-9 {
                    regime = 1;
                }
            }
            if regime == 2 {
                nx = fim.0 + px * 3.0 * folga;
                ny = fim.1;
            } else if regime == 1 {
                let sinal = if pos_q > 0.0 { 1.0 } else { -1.0 };
                cauda = (
                    meio.0 + vx * sinal * (medida / 2.0 + ext),
                    meio.1 + vy * sinal * (medida / 2.0 + ext),
                );
                let alem_da_cauda = pos_q.abs() - medida / 2.0 - ext;
                hx = if qx > fim.0 { 1.0 } else { -1.0 };
                let mut avanco = o.meia_a;
                if alem_da_cauda < seta {
                    avanco += seta;
                }
                let (mut emp_x, mut emp_y) = (0.0, 0.0);
                if alem_da_cauda < 0.0 {
                    emp_x = -alem_da_cauda * sinal * vx;
                    emp_y = -alem_da_cauda * sinal * vy;
                }
                fim = (fim.0 + emp_x, fim.1 + emp_y);
                qx += emp_x;
                // O texto vai sempre para a cauda do lado de F2 (o ponto 10), andando para o lado
                // de V, mesmo com Q do lado de F1 (cad11 F1 e F2 a 345 graus).
                nx = if vx >= 0.0 {
                    f2.0 + vx * ext + avanco + emp_x
                } else {
                    f2.0 + vx * ext - avanco + emp_x
                };
                ny = f2.1 + vy * ext + emp_y;
            } else {
                fim = if lado > 0.0 && vx * px < 0.0 {
                    (f2.0 + vx * ext, f2.1 + vy * ext)
                } else {
                    (f1.0 - vx * ext, f1.1 - vy * ext)
                };
                dir_x = px;
                if tad == 0 {
                    nx = fim.0 + dir_x * (seta + o.meia_a);
                    ny = fim.1;
                } else {
                    nx = fim.0 + dir_x * o.meia_a;
                    ny = fim.1 + dist;
                }
            }
        }
    } else if o.paralelo {
        let centro_s = if lado > 0.0 {
            medida + ext + o.meia_a
        } else {
            -(ext + o.meia_a)
        };
        nx = f1.0 + vx * centro_s;
        ny = f1.1 + vy * centro_s;
        if tad != 0 {
            nx -= sen_t * dist;
            ny += cos_t * dist;
        }
    } else {
        // Texto horizontal fora da linha inclinada: pouso horizontal a partir do fim da extensão.
        fim = if lado > 0.0 {
            (f2.0 + vx * ext, f2.1 + vy * ext)
        } else {
            (f1.0 - vx * ext, f1.1 - vy * ext)
        };
        dir_x = if vx.abs() > 1e-9 {
            if vx > 0.0 { 1.0 } else { -1.0 }
        } else if vy > 0.0 {
            1.0
        } else {
            -1.0
        };
        if lado < 0.0 {
            dir_x = -dir_x;
        }
        if tad == 0 {
            nx = fim.0 + dir_x * (seta + o.meia_a);
            ny = fim.1;
        } else {
            nx = fim.0 + dir_x * o.meia_a;
            ny = fim.1 + dist;
        }
    }
    let (mut mx, mut my) = (nx, ny);
    if !c.texto_movido {
        c.ponto_texto = if movido {
            ponto3(ponto11.0, ponto11.1)
        } else {
            ponto3(nx, ny)
        };
    } else {
        mx = c.ponto_texto.x;
        my = c.ponto_texto.y;
    }
    // Texto movido à mão com DIMTMOVE 0 (alça do texto, DIMTEDIT): a linha de cota passa pelo
    // grupo 11 (quem move ajusta o ponto 10). O texto fica no grupo 11 com o mesmo afastamento da
    // linha do texto não movido (DIMTAD 1: acima, cad15 cotas 13 e 14). Com DIMTAD 0 a linha se
    // quebra no texto (cad15 cotas 5, 8, 9, 10 e 12). Texto além de uma linha de chamada: a linha
    // de cota fica inteira e se estende da linha de chamada até a borda perto do texto (DIMTAD 0,
    // cad15 cota 6) ou até a borda longe (DIMTAD 1, texto acima, cad15 cota 14). Texto em cima da
    // linha de chamada (meio dentro e borda fora) e DIMTAD 2 a 4 não foram medidos.
    let movido_na_linha = c.texto_movido && tmove == 0 && texto_dentro && !vertical;
    let mut fora_das_chamadas = false;
    if movido_na_linha {
        let desc_x = nx - (meio.0 + vx * desloc);
        let desc_y = ny - (meio.1 + vy * desloc);
        desloc = (c.ponto_texto.x - meio.0) * vx + (c.ponto_texto.y - meio.1) * vy;
        mx = c.ponto_texto.x + desc_x;
        my = c.ponto_texto.y + desc_y;
        fora_das_chamadas = desloc.abs() > medida / 2.0 + 1e-9;
        quebra = (tad == 0 || (!o.paralelo && !(tad == 2 || tad == 3)))
            && medida > 0.0
            && !suprimido
            && !fora_das_chamadas;
    }
    // Setas fora (cota curta), DIMTAD 0 e texto paralelo além de uma linha de chamada: o AutoCAD
    // não puxa a linha de cota até o texto; a cauda da seta desse lado vai até a borda do texto, e
    // o texto que cairia antes do fim da cauda normal (2 DIMASZ além da linha de chamada) é
    // encostado nesse fim, com o grupo 11 gravado lá (cad16 c10 e mais 9 pontos de DIMTEDIT
    // medidos na revisão da etapa 11: 812 -> 813,8677; 815 fica, cauda até 811,1323). DIMTAD 1 a
    // 4 e texto não paralelo nesse caso não foram medidos.
    let cauda_ate_o_texto = movido_na_linha
        && fora_das_chamadas
        && !setas_dentro
        && tad == 0
        && o.paralelo
        && medida > 0.0
        && !suprimido;
    if cauda_ate_o_texto {
        let mut encosto = medida / 2.0 + 2.0 * seta + o.meia;
        if desloc < 0.0 {
            encosto = -encosto;
        }
        if desloc.abs() < encosto.abs() {
            mx += vx * (encosto - desloc);
            my += vy * (encosto - desloc);
            c.ponto_texto = Vetor3D::novo(
                c.ponto_texto.x + vx * (encosto - desloc),
                c.ponto_texto.y + vy * (encosto - desloc),
                c.ponto_texto.z,
            );
            desloc = encosto;
        }
    }

    // Linha de cota.
    let meia = o.meia;
    let ponto_na_linha = |d: f64| (meio.0 + vx * d, meio.1 + vy * d);
    if texto_dentro {
        // DIMTOFL 1 com DIMSOXD 1 e texto dentro: DIMTOFL vence e a linha é desenhada, inteira
        // quando o texto cobre o vão (cad10 E6 tofl1-so1).
        if setas_dentro || tofl != 0 {
            if quebra {
                if -medida / 2.0 + corte1 < desloc - meia - 1e-9 {
                    let a = ponto_na_linha(-medida / 2.0 + corte1);
                    let b = ponto_na_linha(desloc - meia);
                    s.linha(a.0, a.1, b.0, b.1);
                }
                if desloc + meia < medida / 2.0 - corte2 - 1e-9 {
                    let a = ponto_na_linha(desloc + meia);
                    let b = ponto_na_linha(medida / 2.0 - corte2);
                    s.linha(a.0, a.1, b.0, b.1);
                }
                if -medida / 2.0 + corte1 >= desloc - meia - 1e-9
                    && desloc + meia >= medida / 2.0 - corte2 - 1e-9
                    && medida - corte1 - corte2 > 1e-9
                {
                    s.linha(
                        f1.0 + vx * corte1,
                        f1.1 + vy * corte1,
                        f2.0 - vx * corte2,
                        f2.1 - vy * corte2,
                    );
                }
            } else if medida - corte1 - corte2 > 1e-9 {
                s.linha(
                    f1.0 + vx * corte1,
                    f1.1 + vy * corte1,
                    f2.0 - vx * corte2,
                    f2.1 - vy * corte2,
                );
            }
        }
        if fora_das_chamadas && !cauda_ate_o_texto {
            // Extensão da linha de cota até o texto movido além da linha de chamada (cad15 cotas
            // 6 e 14).
            if desloc > 0.0 {
                let b = if tad == 0 {
                    ponto_na_linha(desloc - meia)
                } else {
                    ponto_na_linha(desloc + meia)
                };
                s.linha(f2.0, f2.1, b.0, b.1);
            } else {
                let b = if tad == 0 {
                    ponto_na_linha(desloc + meia)
                } else {
                    ponto_na_linha(desloc - meia)
                };
                s.linha(f1.0, f1.1, b.0, b.1);
            }
        }
    } else {
        if setas_dentro {
            if medida - corte1 - corte2 > 1e-9 {
                s.linha(
                    f1.0 + vx * corte1,
                    f1.1 + vy * corte1,
                    f2.0 - vx * corte2,
                    f2.1 - vy * corte2,
                );
            }
        } else if tofl != 0 || com_chamada || regime == 2 {
            s.linha(f1.0, f1.1, f2.0, f2.1);
        }
        if movido {
            if com_chamada {
                s.linha(meio.0, meio.1, fim.0, fim.1);
                if pouso > 1e-9 {
                    s.linha(fim.0, fim.1, fim.0 + px * pouso, fim.1 + py * pouso);
                }
            }
        } else if vertical {
            // DIMJUST 3 e 4: só a linha de cota (acima) e as caudas das setas de fora (abaixo).
        } else if o.paralelo && tad != 0 {
            // Linha sob o texto: da base da seta de fora (ou do pé, se a seta está dentro) até o
            // fim do texto + DIMGAP.
            if lado > 0.0 {
                let ini_s = if setas_dentro { medida } else { medida + seta };
                let fim_s = medida + ext + larg + 2.0 * folga;
                s.linha(
                    f1.0 + vx * ini_s,
                    f1.1 + vy * ini_s,
                    f1.0 + vx * fim_s,
                    f1.1 + vy * fim_s,
                );
            } else {
                let ini_s = if setas_dentro { 0.0 } else { -seta };
                let fim_s = ext + larg + 2.0 * folga;
                s.linha(
                    f1.0 + vx * ini_s,
                    f1.1 + vy * ini_s,
                    f1.0 - vx * fim_s,
                    f1.1 - vy * fim_s,
                );
            }
        } else {
            if setas_dentro {
                if lado > 0.0 {
                    s.linha(f2.0, f2.1, f2.0 + vx * seta, f2.1 + vy * seta);
                } else {
                    s.linha(f1.0, f1.1, f1.0 - vx * seta, f1.1 - vy * seta);
                }
            }
            if regime == 1 {
                // Horizontal da borda do texto (se ficasse em `fim`) até Q e a reta de Q até a
                // cauda.
                s.linha(fim.0 + hx * o.meia_a, fim.1, qx, fim.1);
                if (qx - cauda.0).hypot(fim.1 - cauda.1) > 1e-9 {
                    s.linha(qx, fim.1, cauda.0, cauda.1);
                }
            } else if regime == 0 && !o.paralelo {
                if tad == 0 {
                    s.linha(fim.0, fim.1, fim.0 + dir_x * seta, fim.1);
                } else {
                    s.linha(fim.0, fim.1, fim.0 + dir_x * (folga + larg), fim.1);
                }
            }
        }
    }

    // Setas. DIMSOXD 1 suprime as setas (e as caudas) quando elas ficariam fora e o texto está
    // dentro (cad8 B1; cad10 E6 so1-tix0 a 30 graus, manifesto 277-280, 289-292, 301-304 e
    // 313-316) ou na linha de chamada com DIMJUST 3 e 4 (cad11 F3, manifesto 48-71: vão 4 e 6 só
    // com as duas linhas de chamada e o texto; vão 13 com setas dentro).
    if medida > 0.0 && !(soxd != 0 && (texto_dentro || vertical) && !setas_dentro) {
        if setas_dentro {
            s.seta(doc, &nome_seta1, f1, -vx, -vy, seta);
            s.seta(doc, &nome_seta2, f2, vx, vy, seta);
        } else {
            s.seta(doc, &nome_seta1, f1, vx, vy, seta);
            s.seta(doc, &nome_seta2, f2, -vx, -vy, seta);
            // Cauda de cada seta de fora (a do lado do texto, sob a linha de DIMTAD <> 0, já
            // está na linha longa).
            if cauda_ate_o_texto && desloc > 0.0 {
                let b = ponto_na_linha(desloc - meia);
                s.linha(f2.0 + vx * seta, f2.1 + vy * seta, b.0, b.1);
            } else if texto_dentro || movido || lado < 0.0 || !(o.paralelo && tad != 0) {
                s.linha(
                    f2.0 + vx * seta,
                    f2.1 + vy * seta,
                    f2.0 + vx * 2.0 * seta,
                    f2.1 + vy * 2.0 * seta,
                );
            }
            if cauda_ate_o_texto && desloc < 0.0 {
                let b = ponto_na_linha(desloc + meia);
                s.linha(f1.0 - vx * seta, f1.1 - vy * seta, b.0, b.1);
            } else if texto_dentro || movido || lado > 0.0 || !(o.paralelo && tad != 0) {
                s.linha(
                    f1.0 - vx * seta,
                    f1.1 - vy * seta,
                    f1.0 - vx * 2.0 * seta,
                    f1.1 - vy * 2.0 * seta,
                );
            }
        }
    }
    if caixa && !suprimido {
        // DIMGAP negativo: caixa em volta do texto (base, direita, topo, esquerda).
        let (ca, sa) = (cos_t, sen_t);
        let (ma, mb) = (o.meia_a, o.meia_b);
        let canto = |a: f64, b: f64| (mx + a * ca - b * sa, my + a * sa + b * ca);
        let (c1, c2, c3, c4) = (
            canto(-ma, -mb),
            canto(ma, -mb),
            canto(ma, mb),
            canto(-ma, mb),
        );
        s.linha(c1.0, c1.1, c2.0, c2.1);
        s.linha(c2.0, c2.1, c3.0, c3.1);
        s.linha(c3.0, c3.1, c4.0, c4.1);
        s.linha(c4.0, c4.1, c1.0, c1.1);
    }

    c.anexo = 5;
    if !suprimido {
        let estilo = estilo_da_cota(doc, c)
            .map(|e| e.estilo_texto.clone())
            .filter(|n| !n.is_empty() && doc.estilo_texto(n).is_some())
            .unwrap_or_else(|| "Standard".to_owned());
        s.por(Forma2D::TextoMultilinha(TextoMultilinha {
            posicao: ponto3(mx, my),
            altura,
            anexo: 5,
            rotacao: o.ang_texto,
            valor: texto,
            estilo,
            ..TextoMultilinha::default()
        }));
    }

    s.ponto(c.ponto13);
    s.ponto(c.ponto14);
    s.ponto(c.ponto_definicao);
    s
}

// ---------------------------------------------------------------------------------------
// Ganchos
// ---------------------------------------------------------------------------------------

/// Os ganchos reais do CAD 2D (etapa 2): redesenham as cotas linear e alinhada, geram o bloco
/// `*D` da cota que não tem e criam os blocos de seta do AutoCAD que faltam. A regra por posição
/// (`ligacao_por_posicao`, etapa 3C) é a da edição: [`crate::edicao::ligacao_da_posicao`].
///
/// Passe a `gravar_dxf_com(&doc, &GanchosCotas::default())` (ou use [`gravar_dxf_com_cotas`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct GanchosCotas {
    /// Como medir o texto (ver [`ModoDeMedida`]); o padrão reproduz o AutoCAD.
    pub modo: ModoDeMedida,
}

impl GanchosCotas {
    pub fn novo() -> Self {
        Self::default()
    }

    fn com_cota(
        &self,
        documento: &mut Documento2D,
        id: Id<Entidade2D>,
        refazer: bool,
    ) -> Result<BlocoGerado, ErroCota> {
        let mut c = cota_por_id(documento, id)
            .cloned()
            .ok_or(ErroCota::CotaNaoEncontrada)?;
        let r = if refazer {
            redesenhar_bloco_cota_no_modo(documento, &mut c, self.modo)
        } else {
            gerar_bloco_cota_no_modo(documento, &mut c, self.modo)
        }?;
        if let Some(destino) = cota_por_id_mut(documento, id) {
            *destino = c;
        }
        Ok(r)
    }

    /// Como [`GanchosCotas::com_cota`] (sempre refazendo), mas achando a cota pelo índice e
    /// mantendo em dia o lote (posição dos blocos, uso de cada bloco `*D`).
    fn refazer_no_lote(
        &self,
        documento: &mut Documento2D,
        id: Id<Entidade2D>,
        lote: &mut LoteDeCotas,
    ) -> Result<BlocoGerado, ErroCota> {
        // A posição da cota pode ter ficado velha (cota dentro de um bloco `*D` que um redesenho
        // anterior trocou): refaz o índice uma vez e tenta de novo.
        if lote.indice.cota(documento, id).is_none() {
            lote.indice.reconstruir(documento);
        }
        let mut c = lote
            .indice
            .cota(documento, id)
            .cloned()
            .ok_or(ErroCota::CotaNaoEncontrada)?;
        let nome_antes = c.nome_bloco.clone();
        let r = redesenhar_bloco_cota_em_lote(documento, &mut c, self.modo, Some(&mut *lote))?;
        if c.nome_bloco != nome_antes {
            lote.usos.tirar(&nome_antes);
            lote.usos.somar(&c.nome_bloco);
        }
        if let Some(destino) = lote.indice.cota_mut(documento, id) {
            *destino = c;
        }
        Ok(r)
    }
}

/// O resultado do desenho de uma cota como os ganchos o devolvem: se deu certo e o que o desenho
/// avisou (a cota que ganhou bloco próprio porque o dela era dividido, a seta que virou a cheia).
fn resultado_do_gancho(r: Result<BlocoGerado, ErroCota>) -> ResultadoDoGancho {
    match r {
        Ok(b) => ResultadoDoGancho {
            feito: true,
            avisos: b.avisos,
        },
        Err(_) => ResultadoDoGancho::default(),
    }
}

impl Ganchos for GanchosCotas {
    fn redesenha_cotas(&self) -> bool {
        true
    }

    fn redesenhar_cota(&self, documento: &mut Documento2D, cota: Id<Entidade2D>) -> bool {
        self.redesenhar_cota_avisando(documento, cota).feito
    }

    fn redesenhar_cota_avisando(
        &self,
        documento: &mut Documento2D,
        cota: Id<Entidade2D>,
    ) -> ResultadoDoGancho {
        resultado_do_gancho(self.com_cota(documento, cota, true))
    }

    fn redesenhar_cotas_avisando(
        &self,
        documento: &mut Documento2D,
        cotas: &[Id<Entidade2D>],
    ) -> Vec<ResultadoDoGancho> {
        // Um índice e uma contagem de usos para o lote todo: o resultado é o de refazer cada
        // cota sozinha, mas sem varrer o documento inteiro a cada uma.
        let mut lote = LoteDeCotas::novo(documento);
        cotas
            .iter()
            .map(|&id| resultado_do_gancho(self.refazer_no_lote(documento, id, &mut lote)))
            .collect()
    }

    fn gerar_bloco_cota(&self, documento: &mut Documento2D, cota: Id<Entidade2D>) -> bool {
        self.gerar_bloco_cota_avisando(documento, cota).feito
    }

    fn gerar_bloco_cota_avisando(
        &self,
        documento: &mut Documento2D,
        cota: Id<Entidade2D>,
    ) -> ResultadoDoGancho {
        resultado_do_gancho(self.com_cota(documento, cota, false))
    }

    fn garantir_bloco_de_seta(&self, documento: &mut Documento2D, nome: &str) -> bool {
        garantir_bloco_de_seta(documento, nome)
    }

    fn nome_da_seta(&self, nome: &str) -> String {
        nome_da_seta(nome)
    }

    fn ligacao_por_posicao(
        &self,
        lista: &[Entidade2D],
        cota: &Cota,
        ponta: usize,
    ) -> Option<LigacaoCota> {
        crate::edicao::ligacao_da_posicao(lista, cota, ponta)
    }

    fn ligacoes_por_posicao(&self, lista: &[Entidade2D]) -> Vec<[Option<LigacaoCota>; 2]> {
        crate::edicao::ligacoes_da_posicao_em_lote(lista)
    }
}

/// Grava o documento em DXF R2000 com os ganchos das cotas: a cota sem bloco `*D` ganha o bloco,
/// a cota marcada como desatualizada é redesenhada e as setas do AutoCAD que faltam são criadas.
pub fn gravar_dxf_com_cotas(
    documento: &Documento2D,
) -> Result<crate::dxf::Gravacao, crate::dxf::ErroDxf> {
    crate::dxf::gravar_dxf_com(documento, &GanchosCotas::default())
}

/// Redesenha as cotas marcadas como desatualizadas (as mudadas pela API de
/// [`crate::documento::CotaExt`]) com os ganchos das cotas. Atalho de
/// [`crate::documento::atualizar_cotas`].
pub fn atualizar_cotas(documento: &mut Documento2D) -> crate::documento::AtualizacaoDeCotas {
    crate::documento::atualizar_cotas(documento, &GanchosCotas::default())
}
