//! A fonte do texto: avanço, caixa e contorno das letras, tirados da própria fonte.
//!
//! A fonte padrão do desenho é a **Liberation Sans Regular** (licença SIL OFL 1.1, ver
//! `assets/LiberationSans-OFL.txt` e `docs/fonte-liberation-sans.md`), embutida no programa e lida
//! com o `ttf-parser`. Ela entra no lugar da Arial do AutoCAD: as duas têm os mesmos avanços
//! (a Liberation Sans foi desenhada para ser compatível em medidas com a Arial), então o texto
//! ocupa o mesmo espaço. Nenhuma medida vem de tabela: o avanço, a caixa da tinta e o contorno de
//! cada letra são lidos do arquivo da fonte.
//!
//! # Unidades
//!
//! As medidas saem em **múltiplos da altura do texto** (altura 1 = `UNIDADES_POR_ALTURA` unidades da
//! fonte). Multiplique pela altura do texto para ter mm. O valor 1466 é a calibração do AutoCAD
//! para a Arial (o `TEXTBOX` de um "5" de altura 10 vai de -0,1705 a 9,8636, ou seja, -25 e 1446
//! unidades de uma fonte de 2048 por em); a Liberation Sans também tem 2048 por em.
//!
//! # Regras de medida
//!
//! 1. **Avanço**: o da fonte, mas nunca menor que o fim da tinta (`x_max`): o AutoCAD anda até o
//!    fim da tinta quando ela passa do avanço (a letra `A` da Arial: avanço 1366, fim da tinta 1369).
//! 2. **Espaço e letra sem contorno** (espaço, espaço sem quebra, caracteres de largura zero): a
//!    tinta é a do ponto final (`.`) na horizontal e vazia na vertical. É o que o AutoCAD mede
//!    para o espaço no `TEXTBOX`.
//! 3. **Letra que a fonte não tem**: vale o glifo `.notdef` da própria fonte (o quadrado de "letra
//!    desconhecida"), com o avanço e a caixa dele. Nenhuma tabela de outra fonte.
//! 4. **Os três caracteres que o AutoCAD cria ao explodir `%%c`, `%%p` e `%%d`** (`U+F8FC` a
//!    `U+F8FE`, área de uso privado) valem `Ø`, `±` e `°`.
//! 5. **Medida calibrada no AutoCAD** ([`Fonte::medidas_autocad`]): o avanço da Liberation Sans é
//!    igual ao da Arial, mas a **tinta** (`x_min`, `x_max`, `y_min`, `y_max`) não: as letras têm
//!    outro desenho (a altura das maiúsculas é 1409 contra 1466 da Arial; o `1` começa em 156
//!    contra 223). As cotas do AutoCAD dependem dessa tinta (caixa do texto, fim do texto), então,
//!    para os 26 caracteres que o AutoCAD mediu nos arquivos de referência (algarismos, `. , - + =`,
//!    `m x R L A B X`, espaço, `°`, `±`, `Ø`), as cotas usam a tinta medida no AutoCAD
//!    ([`CALIBRACAO_AUTOCAD`]); o avanço continua o da fonte. Qualquer outra letra vem só da fonte.
//!    [`ModoDeMedida`] escolhe; a diferença em números está em `docs/cad2d-rastreio.md` (Etapa 2A).
//! 6. **Fonte desconhecida ou `.shx`**: [`resolver_fonte`] devolve a fonte padrão e um aviso (caso A11
//!    da especificação de comportamento: abre com fonte substituta e avisa, não falha).

use std::sync::OnceLock;

use ttf_parser::{Face, GlyphId, OutlineBuilder};

use crate::documento::EstiloTexto;

/// Unidades da fonte (de 2048 por em) que valem a altura 1 do texto, como o AutoCAD mede.
pub const UNIDADES_POR_ALTURA: f64 = 1466.0;

/// O arquivo da fonte padrão (Liberation Sans Regular 2.1.5, SIL OFL 1.1).
static DADOS_PADRAO: &[u8] = include_bytes!("../assets/LiberationSans-Regular.ttf");

/// Nome da fonte padrão, como aparece nos avisos.
pub const NOME_DA_FONTE_PADRAO: &str = "Liberation Sans";

