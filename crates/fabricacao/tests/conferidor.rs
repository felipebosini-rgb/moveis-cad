//! Testes do conferidor independente do G-code (`fabricacao::conferidor`).
//!
//! Os textos de G-code são escritos à mão (`PROGRAMA_A`, `PROGRAMA_B`, `PROGRAMA_C` e
//! `PROGRAMA_ESTILOS`) ou montados por `programa_gerado`, que aplica a fórmula de `comum.md` para
//! cada montagem da chapa. A trajetória esperada (`operacoes`) é escrita à mão, em micrômetros da
//! chapa. Nada aqui chama o gerador nem o conferidor para achar o número esperado.

use fabricacao::conferidor::{Conferido, Divergencia, ParaConferir, conferir};
use fabricacao::maquina::{EixoDaMesa, Ferramenta, Mesa, TipoFerramenta, UsoDaFresa, ZeroZ};
use fabricacao::perfil::Canto;
use fabricacao::trajetoria::{Movimento, Operacao, TipoDeOperacao};
use modelo::Medida;

/// Comprimento da chapa (X da chapa), em micrômetros: 600 mm.
const COMPRIMENTO: i64 = 600_000;
/// Largura da chapa, em micrômetros: 400 mm.
const LARGURA: i64 = 400_000;
/// Espessura da chapa, em micrômetros: 18 mm.
const ESPESSURA: i64 = 18_000;
/// Quanto o corte passante desce além do fundo: 1 mm.
const PASSAR: i64 = 1_000;

/// Como a chapa está na mesa: canto do zero, eixo do comprimento e zero do Z.
#[derive(Clone, Copy, Debug)]
struct Montagem {
    canto: Canto,
    comprimento_em_y: bool,
    sacrificio: bool,
}

const A: Montagem = Montagem {
    canto: Canto::InferiorEsquerdo,
    comprimento_em_y: false,
    sacrificio: false,
};
/// Canto superior direito, comprimento em Y, zero na mesa de sacrifício.
const B: Montagem = Montagem {
    canto: Canto::SuperiorDireito,
    comprimento_em_y: true,
    sacrificio: true,
};
/// Canto inferior direito, comprimento em X, zero no topo.
const C: Montagem = Montagem {
    canto: Canto::InferiorDireito,
    comprimento_em_y: false,
    sacrificio: false,
};

impl Montagem {
    fn mesa(&self) -> Mesa {
        Mesa {
            tamanho_x: Medida::de_um(2_440_000),
            tamanho_y: Medida::de_um(1_220_000),
            origem: self.canto,
            comprimento_da_chapa_em: if self.comprimento_em_y {
                EixoDaMesa::Y
            } else {
                EixoDaMesa::X
            },
            zero_z: if self.sacrificio {
                ZeroZ::MesaDeSacrificio
            } else {
                ZeroZ::TopoDaChapa
            },
            altura_segura: Medida::de_um(10_000),
            entrada_maxima_na_mesa: Medida::de_um(5_000),
        }
    }

    /// Ponto da chapa (x, y, z), em micrômetros, para as coordenadas da máquina (X, Y, Z). É a
    /// fórmula de `comum.md`, escrita aqui de novo.
    fn maquina(&self, x: i64, y: i64, z: i64) -> (i64, i64, i64) {
        let (w, h) = if self.comprimento_em_y {
            (LARGURA, COMPRIMENTO)
        } else {
            (COMPRIMENTO, LARGURA)
        };
        let (xm, ym) = if self.comprimento_em_y {
            (LARGURA - y, x)
        } else {
            (x, y)
        };
        let (bx, by) = match self.canto {
            Canto::InferiorEsquerdo => (xm, ym),
            Canto::InferiorDireito => (xm - w, ym),
            Canto::SuperiorEsquerdo => (xm, ym - h),
            Canto::SuperiorDireito => (xm - w, ym - h),
        };
        let bz = if self.sacrificio { z + ESPESSURA } else { z };
        (bx, by, bz)
    }

