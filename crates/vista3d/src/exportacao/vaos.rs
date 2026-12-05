//! Os **vãos** entre grupos vizinhos: a folga em mm entre dois móveis ou eletrodomésticos lado a
//! lado (horizontal) ou um sobre o outro (vertical), como o vão entre a bancada e o armário aéreo.
//! É o que o Felipe pediu para a IA receber junto das larguras, alturas e profundidades.
//!
//! Só contas sobre caixas: a entrada são as caixas dos grupos no mundo, e a saída uma lista
//! ordenada e estável. O JSON (`"vaos"` em [`super::medidas`]) é só a escrita dela.
//!
//! # A regra
//!
//! Participam os grupos de **móvel** e de **decoração** (eletrodoméstico, cuba, painel...); o
//! **ambiente** (`TipoIa::Ambiente`: parede, piso, teto, azulejo, janela da cozinha de teste) não: o
//! vão que interessa é entre peças, e a parede encostaria em tudo. Atenção: **no app nada é
//! ambiente** (só a cozinha de teste marca `TipoIa::Ambiente`); paredes, piso ou janela importados
//! como decoração entram nos vãos (por exemplo, "Parede → Geladeira"). Cada grupo é a **caixa alinhada aos eixos do mundo** de todas as suas
//! peças (visíveis ou não: um móvel escondido atrás de outro ainda ocupa o lugar).
//!
//! Para cada eixo `e` (X, Y e Z) e cada par de grupos `A` e `B`, com `A` antes de `B` no eixo
//! (`A.max[e] <= B.min[e]`), há um **vão** de `B.min[e] - A.max[e]` mm quando:
//!
//! 1. **está dentro do limite**: `0 <= vão <= VAO_MAXIMO_MM` (1500 mm). Acima disso os dois não são
//!    vizinhos, são partes diferentes do ambiente. Vão 0 (encostados) entra; caixas que se
//!    sobrepõem (vão negativo, além de [`TOLERANCIA_MM`]) não têm vão;
//! 2. **se enfrentam**: nos outros dois eixos as caixas se sobrepõem em mais de [`TOLERANCIA_MM`]
//!    e a área da sobreposição é pelo menos metade da área do **menor** dos dois nesse plano
//!    (assim uma geladeira ao lado de um balcão tem vão com ele, mas um armário do outro lado do
//!    cômodo, só raspando, não). **Horizontal** (X e Y): o plano é (o outro eixo horizontal, Z), ou
//!    seja, os dois estão lado a lado **ao longo da mesma parede** e na mesma faixa de altura.
//!    **Vertical** (Z): o plano é o do piso (X, Y), ou seja, o topo do de baixo fica sob a base do
//!    de cima (bancada e aéreo);
//! 3. **ninguém ocupa o vão**: nenhum outro grupo `C` ocupa parte do trecho entre os dois no eixo
//!    (`C.min[e] < B.min[e]` e `C.max[e] > A.max[e]`, com [`TOLERANCIA_MM`]; `C` pode começar antes
//!    do vão ou terminar depois dele, como o móvel que contém um forno embutido) cobrindo metade
//!    ou mais da sobreposição de `A` e `B` no plano. Por isso o balcão não tem vão com o aéreo (a
//!    bancada ocupa o trecho entre eles), o forno não tem vão com o painel do outro lado do
//!    balcão que o contém, mas a bancada tem vão com o aéreo (o fogão sobre ela cobre só uma
//!    parte).
//!
//! Limites da regra (documentados, não corrigidos): dois grupos que cobrem 40 % cada da região
//! comum não bloqueiam, embora juntos cubram 80 %; duas peças com menos de [`TOLERANCIA_MM`] de
//! espessura no mesmo plano dão o vão nos dois sentidos (os dois com 0); e, no app, paredes e piso
//! importados entram como decoração (ver acima).
//!
//! `A` é sempre o de **menor coordenada** no eixo (à esquerda em X, à frente em Y, embaixo em Z).
//!
//! # Limite de exatidão
//!
//! Tudo vale no **sistema do mundo**: a caixa de um móvel girado de um ângulo que não é múltiplo de
//! 90 graus é a envolvente dele, maior que o móvel, e o vão calculado com ela é aproximado; o vão
//! sai com `aproximado = true` quando um dos grupos está nesse caso (o móvel cuja caixa do mundo
//! difere das medidas dele no próprio sistema). Para decoração girada a caixa também é a
//! envolvente, e o programa não tem como saber (`aproximado` não a marca).

use crate::matematica::Caixa3;