/// Medidas de uma letra, em múltiplos da altura do texto, a partir da origem da letra (o ponto
/// onde a pena começa) e da linha de base.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MedidasDaLetra {
    /// Quanto a pena anda (regra 1: nunca menos que `x_max`).
    pub avanco: f64,
    /// Começo da tinta, a partir da origem. Negativo quando a tinta passa para trás da origem.
    pub x_min: f64,
    /// Fim da tinta, a partir da origem.
    pub x_max: f64,
    /// Base da tinta, a partir da linha de base (negativa para letras que descem).
    pub y_min: f64,
    /// Topo da tinta.
    pub y_max: f64,
    /// A letra tem tinta (contorno)? `false` no espaço e parecidos.
    pub tem_tinta: bool,
}

impl MedidasDaLetra {
    /// Do começo da tinta ao fim do avanço: a largura que a letra ocupa quando é a primeira do
    /// texto.
    pub fn do_inicio_da_tinta_ao_fim_do_avanco(&self) -> f64 {
        self.avanco - self.x_min
    }
}

/// Um comando do contorno de uma letra, em múltiplos da altura do texto, com a origem na origem
/// da letra e o `y` para cima (linha de base em 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comando {
    Mover(f64, f64),
    Linha(f64, f64),
    /// Curva de segundo grau: ponto de controle e ponto final.
    Quadratica(f64, f64, f64, f64),
    /// Curva de terceiro grau: dois pontos de controle e ponto final.
    Cubica(f64, f64, f64, f64, f64, f64),
    Fechar,
}

/// O contorno de uma letra: uma lista de comandos de desenho.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contorno {
    pub comandos: Vec<Comando>,
}

impl Contorno {
    /// Os contornos fechados como listas de pontos, com cada curva trocada por `passos` retas
    /// (pelo menos 1). `escala` e `(dx, dy)` levam o contorno para o desenho (a escala é a altura
    /// do texto; `dx`, `dy` o ponto da origem da letra).
    pub fn poligonos(&self, passos: usize, escala: f64, dx: f64, dy: f64) -> Vec<Vec<(f64, f64)>> {
        let passos = passos.max(1);
        self.ligar(|_| passos, escala, dx, dy)
    }

    /// Os contornos fechados com cada curva em tantas retas quantas a `flecha` pede: a corda de
    /// uma curva de segundo grau dividida em `n` partes iguais se afasta dela, no máximo,
    /// `M / (4 n²)` e a de terceiro grau, `3 M / (4 n²)`, com `M` a maior diferença segunda
    /// dos pontos de controle. A flecha é medida nas mesmas unidades dos comandos (múltiplos da
    /// altura do texto) e vale para cada curva, então uma curva quase reta fica com 1 reta e só
    /// as curvas fortes ganham mais (no máximo [`MAXIMO_DE_PASSOS_POR_CURVA`]). Flecha que não é
    /// um número positivo usa 6 retas por curva.
    pub fn poligonos_com_flecha(
        &self,
        flecha: f64,
        escala: f64,
        dx: f64,
        dy: f64,
    ) -> Vec<Vec<(f64, f64)>> {
        if !(flecha > 0.0 && flecha.is_finite()) {
            return self.ligar(|_| 6, escala, dx, dy);
        }
        let por_flecha = |segunda: f64, fator: f64| -> usize {
            let n = (fator * segunda / flecha).sqrt().ceil();
            if n.is_finite() {
                (n as usize).clamp(1, MAXIMO_DE_PASSOS_POR_CURVA)
            } else {
                MAXIMO_DE_PASSOS_POR_CURVA
            }
        };
        self.ligar(
            |curva| match *curva {
                Curva::Quadratica(p0, c, p1) => por_flecha(
                    distancia((p0.0 - 2.0 * c.0 + p1.0, p0.1 - 2.0 * c.1 + p1.1)),
                    0.25,
                ),
                Curva::Cubica(p0, c1, c2, p1) => {
                    let a = (p0.0 - 2.0 * c1.0 + c2.0, p0.1 - 2.0 * c1.1 + c2.1);
                    let b = (c1.0 - 2.0 * c2.0 + p1.0, c1.1 - 2.0 * c2.1 + p1.1);
                    por_flecha(distancia(a).max(distancia(b)), 0.75)
                }
            },
            escala,
            dx,
            dy,
        )
    }