    fn xyz(&self, x: i64, y: i64, z: i64) -> String {
        let (a, b, c) = self.maquina(x, y, z);
        format!("X{} Y{} Z{}", mm3(a), mm3(b), mm3(c))
    }

    fn xy(&self, x: i64, y: i64) -> String {
        let (a, b, _) = self.maquina(x, y, 0);
        format!("X{} Y{}", mm3(a), mm3(b))
    }

    fn z(&self, z: i64) -> String {
        let (_, _, c) = self.maquina(0, 0, z);
        format!("Z{}", mm3(c))
    }

    /// I e J de um arco: o centro menos o início, nas coordenadas da máquina.
    fn ij(&self, inicio: (i64, i64), centro: (i64, i64)) -> String {
        let (ax, ay, _) = self.maquina(inicio.0, inicio.1, 0);
        let (cx, cy, _) = self.maquina(centro.0, centro.1, 0);
        format!("I{} J{}", mm3(cx - ax), mm3(cy - ay))
    }
}

/// Micrômetros em texto de milímetros com três casas: `-19000` vira `-19.000`.
fn mm3(v: i64) -> String {
    let sinal = if v < 0 { "-" } else { "" };
    format!("{sinal}{}.{:03}", v.abs() / 1000, v.abs() % 1000)
}

fn texto(linhas: &[String]) -> String {
    let mut s = linhas.join("\n");
    s.push('\n');
    s
}

fn linhas(t: &str) -> Vec<String> {
    t.lines().map(str::to_owned).collect()
}

fn posicao(v: &[String], marca: &str) -> usize {
    v.iter()
        .position(|l| l == marca)
        .unwrap_or_else(|| panic!("falta a linha {marca:?}"))
}

/// O programa bom para a montagem dada: as mesmas linhas de `PROGRAMA_A`, com as coordenadas que
/// `Montagem::maquina` dá. Os cortes saem com X, Y e Z em todas as linhas.
fn programa_gerado(m: Montagem) -> String {
    let linhas = vec![
        "%".to_owned(),
        "O0100".to_owned(),
        "(FURO A-01-01)".to_owned(),
        "G90 G21 G17 G40 G49 G80 G94 G54".to_owned(),
        "G0 G53 Z0.000".to_owned(),
        "T1 M6".to_owned(),
        "G0 G53 Z0.000".to_owned(),
        "G43 H1".to_owned(),
        "S18000 M3".to_owned(),
        format!("G0 {}", m.xy(100_000, 100_000)),
        format!("G0 {}", m.z(10_000)),
        format!("G1 {} F3000", m.xyz(100_000, 100_000, -19_000)),
        format!("G0 {}", m.z(10_000)),
        "M5".to_owned(),
        "T2 M6".to_owned(),
        "G0 G53 Z0.000".to_owned(),
        "G43 H2".to_owned(),
        "S18000 M3".to_owned(),
        format!("G0 {}", m.xy(50_000, 50_000)),
        format!("G0 {}", m.z(10_000)),
        format!("G1 {} F1500", m.xyz(50_000, 50_000, -19_000)),
        format!("G1 {} F6000", m.xyz(150_000, 50_000, -19_000)),
        format!(
            "G3 {} {}",
            m.xyz(200_000, 100_000, -19_000),
            m.ij((150_000, 50_000), (150_000, 100_000))
        ),
        format!("G1 {}", m.xyz(200_000, 300_000, -10_000)),
        format!(
            "G3 {} {}",
            m.xyz(150_000, 350_000, -19_000),
            m.ij((200_000, 300_000), (150_000, 300_000))
        ),
        format!("G1 {}", m.xyz(50_000, 350_000, -19_000)),
        format!("G1 {}", m.xyz(50_000, 50_000, -19_000)),
        format!("G0 {}", m.z(10_000)),
        "M5".to_owned(),
        "M30".to_owned(),
        "%".to_owned(),
    ];
    texto(&linhas)
}

