//! Entrada de coordenadas digitadas (seção 7 da especificação de comportamento): um texto como
//! `100,50`, `@20,0`, `@50<30`, `#100,50` ou só `150` vira um ponto do desenho.
//!
//! É **pura**: não lê teclado, não tem estado e não muda o documento. A tela passa o texto
//! digitado a [`interpretar`] (que só confere a forma) e, com o último ponto e a posição do
//! cursor, a [`EntradaDeCoordenada::resolver`] (que dá o ponto). 2D apenas: não há Z, cilíndrica
//! nem esférica; um terceiro número é recusado ([`ErroDeCoordenada::TresCoordenadas`]).
//!
//! # Formas aceitas
//!
//! | Texto | Significado | Variante |
//! |---|---|---|
//! | `100,50` ou `100;50` | absoluta: X = 100, Y = 50 | [`EntradaDeCoordenada::Absoluta`] |
//! | `#100,50` | absoluta, forçada (vale também onde a entrada dinâmica seria relativa) | [`EntradaDeCoordenada::Absoluta`] |
//! | `@20,0` | relativa ao **último ponto**: soma (20, 0) | [`EntradaDeCoordenada::Relativa`] |
//! | `@50<30` | polar relativa: 50 de distância, 30 graus (anti-horário desde +X) | [`EntradaDeCoordenada::PolarRelativa`] |
//! | `50<30` ou `#50<30` | polar a partir da **origem** (0, 0) | [`EntradaDeCoordenada::PolarAbsoluta`] |
//! | `150` | distância direta: 150 na direção do cursor, a partir do último ponto | [`EntradaDeCoordenada::Distancia`] |
//!
//! Valores em **milímetros** (o que o usuário digita); [`EntradaDeCoordenada::resolver`] converte
//! para a unidade do desenho com `mm_por_unidade`. O ângulo é em graus, sempre desde o eixo X do
//! desenho (não desde o último segmento).
//!
//! # Vírgula decimal (o programa é brasileiro)
//!
//! A vírgula faz dois papéis (separar X de Y, como no AutoCAD, e marcar a casa decimal em
//! português), e `1,5` poderia ser os dois. A regra, sem adivinhar:
//!
//! 1. o **ponto** (`.`) é sempre decimal: `1.5`;
//! 2. numa **coordenada** sem ponto e vírgula (`;`), a vírgula **separa**: `1,5` é X = 1 e Y = 5,
//!    nunca 1,5. Uma só vírgula: duas ou mais (`1,5,2,5`) são recusadas como ambíguas
//!    ([`ErroDeCoordenada::Ambigua`]);
//! 3. se há **ponto e vírgula**, ele é o separador e a vírgula passa a ser decimal:
//!    `1,5;2,5` é (1,5; 2,5). Quem digita em português usa `;` entre X e Y;
//! 4. na **polar** (`@1,5<30`) e na **distância direta** com sinal explícito não há separador de
//!    coordenada: a vírgula é decimal sem ambiguidade (`@1,5<30` = 1,5 de distância). Na polar
//!    cada número só pode ter um sinal decimal (`1.5` ou `1,5`, nunca os dois);
//! 5. um número sozinho com vírgula e sem `;` é uma coordenada de dois números (regra 2): para
//!    uma distância decimal digite `1.5`. Não existe separador de milhar (`1.000,5` é recusado).
//!
//! # Limites
//!
//! Texto de mais de [`MAXIMO_DE_CARACTERES`] caracteres, número com mais de
//! [`MAXIMO_DE_DIGITOS`] dígitos, expoente (`1e3`), `NaN`, infinito e resultado que passa de
//! [`LIMITE_DE_VALOR_MM`] mm são recusados com erro tipado, nunca com pânico.

use std::fmt;

use modelo::Ponto2D;

/// Máximo de caracteres do texto digitado.
pub const MAXIMO_DE_CARACTERES: usize = 128;

/// Máximo de dígitos de um número (antes e depois da casa decimal, juntos).
pub const MAXIMO_DE_DIGITOS: usize = 30;

/// O maior valor (em mm, em módulo) que se aceita num número digitado: 1e9 mm (mil quilômetros).
/// Acima disso o número não cabe no desenho com a precisão de um `f64`.
pub const LIMITE_DE_VALOR_MM: f64 = 1e9;