    /// Percorre os comandos; `passos` diz em quantas retas cada curva é ligada.
    fn ligar(
        &self,
        passos: impl Fn(&Curva) -> usize,
        escala: f64,
        dx: f64,
        dy: f64,
    ) -> Vec<Vec<(f64, f64)>> {
        let mut saida: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut atual: Vec<(f64, f64)> = Vec::new();
        let mut ultimo = (0.0, 0.0);
        let p = |x: f64, y: f64| (dx + x * escala, dy + y * escala);
        for c in &self.comandos {
            match *c {
                Comando::Mover(x, y) => {
                    if atual.len() > 1 {
                        saida.push(std::mem::take(&mut atual));
                    }
                    atual.clear();
                    atual.push(p(x, y));
                    ultimo = (x, y);
                }
                Comando::Linha(x, y) => {
                    atual.push(p(x, y));
                    ultimo = (x, y);
                }
                Comando::Quadratica(cx, cy, x, y) => {
                    let n = passos(&Curva::Quadratica(ultimo, (cx, cy), (x, y))).max(1);
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        let u = 1.0 - t;
                        atual.push(p(
                            u * u * ultimo.0 + 2.0 * u * t * cx + t * t * x,
                            u * u * ultimo.1 + 2.0 * u * t * cy + t * t * y,
                        ));
                    }
                    ultimo = (x, y);
                }
                Comando::Cubica(c1x, c1y, c2x, c2y, x, y) => {
                    let n = passos(&Curva::Cubica(ultimo, (c1x, c1y), (c2x, c2y), (x, y))).max(1);
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        let u = 1.0 - t;
                        atual.push(p(
                            u * u * u * ultimo.0
                                + 3.0 * u * u * t * c1x
                                + 3.0 * u * t * t * c2x
                                + t * t * t * x,
                            u * u * u * ultimo.1
                                + 3.0 * u * u * t * c1y
                                + 3.0 * u * t * t * c2y
                                + t * t * t * y,
                        ));
                    }
                    ultimo = (x, y);
                }
                Comando::Fechar => {
                    if atual.len() > 1 {
                        saida.push(std::mem::take(&mut atual));
                    }
                    atual.clear();
                }
            }
        }
        if atual.len() > 1 {
            saida.push(atual);
        }
        saida
    }
}

/// Máximo de retas por curva de uma letra ([`Contorno::poligonos_com_flecha`]).
pub const MAXIMO_DE_PASSOS_POR_CURVA: usize = 32;

/// Uma curva do contorno com os pontos de controle, para escolher em quantas retas ligá-la.
enum Curva {
    Quadratica((f64, f64), (f64, f64), (f64, f64)),
    Cubica((f64, f64), (f64, f64), (f64, f64), (f64, f64)),
}

fn distancia(v: (f64, f64)) -> f64 {
    v.0.hypot(v.1)
}

/// Como as cotas medem o texto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModoDeMedida {
    /// Tinta calibrada no AutoCAD para os 26 caracteres medidos, o resto da fonte (regra 5).
    /// É o que faz as cotas saírem iguais às do AutoCAD.
    #[default]
    CalibradoNoAutoCad,
    /// Tudo da própria Liberation Sans, sem calibração.
    SoDaFonte,
}