/// O programa bom para a montagem A, escrito à mão. Linha 12 é a descida da broca; linha 21, a
/// entrada da fresa; 23, o primeiro arco; 25, a hélice.
const PROGRAMA_A: &str = "%
O0100
(FURO A-01-01)
G90 G21 G17 G40 G49 G80 G94 G54
G0 G53 Z0.000
T1 M6
G0 G53 Z0.000
G43 H1
S18000 M3
G0 X100.000 Y100.000
G0 Z10.000
G1 Z-19.000 F3000
G0 Z10.000
M5
T2 M6
G0 G53 Z0.000
G43 H2
S18000 M3
G0 X50.000 Y50.000
G0 Z10.000
G1 Z-19.000 F1500
G1 X150.000 Y50.000 F6000
G3 X200.000 Y100.000 I0.000 J50.000
G1 X200.000 Y300.000 Z-10.000
G3 X150.000 Y350.000 Z-19.000 I-50.000 J0.000
G1 X50.000 Y350.000
G1 X50.000 Y50.000
G0 Z10.000
M5
M30
%
";

/// O mesmo programa de A, escrito à mão para a montagem B (canto superior direito, comprimento
/// em Y, zero na mesa de sacrifício: X = -y, Y = x - 600, Z = z + 18).
const PROGRAMA_B: &str = "%
O0100
(FURO A-01-01)
G90 G21 G17 G40 G49 G80 G94 G54
G0 G53 Z0.000
T1 M6
G0 G53 Z0.000
G43 H1
S18000 M3
G0 X-100.000 Y-500.000
G0 Z28.000
G1 Z-1.000 F3000
G0 Z28.000
M5
T2 M6
G0 G53 Z0.000
G43 H2
S18000 M3
G0 X-50.000 Y-550.000
G0 Z28.000
G1 Z-1.000 F1500
G1 X-50.000 Y-450.000 F6000
G3 X-100.000 Y-400.000 I-50.000 J0.000
G1 X-300.000 Y-400.000 Z8.000
G3 X-350.000 Y-450.000 Z-1.000 I0.000 J-50.000
G1 X-350.000 Y-550.000
G1 X-50.000 Y-550.000
G0 Z28.000
M5
M30
%
";

/// O mesmo programa de A, escrito à mão para a montagem C (canto inferior direito, comprimento em
/// X, zero no topo: X = x - 600, Y = y).
const PROGRAMA_C: &str = "%
O0100
(FURO A-01-01)
G90 G21 G17 G40 G49 G80 G94 G54
G0 G53 Z0.000
T1 M6
G0 G53 Z0.000
G43 H1
S18000 M3
G0 X-500.000 Y100.000
G0 Z10.000
G1 Z-19.000 F3000
G0 Z10.000
M5
T2 M6
G0 G53 Z0.000
G43 H2
S18000 M3
G0 X-550.000 Y50.000
G0 Z10.000
G1 Z-19.000 F1500
G1 X-450.000 Y50.000 F6000
G3 X-400.000 Y100.000 I0.000 J50.000
G1 X-400.000 Y300.000 Z-10.000
G3 X-450.000 Y350.000 Z-19.000 I-50.000 J0.000
G1 X-550.000 Y350.000
G1 X-550.000 Y50.000
G0 Z10.000
M5
M30
%
";

/// O mesmo programa de A em outro estilo: minúsculas, sem zeros, N, `;`, `%`, M6 antes do T na
/// linha, `G00x` colado e `G01` com dois zeros.
const PROGRAMA_ESTILOS: &str = "%
N10 ( comeca aqui )
o0100
(FURO A-01-01)
g90 g21 g17 g40 g49 g80 g94 g54
N20 g0 g53 z0
N30 m6 t1
g0 g53 z0
g43 h1
N40 s18000 m3
g00x100.y100.
g00 z10.
g01z-19.F3000
g0 z10.
m5 ; fim da broca
t2 m6
g0g53z0
g43 h2
s18000m3
g0 x50 y50
g0 z10.
g1 z-19. f1500
g1 x150. y50. f6000
g3 x200. y100. i0 j50.
g1 x200 y300 z-10
g3 x150 y350 z-19 i-50 j0
g01 x50. y350.
g1 x50 y50
g0 z10
m5
m30
%
";

