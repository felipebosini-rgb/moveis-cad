//! Duas usinagens que se sobrepõem na mesma peça (CH003).
//!
//! # Modelo geométrico
//!
//! A conta é em 3D no sistema local da chapa, em micrômetros inteiros:
//!
//! - **Rasgo**: caixa (retângulo do rasgo na face × profundidade).
//! - **Rebaixo e recorte**: caixa envolvente do contorno × profundidade (o recorte atravessa a
//!   peça). Num contorno côncavo (em "L") a caixa envolvente é maior que o rebaixo: pode
//!   acusar um furo que cai no canto vazio do "L". É o único falso alarme conhecido.
//! - **Furo**: cilindro de eixo na direção do furo, da face até a profundidade (ou a peça
//!   inteira, se passante), cortado pela peça.
//!
//! Duas caixas se sobrepõem se o volume comum é positivo. Cilindro e caixa: exato (intervalo
//! comum ao longo do eixo e círculo contra retângulo no plano). Dois cilindros de mesmo
//! eixo: exato. Dois cilindros de eixos perpendiculares (furo de face contra furo de borda):
//! exato, pela conta de [`cilindros_ortogonais`].
//!
//! **Encostar não é sobrepor**: volume comum zero não é achado.
//!
//! **Usinagens da mesma ferragem não contam entre si** (a haste do minifix, pela borda,
//! encontra o tambor, de propósito). Usinagens de ferragens diferentes, ou de uma ferragem e
//! da receita ou do usuário, contam.

use modelo::{Chapa, Dimensoes, Face, Id, OrigemUsinagem, RefObjeto, Usinagem};

use super::achado::Codigo;
use super::formas::{medida, metade_para_baixo, metade_para_cima, profundidade_efetiva, retangulo};
use super::saida::{Ocorrencias, Saida};
use super::texto::{descrever_usinagem, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas, objetos_da_usinagem};

/// Um sólido no sistema local da chapa, em micrômetros.
#[derive(Clone, Copy, Debug)]
enum Solido {
    Caixa {
        min: [i64; 3],
        max: [i64; 3],
    },
    Cilindro {
        eixo: usize,
        /// Centro no plano perpendicular ao eixo (a coordenada do eixo não é usada).
        centro: [i64; 3],
        diametro: i64,
        de: i64,
        ate: i64,
    },
}

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut ocorrencias = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if !chapa_com_medidas_validas(chapa) {
            continue;
        }
        conferir_chapa(id, chapa, &mut ocorrencias);
    }
    ocorrencias.emitir(
        saida,
        Codigo::UsinagensSobrepostas,
        vista.id,
        "Mova ou remova uma das usinagens. Se uma delas vem de uma ferragem, mova ou troque a ferragem.",
    );
}

fn conferir_chapa(id: Id<Chapa>, chapa: &Chapa, ocorrencias: &mut Ocorrencias) {
    let d = chapa.dimensoes();
    let solidos: Vec<Option<Solido>> = chapa.usinagens.iter().map(|u| solido(u, d)).collect();
    for (i, (ui, si)) in chapa.usinagens.iter().zip(&solidos).enumerate() {
        let Some(si) = si else { continue };
        for (uj, sj) in chapa.usinagens.iter().zip(&solidos).skip(i + 1) {
            let Some(sj) = sj else { continue };
            if da_mesma_ferragem(ui.origem(), uj.origem()) || !se_sobrepoem(si, sj) {
                continue;
            }
            let mut objetos = objetos_da_usinagem(id, ui);
            objetos.extend(objetos_da_usinagem(id, uj));
            ocorrencias.adicionar(
                dedup(objetos),
                format!(
                    "{}: {} se sobrepõe a {}",
                    rotulo(chapa),
                    descrever_usinagem(ui),
                    descrever_usinagem(uj)
                ),
            );
        }
    }
}

/// Se duas usinagens da mesma chapa se sobrepõem pelo modelo geométrico deste módulo (sem a
/// exceção da mesma ferragem). O desvio de colisão do motor usa esta conta, para que ele
/// nunca aceite uma posição que o `CH003` acusaria.
pub(crate) fn usinagens_se_sobrepoem(a: &Usinagem, b: &Usinagem, d: Dimensoes) -> bool {
    match (solido(a, d), solido(b, d)) {
        (Some(x), Some(y)) => se_sobrepoem(&x, &y),
        _ => false,
    }
}