/// Por que um texto não é uma coordenada, ou não deu um ponto.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroDeCoordenada {
    /// Texto vazio ou só espaços.
    Vazia,
    /// Texto maior que [`MAXIMO_DE_CARACTERES`].
    MuitoLonga { maximo: usize },
    /// Caractere que não pode aparecer numa coordenada.
    CaractereInvalido { caractere: char },
    /// Número mal formado (`1.2.3`, `-`, `.`, `1,5` com `.` junto...).
    NumeroInvalido { texto: String },
    /// Número com mais de [`MAXIMO_DE_DIGITOS`] dígitos ou acima de [`LIMITE_DE_VALOR_MM`].
    NumeroForaDoLimite { texto: String },
    /// Faltou um dos dois números (`100,`, `,50`, `@20`, `#100`).
    FaltaCoordenada,
    /// Três números ou mais (X,Y,Z): o desenho é 2D.
    TresCoordenadas,
    /// Várias vírgulas sem `;`: não dá para saber se são separadores ou decimais (`1,5,2,5`).
    Ambigua,
    /// Espaço no meio de um número ou entre dois números sem separador (`100 50`): o programa
    /// não adivinha se é `10050`, `100,50` ou um erro de digitação.
    EspacoNoNumero,
    /// `#` e `@` juntos, ou no meio do texto, ou repetidos.
    PrefixoInvalido,
    /// Polar mal formada (`@50<`, `@<30`, `@50<30<10`, `@5,0<30` com separador).
    PolarInvalida,
    /// Coordenada relativa, polar relativa ou distância direta sem um ponto anterior.
    SemPontoAnterior,
    /// Distância direta sem direção: o cursor não está em lugar nenhum ou está em cima do último
    /// ponto.
    SemDirecao,
    /// A conta deu um número que não é finito (escala da unidade absurda, por exemplo).
    ResultadoInvalido,
}

impl fmt::Display for ErroDeCoordenada {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDeCoordenada::Vazia => f.write_str("Digite uma coordenada."),
            ErroDeCoordenada::MuitoLonga { maximo } => {
                write!(
                    f,
                    "Coordenada longa demais (no máximo {maximo} caracteres)."
                )
            }
            ErroDeCoordenada::CaractereInvalido { caractere } => {
                write!(f, "Caractere inválido na coordenada: «{caractere}».")
            }
            ErroDeCoordenada::NumeroInvalido { texto } => {
                write!(f, "Número inválido na coordenada: «{texto}».")
            }
            ErroDeCoordenada::NumeroForaDoLimite { texto } => {
                write!(f, "Número grande demais na coordenada: «{texto}».")
            }
            ErroDeCoordenada::FaltaCoordenada => {
                f.write_str("Faltou um número: use X,Y (por exemplo 100,50 ou @20,0).")
            }
            ErroDeCoordenada::TresCoordenadas => {
                f.write_str("O desenho é 2D: use só X e Y, sem Z.")
            }
            ErroDeCoordenada::Ambigua => f.write_str(
                "Coordenada ambígua: com várias vírgulas, separe X de Y por ponto e vírgula \
                 (por exemplo 1,5;2,5).",
            ),
            ErroDeCoordenada::EspacoNoNumero => f.write_str(
                "Espaço no meio do número: separe X de Y com vírgula (100,50) ou apague o espaço.",
            ),
            ErroDeCoordenada::PrefixoInvalido => {
                f.write_str("Use só um prefixo no começo: # (absoluta) ou @ (relativa).")
            }
            ErroDeCoordenada::PolarInvalida => f.write_str(
                "Coordenada polar inválida: use @distância<ângulo (por exemplo @50<30).",
            ),
            ErroDeCoordenada::SemPontoAnterior => {
                f.write_str("Não há ponto anterior para a coordenada relativa.")
            }
            ErroDeCoordenada::SemDirecao => {
                f.write_str("Sem direção para a distância: aponte o cursor para o lado desejado.")
            }
            ErroDeCoordenada::ResultadoInvalido => {
                f.write_str("A coordenada não dá um ponto válido.")
            }
        }
    }
}

impl std::error::Error for ErroDeCoordenada {}

/// Uma coordenada digitada, já separada nas suas partes (em **mm**; ângulo em graus). Não
/// depende de ponto anterior nem de cursor: isso é de [`EntradaDeCoordenada::resolver`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntradaDeCoordenada {
    /// `100,50` ou `#100,50`.
    Absoluta { x: f64, y: f64 },
    /// `@20,0`.
    Relativa { dx: f64, dy: f64 },
    /// `@50<30`.
    PolarRelativa { distancia: f64, angulo: f64 },
    /// `50<30` ou `#50<30`: a partir da origem.
    PolarAbsoluta { distancia: f64, angulo: f64 },
    /// `150`: na direção do cursor.
    Distancia(f64),
}