/// A trajetória esperada, em micrômetros da chapa. Cada operação começa e termina com rápido.
fn operacoes() -> Vec<Operacao> {
    vec![
        Operacao {
            tipo: TipoDeOperacao::Furo,
            ferramenta: 1,
            peca: "A-01-01".to_owned(),
            movimentos: vec![
                Movimento::Rapido {
                    x: 100_000,
                    y: 100_000,
                    z: 10_000,
                },
                Movimento::Corte {
                    x: 100_000,
                    y: 100_000,
                    z: -19_000,
                    avanco: 3_000,
                },
                Movimento::Rapido {
                    x: 100_000,
                    y: 100_000,
                    z: 10_000,
                },
            ],
        },
        Operacao {
            tipo: TipoDeOperacao::Contorno,
            ferramenta: 2,
            peca: "A-02-01".to_owned(),
            movimentos: vec![
                Movimento::Rapido {
                    x: 50_000,
                    y: 50_000,
                    z: 10_000,
                },
                Movimento::Corte {
                    x: 50_000,
                    y: 50_000,
                    z: -19_000,
                    avanco: 1_500,
                },
                Movimento::Corte {
                    x: 150_000,
                    y: 50_000,
                    z: -19_000,
                    avanco: 6_000,
                },
                Movimento::Arco {
                    x: 200_000,
                    y: 100_000,
                    z: -19_000,
                    cx: 150_000,
                    cy: 100_000,
                    horario: false,
                    avanco: 6_000,
                },
                Movimento::Corte {
                    x: 200_000,
                    y: 300_000,
                    z: -10_000,
                    avanco: 6_000,
                },
                Movimento::Arco {
                    x: 150_000,
                    y: 350_000,
                    z: -19_000,
                    cx: 150_000,
                    cy: 300_000,
                    horario: false,
                    avanco: 6_000,
                },
                Movimento::Corte {
                    x: 50_000,
                    y: 350_000,
                    z: -19_000,
                    avanco: 6_000,
                },
                Movimento::Corte {
                    x: 50_000,
                    y: 50_000,
                    z: -19_000,
                    avanco: 6_000,
                },
                Movimento::Rapido {
                    x: 50_000,
                    y: 50_000,
                    z: 10_000,
                },
            ],
        },
    ]
}

fn ferramentas_do_cadastro() -> Vec<Ferramenta> {
    vec![
        Ferramenta {
            posicao: 1,
            nome: "Broca 8".to_owned(),
            tipo: TipoFerramenta::Broca,
            diametro: Medida::de_um(8_000),
            comprimento_util: Medida::de_um(25_000),
            profundidade_por_passada: Medida::de_um(5_000),
            avanco_de_entrada: 3_000,
            avanco_de_corte: 6_000,
            rotacao: 18_000,
            usos: Vec::new(),
        },
        Ferramenta {
            posicao: 2,
            nome: "Fresa 6".to_owned(),
            tipo: TipoFerramenta::Fresa,
            diametro: Medida::de_um(6_000),
            comprimento_util: Medida::de_um(22_000),
            profundidade_por_passada: Medida::de_um(5_000),
            avanco_de_entrada: 1_500,
            avanco_de_corte: 6_000,
            rotacao: 18_000,
            usos: vec![UsoDaFresa::Contorno],
        },
    ]
}

fn conferir_em(
    texto: &str,
    m: Montagem,
    troca_so_com_t: bool,
    casas: u8,
) -> Result<Conferido, Vec<Divergencia>> {
    let mesa = m.mesa();
    let ferramentas = ferramentas_do_cadastro();
    let ops = operacoes();
    conferir(&ParaConferir {
        texto,
        operacoes: &ops,
        mesa: &mesa,
        ferramentas: &ferramentas,
        comprimento: COMPRIMENTO,
        largura: LARGURA,
        espessura: ESPESSURA,
        passar: PASSAR,
        casas,
        troca_so_com_t,
    })
}