fn dedup(mut objetos: Vec<RefObjeto>) -> Vec<RefObjeto> {
    objetos.sort();
    objetos.dedup();
    objetos
}

fn da_mesma_ferragem(a: OrigemUsinagem, b: OrigemUsinagem) -> bool {
    matches!((a, b), (OrigemUsinagem::Ferragem(x), OrigemUsinagem::Ferragem(y)) if x == y)
}

fn coordenadas(p: modelo::Ponto3) -> [i64; 3] {
    [
        i64::from(p.x.um()),
        i64::from(p.y.um()),
        i64::from(p.z.um()),
    ]
}

/// O sólido da usinagem, ou `None` se não tem volume (contorno vazio).
fn solido(u: &Usinagem, d: Dimensoes) -> Option<Solido> {
    let profundidade = profundidade_efetiva(u, d);
    match u {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            ..
        } => {
            let centro = coordenadas(face.ponto_local(d, *x, *y, modelo::Medida::ZERO));
            let (eixo, sinal) = eixo_da_face(*face);
            let origem = *centro.get(eixo)?;
            let (de, ate) = if sinal > 0 {
                (origem, origem.saturating_add(profundidade))
            } else {
                (origem.saturating_sub(profundidade), origem)
            };
            Some(Solido::Cilindro {
                eixo,
                centro,
                diametro: i64::from(diametro.um()).max(0),
                de,
                ate,
            })
        }
        Usinagem::Rasgo { .. } | Usinagem::Rebaixo { .. } | Usinagem::Recorte { .. } => {
            let (face, r) = retangulo(u)?;
            let (x0, y0) = (metade_para_baixo(r.x0), metade_para_baixo(r.y0));
            let (x1, y1) = (metade_para_cima(r.x1), metade_para_cima(r.y1));
            let a = coordenadas(face.ponto_local(d, medida(x0), medida(y0), modelo::Medida::ZERO));
            let b = coordenadas(face.ponto_local(d, medida(x1), medida(y1), medida(profundidade)));
            let mut min = [0; 3];
            let mut max = [0; 3];
            for i in 0..3 {
                let (va, vb) = (*a.get(i)?, *b.get(i)?);
                *min.get_mut(i)? = va.min(vb);
                *max.get_mut(i)? = va.max(vb);
            }
            Some(Solido::Caixa { min, max })
        }
    }
}

/// A caixa (em micrômetros, no sistema local da chapa) de um rasgo, rebaixo ou recorte; `None`
/// para furo ou contorno vazio.
pub(super) fn caixa_local(u: &Usinagem, d: Dimensoes) -> Option<([i64; 3], [i64; 3])> {
    match (u, solido(u, d)?) {
        (Usinagem::Furo { .. }, _) => None,
        (_, Solido::Caixa { min, max }) => Some((min, max)),
        (_, Solido::Cilindro { .. }) => None,
    }
}

/// O eixo local (0 = x, 1 = y, 2 = z) e o sentido (+1 ou −1) em que a usinagem entra na peça.
fn eixo_da_face(face: Face) -> (usize, i8) {
    let dir = face.direcao_para_dentro();
    for (i, v) in dir.iter().enumerate() {
        if *v != 0 {
            return (i, *v);
        }
    }
    (2, -1)
}

fn intervalo_comum(a0: i64, a1: i64, b0: i64, b1: i64) -> i64 {
    a1.min(b1).saturating_sub(a0.max(b0))
}

fn se_sobrepoem(a: &Solido, b: &Solido) -> bool {
    match (a, b) {
        (Solido::Caixa { min: a0, max: a1 }, Solido::Caixa { min: b0, max: b1 }) => {
            caixas(a0, a1, b0, b1)
        }
        (
            Solido::Cilindro {
                eixo,
                centro,
                diametro,
                de,
                ate,
            },
            Solido::Caixa { min, max },
        )
        | (
            Solido::Caixa { min, max },
            Solido::Cilindro {
                eixo,
                centro,
                diametro,
                de,
                ate,
            },
        ) => cilindro_e_caixa(*eixo, centro, *diametro, *de, *ate, min, max),
        (
            Solido::Cilindro {
                eixo: ea,
                centro: ca,
                diametro: da,
                de: de_a,
                ate: ate_a,
            },
            Solido::Cilindro {
                eixo: eb,
                centro: cb,
                diametro: db,
                de: de_b,
                ate: ate_b,
            },
        ) => {
            if ea == eb {
                mesmo_eixo(*ea, ca, *da, (*de_a, *ate_a), cb, *db, (*de_b, *ate_b))
            } else {
                cilindros_ortogonais(
                    (*ea, ca, *da, (*de_a, *ate_a)),
                    (*eb, cb, *db, (*de_b, *ate_b)),
                )
            }
        }
    }
}