/// Tinta medida no AutoCAD 2020 (arquivos de referência `cad7`, `cad18` e as larguras da etapa
/// 4 do original): caractere e `[avanço, x_min, x_max, y_min, y_max]` em unidades da fonte
/// (de 2048 por em; altura do texto = 1466). O avanço aqui é o que o AutoCAD usou (o `A` anda
/// até o fim da tinta, 1369); [`Fonte::medidas_autocad`] confere que ele é o da fonte (regra 1).
/// O espaço tem a tinta do ponto (regra 2).
pub const CALIBRACAO_AUTOCAD: [(char, [i16; 5]); 26] = [
    ('0', [1139, 85, 1041, -25, 1472]),
    ('1', [1139, 223, 763, 0, 1472]),
    ('2', [1139, 60, 1031, 0, 1472]),
    ('3', [1139, 86, 1046, -26, 1472]),
    ('4', [1139, 26, 1040, 0, 1466]),
    ('5', [1139, 85, 1057, -25, 1446]),
    ('6', [1139, 77, 1045, -25, 1472]),
    ('7', [1139, 97, 1046, 0, 1447]),
    ('8', [1139, 83, 1049, -25, 1472]),
    ('9', [1139, 85, 1049, -25, 1472]),
    ('.', [569, 186, 391, 0, 205]),
    (',', [569, 170, 387, -290, 205]),
    ('-', [682, 65, 618, 440, 621]),
    ('+', [1196, 114, 1082, 237, 1206]),
    ('=', [1196, 114, 1082, 417, 1030]),
    ('m', [1706, 135, 1574, 0, 1086]),
    ('x', [1024, 15, 1009, 0, 1062]),
    ('R', [1479, 161, 1453, 0, 1466]),
    ('L', [1139, 150, 1066, 0, 1466]),
    (' ', [569, 186, 391, 0, 0]),
    ('A', [1369, -3, 1369, 0, 1466]),
    ('B', [1366, 150, 1257, 0, 1466]),
    ('X', [1366, 9, 1353, 0, 1466]),
    ('\u{00B0}', [819, 128, 683, 936, 1491]),
    ('\u{00B1}', [1124, 78, 1046, 0, 1229]),
    ('\u{00D8}', [1593, 83, 1517, -59, 1520]),
];

/// Uma fonte carregada.
pub struct Fonte {
    nome: &'static str,
    face: Option<Face<'static>>,
}

impl std::fmt::Debug for Fonte {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonte")
            .field("nome", &self.nome)
            .field("carregada", &self.face.is_some())
            .finish()
    }
}

/// Medidas de reserva se o arquivo embutido não abrir (nunca acontece: o teste `abre_a_fonte`
/// confere), para a função de medida não precisar de `Result`.
const RESERVA: MedidasDaLetra = MedidasDaLetra {
    avanco: 0.5,
    x_min: 0.0,
    x_max: 0.5,
    y_min: 0.0,
    y_max: 0.7,
    tem_tinta: true,
};