fn conferir_a(texto: &str) -> Result<Conferido, Vec<Divergencia>> {
    conferir_em(texto, A, false, 2)
}

/// Troca uma linha inteira de `t` (a primeira que bate) por `para`.
fn subst(t: &str, de: &str, para: &str) -> String {
    assert!(t.contains(de), "falta {de:?} no programa");
    t.replacen(de, para, 1)
}

fn remover(t: &str, marca: &str) -> String {
    let mut v = linhas(t);
    let i = posicao(&v, marca);
    v.remove(i);
    texto(&v)
}

/// Apaga a linha que vem logo depois da primeira que bate com `marca`.
fn remover_depois(t: &str, marca: &str) -> String {
    let mut v = linhas(t);
    let i = posicao(&v, marca);
    assert!(i + 1 < v.len(), "não há linha depois de {marca:?}");
    v.remove(i + 1);
    texto(&v)
}

fn repetir(t: &str, marca: &str) -> String {
    let mut v = linhas(t);
    let i = posicao(&v, marca);
    let copia = v[i].clone();
    v.insert(i + 1, copia);
    texto(&v)
}

fn inserir_depois(t: &str, marca: &str, nova: &str) -> String {
    let mut v = linhas(t);
    let i = posicao(&v, marca);
    v.insert(i + 1, nova.to_owned());
    texto(&v)
}

fn trocar_ordem(t: &str, a: &str, b: &str) -> String {
    let mut v = linhas(t);
    let i = posicao(&v, a);
    let j = posicao(&v, b);
    v.swap(i, j);
    texto(&v)
}

/// O arco de A (linha 23, de (150, 50) a (200, 100), centro (150, 100), raio 50 mm) trocado por
/// `n` segmentos de G1 sobre o mesmo círculo, com o ângulo dividindo o quarto de volta em partes
/// iguais. Os pontos são calculados aqui, com `f64` só para o ângulo.
fn arco_em_polilinha(t: &str, n: u32) -> String {
    let arco = "G3 X200.000 Y100.000 I0.000 J50.000";
    let mut v = linhas(t);
    let i = posicao(&v, arco);
    v.remove(i);
    for k in 1..=n {
        let ang = -std::f64::consts::FRAC_PI_2
            + std::f64::consts::FRAC_PI_2 * f64::from(k) / f64::from(n);
        let x = (150_000.0 + 50_000.0 * ang.cos()).round() as i64;
        let y = (100_000.0 + 50_000.0 * ang.sin()).round() as i64;
        v.insert(
            i + (k as usize) - 1,
            format!("G1 X{} Y{} Z-19.000 F6000", mm3(x), mm3(y)),
        );
    }
    texto(&v)
}

fn programa_com_y_fora_do_curso() -> String {
    subst(PROGRAMA_A, "G0 X100.000 Y100.000", "G0 X2500.000 Y100.000")
}