/// O que a tela sabe na hora de resolver a coordenada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextoDeCoordenada {
    /// O último ponto marcado, na unidade do desenho.
    pub ultimo_ponto: Option<Ponto2D>,
    /// A posição do cursor, na unidade do desenho (só a distância direta usa).
    pub cursor: Option<Ponto2D>,
    /// Quantos mm tem a unidade do desenho (`exibicao::mm_por_unidade`): 1 em mm, 1000 em m.
    pub mm_por_unidade: f64,
}

impl ContextoDeCoordenada {
    /// Desenho em mm.
    pub fn em_mm(ultimo_ponto: Option<Ponto2D>, cursor: Option<Ponto2D>) -> Self {
        ContextoDeCoordenada {
            ultimo_ponto,
            cursor,
            mm_por_unidade: 1.0,
        }
    }
}

impl EntradaDeCoordenada {
    /// O ponto, na unidade do desenho. Erros: [`ErroDeCoordenada::SemPontoAnterior`] (relativa,
    /// polar relativa e distância sem último ponto), [`ErroDeCoordenada::SemDirecao`] (distância
    /// sem cursor ou com o cursor em cima do último ponto) e
    /// [`ErroDeCoordenada::ResultadoInvalido`] (`mm_por_unidade` que não é positivo e finito, ou
    /// a conta sai do intervalo finito).
    pub fn resolver(&self, contexto: &ContextoDeCoordenada) -> Result<Ponto2D, ErroDeCoordenada> {
        let k = contexto.mm_por_unidade;
        if !(k.is_finite() && k > 0.0) {
            return Err(ErroDeCoordenada::ResultadoInvalido);
        }
        let ponto = match *self {
            EntradaDeCoordenada::Absoluta { x, y } => Ponto2D::novo(x / k, y / k),
            EntradaDeCoordenada::Relativa { dx, dy } => {
                let u = contexto
                    .ultimo_ponto
                    .ok_or(ErroDeCoordenada::SemPontoAnterior)?;
                Ponto2D::novo(u.x + dx / k, u.y + dy / k)
            }
            EntradaDeCoordenada::PolarRelativa { distancia, angulo } => {
                let u = contexto
                    .ultimo_ponto
                    .ok_or(ErroDeCoordenada::SemPontoAnterior)?;
                let (s, c) = angulo.to_radians().sin_cos();
                Ponto2D::novo(u.x + distancia * c / k, u.y + distancia * s / k)
            }
            EntradaDeCoordenada::PolarAbsoluta { distancia, angulo } => {
                let (s, c) = angulo.to_radians().sin_cos();
                Ponto2D::novo(distancia * c / k, distancia * s / k)
            }
            EntradaDeCoordenada::Distancia(d) => {
                let u = contexto
                    .ultimo_ponto
                    .ok_or(ErroDeCoordenada::SemPontoAnterior)?;
                let cursor = contexto.cursor.ok_or(ErroDeCoordenada::SemDirecao)?;
                let (vx, vy) = (cursor.x - u.x, cursor.y - u.y);
                let comprimento = vx.hypot(vy);
                if !(comprimento.is_finite() && comprimento > 0.0) {
                    return Err(ErroDeCoordenada::SemDirecao);
                }
                Ponto2D::novo(
                    u.x + vx / comprimento * d / k,
                    u.y + vy / comprimento * d / k,
                )
            }
        };
        if ponto.x.is_finite() && ponto.y.is_finite() {
            Ok(ponto)
        } else {
            Err(ErroDeCoordenada::ResultadoInvalido)
        }
    }

    /// Precisa de um ponto anterior para dar um ponto?
    pub fn e_relativa(&self) -> bool {
        matches!(
            self,
            EntradaDeCoordenada::Relativa { .. }
                | EntradaDeCoordenada::PolarRelativa { .. }
                | EntradaDeCoordenada::Distancia(_)
        )
    }
}