impl Fonte {
    /// A fonte padrão do desenho: Liberation Sans Regular.
    pub fn padrao() -> &'static Fonte {
        static PADRAO: OnceLock<Fonte> = OnceLock::new();
        PADRAO.get_or_init(|| Fonte {
            nome: NOME_DA_FONTE_PADRAO,
            face: Face::parse(DADOS_PADRAO, 0).ok(),
        })
    }

    pub fn nome(&self) -> &str {
        self.nome
    }

    /// O arquivo da fonte abriu? (sempre `true` para a padrão)
    pub fn carregada(&self) -> bool {
        self.face.is_some()
    }

    /// Unidades por em da fonte (2048 na Liberation Sans).
    pub fn unidades_por_em(&self) -> u16 {
        self.face.as_ref().map_or(2048, Face::units_per_em)
    }

    /// A letra que vale para `c` (regra 4: os três caracteres de uso privado do AutoCAD).
    fn letra_efetiva(c: char) -> char {
        match c {
            '\u{F8FC}' => 'Ø',
            '\u{F8FD}' => '±',
            '\u{F8FE}' => '°',
            outro => outro,
        }
    }

    /// O glifo da letra; `.notdef` (glifo 0) se a fonte não a tem (regra 3).
    fn glifo(face: &Face<'_>, c: char) -> GlyphId {
        face.glyph_index(Self::letra_efetiva(c))
            .unwrap_or(GlyphId(0))
    }

    /// Se a fonte tem a letra (sem contar o `.notdef`).
    pub fn tem_a_letra(&self, c: char) -> bool {
        self.face
            .as_ref()
            .is_some_and(|f| f.glyph_index(Self::letra_efetiva(c)).is_some())
    }

    /// As medidas da letra em múltiplos da altura do texto (ver as regras no topo do módulo).
    pub fn medidas(&self, c: char) -> MedidasDaLetra {
        let Some(face) = self.face.as_ref() else {
            return RESERVA;
        };
        let u = UNIDADES_POR_ALTURA;
        let g = Self::glifo(face, c);
        let avanco_fonte = f64::from(face.glyph_hor_advance(g).unwrap_or(0));
        match face.glyph_bounding_box(g) {
            Some(r) => {
                let x_min = f64::from(r.x_min);
                let x_max = f64::from(r.x_max);
                MedidasDaLetra {
                    avanco: avanco_fonte.max(x_max) / u,
                    x_min: x_min / u,
                    x_max: x_max / u,
                    y_min: f64::from(r.y_min) / u,
                    y_max: f64::from(r.y_max) / u,
                    tem_tinta: true,
                }
            }
            None => {
                // Regra 2: sem contorno, a tinta é a do ponto final.
                let (x_min, x_max) = Self::glifo_do_ponto(face);
                MedidasDaLetra {
                    avanco: avanco_fonte / u,
                    x_min: x_min / u,
                    x_max: x_max / u,
                    y_min: 0.0,
                    y_max: 0.0,
                    tem_tinta: false,
                }
            }
        }
    }

    /// As medidas como as cotas as usam (ver [`ModoDeMedida`]): para os caracteres de
    /// [`CALIBRACAO_AUTOCAD`] a tinta medida no AutoCAD (e o avanço da fonte, no mínimo até o fim
    /// da tinta); os outros, [`Fonte::medidas`].
    pub fn medidas_autocad(&self, c: char) -> MedidasDaLetra {
        let letra = Self::letra_efetiva(c);
        let Some((_, t)) = CALIBRACAO_AUTOCAD.iter().find(|(k, _)| *k == letra) else {
            return self.medidas(c);
        };
        let u = UNIDADES_POR_ALTURA;
        let da_fonte = self.medidas(c);
        let x_max = f64::from(t[2]) / u;
        MedidasDaLetra {
            avanco: da_fonte.avanco.max(x_max),
            x_min: f64::from(t[1]) / u,
            x_max,
            y_min: f64::from(t[3]) / u,
            y_max: f64::from(t[4]) / u,
            tem_tinta: letra != ' ',
        }
    }

    /// [`Fonte::medidas`] ou [`Fonte::medidas_autocad`], conforme o modo.
    pub fn medidas_no_modo(&self, c: char, modo: ModoDeMedida) -> MedidasDaLetra {
        match modo {
            ModoDeMedida::CalibradoNoAutoCad => self.medidas_autocad(c),
            ModoDeMedida::SoDaFonte => self.medidas(c),
        }
    }

    fn glifo_do_ponto(face: &Face<'_>) -> (f64, f64) {
        face.glyph_index('.')
            .and_then(|g| face.glyph_bounding_box(g))
            .map_or((0.0, 0.0), |r| (f64::from(r.x_min), f64::from(r.x_max)))
    }

    /// O contorno da letra (`None` se não tem: espaço e parecidos).
    pub fn contorno(&self, c: char) -> Option<Contorno> {
        let face = self.face.as_ref()?;
        let g = Self::glifo(face, c);
        let mut b = Construtor {
            comandos: Vec::new(),
            u: UNIDADES_POR_ALTURA,
        };
        face.outline_glyph(g, &mut b)?;
        Some(Contorno {
            comandos: b.comandos,
        })
    }
}

struct Construtor {
    comandos: Vec<Comando>,
    u: f64,
}

impl OutlineBuilder for Construtor {
    fn move_to(&mut self, x: f32, y: f32) {
        self.comandos
            .push(Comando::Mover(f64::from(x) / self.u, f64::from(y) / self.u));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.comandos
            .push(Comando::Linha(f64::from(x) / self.u, f64::from(y) / self.u));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let u = self.u;
        self.comandos.push(Comando::Quadratica(
            f64::from(x1) / u,
            f64::from(y1) / u,
            f64::from(x) / u,
            f64::from(y) / u,
        ));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let u = self.u;
        self.comandos.push(Comando::Cubica(
            f64::from(x1) / u,
            f64::from(y1) / u,
            f64::from(x2) / u,
            f64::from(y2) / u,
            f64::from(x) / u,
            f64::from(y) / u,
        ));
    }
    fn close(&mut self) {
        self.comandos.push(Comando::Fechar);
    }
}