/// O maior vão considerado, em mm. Acima disso os grupos não são vizinhos.
pub const VAO_MAXIMO_MM: f64 = 1500.0;
/// Tolerância das comparações de posição e de sobreposição, em mm (cobre o arredondamento de uma
/// rotação de 90 graus e peças que "encostam").
pub const TOLERANCIA_MM: f64 = 0.5;
/// A fração da área do menor que a sobreposição precisa cobrir para os dois se enfrentarem, e da
/// sobreposição que um grupo no meio precisa cobrir para bloquear o vão.
const FRACAO_MINIMA: f64 = 0.5;

/// Um grupo para o cálculo dos vãos.
#[derive(Clone, Debug, PartialEq)]
pub struct CaixaDoGrupo {
    /// O índice do grupo no JSON (a partir de 1).
    pub indice: u32,
    /// A caixa de todas as peças do grupo, no mundo.
    pub caixa: Caixa3,
    /// `false` se a caixa do mundo é só uma envolvente aproximada do grupo (móvel girado fora dos
    /// múltiplos de 90 graus).
    pub exata: bool,
}

/// Horizontal (lado a lado, eixos X e Y) ou vertical (um sobre o outro, eixo Z).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDoVao {
    Horizontal,
    Vertical,
}

impl TipoDoVao {
    pub const fn texto(self) -> &'static str {
        match self {
            TipoDoVao::Horizontal => "horizontal",
            TipoDoVao::Vertical => "vertical",
        }
    }
}

/// Um vão entre dois grupos.
#[derive(Clone, Debug, PartialEq)]
pub struct Vao {
    pub tipo: TipoDoVao,
    /// 0 = X, 1 = Y, 2 = Z.
    pub eixo: usize,
    /// O grupo de menor coordenada no eixo (índice do JSON).
    pub grupo_a: u32,
    /// O grupo de maior coordenada no eixo.
    pub grupo_b: u32,
    /// A distância livre entre os dois, em mm (0 = encostados).
    pub vao_mm: f64,
    /// Onde o vão começa (a face de `A`) e termina (a face de `B`) no eixo, em mm do mundo.
    pub inicio_mm: f64,
    pub fim_mm: f64,
    /// Calculado com a envolvente de um móvel girado (ver o módulo).
    pub aproximado: bool,
}

impl Vao {
    /// O nome do eixo no JSON: `x`, `y` ou `z`.
    pub const fn nome_do_eixo(&self) -> &'static str {
        match self.eixo {
            0 => "x",
            1 => "y",
            _ => "z",
        }
    }
}