fn caixas(a0: &[i64; 3], a1: &[i64; 3], b0: &[i64; 3], b1: &[i64; 3]) -> bool {
    (0..3).all(|i| match (a0.get(i), a1.get(i), b0.get(i), b1.get(i)) {
        (Some(a0), Some(a1), Some(b0), Some(b1)) => intervalo_comum(*a0, *a1, *b0, *b1) > 0,
        _ => false,
    })
}

/// Os dois eixos perpendiculares ao eixo dado.
fn perpendiculares(eixo: usize) -> (usize, usize) {
    match eixo {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

fn mesmo_eixo(
    eixo: usize,
    ca: &[i64; 3],
    da: i64,
    ia: (i64, i64),
    cb: &[i64; 3],
    db: i64,
    ib: (i64, i64),
) -> bool {
    if intervalo_comum(ia.0, ia.1, ib.0, ib.1) <= 0 {
        return false;
    }
    let (p, q) = perpendiculares(eixo);
    let dif = |i: usize| {
        i128::from(ca.get(i).copied().unwrap_or(0)) - i128::from(cb.get(i).copied().unwrap_or(0))
    };
    let dist2 = dif(p) * dif(p) + dif(q) * dif(q);
    let soma = i128::from(da) + i128::from(db);
    // Raios são metade dos diâmetros: 4·dist² < (d1 + d2)².
    4 * dist2 < soma * soma
}

fn cilindro_e_caixa(
    eixo: usize,
    centro: &[i64; 3],
    diametro: i64,
    de: i64,
    ate: i64,
    min: &[i64; 3],
    max: &[i64; 3],
) -> bool {
    let (Some(b0), Some(b1)) = (min.get(eixo), max.get(eixo)) else {
        return false;
    };
    if intervalo_comum(de, ate, *b0, *b1) <= 0 {
        return false;
    }
    let (p, q) = perpendiculares(eixo);
    let mut dist2: i128 = 0;
    for i in [p, q] {
        let (Some(lo), Some(hi), Some(c)) = (min.get(i), max.get(i), centro.get(i)) else {
            return false;
        };
        if hi <= lo {
            return false;
        }
        let fora = (i128::from(*lo) - i128::from(*c))
            .max(i128::from(*c) - i128::from(*hi))
            .max(0);
        dist2 += fora * fora;
    }
    let d = i128::from(diametro);
    4 * dist2 < d * d
}

/// Um cilindro: eixo, centro, diâmetro e intervalo ao longo do eixo.
type Cilindro<'a> = (usize, &'a [i64; 3], i64, (i64, i64));

/// Distância de `v` ao intervalo aberto `(a, b)` (zero dentro dele).
fn distancia_ao_intervalo(v: f64, (a, b): (f64, f64)) -> f64 {
    (a - v).max(v - b).max(0.0)
}

/// Se dois cilindros de eixos perpendiculares têm volume comum (conta exata).
///
/// A tem eixo `i`, B tem eixo `j ≠ i`, e `k` é o terceiro eixo. Um ponto está nos dois se
/// `(p_j − a_j)² + (p_k − a_k)² < ra²` com `p_i` no intervalo de A, e
/// `(p_i − b_i)² + (p_k − b_k)² < rb²` com `p_j` no intervalo de B. Fixado `p_k = t`, as duas
/// condições se separam: é preciso `|t − a_k| < √(ra² − Da²)` e `|t − b_k| < √(rb² − Db²)`,
/// onde `Da` é a distância de `a_j` ao intervalo de B e `Db` a de `b_i` ao intervalo de A. Os
/// dois intervalos de `t` se cruzam quando `|a_k − b_k|` é menor que a soma dos meios-
/// comprimentos. Encostar (igualdade) não é sobrepor.
fn cilindros_ortogonais(a: Cilindro<'_>, b: Cilindro<'_>) -> bool {
    let (i, ca, da, ia) = a;
    let (j, cb, db, ib) = b;
    let Some(k) = (0..3).find(|e| *e != i && *e != j) else {
        return false;
    };
    let v = |c: &[i64; 3], e: usize| c.get(e).copied().unwrap_or(0) as f64;
    let (ra, rb) = (da as f64 / 2.0, db as f64 / 2.0);
    let intervalo = |(x, y): (i64, i64)| (x as f64, y as f64);
    let dist_a = distancia_ao_intervalo(v(ca, j), intervalo(ib));
    let dist_b = distancia_ao_intervalo(v(cb, i), intervalo(ia));
    if ia.1 <= ia.0 || ib.1 <= ib.0 || dist_a >= ra || dist_b >= rb {
        return false;
    }
    let meio_a = (ra * ra - dist_a * dist_a).sqrt();
    let meio_b = (rb * rb - dist_b * dist_b).sqrt();
    (v(ca, k) - v(cb, k)).abs() < meio_a + meio_b
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn caixas_que_so_encostam_nao_se_sobrepoem() {
        let a = Solido::Caixa {
            min: [0, 0, 0],
            max: [10, 10, 10],
        };
        let encostada = Solido::Caixa {
            min: [10, 0, 0],
            max: [20, 10, 10],
        };
        let dentro = Solido::Caixa {
            min: [9, 0, 0],
            max: [20, 10, 10],
        };
        assert!(!se_sobrepoem(&a, &encostada));
        assert!(se_sobrepoem(&a, &dentro));
    }

    #[test]
    fn cilindros_de_mesmo_eixo_pelo_circulo() {
        let c = |x: i64| Solido::Cilindro {
            eixo: 2,
            centro: [x, 0, 0],
            diametro: 10_000,
            de: 0,
            ate: 10_000,
        };
        // Centros a 10 mm de distância, diâmetros de 10 mm: tangentes, não se sobrepõem.
        assert!(!se_sobrepoem(&c(0), &c(10_000)));
        assert!(se_sobrepoem(&c(0), &c(9_999)));
    }

    #[test]
    fn cilindro_contra_caixa() {
        let cil = Solido::Cilindro {
            eixo: 2,
            centro: [0, 0, 0],
            diametro: 10_000,
            de: 0,
            ate: 10_000,
        };
        let caixa = |x0: i64| Solido::Caixa {
            min: [x0, -5_000, 0],
            max: [x0 + 1_000, 5_000, 10_000],
        };
        // A parede do cilindro está a 5 mm do centro.
        assert!(!se_sobrepoem(&cil, &caixa(5_000)));
        assert!(se_sobrepoem(&cil, &caixa(4_999)));
    }

    /// Furo de face Ø15 (eixo z, de z = 3 a 15) em (300, 30) e furo de borda Ø8 (eixo y, de
    /// y = 0 a 35) em x = 309, z = 7,5: cruzam 2,5 mm em x. A conta antiga (quadrado inscrito)
    /// deixava passar.
    #[test]
    fn cilindros_perpendiculares_que_se_cruzam() {
        let face = Solido::Cilindro {
            eixo: 2,
            centro: [300_000, 30_000, 0],
            diametro: 15_000,
            de: 3_000,
            ate: 15_000,
        };
        let borda = |x: i64| Solido::Cilindro {
            eixo: 1,
            centro: [x, 0, 7_500],
            diametro: 8_000,
            de: 0,
            ate: 35_000,
        };
        assert!(se_sobrepoem(&face, &borda(309_000)));
        assert!(se_sobrepoem(&borda(309_000), &face));
        // Paredes tangentes em x (300 + 7,5 = 311,5 − 4): encostar não é sobrepor.
        assert!(!se_sobrepoem(&face, &borda(311_500)));
        assert!(se_sobrepoem(&face, &borda(311_400)));
        // O furo de borda para antes do de face (y até 22 < 30 − 7,5 = 22,5).
        let curto = Solido::Cilindro {
            eixo: 1,
            centro: [300_000, 0, 7_500],
            diametro: 8_000,
            de: 0,
            ate: 22_000,
        };
        assert!(!se_sobrepoem(&face, &curto));
        // Na altura: o de borda em z = 7,5 ± 4 e o de face de z = 3 a 15 se cruzam; com o de
        // face raso (z de 12 a 15), a 0,5 mm acima do de borda (que vai até 11,5), não.
        let raso = Solido::Cilindro {
            eixo: 2,
            centro: [300_000, 30_000, 0],
            diametro: 15_000,
            de: 12_000,
            ate: 15_000,
        };
        assert!(!se_sobrepoem(&raso, &borda(300_000)));
    }
}