#[test]
fn programa_a_e_aceito_e_devolve_os_cortes_na_chapa() {
    let c = conferir_a(PROGRAMA_A).expect("o programa bom passa");
    assert_eq!(c.trechos.len(), 8, "1 broca + 7 cortes do contorno");
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    assert!(
        c.trechos
            .iter()
            .all(|t| !matches!(t.movimento, Movimento::Rapido { .. })),
        "trecho nunca é rápido"
    );
    let broca = &c.trechos[0];
    assert_eq!(broca.linha, 12);
    assert_eq!(broca.ferramenta, 1);
    assert_eq!(broca.inicio, (100_000, 100_000, 10_000));
    assert_eq!(
        broca.movimento,
        Movimento::Corte {
            x: 100_000,
            y: 100_000,
            z: -19_000,
            avanco: 3_000
        }
    );
    let entrada = &c.trechos[1];
    assert_eq!(entrada.linha, 21);
    assert_eq!(entrada.ferramenta, 2);
    assert_eq!(entrada.inicio, (50_000, 50_000, 10_000));
    let primeiro_arco = &c.trechos[3];
    assert_eq!(primeiro_arco.linha, 23);
    assert_eq!(primeiro_arco.inicio, (150_000, 50_000, -19_000));
    assert_eq!(
        primeiro_arco.movimento,
        Movimento::Arco {
            x: 200_000,
            y: 100_000,
            z: -19_000,
            cx: 150_000,
            cy: 100_000,
            horario: false,
            avanco: 6_000
        }
    );
    let helice = &c.trechos[5];
    assert_eq!(helice.linha, 25);
    assert_eq!(helice.inicio, (200_000, 300_000, -10_000));
}

#[test]
fn programa_bom_passa_nos_quatro_cantos_nos_dois_eixos_e_nos_dois_zeros_de_z() {
    for canto in [
        Canto::InferiorEsquerdo,
        Canto::InferiorDireito,
        Canto::SuperiorEsquerdo,
        Canto::SuperiorDireito,
    ] {
        for comprimento_em_y in [false, true] {
            for sacrificio in [false, true] {
                let m = Montagem {
                    canto,
                    comprimento_em_y,
                    sacrificio,
                };
                let t = programa_gerado(m);
                match conferir_em(&t, m, false, 2) {
                    Ok(c) => assert_eq!(c.trechos.len(), 8, "{m:?}"),
                    Err(e) => panic!("{m:?} recusado: {e:?}"),
                }
            }
        }
    }
}

#[test]
fn programas_escritos_a_mao_para_as_montagens_b_e_c_passam() {
    let b = conferir_em(PROGRAMA_B, B, false, 2).expect("B à mão passa");
    let c = conferir_em(PROGRAMA_C, C, false, 2).expect("C à mão passa");
    let de = |x: &Conferido| {
        x.trechos
            .iter()
            .map(|t| (t.ferramenta, t.inicio, t.movimento))
            .collect::<Vec<_>>()
    };
    let a = conferir_a(PROGRAMA_A).expect("A passa");
    assert_eq!(de(&b), de(&a), "B lê a mesma trajetória da chapa que A");
    assert_eq!(de(&c), de(&a), "C lê a mesma trajetória da chapa que A");
}

#[test]
fn casas_decimais_de_tres_tambem_aceitam_o_programa() {
    conferir_em(PROGRAMA_A, A, false, 3).expect("3 casas: o mesmo programa passa");
}

#[test]
fn casas_invalidas_sao_recusadas_no_programa_todo() {
    let erros = conferir_em(PROGRAMA_A, A, false, 4).expect_err("4 casas não existe");
    assert!(erros.iter().any(|d| d.linha == 0), "{erros:?}");
}

#[test]
fn estilos_diferentes_do_mesmo_programa_leem_a_mesma_trajetoria() {
    let de = |x: &Conferido| {
        x.trechos
            .iter()
            .map(|t| (t.ferramenta, t.inicio, t.movimento))
            .collect::<Vec<_>>()
    };
    let estilos = conferir_a(PROGRAMA_ESTILOS).expect("o programa em outro estilo passa");
    let a = conferir_a(PROGRAMA_A).expect("A passa");
    assert_eq!(de(&estilos), de(&a));
}