/// Lê o texto digitado. Ver o módulo para as formas aceitas e a regra da vírgula.
pub fn interpretar(texto: &str) -> Result<EntradaDeCoordenada, ErroDeCoordenada> {
    if texto.chars().count() > MAXIMO_DE_CARACTERES {
        return Err(ErroDeCoordenada::MuitoLonga {
            maximo: MAXIMO_DE_CARACTERES,
        });
    }
    let t = texto.trim();
    if t.is_empty() {
        return Err(ErroDeCoordenada::Vazia);
    }
    // Só dígitos, sinais, os separadores e os prefixos; espaços só como enfeite ao redor dos
    // separadores e prefixos (`10 , 5`, `@ 20 < 30`). Espaço no meio de um número, ou entre dois
    // números sem separador (`100 50`), é erro: não vira `10050` (revisão do PR 38, M11).
    if let Some(c) = t.chars().find(|c| {
        !(c.is_ascii_digit()
            || matches!(c, '+' | '-' | '.' | ',' | ';' | '<' | '@' | '#')
            || c.is_whitespace())
    }) {
        return Err(ErroDeCoordenada::CaractereInvalido { caractere: c });
    }
    let t = sem_espacos_de_enfeite(t)?;

    let (relativa, corpo) = tirar_prefixo(&t)?;
    if corpo.is_empty() {
        return Err(ErroDeCoordenada::FaltaCoordenada);
    }

    // Polar: distância<ângulo.
    if corpo.contains('<') {
        if corpo.contains(';') {
            return Err(ErroDeCoordenada::PolarInvalida);
        }
        let mut partes = corpo.split('<');
        let (Some(d), Some(a), None) = (partes.next(), partes.next(), partes.next()) else {
            return Err(ErroDeCoordenada::PolarInvalida);
        };
        if d.is_empty() || a.is_empty() {
            return Err(ErroDeCoordenada::PolarInvalida);
        }
        // Na polar não há separador de coordenada: a vírgula é decimal.
        let distancia = numero(d, true)?;
        let angulo = numero(a, true)?;
        return Ok(match relativa {
            Prefixo::Arroba => EntradaDeCoordenada::PolarRelativa { distancia, angulo },
            Prefixo::Nenhum | Prefixo::Absoluto => {
                EntradaDeCoordenada::PolarAbsoluta { distancia, angulo }
            }
        });
    }

    // Duas coordenadas: separador `;` (e então a vírgula é decimal) ou uma só `,`.
    let (x, y) = if corpo.contains(';') {
        let partes: Vec<&str> = corpo.split(';').collect();
        if partes.len() > 2 {
            return Err(ErroDeCoordenada::TresCoordenadas);
        }
        par(partes[0], partes.get(1).copied().unwrap_or(""), true)?
    } else {
        match corpo.matches(',').count() {
            0 => {
                // Um número só.
                return match relativa {
                    Prefixo::Nenhum => Ok(EntradaDeCoordenada::Distancia(numero(corpo, false)?)),
                    Prefixo::Arroba | Prefixo::Absoluto => Err(ErroDeCoordenada::FaltaCoordenada),
                };
            }
            1 => {
                let (a, b) = corpo.split_once(',').unwrap_or((corpo, ""));
                par(a, b, false)?
            }
            2 => return Err(ErroDeCoordenada::TresCoordenadas),
            _ => return Err(ErroDeCoordenada::Ambigua),
        }
    };
    Ok(match relativa {
        Prefixo::Arroba => EntradaDeCoordenada::Relativa { dx: x, dy: y },
        Prefixo::Nenhum | Prefixo::Absoluto => EntradaDeCoordenada::Absoluta { x, y },
    })
}

/// Tira os espaços que só enfeitam (nas bordas, e junto de `,` `;` `<` `@` `#`). Um espaço que
/// fica entre dois pedaços de número (dígito, sinal ou ponto dos dois lados) é
/// [`ErroDeCoordenada::EspacoNoNumero`]. `t` já vem sem espaços nas bordas.
fn sem_espacos_de_enfeite(t: &str) -> Result<String, ErroDeCoordenada> {
    let separador = |c: char| matches!(c, ',' | ';' | '<' | '@' | '#');
    let cs: Vec<char> = t.chars().collect();
    let mut saida = String::with_capacity(t.len());
    for (k, &c) in cs.iter().enumerate() {
        if !c.is_whitespace() {
            saida.push(c);
            continue;
        }
        let antes = cs[..k].iter().rev().find(|x| !x.is_whitespace());
        let depois = cs[k + 1..].iter().find(|x| !x.is_whitespace());
        match (antes, depois) {
            (Some(a), Some(d)) if !separador(*a) && !separador(*d) => {
                return Err(ErroDeCoordenada::EspacoNoNumero);
            }
            _ => {}
        }
    }
    Ok(saida)
}

/// Os dois números de uma coordenada. `decimal_virgula`: a vírgula é decimal (houve `;`).
fn par(a: &str, b: &str, decimal_virgula: bool) -> Result<(f64, f64), ErroDeCoordenada> {
    if a.is_empty() || b.is_empty() {
        return Err(ErroDeCoordenada::FaltaCoordenada);
    }
    Ok((numero(a, decimal_virgula)?, numero(b, decimal_virgula)?))
}

#[derive(Clone, Copy, PartialEq)]
enum Prefixo {
    Nenhum,
    Arroba,
    Absoluto,
}

