//! Testes do conferidor independente do G-code (`fabricacao::conferidor`).
//!
//! Os textos de G-code são escritos à mão (`PROGRAMA_A` a `PROGRAMA_D` e `PROGRAMA_ESTILOS`) ou
//! montados por `programa_gerado`, que aplica a conta das coordenadas, escrita aqui de novo, para
//! cada montagem da chapa. A trajetória esperada é escrita à mão, em micrômetros da chapa. Nada aqui
//! chama o gerador nem o conferidor para achar o número esperado.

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
    /// conta que o conferidor desfaz, escrita aqui de novo.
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
        // Igual à altura segura: as regras da altura de troca têm os testes delas.
        altura_de_troca: 10_000,
        casas,
        troca_so_com_t,
    })
}

fn conferir_a(texto: &str) -> Result<Conferido, Vec<Divergencia>> {
    conferir_em(texto, A, false, 2)
}

/// Troca a primeira ocorrência de `de` por `para`.
fn subst(t: &str, de: &str, para: &str) -> String {
    assert!(t.contains(de), "falta {de:?} no programa");
    t.replacen(de, para, 1)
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

/// Recusado, e pelo motivo certo: a primeira divergência é na linha dada e fala do problema.
fn recusa(nome: &str, r: Result<Conferido, Vec<Divergencia>>, linha: usize, motivo: &str) {
    match r {
        Ok(_) => panic!("«{nome}» passou e não devia"),
        Err(erros) => {
            let d = erros.first().expect("Err nunca vazio");
            assert!(
                d.linha == linha && d.mensagem.contains(motivo),
                "«{nome}» devia ser recusado na linha {linha} por «{motivo}»: {erros:?}"
            );
        }
    }
}

#[test]
fn mutacoes_do_programa_bom_sao_recusadas_pelo_motivo_certo() {
    // (nome, o que sai, o que entra, linha, motivo)
    let trocas = [
        (
            "G3 por G2",
            "G3 X200.000",
            "G2 X200.000",
            23,
            "mais de meia volta",
        ),
        (
            "sinal de J",
            "I0.000 J50.000",
            "I0.000 J-50.000",
            23,
            "centro (I e J)",
        ),
        (
            "sinal de I",
            "I-50.000 J0.000",
            "I50.000 J0.000",
            25,
            "centro (I e J)",
        ),
        (
            "Z 1 mm mais fundo",
            "Z-19.000 F1500",
            "Z-20.000 F1500",
            21,
            "abaixo do limite",
        ),
        (
            "Z 1 mm mais raso",
            "Z-19.000 F1500",
            "Z-18.000 F1500",
            21,
            "vai até",
        ),
        (
            "Y 0,05 mm a mais",
            "G1 X50.000 Y350.000",
            "G1 X50.000 Y350.050",
            26,
            "vai até",
        ),
        (
            "X do arco 0,05 mm a mais",
            "G1 X150.000 Y50.000",
            "G1 X150.050 Y50.000",
            23,
            "raio",
        ),
        (
            "furo 0,05 mm ao lado",
            "G0 X100.000",
            "G0 X100.050",
            12,
            "começa em",
        ),
        (
            "apagar um corte",
            "G1 X50.000 Y350.000\n",
            "",
            26,
            "vai até",
        ),
        (
            "repetir um corte",
            "G1 X50.000 Y350.000\n",
            "G1 X50.000 Y350.000\nG1 X50.000 Y350.000\n",
            27,
            "vai até",
        ),
        (
            "repetir o último corte",
            "G1 X50.000 Y50.000\n",
            "G1 X50.000 Y50.000\nG1 X50.000 Y50.000\n",
            28,
            "corte a mais",
        ),
        (
            "apagar o último corte",
            "G1 X50.000 Y50.000\n",
            "",
            0,
            "corte faltando",
        ),
        (
            "trocar dois cortes de ordem",
            "G1 X50.000 Y350.000\nG1 X50.000 Y50.000\n",
            "G1 X50.000 Y50.000\nG1 X50.000 Y350.000\n",
            26,
            "vai até",
        ),
        (
            "apagar a subida antes da troca",
            "F3000\nG0 Z10.000\n",
            "F3000\n",
            14,
            "faltou subir",
        ),
        (
            "apagar a subida do fim",
            "Y50.000\nG0 Z10.000\nM5\n",
            "Y50.000\nM5\n",
            29,
            "acaba com a ferramenta",
        ),
        (
            "apagar o Z depois da troca",
            "Y50.000\nG0 Z10.000\n",
            "Y50.000\n",
            20,
            "Z de partida",
        ),
        (
            "apagar todo Z depois da troca",
            "T2 M6\nG0 G53 Z0.000\n",
            "T2 M6\n",
            18,
            "sem o programa ter dito o Z",
        ),
        ("apagar M3", "S18000 M3", "S18000", 12, "fuso parado"),
        ("apagar S", "S18000 M3", "M3", 12, "sem S"),
        ("S errado", "S18000 M3", "S12000 M3", 12, "S12000"),
        ("F errado", "F1500", "F1000", 21, "F1000"),
        ("apagar F", " F3000", "", 12, "sem F"),
        ("F da broca na fresa", " F1500", "", 21, "F3000"),
        ("F zero", "F3000", "F0", 12, "sem F"),
        ("T errado", "T1 M6", "T2 M6", 8, "G43 H1 com a T2"),
        (
            "T fora do cadastro",
            "T1 M6",
            "T7 M6",
            6,
            "T7 não está no cadastro",
        ),
        ("M6 sem T", "T1 M6", "M6", 6, "M6 sem T"),
        ("H errado", "G43 H1", "G43 H2", 8, "G43 H2 com a T1"),
        ("G43 sem H", "G43 H1", "G43", 8, "sem H"),
        (
            "apagar o G43 da segunda",
            "G43 H2\n",
            "",
            19,
            "sem o comprimento dela",
        ),
        (
            "G49 antes do corte",
            "G1 Z-19.000 F1500",
            "G49\nG0 Z10.000\nG1 Z-19.000 F1500",
            22,
            "sem o comprimento dela",
        ),
        ("M30 apagado", "M30\n", "", 30, "«%»"),
        ("M30 e % apagados", "M30\n%\n", "", 0, "M2 nem M30"),
        (
            "corte depois do M30",
            "M30\n%\n",
            "M30\n%\nG1 X60.000\n",
            32,
            "depois do fim",
        ),
        ("G91", "G90 G21", "G91 G21", 4, "G91"),
        ("G20", "G21 G17", "G20 G17", 4, "G20"),
        ("G18", "G21 G17", "G21 G18", 4, "G18"),
        ("G41", "G40 G49", "G41 G49", 4, "G41"),
        ("G92", "G43 H1", "G92 Z0", 8, "G92"),
        (
            "ciclo G81",
            "G1 Z-19.000 F3000",
            "G81 Z-19.000 F3000",
            12,
            "G81",
        ),
        ("G54.1", "G54\n", "G54.1\n", 4, "número inteiro"),
        ("M4", "S18000 M3", "S18000 M4", 9, "M4"),
        ("M3 e M5 juntos", "S18000 M3", "S18000 M3 M5", 9, "M3 e M5"),
        (
            "volta inteira",
            "G3 X200.000 Y100.000",
            "G3 X150.000 Y50.000",
            23,
            "volta inteira",
        ),
        ("arco sem centro", " I0.000 J50.000", "", 23, "sem I nem J"),
        (
            "I numa reta",
            "G1 X50.000 Y50.000",
            "G1 X50.000 Y50.000 I1.",
            27,
            "fora de um arco",
        ),
        (
            "arco virou reta",
            "G3 X200.000 Y100.000 I0.000 J50.000",
            "G1 X200.000 Y100.000",
            23,
            "a reta passa a",
        ),
        (
            "vírgula decimal",
            "Z-19.000 F3000",
            "Z-19,000 F3000",
            12,
            "«,»",
        ),
        ("variável", "Z-19.000 F3000", "Z#1 F3000", 12, "sem número"),
        ("conta", "Z-19.000 F3000", "Z[1-20] F3000", 12, "sem número"),
        (
            "espaço no número",
            "Z-19.000 F3000",
            "Z-1 9.000 F3000",
            12,
            "«9»",
        ),
        (
            "quatro casas",
            "Z-19.000 F3000",
            "Z-19.0001 F3000",
            12,
            "3 casas",
        ),
        (
            "letra repetida",
            "Z-19.000 F3000",
            "Z-19.000 Z-19.000 F3000",
            12,
            "duas vezes",
        ),
        (
            "palavra R",
            "Z-19.000 F1500",
            "Z-19.000 R5 F1500",
            21,
            "palavra R",
        ),
        ("palavra K", "J50.000", "J50.000 K0", 23, "palavra K"),
        ("P solto", "G43 H1", "G43 H1 P1", 8, "P fora"),
        ("H solto", "G43 H1", "H1", 8, "H sem G43"),
        (
            "número gigante",
            "G0 X100.000",
            "G0 X9223372036854775807",
            10,
            "grande demais",
        ),
        (
            "dois G de movimento",
            "G1 Z-19.000 F3000",
            "G0 G1 Z-19.000 F3000",
            12,
            "dois G de movimento",
        ),
        (
            "fora do curso",
            "G0 X100.000",
            "G0 X2500.000",
            10,
            "fora do curso",
        ),
        (
            "fora do curso, lado negativo",
            "Y50.000\nG0 Z10",
            "Y-0.010\nG0 Z10",
            19,
            "fora do curso",
        ),
        (
            "rápido dentro do material",
            "G1 Z-19.000 F3000\n",
            "G1 Z-19.000 F3000\nG0 X120.000\n",
            13,
            "arrastaria",
        ),
        (
            "corte virou rápido",
            "G1 X50.000 Y350.000",
            "G0 X50.000 Y350.000",
            26,
            "arrastaria",
        ),
        (
            "descida em rápido",
            "G1 Z-19.000 F3000",
            "G0 Z-19.000 F3000",
            12,
            "velocidade máxima",
        ),
        (
            "rápido baixo demais",
            "G0 Z10.000",
            "G0 Z9.000",
            11,
            "abaixo da altura segura",
        ),
        (
            "rápido na diagonal",
            "Y100.000\nG0 Z10",
            "Y100.000\nG0 X101. Z10",
            11,
            "junto com Z",
        ),
        ("troca com o fuso ligado", "M5\n", "", 14, "fuso ligado"),
        (
            "comentário sem fechar",
            "A-01-01)",
            "A-01-01",
            3,
            "comentário aberto",
        ),
        (
            "comentário engole um corte",
            "G1 X50.000 Y350.000",
            "(G1 X50.000 Y350.000)",
            27,
            "vai até",
        ),
        (
            "CR solto num comentário",
            "(FURO A-01-01)",
            "(FURO\rA-01-01)",
            3,
            "controle",
        ),
        (
            "G53 em corte",
            "G1 Z-19.000 F3000",
            "G1 G53 Z-19.000 F3000",
            12,
            "G53 sem G0",
        ),
        (
            "G53 X com o Z embaixo",
            "G0 Z10.000\nM5\n",
            "G0 G53 X0\nM5\n",
            13,
            "sem o Z recolhido",
        ),
        (
            "G53 na diagonal",
            "G0 G53 Z0.000\nT1",
            "G0 G53 X0 Z0\nT1",
            5,
            "sem o Z recolhido",
        ),
        (
            "M desconhecido com eixo",
            "G0 X100.000",
            "M98 X100.000",
            10,
            "M98 com coordenada",
        ),
        (
            "posição depois de M desconhecido",
            "G1 X50.000 Y50.000\n",
            "M98 P1\nG1 X50.000 Y50.000\n",
            28,
            "X e o Y de partida",
        ),
        ("% no meio", "M5\n", "%\nM5\n", 14, "«%»"),
        (
            "espera e movimento",
            "G1 Z-19.000 F3000",
            "G4 G1 Z-19.000 F3000",
            12,
            "espera",
        ),
        (
            "F só na linha de espera",
            "G1 Z-19.000 F3000",
            "G4 P1 F3000\nG1 Z-19.000",
            13,
            "sem F",
        ),
        (
            "eixo sem modo depois de G80",
            "G1 X50.000 Y50.000",
            "G80 X50.000 Y50.000",
            27,
            "sem G0, G1",
        ),
    ];
    for (nome, sai, entra, linha, motivo) in trocas {
        recusa(
            nome,
            conferir_a(&subst(PROGRAMA_A, sai, entra)),
            linha,
            motivo,
        );
    }
}

/// Um rasgo com duas meias voltas, a segunda em hélice, sem G43 nem G53, com 2 casas. Começa na
/// troca, sem dizer o Z: quem leva a ferramenta ao alto é a máquina. Linha 7: a primeira meia volta.
const PROGRAMA_D: &str = "G90 G21 G17 G40 G49 G80 G94
M6 T2
S18000 M3
G0 Z10.00
G0 X100.00 Y100.00
G1 Z-5.00 F1500
G2 X200.00 Y100.00 I50.00 J0.00 F6000
G1 Y60.00
G2 X100.00 Y60.00 Z-8.00 I-50.00 J0.00 F1500
G0 Z10.00
M5
M30
";

fn uma_operacao(movimentos: Vec<Movimento>) -> Vec<Operacao> {
    vec![Operacao {
        tipo: TipoDeOperacao::Rasgo,
        ferramenta: 2,
        peca: String::new(),
        movimentos,
    }]
}

fn rapido(x: i64, y: i64, z: i64) -> Movimento {
    Movimento::Rapido { x, y, z }
}

fn reta(x: i64, y: i64, z: i64, avanco: u32) -> Movimento {
    Movimento::Corte { x, y, z, avanco }
}

fn arco(fim: (i64, i64, i64), centro: (i64, i64), horario: bool, avanco: u32) -> Movimento {
    Movimento::Arco {
        x: fim.0,
        y: fim.1,
        z: fim.2,
        cx: centro.0,
        cy: centro.1,
        horario,
        avanco,
    }
}

fn operacoes_d() -> Vec<Operacao> {
    uma_operacao(vec![
        rapido(100_000, 100_000, 10_000),
        reta(100_000, 100_000, -5_000, 1_500),
        arco((200_000, 100_000, -5_000), (150_000, 100_000), true, 6_000),
        reta(200_000, 60_000, -5_000, 6_000),
        arco((100_000, 60_000, -8_000), (150_000, 60_000), true, 1_500),
        rapido(100_000, 60_000, 10_000),
    ])
}

fn conferir_ops(
    texto: &str,
    ops: &[Operacao],
    mesa: &Mesa,
    casas: u8,
    troca_so_com_t: bool,
) -> Result<Conferido, Vec<Divergencia>> {
    let segura = i64::from(mesa.altura_segura.um());
    conferir_na_altura(texto, ops, mesa, casas, troca_so_com_t, segura)
}

fn conferir_na_altura(
    texto: &str,
    ops: &[Operacao],
    mesa: &Mesa,
    casas: u8,
    troca_so_com_t: bool,
    altura_de_troca: i64,
) -> Result<Conferido, Vec<Divergencia>> {
    conferir(&ParaConferir {
        texto,
        operacoes: ops,
        mesa,
        ferramentas: &ferramentas_do_cadastro(),
        comprimento: COMPRIMENTO,
        largura: LARGURA,
        espessura: ESPESSURA,
        passar: PASSAR,
        altura_de_troca,
        casas,
        troca_so_com_t,
    })
}

fn conferir_d(texto: &str) -> Result<Conferido, Vec<Divergencia>> {
    conferir_ops(texto, &operacoes_d(), &A.mesa(), 2, false)
}

#[test]
fn programa_sem_g53_que_comeca_na_troca_e_aceito() {
    let c = conferir_d(PROGRAMA_D).expect("o programa D passa");
    assert_eq!(c.trechos.len(), 4);
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    let so_t = subst(PROGRAMA_D, "M6 T2", "T2");
    conferir_ops(&so_t, &operacoes_d(), &A.mesa(), 2, true).expect("o mesmo, trocando só com T");
    let t_m6 = conferir_ops(PROGRAMA_D, &operacoes_d(), &A.mesa(), 2, true);
    t_m6.expect("o M6 na linha do T é a mesma troca");
}

#[test]
fn mutacoes_do_rasgo_sao_recusadas_pelo_motivo_certo() {
    for (nome, sai, entra, linha, motivo) in [
        // Meia volta: G2 e G3 têm o mesmo raio, as mesmas pontas e o mesmo tamanho. Só o sentido
        // comparado com o da trajetória mostra a troca.
        (
            "G2 por G3 na meia volta",
            "G2 X200",
            "G3 X200",
            7,
            "gira no sentido anti-horário",
        ),
        // As duas ferramentas têm a mesma rotação e aqui não há H: só a comparação mostra.
        ("ferramenta trocada", "M6 T2", "M6 T1", 6, "pede a T2"),
        // Um arco raso com as mesmas pontas: centro 5 mm abaixo, 50,25 mm de raio.
        (
            "centro fora do lugar",
            "I50.00 J0.00 F6000",
            "I50.00 J-5.00 F6000",
            7,
            "centro do arco",
        ),
        ("hélice que não desce", " Z-8.00", "", 9, "vai até"),
        (
            "X e Y logo depois da troca",
            "G0 Z10.00\nG0 X100",
            "G0 X100",
            4,
            "sem o programa ter dito o Z",
        ),
    ] {
        recusa(
            nome,
            conferir_d(&subst(PROGRAMA_D, sai, entra)),
            linha,
            motivo,
        );
    }
}

#[test]
fn troca_com_t_e_a_ferramenta_baixa_e_recusada() {
    // A mesma regra do M6 com Z conhecido abaixo da altura segura, nas duas formas de troca.
    let baixo = |troca: &str| {
        format!(
            "G90 G21 G17\nT2 M6\nS18000 M3\nG0 Z10.\nG0 X1. Y1.\nG1 Z-5. F1500\nM5\n{troca}\nM30\n"
        )
    };
    recusa("M6", conferir_d(&baixo("T1 M6")), 8, "faltou subir");
    let r = conferir_ops(&baixo("T1"), &operacoes_d(), &A.mesa(), 2, true);
    recusa("T", r, 8, "faltou subir");
}

#[test]
fn comprimento_mudado_com_o_z_ja_dito_pede_o_z_de_novo() {
    // O Z10 dito antes do H2 já é erro; dito com ele, o G49 depois deixa a altura sem se saber até o
    // próximo Z.
    let t = subst(PROGRAMA_D, "G0 Z10.00\n", "G0 Z10.00\nG43 H2\n");
    recusa("G43 tarde", conferir_d(&t), 4, "sem o comprimento dela");
    let t = subst(PROGRAMA_D, "G0 Z10.00\n", "G0 G43 H2 Z10.00\nG49\n");
    recusa("G49 cedo", conferir_d(&t), 6, "mudar o comprimento");
    let t = subst(PROGRAMA_D, "G0 Z10.00\n", "G0 G43 H2 Z10.00\n");
    conferir_d(&t).expect("G43 na linha do Z vale para este Z");
    let t = subst(PROGRAMA_D, "G0 Z10.00\n", "G43 H2\nG0 Z10.00\n");
    let t = subst(&t, "M30", "G49\nM30");
    conferir_d(&t).expect("G49 no fim, com a fresa no alto, não atrapalha");
}

#[test]
fn g53_z_so_recolhe_em_zero() {
    let t = subst(PROGRAMA_A, "T2 M6\nG0 G53 Z0.000", "T2 M6\nG0 G53 Z-5.000");
    recusa("G53 Z-5", conferir_a(&t), 19, "sem o programa ter dito o Z");
    // Antes da troca, a altura não importa: passa, com o aviso.
    let t = subst(PROGRAMA_A, "G0 G53 Z0.000\nT1", "G0 G53 Z-5.000\nT1");
    let c = conferir_a(&t).expect("outro Z em G53 é aviso");
    assert_eq!(c.avisos.len(), 1, "{:?}", c.avisos);
    assert_eq!(c.avisos[0].linha, 5);
    assert!(
        c.avisos[0].mensagem.starts_with("G53 Z-5.000 não é"),
        "{:?}",
        c.avisos
    );
    let t = subst(PROGRAMA_A, "M30", "G0 G53 Z0\nG0 G53 X0 Y0\nM30");
    conferir_a(&t).expect("estacionar com o Z recolhido na linha de antes");
}

#[test]
fn t_pedida_duas_vezes_vale_a_ultima_com_aviso() {
    let c = conferir_a(&subst(PROGRAMA_A, "T1 M6", "T2\nT1 M6")).expect("vale a T1");
    assert_eq!(c.avisos.len(), 1, "{:?}", c.avisos);
    assert_eq!(c.avisos[0].linha, 7);
    let c = conferir_a(&subst(PROGRAMA_A, "T1 M6", "T1\nT1 M6")).expect("a mesma T");
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    // Pedir a próxima durante o corte (a máquina já a vai buscando) é o uso normal.
    let c = conferir_a(&subst(PROGRAMA_A, "F3000", "F3000 T2")).expect("T2 adiantada");
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
}

#[test]
fn barriga_do_arco_fora_da_mesa_e_recusada() {
    // Meia volta por baixo, de (200, y) a (100, y), raio 50: chega a y - 50. As pontas estão
    // sempre dentro da mesa.
    let caso = |y: i64| {
        let ops = uma_operacao(vec![
            rapido(200_000, y, 10_000),
            reta(200_000, y, -5_000, 1_500),
            arco((100_000, y, -5_000), (150_000, y), true, 1_500),
            rapido(100_000, y, 10_000),
        ]);
        let y = mm3(y);
        let t = format!(
            "G90 G21 G17\nT2 M6\nS18000 M3\nG0 Z10.\nG0 X200. Y{y}\nG1 Z-5. F1500\nG2 X100. Y{y} I-50. J0.\nG0 Z10.\nM5\nM30\n"
        );
        conferir_ops(&t, &ops, &A.mesa(), 2, false)
    };
    caso(50_000).expect("encosta na borda da mesa, em Y 0");
    recusa(
        "1 mm para fora",
        caso(49_000),
        7,
        "Y -1.000 mm, fora do curso",
    );
}

#[test]
fn arredondamento_para_duas_casas_passa() {
    // Medidas que não cabem em 2 casas, com o texto arredondado à mão. A altura segura (10,004)
    // arredonda para baixo e o fundo (-19 na chapa de 18) fica no limite.
    let mut mesa = A.mesa();
    mesa.altura_segura = Medida::de_um(10_004);
    mesa.tamanho_x = Medida::de_um(200_005);
    let ops = uma_operacao(vec![
        rapido(100_004, 100_006, 10_004),
        reta(100_004, 100_006, -19_000, 1_500),
        arco((150_004, 50_006, -19_000), (150_004, 100_006), false, 1_500),
        arco(
            (200_004, 100_006, -19_000),
            (150_004, 100_006),
            false,
            1_500,
        ),
        // Um quarto de volta de 6 µm de raio: some no arredondamento e vira uma reta.
        arco((200_005, 100_012, -19_000), (200_004, 100_009), true, 1_500),
        rapido(200_005, 100_012, 10_004),
    ]);
    let t = "G90 G21 G17\nT2 M6\nS18000 M3\nG0 Z10.00\nG0 X100.00 Y100.01\nG1 Z-19.00 F1500\n\
             G3 X150.00 Y50.01 I50.00 J0.00\nG3 X200.00 Y100.01 I0.00 J50.00\n\
             G1 X200.01 Y100.01\nG0 Z10.00\nM5\nM30\n";
    let c = conferir_ops(t, &ops, &mesa, 2, false).expect("só arredondamento");
    assert_eq!(c.trechos.len(), 4);
    // Com 3 casas não há o que arredondar: o mesmo texto está 4 a 6 µm fora.
    recusa(
        "3 casas",
        conferir_ops(t, &ops, &mesa, 3, false),
        4,
        "abaixo da altura segura",
    );
}

/// Troca a hélice de A (linha 25: de 0° a 90° em volta de (150, 300), Z de -10 a -19) por retas,
/// uma por par (graus, Z).
fn helice_em_retas(pontos: &[(f64, i64)]) -> String {
    let retas: String = pontos
        .iter()
        .map(|(graus, z)| {
            let a = graus.to_radians();
            let x = (150_000.0 + 50_000.0 * a.cos()).round() as i64;
            let y = (300_000.0 + 50_000.0 * a.sin()).round() as i64;
            format!("G1 X{} Y{} Z{}\n", mm3(x), mm3(y), mm3(*z))
        })
        .collect();
    subst(
        PROGRAMA_A,
        "G3 X150.000 Y350.000 Z-19.000 I-50.000 J0.000\n",
        &retas,
    )
}

/// De 3 em 3 graus: 9 mm em 30 retas são 0,3 mm por reta.
fn helice_certa() -> Vec<(f64, i64)> {
    (1..=30_i32)
        .map(|k| (f64::from(k * 3), -10_000 - 300 * i64::from(k)))
        .collect()
}

#[test]
fn helice_em_retas_e_aceita_e_os_desvios_sao_recusados() {
    let certa = helice_certa();
    let c = conferir_a(&helice_em_retas(&certa)).expect("a hélice em retas de 3 graus");
    assert_eq!(c.trechos.len(), 37);

    // A décima reta (linha 34) desce 0,03 mm a mais (a folga é 0,02), e a seguinte volta ao lugar.
    let mut v = certa.clone();
    v[9].1 -= 30;
    recusa(
        "Z fora",
        conferir_a(&helice_em_retas(&v)),
        34,
        "descer por igual",
    );

    // Volta sobre o próprio corte.
    let mut v = certa.clone();
    v.insert(10, certa[8]);
    recusa(
        "volta",
        conferir_a(&helice_em_retas(&v)),
        35,
        "não anda no sentido",
    );

    // Para antes do fim.
    let v = &certa[..29];
    recusa(
        "falta",
        conferir_a(&helice_em_retas(v)),
        54,
        "a reta passa a",
    );
}

#[test]
fn retas_que_passam_do_fim_do_arco_sao_recusadas() {
    // O primeiro arco de A (Z constante): de 4 em 4 graus pula o fim, a 90°, dá mais uma volta e só
    // então para nele. Está sempre sobre o círculo e termina no lugar certo.
    let mut graus: Vec<i32> = (1..=112).map(|k| k * 4).collect();
    graus.push(450);
    let retas: String = graus
        .iter()
        .map(|g| {
            let a = f64::from(g - 90).to_radians();
            let x = (150_000.0 + 50_000.0 * a.cos()).round() as i64;
            let y = (100_000.0 + 50_000.0 * a.sin()).round() as i64;
            format!("G1 X{} Y{}\n", mm3(x), mm3(y))
        })
        .collect();
    let t = subst(PROGRAMA_A, "G3 X200.000 Y100.000 I0.000 J50.000\n", &retas);
    // 92° é a 23ª reta, na linha 45.
    recusa("volta a mais", conferir_a(&t), 45, "passa do fim");
}

#[test]
fn coordenada_sem_ponto_e_troca_de_origem_dao_aviso() {
    let c = conferir_a(&subst(PROGRAMA_A, "G0 X100.000", "G0 X100")).expect("X100 é 100 mm");
    assert_eq!(c.avisos.len(), 1, "{:?}", c.avisos);
    assert_eq!(c.avisos[0].linha, 10);
    assert!(c.avisos[0].mensagem.contains("sem ponto decimal:"));
    let c = conferir_a(&subst(PROGRAMA_A, "T2 M6", "G55 T2 M6")).expect("outra origem é aviso");
    assert_eq!(c.avisos.len(), 1, "{:?}", c.avisos);
    assert_eq!(c.avisos[0].linha, 15);
    assert!(c.avisos[0].mensagem.contains("G54 para G55:"));
}

#[test]
fn modos_nao_declarados_dao_aviso_cada_um() {
    let c = conferir_a(&subst(PROGRAMA_A, "G90 G21 G17 ", "")).expect("são avisos");
    assert_eq!(c.avisos.len(), 3, "{:?}", c.avisos);
    for (aviso, codigo) in c.avisos.iter().zip(["G90", "G21", "G17"]) {
        assert_eq!(aviso.linha, 0, "é do programa todo");
        assert!(aviso.mensagem.contains(codigo), "{aviso:?}");
    }
    // Sem nenhum arco, o plano não importa.
    let ops = uma_operacao(vec![
        rapido(1_000, 1_000, 10_000),
        reta(1_000, 1_000, -5_000, 1_500),
    ]);
    let t = "G90 G21 G40 G49 G80 G94\nT2 M6\nS18000 M3\nG0 Z10.\nG0 X1. Y1.\nG1 Z-5. F1500\nG0 Z10.\nM5\nM2\n";
    let c = conferir_ops(t, &ops, &A.mesa(), 2, false).expect("furo só com G1");
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
}

#[test]
fn programa_que_nao_corta_nada_e_recusado() {
    recusa("vazio", conferir_a(""), 0, "M2 nem M30");
    recusa(
        "só M30",
        conferir_a("G90\nG0 Z10.\nM30\n"),
        0,
        "não corta nada",
    );
    let c = conferir_ops("G0 Z10.\r\nM30\r\n", &[], &A.mesa(), 2, false).expect("nada a cortar");
    assert!(c.trechos.is_empty());
    recusa(
        "corta sem operação",
        conferir_ops(PROGRAMA_D, &[], &A.mesa(), 2, false),
        6,
        "corte a mais",
    );
}

#[test]
fn fim_de_linha_do_windows_e_aceito() {
    conferir_a(&PROGRAMA_A.replace('\n', "\r\n")).expect("CR e LF");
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
    assert!(
        c.avisos.iter().any(|a| a.mensagem.contains("M98")),
        "{:?}",
        c.avisos
    );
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
    assert!(
        c.avisos.iter().any(|a| a.mensagem.contains("G90")),
        "{:?}",
        c.avisos
    );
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

#[test]
fn reta_minuscula_no_lugar_de_uma_volta_quase_inteira_e_recusada() {
    // De (100, y) a (100, 60) anti-horário em volta de (50, 60): com `y` pouco acima de 60, a volta é
    // quase inteira, e as pontas estão a centésimos uma da outra.
    let ops = |y: i64| {
        uma_operacao(vec![
            rapido(100_000, y, 10_000),
            reta(100_000, y, -5_000, 1_500),
            arco((100_000, 60_000, -5_000), (50_000, 60_000), false, 6_000),
            rapido(100_000, 60_000, 10_000),
        ])
    };
    let texto = |y: &str| {
        format!(
            "G90 G21 G17\nT2 M6\nS18000 M3\nG0 Z10.\nG0 X100. Y{y}\nG1 Z-5. F1500\nG1 X100. Y60. F6000\nG0 Z10.\nM5\nM30\n"
        )
    };
    recusa(
        "volta trocada por reta",
        conferir_ops(&texto("60.005"), &ops(60_005), &A.mesa(), 3, false),
        7,
        "mais de meia volta",
    );
    // Até 4 µm a volta não existe: são as pontas invertidas pelo arredondamento.
    conferir_ops(&texto("60.004"), &ops(60_004), &A.mesa(), 3, false).expect("pontas juntas");
}

#[test]
fn zero_sem_ponto_nao_da_aviso() {
    // X0 é zero em qualquer unidade; X100 sem ponto pode ser 0,1 mm.
    let c = conferir_a(&subst(PROGRAMA_A, "M30", "G0 X0 Y0\nM30")).expect("X0 e Y0");
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
}

// ---------------------------------------------------------------------------------------------
// Comprimento da ferramenta, altura de troca e fuso no fim
// ---------------------------------------------------------------------------------------------

/// A trajetória de A sem nenhum G53: toda viagem longa a 50 mm da chapa. Linha 2: a primeira troca;
/// 12, a segunda; 28, o estacionamento.
const PROGRAMA_E: &str = "G21 G17 G90 G94 G40 G49 G80 M5
M6 T1
G43 H1
S18000 M3
G0 Z50.
G0 X100. Y100.
G0 Z10.
G1 Z-19. F3000
G0 Z10.
G0 Z50.
M5
M6 T2
G43 H2
S18000 M3
G0 Z50.
G0 X50. Y50.
G0 Z10.
G1 Z-19. F1500
G1 X150. F6000
G3 X200. Y100. I0. J50.
G1 Y300. Z-10.
G3 X150. Y350. Z-19. I-50. J0.
G1 X50.
G1 Y50.
G0 Z10.
G0 Z50.
M5
G0 X0 Y0
M30
";

fn conferir_e(texto: &str) -> Result<Conferido, Vec<Divergencia>> {
    conferir_na_altura(texto, &operacoes(), &A.mesa(), 3, false, 50_000)
}

#[test]
fn programa_com_altura_de_troca_passa_sem_aviso() {
    let c = conferir_e(PROGRAMA_E).expect("o programa E passa");
    assert_eq!(c.trechos.len(), 8);
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    for (nome, sai, entra) in [
        (
            "G43 na linha do Z",
            "G43 H1\nS18000 M3\nG0 Z50.",
            "S18000 M3\nG0 G43 H1 Z50.",
        ),
        (
            "recolhido em vez da altura de troca",
            "G0 Z50.\nM5\nM6 T2\nG43 H2\nS18000 M3\nG0 Z50.",
            "G0 G53 Z0\nM5\nM6 T2\nG43 H2\nS18000 M3\nG0 G53 Z0",
        ),
        (
            "G49 no fim, só com G53 depois",
            "M5\nG0 X0 Y0",
            "M5\nG49\nG0 G53 Z0\nG0 G53 X0 Y0",
        ),
        (
            "M5 na linha do fim",
            "M5\nG0 X0 Y0\nM30",
            "G0 X0 Y0\nM5 M30",
        ),
    ] {
        let r = conferir_e(&subst(PROGRAMA_E, sai, entra));
        assert!(r.is_ok(), "{nome}: {r:?}");
    }
}

#[test]
fn z_sem_o_comprimento_da_ferramenta_ativa_e_recusado() {
    for (nome, sai, entra, linha, motivo) in [
        (
            "sem o G43 da primeira",
            "G43 H1\n",
            "",
            4,
            "sem o comprimento dela (G43 H1)",
        ),
        (
            "sem o G43 da segunda",
            "G43 H2\n",
            "",
            14,
            "sem o comprimento dela (G43 H2)",
        ),
        (
            "G49 e Z no fim",
            "M5\nG0 X0 Y0",
            "M5\nG49\nG0 Z50.\nG0 X0 Y0",
            29,
            "sem o comprimento dela",
        ),
        (
            "G49 e X/Y no fim",
            "M5\nG0 X0 Y0",
            "M5\nG49\nG0 X0 Y0",
            29,
            "mudar o comprimento",
        ),
        (
            "Z antes do G43, com o H da anterior",
            "M6 T2\n",
            "M6 T2\nG0 Z50.\n",
            13,
            "sem o comprimento dela",
        ),
        (
            "G49 e Z antes da troca",
            "M5\nM6 T2",
            "M5\nG49\nG0 Z50.\nM6 T2",
            13,
            "sem o comprimento dela",
        ),
        (
            "Z antes da primeira troca",
            "M6 T1",
            "G0 Z50.\nM6 T1",
            2,
            "antes da primeira troca",
        ),
    ] {
        recusa(
            nome,
            conferir_e(&subst(PROGRAMA_E, sai, entra)),
            linha,
            motivo,
        );
    }
    // A mesma ferramenta de volta ao fuso: o H de antes da troca não conta.
    let ops = uma_operacao(vec![
        rapido(1_000, 1_000, 10_000),
        reta(1_000, 1_000, -5_000, 1_500),
    ]);
    let t = "G90 G21 G17\nT2 M6\nG43 H2\nT2 M6\nS18000 M3\nG0 Z50.\nG0 X1. Y1.\nG0 Z10.\nG1 Z-5. F1500\nG0 Z50.\nM5\nM30\n";
    let r = conferir_na_altura(t, &ops, &A.mesa(), 3, false, 50_000);
    recusa("H de antes do M6", r, 6, "sem o comprimento dela");
}

#[test]
fn viagem_abaixo_da_altura_de_troca_e_recusada() {
    for (nome, sai, entra, linha, motivo) in [
        (
            "troca embaixo",
            "G0 Z50.\nM5\nM6 T2",
            "M5\nM6 T2",
            11,
            "abaixo da altura de troca",
        ),
        (
            "desce onde a troca deixou",
            "G0 Z50.\nG0 X100.",
            "G0 Z10.\nG0 X100.",
            5,
            "sem se saber o X e o Y",
        ),
        (
            "sobe, e desce antes do X e Y",
            "G0 Z50.\nG0 X100.",
            "G0 Z50.\nG0 Z10.\nG0 X100.",
            6,
            "sem se saber o X e o Y",
        ),
        (
            "só o X não basta",
            "G0 X100. Y100.\nG0 Z10.",
            "G0 X100.\nG0 Z10.\nG0 Y100.",
            7,
            "sem se saber o X e o Y",
        ),
        (
            "desce no canto do zero e vai baixo até a peça",
            "G0 X100. Y100.\nG0 Z10.",
            "G0 X0 Y0\nG0 Z10.\nG0 X100. Y100.",
            8,
            "antes do primeiro corte",
        ),
        (
            "desce no canto do zero e sobe de novo",
            "G0 X100. Y100.",
            "G0 X0 Y0\nG0 Z10.\nG0 Z50.\nG0 X100. Y100.",
            9,
            "antes do primeiro corte",
        ),
        (
            "estaciona embaixo",
            "G0 Z50.\nM5\nG0 X0 Y0",
            "M5\nG0 X0 Y0",
            27,
            "depois do último corte",
        ),
        (
            "desce no estacionamento",
            "G0 X0 Y0\n",
            "G0 X0 Y0\nG0 Z10.\n",
            29,
            "depois do último corte",
        ),
        (
            "anda embaixo antes de subir para a troca",
            "G0 Z50.\nM5\nM6 T2",
            "G0 X120.\nG0 Z50.\nM5\nM6 T2",
            10,
            "depois do último corte",
        ),
        (
            "desce depois de um M que pode ter movido a máquina",
            "G0 X0 Y0\n",
            "M98 P1\nG0 Z10.\n",
            29,
            "sem se saber o X e o Y",
        ),
    ] {
        recusa(
            nome,
            conferir_e(&subst(PROGRAMA_E, sai, entra)),
            linha,
            motivo,
        );
    }
}

#[test]
fn entre_dois_cortes_da_mesma_ferramenta_vale_a_altura_segura() {
    let furo = |x: i64| {
        [
            rapido(x, 1_000, 10_000),
            reta(x, 1_000, -5_000, 1_500),
            rapido(x, 1_000, 10_000),
        ]
    };
    let ops = uma_operacao([furo(1_000), furo(90_000)].concat());
    // Zero na mesa de sacrifício: o topo da chapa é Z 18, a altura segura Z 28 e a de troca Z 68.
    let mesa = Montagem {
        sacrificio: true,
        ..A
    }
    .mesa();
    let com = |alto: &str| {
        let t = format!(
            "G90 G21 G17\nT2 M6\nS18000 M3\nG0 Z{alto}\nG0 X1. Y1.\nG0 Z28.\nG1 Z13. F1500\nG0 Z28.\nG0 X90.\nG1 Z13.\nG0 Z28.\nG0 Z{alto}\nM5\nM30\n"
        );
        conferir_na_altura(&t, &ops, &mesa, 3, false, 50_000)
    };
    com("68.").expect("a 10 mm entre os furos, a 50 mm no começo e no fim");
    recusa("67,999", com("67.999"), 4, "sem se saber o X e o Y");
}

#[test]
fn fim_com_o_fuso_ligado_e_recusado() {
    let t = subst(PROGRAMA_E, "M5\nG0 X0 Y0", "G0 X0 Y0");
    recusa(
        "sem o último M5",
        conferir_e(&t),
        28,
        "falta M5 antes do fim",
    );
    let t = subst(&t, "M30", "M2");
    recusa("com M2", conferir_e(&t), 28, "falta M5 antes do fim");
}

#[test]
fn o_que_o_programa_deixa_por_conta_da_maquina_e_aviso() {
    let avisos = |t: &str| -> Vec<String> {
        let c = conferir_e(t).expect("são avisos");
        c.avisos.into_iter().map(|a| a.mensagem).collect()
    };
    // Duas ferramentas e nenhum G43. Com uma só (programa D), nenhum aviso.
    let a = avisos(&PROGRAMA_E.replace("G43 H1\n", "").replace("G43 H2\n", ""));
    assert!(a.len() == 1 && a[0].contains("nenhum G43"), "{a:?}");
    // O que pode ter sobrado do programa anterior: um aviso só, com os que faltam.
    let a = avisos(&subst(PROGRAMA_E, "G40 G49 G80 ", ""));
    assert!(a.len() == 1 && a[0].contains("G40, G49 e G80"), "{a:?}");
    // Sem G94, o avanço por rotação do programa anterior faria do F outra velocidade.
    let a = avisos(&subst(PROGRAMA_E, "G94 G40 G49 G80 ", "G49 "));
    assert!(a.len() == 1 && a[0].contains("G40, G80 e G94"), "{a:?}");
    let a = avisos(&subst(PROGRAMA_E, "G94 ", ""));
    assert!(
        a.len() == 1 && a[0].contains("não diz G94:") && a[0].contains("avanço"),
        "{a:?}"
    );
    let a = avisos(&subst(PROGRAMA_E, "G40 G49 G80 ", "G40 G80 "));
    assert!(a.len() == 1 && a[0].contains("não diz G49:"), "{a:?}");
    // Dito só depois do primeiro movimento não vale.
    let tarde = subst(PROGRAMA_E, "G80 M5", "M5");
    let a = avisos(&subst(&tarde, "F3000\nG0 Z10.", "F3000\nG80\nG0 Z10."));
    assert!(a.len() == 1 && a[0].contains("não diz G80:"), "{a:?}");
    // M7, M8 e M9: um por código, com a linha do primeiro, e a posição continua conhecida.
    let t = subst(PROGRAMA_E, "G1 X150. F6000", "M8\nG1 X150. F6000\nM8\nM7");
    let c = conferir_e(&subst(&t, "G1 X50.\n", "G1 X50.\nM9\n")).expect("são avisos");
    assert_eq!(c.avisos.len(), 3, "{:?}", c.avisos);
    for (aviso, (codigo, linha)) in c.avisos.iter().zip([("M8 ", 19), ("M7 ", 22), ("M9 ", 27)]) {
        assert!(
            aviso.linha == linha
                && aviso.mensagem.starts_with(codigo)
                && aviso.mensagem.contains("confira qual"),
            "{aviso:?}"
        );
    }
}

/// O texto do aviso é a chave do "ciente": não leva a linha, e o repetido sai uma vez só.
#[test]
fn aviso_repetido_sai_uma_vez_e_o_texto_nao_muda_com_a_linha() {
    let com = |antes: &str| {
        let voltas = "G55\nG54\n".repeat(200);
        let t = subst(PROGRAMA_A, "G43 H1\n", &format!("{antes}{voltas}G43 H1\n"));
        conferir_a(&t).expect("são avisos").avisos
    };
    let (perto, longe) = (com(""), com("(a)\n(b)\n"));
    assert_eq!(perto.len(), 2, "{perto:?}");
    let ida = &perto[0].mensagem;
    assert!(ida.contains("G54 para G55"), "{ida}");
    assert!(perto[1].mensagem.contains("G55 para G54"));
    assert_eq!((perto[0].linha, longe[0].linha), (8, 10));
    assert_eq!(*ida, longe[0].mensagem);
    assert_eq!(perto[1].mensagem, longe[1].mensagem);
}

#[test]
fn origem_dita_so_depois_de_andar_e_aviso() {
    let sem = subst(PROGRAMA_A, " G54\n", "\n");
    assert!(conferir_a(&sem).expect("nenhuma").avisos.is_empty());
    // A broca furou na origem que estava ativa; a fresa contorna na G55.
    let c = conferir_a(&subst(&sem, "T2 M6", "G55 T2 M6")).expect("é aviso");
    assert_eq!(c.avisos.len(), 1, "{:?}", c.avisos);
    assert_eq!(c.avisos[0].linha, 15);
    let m = &c.avisos[0].mensagem;
    assert!(
        m.contains("G55") && m.contains("diga em `inicio` a origem dos cortes"),
        "{m}"
    );
    // Antes do primeiro movimento, ou na linha dele, está em tempo. O G53 não usa origem nenhuma.
    for (sai, entra) in [
        ("G43 H1\n", "G55\nG43 H1\n"),
        ("G0 X100.000 Y100.000", "G55 G0 X100.000 Y100.000"),
    ] {
        let c = conferir_a(&subst(&sem, sai, entra)).expect("em tempo");
        assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    }
    let c = conferir_a(&subst(
        &sem,
        "G0 Z10.000\nG1 Z-19.000 F3000",
        "G55\nG0 Z10.000\nG1 Z-19.000 F3000",
    ))
    .expect("é aviso");
    assert_eq!((c.avisos.len(), c.avisos[0].linha), (1, 11));
}

/// A recusa cita o M que apagou a posição só enquanto a culpa é dele, e sempre o último.
#[test]
fn recusa_por_posicao_perdida_cita_o_m_e_a_linha_dele() {
    let fim = |entra: &str| conferir_e(&subst(PROGRAMA_E, "G0 X0 Y0\nM30", entra));
    for (nome, entra, linha, motivo) in [
        ("no fim", "M11\nM30", 29, "depois do M11 (linha 28)"),
        (
            "X e Y",
            "M11\nG0 X0 Y0\nM30",
            29,
            "depois do M11 (linha 28)",
        ),
        ("o último", "M11\nM12\nM30", 30, "depois do M12 (linha 29)"),
        (
            "descida",
            "M11\nG0 Z10.\nM30",
            29,
            "depois do M11 (linha 28)",
        ),
        (
            "G53",
            "M11\nG0 G53 X0 Y0\nM30",
            29,
            "depois do M11 (linha 28)",
        ),
    ] {
        recusa(nome, fim(entra), linha, motivo);
    }
    // O G53 com outro Z veio depois: a culpa já não é do M11.
    for entra in ["M11\nG0 G53 Z-5.\nM30", "M11\nG0 Z50.\nG0 G53 Z-5.\nM30"] {
        let erros = fim(entra).expect_err("sem altura no fim");
        assert!(!erros[0].mensagem.contains("M11"), "{erros:?}");
    }
    // E a troca que vem depois do M também a tira dele.
    let t = subst(
        PROGRAMA_E,
        "S18000 M3\nG0 Z50.\nG0 X50. Y50.",
        "S18000 M3\nG0 X50. Y50.",
    );
    let erros = conferir_e(&subst(&t, "M5\nM6 T2", "M5\nM11\nM6 T2")).expect_err("sem o Z");
    assert!(!erros[0].mensagem.contains("M11"), "{erros:?}");
}

#[test]
fn xy_perdido_num_m_desconhecido_pede_o_z_e_tambem_o_xy() {
    // M11 no fim e uma descida à altura segura: dizer só o Z de novo daria a mesma recusa.
    let ruim = subst(PROGRAMA_E, "M30", "M11\nG0 Z10.\nM30");
    let erros = conferir_e(&ruim).expect_err("desce sem o X e o Y");
    let m = &erros[0].mensagem;
    assert!(
        m.contains("depois do M11") && m.contains("em seguida o X e o Y"),
        "{m}"
    );
}