#[test]
fn mutacoes_do_programa_bom_sao_recusadas() {
    let casos: Vec<(&str, String)> = vec![
        (
            "trocar G2 por G3",
            subst(
                PROGRAMA_A,
                "G3 X200.000 Y100.000 I0.000 J50.000",
                "G2 X200.000 Y100.000 I0.000 J50.000",
            ),
        ),
        (
            "sinal de I",
            subst(PROGRAMA_A, "I0.000 J50.000", "I0.000 J-50.000"),
        ),
        (
            "Z 1 mm mais fundo",
            subst(PROGRAMA_A, "G1 Z-19.000 F1500", "G1 Z-20.000 F1500"),
        ),
        (
            "X com 0,05 mm a mais",
            subst(
                PROGRAMA_A,
                "G1 X150.000 Y50.000 F6000",
                "G1 X150.050 Y50.000 F6000",
            ),
        ),
        (
            "apagar uma linha de corte",
            remover(PROGRAMA_A, "G1 X50.000 Y350.000"),
        ),
        (
            "repetir uma linha de corte",
            repetir(PROGRAMA_A, "G1 X50.000 Y350.000"),
        ),
        (
            "trocar duas linhas de ordem",
            trocar_ordem(
                PROGRAMA_A,
                "G1 X200.000 Y300.000 Z-10.000",
                "G3 X150.000 Y350.000 Z-19.000 I-50.000 J0.000",
            ),
        ),
        (
            "apagar uma subida",
            remover_depois(PROGRAMA_A, "G1 Z-19.000 F3000"),
        ),
        (
            "apagar o Z depois da troca",
            remover_depois(PROGRAMA_A, "T2 M6"),
        ),
        ("apagar M3", subst(PROGRAMA_A, "S18000 M3", "S18000")),
        ("S errado", subst(PROGRAMA_A, "S18000 M3", "S12000 M3")),
        (
            "F errado",
            subst(PROGRAMA_A, "G1 Z-19.000 F1500", "G1 Z-19.000 F1000"),
        ),
        ("T errado", subst(PROGRAMA_A, "T1 M6", "T2 M6")),
        ("H errado", subst(PROGRAMA_A, "G43 H1", "G43 H2")),
        ("apagar M30", remover(PROGRAMA_A, "M30")),
        (
            "corte depois do M30",
            format!("{PROGRAMA_A}G1 X60.000 Y60.000 Z-19.000\n"),
        ),
        ("G91", subst(PROGRAMA_A, "G90 G21", "G91 G21")),
        ("G20", subst(PROGRAMA_A, "G21 G17", "G20 G17")),
        ("G41", subst(PROGRAMA_A, "G40 G49", "G41 G49")),
        ("M4", subst(PROGRAMA_A, "S18000 M3", "S18000 M4")),
        (
            "arco de volta inteira",
            subst(
                PROGRAMA_A,
                "G3 X200.000 Y100.000 I0.000 J50.000",
                "G3 X150.000 Y50.000 I0.000 J50.000",
            ),
        ),
        (
            "vírgula decimal",
            subst(PROGRAMA_A, "G1 Z-19.000 F3000", "G1 Z-19,000 F3000"),
        ),
        ("ponto fora do curso", programa_com_y_fora_do_curso()),
        (
            "rápido dentro do material",
            inserir_depois(PROGRAMA_A, "G1 Z-19.000 F3000", "G0 X120.000 Y100.000"),
        ),
        (
            "rápido que desce abaixo da altura segura",
            subst(PROGRAMA_A, "G0 Z10.000\nM5\nT2 M6", "G0 Z9.000\nM5\nT2 M6"),
        ),
        ("M6 com o fuso ligado", remover(PROGRAMA_A, "M5")),
        (
            "comentário sem fechar engolindo uma linha",
            subst(PROGRAMA_A, "(FURO A-01-01)", "(FURO A-01-01"),
        ),
        (
            "G2 sem I e J",
            subst(
                PROGRAMA_A,
                "G3 X200.000 Y100.000 I0.000 J50.000",
                "G3 X200.000 Y100.000",
            ),
        ),
        (
            "letra R no movimento",
            subst(PROGRAMA_A, "G1 Z-19.000 F1500", "G1 Z-19.000 R5 F1500"),
        ),
    ];
    for (nome, t) in casos {
        match conferir_a(&t) {
            Ok(_) => panic!("a mutação «{nome}» passou e não devia"),
            Err(erros) => assert!(!erros.is_empty(), "«{nome}» sem mensagem"),
        }
    }
}