/// Tira o `@` ou o `#` do começo. Os dois, repetidos ou fora do começo, são recusados.
fn tirar_prefixo(t: &str) -> Result<(Prefixo, &str), ErroDeCoordenada> {
    let (prefixo, resto) = if let Some(r) = t.strip_prefix('@') {
        (Prefixo::Arroba, r)
    } else if let Some(r) = t.strip_prefix('#') {
        (Prefixo::Absoluto, r)
    } else {
        (Prefixo::Nenhum, t)
    };
    if resto.contains('@') || resto.contains('#') {
        return Err(ErroDeCoordenada::PrefixoInvalido);
    }
    Ok((prefixo, resto))
}

/// Um número: sinal opcional, dígitos e **um** sinal decimal. `virgula_decimal`: aceita `,` como
/// decimal (além do `.`), mas nunca os dois no mesmo número.
fn numero(texto: &str, virgula_decimal: bool) -> Result<f64, ErroDeCoordenada> {
    let invalido = || ErroDeCoordenada::NumeroInvalido {
        texto: texto.to_owned(),
    };
    let sem_sinal = texto
        .strip_prefix('+')
        .or_else(|| texto.strip_prefix('-'))
        .unwrap_or(texto);
    let negativo = texto.starts_with('-');
    if sem_sinal.is_empty() {
        return Err(invalido());
    }
    let mut normal = String::with_capacity(sem_sinal.len());
    let (mut pontos, mut virgulas, mut digitos) = (0, 0, 0);
    for c in sem_sinal.chars() {
        match c {
            '0'..='9' => {
                digitos += 1;
                normal.push(c);
            }
            '.' => {
                pontos += 1;
                normal.push('.');
            }
            ',' if virgula_decimal => {
                virgulas += 1;
                normal.push('.');
            }
            _ => return Err(invalido()),
        }
    }
    if digitos == 0 || pontos + virgulas > 1 {
        return Err(invalido());
    }
    if digitos > MAXIMO_DE_DIGITOS {
        return Err(ErroDeCoordenada::NumeroForaDoLimite {
            texto: texto.chars().take(16).collect::<String>() + "…",
        });
    }
    let v: f64 = normal.parse().map_err(|_| invalido())?;
    let v = if negativo { -v } else { v };
    if !v.is_finite() || v.abs() > LIMITE_DE_VALOR_MM {
        return Err(ErroDeCoordenada::NumeroForaDoLimite {
            texto: texto.to_owned(),
        });
    }
    Ok(v)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ok(t: &str) -> EntradaDeCoordenada {
        interpretar(t).unwrap_or_else(|e| panic!("{t:?} deveria valer: {e}"))
    }

    fn erro(t: &str) -> ErroDeCoordenada {
        interpretar(t).expect_err(&format!("{t:?} deveria ser recusada"))
    }

    #[test]
    fn as_formas_da_especificacao() {
        assert_eq!(
            ok("100,50"),
            EntradaDeCoordenada::Absoluta { x: 100.0, y: 50.0 }
        );
        assert_eq!(
            ok("@20,0"),
            EntradaDeCoordenada::Relativa { dx: 20.0, dy: 0.0 }
        );
        assert_eq!(
            ok("@50<30"),
            EntradaDeCoordenada::PolarRelativa {
                distancia: 50.0,
                angulo: 30.0
            }
        );
        assert_eq!(
            ok("#100,50"),
            EntradaDeCoordenada::Absoluta { x: 100.0, y: 50.0 }
        );
        assert_eq!(ok("150"), EntradaDeCoordenada::Distancia(150.0));
        assert_eq!(
            ok("50<30"),
            EntradaDeCoordenada::PolarAbsoluta {
                distancia: 50.0,
                angulo: 30.0
            }
        );
        assert_eq!(
            ok("#50<30"),
            EntradaDeCoordenada::PolarAbsoluta {
                distancia: 50.0,
                angulo: 30.0
            }
        );
    }

    #[test]
    fn regra_da_virgula() {
        // Uma vírgula sem `;` separa.
        assert_eq!(ok("1,5"), EntradaDeCoordenada::Absoluta { x: 1.0, y: 5.0 });
        // Com `;` a vírgula é decimal.
        assert_eq!(
            ok("1,5;2,5"),
            EntradaDeCoordenada::Absoluta { x: 1.5, y: 2.5 }
        );
        assert_eq!(
            ok("@1,5;-2,5"),
            EntradaDeCoordenada::Relativa { dx: 1.5, dy: -2.5 }
        );
        // O ponto é sempre decimal.
        assert_eq!(
            ok("1.5,2.5"),
            EntradaDeCoordenada::Absoluta { x: 1.5, y: 2.5 }
        );
        assert_eq!(ok("1.5"), EntradaDeCoordenada::Distancia(1.5));
        // Na polar a vírgula é decimal.
        assert_eq!(
            ok("@1,5<30,5"),
            EntradaDeCoordenada::PolarRelativa {
                distancia: 1.5,
                angulo: 30.5
            }
        );
        // Várias vírgulas sem `;`: ambígua (ou três coordenadas).
        assert_eq!(erro("1,5,2,5"), ErroDeCoordenada::Ambigua);
        assert_eq!(erro("1,2,3"), ErroDeCoordenada::TresCoordenadas);
        // Os dois sinais decimais no mesmo número, e milhar.
        assert!(matches!(
            erro("1.000,5;2"),
            ErroDeCoordenada::NumeroInvalido { .. }
        ));
        assert!(matches!(
            erro("@1.5,5<30"),
            ErroDeCoordenada::NumeroInvalido { .. }
        ));
    }

    /// Revisão do PR 38, M11: espaço entre dígitos não junta os números (`100 50` não é 10050).
    #[test]
    fn espaco_entre_digitos_e_erro_e_nao_outro_numero() {
        for t in [
            "100 50", "12 34", "1 000", "@10 0", "5 0<30", "50<3 0", "1.5 2", "10 ;5 0", "- 5",
        ] {
            assert_eq!(erro(t), ErroDeCoordenada::EspacoNoNumero, "{t:?}");
        }
        // O que continua valendo: espaço de enfeite nas bordas e junto dos separadores e prefixos.
        assert_eq!(
            ok("100 , 50"),
            EntradaDeCoordenada::Absoluta { x: 100.0, y: 50.0 }
        );
        assert_eq!(
            ok("100 ;50"),
            EntradaDeCoordenada::Absoluta { x: 100.0, y: 50.0 }
        );
        assert_eq!(
            ok("  100,50  "),
            EntradaDeCoordenada::Absoluta { x: 100.0, y: 50.0 }
        );
        assert_eq!(
            ok("# 100,50"),
            EntradaDeCoordenada::Absoluta { x: 100.0, y: 50.0 }
        );
        assert_eq!(
            ok("@ 50 < 30"),
            EntradaDeCoordenada::PolarRelativa {
                distancia: 50.0,
                angulo: 30.0
            }
        );
        assert_eq!(ok("\t12\u{a0}"), EntradaDeCoordenada::Distancia(12.0));
        // A mensagem diz o que fazer.
        assert!(
            ErroDeCoordenada::EspacoNoNumero
                .to_string()
                .contains("100,50")
        );
    }

    #[test]
    fn sinais_e_espacos() {
        assert_eq!(
            ok(" -10 , +20 "),
            EntradaDeCoordenada::Absoluta { x: -10.0, y: 20.0 }
        );
        assert_eq!(ok("-5"), EntradaDeCoordenada::Distancia(-5.0));
        assert_eq!(
            ok("@ -20 , 0"),
            EntradaDeCoordenada::Relativa { dx: -20.0, dy: 0.0 }
        );
        assert_eq!(
            ok("@50<-30"),
            EntradaDeCoordenada::PolarRelativa {
                distancia: 50.0,
                angulo: -30.0
            }
        );
        assert_eq!(
            ok(".5,5."),
            EntradaDeCoordenada::Absoluta { x: 0.5, y: 5.0 }
        );
    }

    #[test]
    fn erros_de_forma() {
        assert_eq!(erro(""), ErroDeCoordenada::Vazia);
        assert_eq!(erro("   "), ErroDeCoordenada::Vazia);
        assert_eq!(erro("@"), ErroDeCoordenada::FaltaCoordenada);
        assert_eq!(erro("100,"), ErroDeCoordenada::FaltaCoordenada);
        assert_eq!(erro(",50"), ErroDeCoordenada::FaltaCoordenada);
        assert_eq!(erro("@20"), ErroDeCoordenada::FaltaCoordenada);
        assert_eq!(erro("#100"), ErroDeCoordenada::FaltaCoordenada);
        assert_eq!(erro("1;2;3"), ErroDeCoordenada::TresCoordenadas);
        assert_eq!(erro("@#1,2"), ErroDeCoordenada::PrefixoInvalido);
        assert_eq!(erro("@@1,2"), ErroDeCoordenada::PrefixoInvalido);
        assert_eq!(erro("1,@2"), ErroDeCoordenada::PrefixoInvalido);
        assert_eq!(erro("@50<"), ErroDeCoordenada::PolarInvalida);
        assert_eq!(erro("@<30"), ErroDeCoordenada::PolarInvalida);
        assert_eq!(erro("@50<30<10"), ErroDeCoordenada::PolarInvalida);
        assert_eq!(erro("@5;0<30"), ErroDeCoordenada::PolarInvalida);
        assert!(matches!(erro("-"), ErroDeCoordenada::NumeroInvalido { .. }));
        assert!(matches!(erro("."), ErroDeCoordenada::NumeroInvalido { .. }));
        assert!(matches!(
            erro("1.2.3"),
            ErroDeCoordenada::NumeroInvalido { .. }
        ));
        assert!(matches!(
            erro("--1"),
            ErroDeCoordenada::NumeroInvalido { .. }
        ));
        assert!(matches!(
            erro("1-2,3"),
            ErroDeCoordenada::NumeroInvalido { .. }
        ));
    }

    #[test]
    fn hostis_nao_dao_panico_nem_numero_ruim() {
        for t in [
            "NaN",
            "nan",
            "inf",
            "-inf",
            "Infinity",
            "1e5",
            "1E5",
            "0x10",
            "١٢٣",
            "1,5\u{0}",
            "１００,５０",
            "💥",
            "@\u{202e}5,5",
        ] {
            assert!(
                matches!(erro(t), ErroDeCoordenada::CaractereInvalido { .. }),
                "{t:?}"
            );
        }
        // Dígitos demais e valores acima do limite.
        let longo = "9".repeat(MAXIMO_DE_DIGITOS + 1);
        assert!(matches!(
            erro(&format!("{longo},1")),
            ErroDeCoordenada::NumeroForaDoLimite { .. }
        ));
        assert!(matches!(
            erro("2000000000,0"),
            ErroDeCoordenada::NumeroForaDoLimite { .. }
        ));
        assert!(matches!(
            erro("@50<99999999999"),
            ErroDeCoordenada::NumeroForaDoLimite { .. }
        ));
        assert_eq!(
            ok("1000000000,0"),
            EntradaDeCoordenada::Absoluta { x: 1e9, y: 0.0 }
        );
        // Texto muito longo.
        assert_eq!(
            erro(&"1".repeat(MAXIMO_DE_CARACTERES + 1)),
            ErroDeCoordenada::MuitoLonga {
                maximo: MAXIMO_DE_CARACTERES
            }
        );
        // O limite de caracteres conta caracteres, não bytes.
        assert!(interpretar(&"é".repeat(MAXIMO_DE_CARACTERES)).is_err());
    }

    #[test]
    fn resolver_absoluta_e_polar_da_origem() {
        let c = ContextoDeCoordenada::em_mm(None, None);
        let p = ok("100,50").resolver(&c).unwrap();
        assert_eq!((p.x, p.y), (100.0, 50.0));
        let p = ok("50<90").resolver(&c).unwrap();
        assert!(p.x.abs() < 1e-9 && (p.y - 50.0).abs() < 1e-9);
        // Absoluta e polar da origem não precisam de ponto anterior.
        assert!(!ok("100,50").e_relativa() && !ok("50<30").e_relativa());
        assert!(ok("@1,2").e_relativa() && ok("5").e_relativa() && ok("@5<3").e_relativa());
    }

    #[test]
    fn resolver_relativa_polar_e_distancia() {
        let u = Some(Ponto2D::novo(10.0, 20.0));
        let c = ContextoDeCoordenada::em_mm(u, Some(Ponto2D::novo(10.0, 120.0)));
        let p = ok("@20,0").resolver(&c).unwrap();
        assert_eq!((p.x, p.y), (30.0, 20.0));
        let p = ok("@50<30").resolver(&c).unwrap();
        assert!((p.x - (10.0 + 50.0 * 30f64.to_radians().cos())).abs() < 1e-9);
        assert!((p.y - (20.0 + 25.0)).abs() < 1e-9);
        // Distância na direção do cursor (para cima).
        let p = ok("150").resolver(&c).unwrap();
        assert!((p.x - 10.0).abs() < 1e-9 && (p.y - 170.0).abs() < 1e-9);
        // Negativa: para o lado oposto.
        let p = ok("-30").resolver(&c).unwrap();
        assert!((p.y - -10.0).abs() < 1e-9);
        // Distância zero: o próprio ponto.
        let p = ok("0").resolver(&c).unwrap();
        assert_eq!((p.x, p.y), (10.0, 20.0));
    }

    #[test]
    fn resolver_convertendo_a_unidade() {
        // Desenho em metros: 1000 mm = 1 unidade.
        let c = ContextoDeCoordenada {
            ultimo_ponto: Some(Ponto2D::novo(1.0, 1.0)),
            cursor: Some(Ponto2D::novo(5.0, 1.0)),
            mm_por_unidade: 1000.0,
        };
        let p = ok("2500,500").resolver(&c).unwrap();
        assert_eq!((p.x, p.y), (2.5, 0.5));
        let p = ok("@500,0").resolver(&c).unwrap();
        assert_eq!((p.x, p.y), (1.5, 1.0));
        let p = ok("750").resolver(&c).unwrap();
        assert!((p.x - 1.75).abs() < 1e-12 && p.y == 1.0);
    }

    #[test]
    fn resolver_erros() {
        let sem = ContextoDeCoordenada::em_mm(None, Some(Ponto2D::novo(1.0, 1.0)));
        for t in ["@1,2", "@5<30", "5"] {
            assert_eq!(
                ok(t).resolver(&sem),
                Err(ErroDeCoordenada::SemPontoAnterior),
                "{t}"
            );
        }
        let u = Some(Ponto2D::novo(0.0, 0.0));
        // Sem cursor, ou cursor em cima do último ponto: sem direção.
        let c = ContextoDeCoordenada::em_mm(u, None);
        assert_eq!(ok("5").resolver(&c), Err(ErroDeCoordenada::SemDirecao));
        let c = ContextoDeCoordenada::em_mm(u, u);
        assert_eq!(ok("5").resolver(&c), Err(ErroDeCoordenada::SemDirecao));
        // Cursor com NaN.
        let c = ContextoDeCoordenada::em_mm(u, Some(Ponto2D::novo(f64::NAN, 0.0)));
        assert_eq!(ok("5").resolver(&c), Err(ErroDeCoordenada::SemDirecao));
        // Unidade absurda.
        for k in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let c = ContextoDeCoordenada {
                ultimo_ponto: u,
                cursor: u,
                mm_por_unidade: k,
            };
            assert_eq!(
                ok("1,1").resolver(&c),
                Err(ErroDeCoordenada::ResultadoInvalido)
            );
        }
        // Resultado que estoura: unidade minúscula (1e9 mm / 1e-300 não cabe num f64).
        let c = ContextoDeCoordenada {
            ultimo_ponto: u,
            cursor: None,
            mm_por_unidade: 1e-300,
        };
        assert_eq!(
            ok("1000000000,0").resolver(&c),
            Err(ErroDeCoordenada::ResultadoInvalido)
        );
    }

    #[test]
    fn mensagens_em_portugues() {
        assert!(ErroDeCoordenada::Vazia.to_string().contains("Digite"));
        assert!(ErroDeCoordenada::TresCoordenadas.to_string().contains("2D"));
        assert!(
            ErroDeCoordenada::Ambigua
                .to_string()
                .contains("ponto e vírgula")
        );
    }

    mod propriedades {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            /// Qualquer texto: nunca dá pânico, e o que vale só tem números finitos.
            #[test]
            fn texto_qualquer_nao_da_panico(t in "[0-9+\\-.,;<@# eE\\u{0}\\u{e9}]{0,40}") {
                if let Ok(e) = interpretar(&t) {
                    let numeros = match e {
                        EntradaDeCoordenada::Absoluta { x, y } => vec![x, y],
                        EntradaDeCoordenada::Relativa { dx, dy } => vec![dx, dy],
                        EntradaDeCoordenada::PolarRelativa { distancia, angulo }
                        | EntradaDeCoordenada::PolarAbsoluta { distancia, angulo } => {
                            vec![distancia, angulo]
                        }
                        EntradaDeCoordenada::Distancia(d) => vec![d],
                    };
                    for n in numeros {
                        prop_assert!(n.is_finite() && n.abs() <= LIMITE_DE_VALOR_MM);
                    }
                }
            }

            /// Escrever um par com ponto decimal e ler de volta dá o mesmo par.
            #[test]
            fn par_escrito_volta_igual(x in -1.0e6..1.0e6f64, y in -1.0e6..1.0e6f64) {
                let (x, y) = ((x * 1000.0).round() / 1000.0, (y * 1000.0).round() / 1000.0);
                for texto in [format!("{x},{y}"), format!("{x};{y}"), format!("#{x},{y}")] {
                    prop_assert_eq!(
                        interpretar(&texto),
                        Ok(EntradaDeCoordenada::Absoluta { x, y }),
                        "{}", texto
                    );
                }
                prop_assert_eq!(
                    interpretar(&format!("@{x},{y}")),
                    Ok(EntradaDeCoordenada::Relativa { dx: x, dy: y })
                );
            }

            /// Com vírgula decimal e `;`, o valor é o mesmo que com ponto.
            #[test]
            fn virgula_decimal_com_ponto_e_virgula(x in -1.0e6..1.0e6f64, y in -1.0e6..1.0e6f64) {
                let (x, y) = ((x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0);
                let com_virgula = format!("{x};{y}").replace('.', ",");
                prop_assert_eq!(
                    interpretar(&com_virgula),
                    Ok(EntradaDeCoordenada::Absoluta { x, y })
                );
            }
        }
    }
}