/// Os dois eixos do plano em que `A` e `B` se enfrentam, para o vão no eixo `e`.
const fn outros_eixos(e: usize) -> [usize; 2] {
    match e {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

/// O intervalo da sobreposição de duas caixas num eixo (`None` se não passa da tolerância).
fn sobreposicao(a: &Caixa3, b: &Caixa3, eixo: usize) -> Option<(f64, f64)> {
    let (ini, fim) = (a.min[eixo].max(b.min[eixo]), a.max[eixo].min(b.max[eixo]));
    (fim - ini > TOLERANCIA_MM).then_some((ini, fim))
}

/// A região em que as duas caixas se sobrepõem nos `eixos`: `[(ini, fim); 2]`.
fn regiao_comum(a: &Caixa3, b: &Caixa3, eixos: [usize; 2]) -> Option<[(f64, f64); 2]> {
    Some([sobreposicao(a, b, eixos[0])?, sobreposicao(a, b, eixos[1])?])
}

fn area_da_regiao(r: &[(f64, f64); 2]) -> f64 {
    (r[0].1 - r[0].0) * (r[1].1 - r[1].0)
}

fn area_da_caixa(c: &Caixa3, eixos: [usize; 2]) -> f64 {
    (c.max[eixos[0]] - c.min[eixos[0]]) * (c.max[eixos[1]] - c.min[eixos[1]])
}

/// A área em que `c` cobre a região `r` (nos `eixos`).
fn area_coberta(c: &Caixa3, r: &[(f64, f64); 2], eixos: [usize; 2]) -> f64 {
    let lado = |k: usize| {
        let (ini, fim) = (c.min[eixos[k]].max(r[k].0), c.max[eixos[k]].min(r[k].1));
        (fim - ini).max(0.0)
    };
    lado(0) * lado(1)
}

/// Calcula os vãos entre os `grupos` (só os que participam: o chamador tira o ambiente). A saída é
/// ordenada por eixo (X, Y, Z), depois pelo grupo `A` e pelo `B`.
pub fn calcular_vaos(grupos: &[CaixaDoGrupo]) -> Vec<Vao> {
    let mut saida = Vec::new();
    for eixo in 0..3 {
        let outros = outros_eixos(eixo);
        for (i, g) in grupos.iter().enumerate() {
            for (j, h) in grupos.iter().enumerate() {
                if i == j || g.caixa.e_vazia() || h.caixa.e_vazia() {
                    continue;
                }
                // `g` é o A (antes no eixo) e `h` o B (depois).
                let vao = h.caixa.min[eixo] - g.caixa.max[eixo];
                if !(-TOLERANCIA_MM..=VAO_MAXIMO_MM).contains(&vao) {
                    continue;
                }
                let Some(regiao) = regiao_comum(&g.caixa, &h.caixa, outros) else {
                    continue;
                };
                let menor = area_da_caixa(&g.caixa, outros).min(area_da_caixa(&h.caixa, outros));
                if area_da_regiao(&regiao) < FRACAO_MINIMA * menor {
                    continue;
                }
                // Alguém ocupa parte do vão? (Inclui o eletrodoméstico embutido: o móvel que o
                // contém começa antes do vão e termina depois, mas ainda ocupa o vão.)
                let bloqueado = grupos.iter().enumerate().any(|(k, c)| {
                    k != i
                        && k != j
                        && !c.caixa.e_vazia()
                        && c.caixa.min[eixo] < h.caixa.min[eixo] - TOLERANCIA_MM
                        && c.caixa.max[eixo] > g.caixa.max[eixo] + TOLERANCIA_MM
                        && area_coberta(&c.caixa, &regiao, outros)
                            >= FRACAO_MINIMA * area_da_regiao(&regiao)
                });
                if bloqueado {
                    continue;
                }
                saida.push(Vao {
                    tipo: if eixo == 2 {
                        TipoDoVao::Vertical
                    } else {
                        TipoDoVao::Horizontal
                    },
                    eixo,
                    grupo_a: g.indice,
                    grupo_b: h.indice,
                    vao_mm: vao.max(0.0),
                    inicio_mm: g.caixa.max[eixo],
                    fim_mm: h.caixa.min[eixo],
                    aproximado: !(g.exata && h.exata),
                });
            }
        }
    }
    saida.sort_by_key(|v| (v.eixo, v.grupo_a, v.grupo_b));
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    fn g(indice: u32, min: [f64; 3], max: [f64; 3]) -> CaixaDoGrupo {
        CaixaDoGrupo {
            indice,
            caixa: Caixa3 { min, max },
            exata: true,
        }
    }

    fn vaos(grupos: &[CaixaDoGrupo]) -> Vec<(usize, u32, u32, f64)> {
        calcular_vaos(grupos)
            .iter()
            .map(|v| (v.eixo, v.grupo_a, v.grupo_b, v.vao_mm))
            .collect()
    }

    #[test]
    fn lado_a_lado_na_mesma_parede_tem_vao_horizontal() {
        // Dois balcões em X, de 0 a 600 e de 650 a 1250: vão de 50 em X.
        let v = vaos(&[
            g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
            g(2, [650.0, 0.0, 0.0], [1250.0, 500.0, 870.0]),
        ]);
        assert_eq!(v, [(0, 1, 2, 50.0)]);
        // A ordem da lista não importa: A é sempre o de menor coordenada.
        let v = vaos(&[
            g(2, [650.0, 0.0, 0.0], [1250.0, 500.0, 870.0]),
            g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
        ]);
        assert_eq!(v, [(0, 1, 2, 50.0)]);
    }

    #[test]
    fn encostados_tem_vao_zero_e_sobrepostos_nao_tem_vao() {
        let v = vaos(&[
            g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
            g(2, [600.0, 0.0, 0.0], [1200.0, 500.0, 870.0]),
        ]);
        assert_eq!(v, [(0, 1, 2, 0.0)]);
        let v = vaos(&[
            g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
            g(2, [550.0, 0.0, 0.0], [1200.0, 500.0, 870.0]),
        ]);
        assert!(v.is_empty(), "{v:?}");
    }

    #[test]
    fn mais_longe_que_o_limite_ou_fora_da_faixa_nao_e_vizinho() {
        // 1600 mm de distância: passou do limite.
        assert!(
            vaos(&[
                g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
                g(2, [2200.0, 0.0, 0.0], [2800.0, 500.0, 870.0]),
            ])
            .is_empty()
        );
        // Exatamente no limite entra.
        assert_eq!(
            vaos(&[
                g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
                g(2, [2100.0, 0.0, 0.0], [2700.0, 500.0, 870.0]),
            ]),
            [(0, 1, 2, 1500.0)]
        );
        // Em paredes diferentes (sem sobreposição em Y): sem vão.
        assert!(
            vaos(&[
                g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
                g(2, [650.0, 1000.0, 0.0], [1250.0, 1500.0, 870.0]),
            ])
            .is_empty()
        );
        // Em alturas diferentes (um embaixo, outro no alto): sem vão horizontal.
        assert!(
            vaos(&[
                g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
                g(2, [650.0, 0.0, 1450.0], [1250.0, 400.0, 2150.0]),
            ])
            .iter()
            .all(|v| v.0 == 2)
        );
        // Só raspando (menos de metade do menor): não se enfrentam.
        assert!(
            vaos(&[
                g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
                g(2, [650.0, 450.0, 0.0], [1250.0, 950.0, 870.0]),
            ])
            .is_empty()
        );
    }

    #[test]
    fn vertical_entre_o_topo_do_de_baixo_e_a_base_do_de_cima() {
        let v = vaos(&[
            g(1, [0.0, 0.0, 870.0], [3000.0, 620.0, 910.0]), // bancada
            g(2, [0.0, 0.0, 1450.0], [3000.0, 395.0, 2150.0]), // aéreo
        ]);
        assert_eq!(v, [(2, 1, 2, 540.0)]);
    }

    #[test]
    fn quem_esta_no_meio_bloqueia_mas_um_objeto_pequeno_nao() {
        // Balcão (topo 870), bancada (870 a 910) e aéreo (base 1450): o balcão não tem vão com o
        // aéreo, a bancada tem. O fogão (910 a 920, 20% da bancada) não bloqueia bancada-aéreo, e
        // tem vão com o aéreo.
        let balcao = g(1, [0.0, 0.0, 0.0], [3000.0, 600.0, 870.0]);
        let bancada = g(2, [0.0, 0.0, 870.0], [3000.0, 620.0, 910.0]);
        let aereo = g(3, [0.0, 0.0, 1450.0], [3000.0, 395.0, 2150.0]);
        let fogao = g(4, [500.0, 100.0, 910.0], [1100.0, 400.0, 920.0]);
        let v = vaos(&[balcao, bancada, aereo, fogao]);
        assert_eq!(
            v,
            [
                (2, 1, 2, 0.0),   // balcão sob a bancada
                (2, 2, 3, 540.0), // bancada e aéreo
                (2, 2, 4, 0.0),   // fogão sobre a bancada
                (2, 4, 3, 530.0), // fogão e aéreo
            ]
        );
    }

    #[test]
    fn quem_ocupa_so_parte_do_vao_tambem_bloqueia() {
        // Um eletrodoméstico embutido: o balcão (950 a 3950) contém o forno (2454 a 2946), e o
        // painel (3950 a 3962) fica na ponta. O forno não tem vão de 1004 mm com o painel: entre
        // eles há balcão, não vão. Só sobra o balcão encostado no painel.
        let balcao = g(1, [950.0, 0.0, 0.0], [3950.0, 600.0, 870.0]);
        let forno = g(2, [2454.0, 580.0, 244.0], [2946.0, 633.0, 866.0]);
        let painel = g(3, [3950.0, 0.0, 0.0], [3962.0, 600.0, 870.0]);
        let v = vaos(&[balcao, forno, painel]);
        assert_eq!(v, [(0, 1, 3, 0.0)], "{v:?}");
        // Um C que começa dentro do vão A-B e entra em B ocupa 300 mm dele: só sobra o vão A-C.
        let v = vaos(&[
            g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
            g(2, [1000.0, 0.0, 0.0], [1600.0, 500.0, 870.0]),
            g(3, [700.0, 0.0, 0.0], [1100.0, 500.0, 870.0]),
        ]);
        assert_eq!(v, [(0, 1, 3, 100.0)], "{v:?}");
        // Quem fica inteiro antes do vão ou depois dele não o ocupa.
        let v = vaos(&[
            g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
            g(2, [1000.0, 0.0, 0.0], [1600.0, 500.0, 870.0]),
            g(3, [0.0, 0.0, 900.0], [600.0, 500.0, 1200.0]),
        ]);
        assert!(v.contains(&(0, 1, 2, 400.0)), "{v:?}");
    }

    #[test]
    fn a_ordem_e_estavel_por_eixo_e_grupos() {
        let todos = [
            g(3, [1300.0, 0.0, 0.0], [1900.0, 500.0, 870.0]),
            g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]),
            g(2, [650.0, 0.0, 0.0], [1250.0, 500.0, 870.0]),
        ];
        let v = vaos(&todos);
        assert_eq!(v, [(0, 1, 2, 50.0), (0, 2, 3, 50.0)]);
        assert_eq!(calcular_vaos(&todos), calcular_vaos(&todos));
    }

    #[test]
    fn movel_girado_fora_de_90_graus_marca_aproximado() {
        let mut a = g(1, [0.0, 0.0, 0.0], [600.0, 500.0, 870.0]);
        let b = g(2, [650.0, 0.0, 0.0], [1250.0, 500.0, 870.0]);
        assert!(!calcular_vaos(&[a.clone(), b.clone()])[0].aproximado);
        a.exata = false;
        assert!(calcular_vaos(&[a, b])[0].aproximado);
    }
}