#[test]
fn g4_com_x_nao_e_movimento() {
    let t = subst(
        PROGRAMA_A,
        "G1 Z-19.000 F1500",
        "G1 Z-19.000 F1500\nG4 X2.000",
    );
    let c = conferir_a(&t).expect("a espera não move o X");
    assert_eq!(c.trechos.len(), 8);
}

#[test]
fn troca_so_com_t_dispensa_m6() {
    let t = subst(&subst(PROGRAMA_A, "T1 M6", "T1"), "T2 M6", "T2");
    conferir_em(&t, A, true, 2).expect("com troca só com T, a palavra T troca a ferramenta");
    conferir_em(&t, A, false, 2).expect_err("sem troca só com T, T sem M6 não troca");
}

#[test]
fn m98_gera_aviso_e_nao_erro() {
    let t = subst(
        PROGRAMA_A,
        "M5\nM30",
        "M5\nG0 G53 Z0.000\nM98 P100\nG0 G53 Z0.000\nM30",
    );
    let c = conferir_a(&t).expect("M98 é aviso, desde que a máquina volte o Z antes do fim");
    assert!(c.avisos.iter().any(|a| a.contains("M98")), "{:?}", c.avisos);
}

#[test]
fn m98_sem_recolher_o_z_antes_do_fim_e_erro() {
    let t = subst(PROGRAMA_A, "M5\nM30", "M5\nM98 P100\nM30");
    conferir_a(&t).expect_err("depois do M98 o Z é desconhecido no fim");
}

#[test]
fn sem_g90_e_aviso_e_nao_erro() {
    let t = subst(PROGRAMA_A, "G90 G21", "G21");
    let c = conferir_a(&t).expect("sem G90 é aviso");
    assert!(c.avisos.iter().any(|a| a.contains("G90")), "{:?}", c.avisos);
}

#[test]
fn g20_g91_e_g41_dizem_o_codigo_na_mensagem() {
    for (codigo, t) in [
        ("G91", subst(PROGRAMA_A, "G90 G21", "G91 G21")),
        ("G20", subst(PROGRAMA_A, "G21 G17", "G20 G17")),
        ("G41", subst(PROGRAMA_A, "G40 G49", "G41 G49")),
    ] {
        let erros = conferir_a(&t).expect_err(codigo);
        assert!(
            erros.iter().any(|d| d.mensagem.contains(codigo)),
            "{codigo}: {erros:?}"
        );
    }
}

#[test]
fn divergencia_aponta_a_linha_do_erro() {
    let t = subst(PROGRAMA_A, "G90 G21", "G91 G21");
    let erros = conferir_a(&t).expect_err("G91 recusado");
    assert_eq!(erros[0].linha, 4, "{erros:?}");
}

#[test]
fn no_maximo_vinte_divergencias() {
    let erros = conferir_a(&"G91\n".repeat(30)).expect_err("30 linhas ruins");
    assert_eq!(erros.len(), 20, "{erros:?}");
}

#[test]
fn sequencia_de_g1_fina_no_lugar_do_arco_e_aceita() {
    let t = arco_em_polilinha(PROGRAMA_A, 30);
    let c = conferir_a(&t).expect("30 cordas de 3° seguem o arco dentro da tolerância");
    assert_eq!(c.trechos.len(), 37, "a broca, 30 cordas e as demais");
    let cortes = c
        .trechos
        .iter()
        .filter(|t| matches!(t.movimento, Movimento::Corte { .. }))
        .count();
    assert_eq!(
        cortes, 36,
        "os 30 G1 da sequência e os 6 cortes retos; só a hélice é arco"
    );
}

#[test]
fn sequencia_de_g1_grossa_no_lugar_do_arco_e_recusada() {
    let t = arco_em_polilinha(PROGRAMA_A, 15);
    conferir_a(&t).expect_err("cordas de 6° deixam o meio do segmento 68 µm fora do arco");
}