/// A fonte que vale para um estilo de texto, e o aviso se foi preciso trocar.
#[derive(Debug)]
pub struct FonteResolvida {
    pub fonte: &'static Fonte,
    /// `Some` quando a fonte pedida não existe no programa e foi trocada pela padrão.
    pub aviso: Option<String>,
}

/// Qual fonte usar para o nome de arquivo de fonte de um estilo de texto (grupo 3 do STYLE).
///
/// Sem aviso: o nome vazio, `arial.ttf` (e `arial`) e `LiberationSans`: a fonte padrão
/// ocupa o mesmo espaço da Arial. Qualquer outra (`.shx`, `romans.shx`, `txt.shx`, `times.ttf`,
/// fonte que o programa não tem): a fonte padrão **com aviso** (caso A11).
pub fn resolver_fonte(nome_do_arquivo: &str) -> FonteResolvida {
    let n = nome_do_arquivo.trim();
    let base = n
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(n)
        .to_ascii_lowercase();
    let sem_extensao = base.strip_suffix(".ttf").unwrap_or(&base);
    let conhecida = matches!(
        sem_extensao,
        "" | "arial" | "liberationsans" | "liberationsans-regular" | "liberation sans"
    );
    let aviso = if conhecida {
        None
    } else {
        Some(format!(
            "Fonte {n} não disponível no programa; usada a {NOME_DA_FONTE_PADRAO} no lugar."
        ))
    };
    FonteResolvida {
        fonte: Fonte::padrao(),
        aviso,
    }
}

/// A fonte que vale para o estilo de texto (`fonte` do estilo; a `fonte_grande` é ignorada).
pub fn resolver_fonte_do_estilo(estilo: &EstiloTexto) -> FonteResolvida {
    resolver_fonte(&estilo.fonte)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn abre_a_fonte() {
        let f = Fonte::padrao();
        assert!(f.carregada());
        assert_eq!(f.unidades_por_em(), 2048);
        assert_eq!(f.nome(), "Liberation Sans");
    }

    #[test]
    fn avanco_vem_da_fonte() {
        let f = Fonte::padrao();
        // Todos os algarismos têm o mesmo avanço (1139 de 2048) e o ponto metade.
        let m0 = f.medidas('0');
        for c in '1'..='9' {
            assert_eq!(f.medidas(c).avanco, m0.avanco, "algarismo {c}");
        }
        assert_eq!(m0.avanco, 1139.0 / UNIDADES_POR_ALTURA);
        assert_eq!(f.medidas('.').avanco, 569.0 / UNIDADES_POR_ALTURA);
    }

    #[test]
    fn calibracao_tem_os_mesmos_avancos_da_fonte() {
        // "Mesmas larguras": o avanço de cada um dos 26 caracteres medidos no AutoCAD é o da
        // Liberation Sans, e só o `A` anda além do avanço (até o fim da tinta, 1369 contra 1366).
        let f = Fonte::padrao();
        let u = UNIDADES_POR_ALTURA;
        for (c, t) in CALIBRACAO_AUTOCAD {
            let da_fonte = f.medidas(c).avanco * u;
            let medido = f64::from(t[0]);
            let perto = |a: f64, b: f64| (a - b).abs() < 1e-9;
            if c == 'A' {
                assert!(perto(da_fonte, 1366.0) && perto(medido, 1369.0));
                assert!(perto(f.medidas_autocad(c).avanco * u, 1369.0));
            } else {
                assert!(perto(da_fonte, medido), "{c}: {da_fonte} e {medido}");
                assert!(perto(f.medidas_autocad(c).avanco * u, medido), "{c}");
            }
        }
    }

    #[test]
    fn calibracao_so_mexe_na_tinta_e_o_resto_vem_da_fonte() {
        let f = Fonte::padrao();
        // `1`: a tinta da Liberation começa em 156, a do AutoCAD em 223.
        assert!((f.medidas('1').x_min * UNIDADES_POR_ALTURA - 156.0).abs() < 1e-9);
        assert!((f.medidas_autocad('1').x_min * UNIDADES_POR_ALTURA - 223.0).abs() < 1e-9);
        // Letra fora da calibração: igual à fonte, nos dois modos.
        assert_eq!(f.medidas_autocad('g'), f.medidas('g'));
        assert_eq!(
            f.medidas_no_modo('1', ModoDeMedida::SoDaFonte),
            f.medidas('1')
        );
        assert_eq!(
            f.medidas_no_modo('1', ModoDeMedida::CalibradoNoAutoCad),
            f.medidas_autocad('1')
        );
        // Os caracteres de uso privado do AutoCAD valem os calibrados.
        assert_eq!(f.medidas_autocad('\u{F8FC}'), f.medidas_autocad('Ø'));
    }

    #[test]
    fn avanco_nunca_menor_que_o_fim_da_tinta() {
        let f = Fonte::padrao();
        for c in ['A', 'm', 'W', 'Ø', '°', '1'] {
            let m = f.medidas(c);
            assert!(m.avanco >= m.x_max, "{c}: {m:?}");
        }
    }

    #[test]
    fn espaco_tem_a_tinta_do_ponto_e_nao_tem_contorno() {
        let f = Fonte::padrao();
        let e = f.medidas(' ');
        let p = f.medidas('.');
        assert!(!e.tem_tinta);
        assert_eq!(e.x_min, p.x_min);
        assert_eq!(e.x_max, p.x_max);
        assert_eq!((e.y_min, e.y_max), (0.0, 0.0));
        assert!(f.contorno(' ').is_none());
        // Espaço sem quebra e largura zero seguem a mesma regra.
        assert!(!f.medidas('\u{00A0}').tem_tinta);
    }

    #[test]
    fn letra_fora_da_fonte_vale_o_notdef_da_propria_fonte() {
        let f = Fonte::padrao();
        // O ideograma não existe na Liberation Sans.
        assert!(!f.tem_a_letra('日'));
        let a = f.medidas('日');
        let b = f.medidas('\u{10FFFF}');
        assert_eq!(a, b, "toda letra que falta vale o mesmo .notdef");
        let face = f.face.as_ref().unwrap();
        let g0 = GlyphId(0);
        let u = UNIDADES_POR_ALTURA;
        assert_eq!(
            a.avanco,
            f64::from(face.glyph_hor_advance(g0).unwrap()).max(a.x_max * u) / u
        );
        let r = face.glyph_bounding_box(g0).expect(".notdef tem contorno");
        assert_eq!(a.y_max, f64::from(r.y_max) / u);
        assert!(a.tem_tinta);
        assert!(f.contorno('日').is_some());
        // Letra que a fonte tem não cai no .notdef.
        assert_ne!(f.medidas('A'), a);
    }

    #[test]
    fn caracteres_de_uso_privado_do_autocad() {
        let f = Fonte::padrao();
        assert_eq!(f.medidas('\u{F8FC}'), f.medidas('Ø'));
        assert_eq!(f.medidas('\u{F8FD}'), f.medidas('±'));
        assert_eq!(f.medidas('\u{F8FE}'), f.medidas('°'));
        assert!(f.tem_a_letra('\u{F8FE}'));
    }

    #[test]
    fn contorno_da_letra_cabe_na_caixa_medida() {
        let f = Fonte::padrao();
        for c in ['1', 'A', 'Ø', 'g', 'e', '%'] {
            let m = f.medidas(c);
            let ct = f.contorno(c).expect("tem contorno");
            let polis = ct.poligonos(8, 1.0, 0.0, 0.0);
            assert!(!polis.is_empty(), "{c}");
            let xs = polis.iter().flatten().map(|p| p.0);
            let ys = polis.iter().flatten().map(|p| p.1);
            let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
            let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
            // As curvas achatadas ficam dentro da caixa do glifo (e perto dela).
            assert!(x0 >= m.x_min - 1e-9 && x1 <= m.x_max + 1e-9, "{c} x");
            assert!(y0 >= m.y_min - 1e-9 && y1 <= m.y_max + 1e-9, "{c} y");
            assert!((x1 - x0) > 0.5 * (m.x_max - m.x_min), "{c} largura");
        }
    }

    /// Distância de um ponto a um segmento.
    fn distancia_ao_segmento(q: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (q.0 - (a.0 + t * dx)).hypot(q.1 - (a.1 + t * dy))
    }

    // Revisão do PR 32 (segunda), N2: as retas de cada curva vêm da flecha pedida, e não de um
    // número fixo por letra. A letra fica dentro da flecha e com bem menos pontos que as 16 retas
    // por curva de antes.
    #[test]
    fn letra_ligada_pela_flecha_respeita_a_flecha_e_usa_poucos_pontos() {
        let f = Fonte::padrao();
        let flecha = 0.004; // 0,01 mm numa letra de 2,5 mm
        let (mut pontos, mut pontos_antigos) = (0usize, 0usize);
        for c in "OSQ&@g8aeRB%Ø".chars() {
            let ct = f.contorno(c).expect("tem contorno");
            let fino = ct.poligonos(400, 1.0, 0.0, 0.0);
            let grosso = ct.poligonos_com_flecha(flecha, 1.0, 0.0, 0.0);
            assert_eq!(fino.len(), grosso.len(), "{c}: anéis");
            pontos += grosso.iter().map(Vec::len).sum::<usize>();
            pontos_antigos += ct
                .poligonos(16, 1.0, 0.0, 0.0)
                .iter()
                .map(Vec::len)
                .sum::<usize>();
            for (pf, pg) in fino.iter().zip(&grosso) {
                let n = pg.len();
                let mut pior = 0.0_f64;
                for q in pf {
                    let d = (0..n)
                        .map(|i| distancia_ao_segmento(*q, pg[i], pg[(i + 1) % n]))
                        .fold(f64::MAX, f64::min);
                    pior = pior.max(d);
                }
                // A referência fina também tem erro (muito menor que a flecha).
                assert!(pior <= flecha * 1.01, "{c}: flecha {pior} > {flecha}");
            }
        }
        assert!(
            pontos * 2 < pontos_antigos,
            "{pontos} contra {pontos_antigos}"
        );
    }

    #[test]
    fn flecha_que_nao_e_positiva_usa_retas_fixas() {
        let f = Fonte::padrao();
        let ct = f.contorno('O').expect("tem contorno");
        let fixo = ct.poligonos(6, 1.0, 0.0, 0.0);
        for ruim in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(ct.poligonos_com_flecha(ruim, 1.0, 0.0, 0.0), fixo, "{ruim}");
        }
        // Flecha minúscula: nunca passa do máximo de retas por curva.
        let muito = ct.poligonos_com_flecha(1e-30, 1.0, 0.0, 0.0);
        let curvas = ct
            .comandos
            .iter()
            .filter(|c| matches!(c, Comando::Quadratica(..) | Comando::Cubica(..)))
            .count();
        let total: usize = muito.iter().map(Vec::len).sum();
        assert!(total <= curvas * MAXIMO_DE_PASSOS_POR_CURVA + 2 * ct.comandos.len());
    }

    #[test]
    fn fonte_conhecida_e_sem_aviso_e_o_resto_avisa() {
        for n in [
            "",
            "arial.ttf",
            "Arial.TTF",
            "C:\\Windows\\Fonts\\arial.ttf",
            "LiberationSans-Regular.ttf",
        ] {
            let r = resolver_fonte(n);
            assert!(r.aviso.is_none(), "{n}: {:?}", r.aviso);
            assert_eq!(r.fonte.nome(), "Liberation Sans");
        }
        for n in [
            "romans.shx",
            "txt.shx",
            "times.ttf",
            "FonteQueNaoExiste.ttf",
        ] {
            let r = resolver_fonte(n);
            let aviso = r.aviso.unwrap_or_else(|| panic!("{n} sem aviso"));
            assert!(aviso.contains(n), "{aviso}");
            assert!(aviso.contains("Liberation Sans"), "{aviso}");
            assert!(r.fonte.carregada(), "mesmo assim mede");
        }
    }

    #[test]
    fn fonte_do_estilo_de_texto() {
        let mut e = EstiloTexto::novo("Standard");
        assert!(resolver_fonte_do_estilo(&e).aviso.is_none());
        e.fonte = "romans.shx".into();
        assert!(resolver_fonte_do_estilo(&e).aviso.is_some());
    }
}
