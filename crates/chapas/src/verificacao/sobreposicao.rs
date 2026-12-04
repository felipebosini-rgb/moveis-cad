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
//! eixo: exato. Dois cilindros de eixos diferentes: cada um vira a caixa quadrada inscrita
//! no círculo, o que nunca acusa a mais (só pode deixar passar um roçar de parede).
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
                let (a0, a1) = caixa_inscrita(*ea, ca, *da, *de_a, *ate_a);
                let (b0, b1) = caixa_inscrita(*eb, cb, *db, *de_b, *ate_b);
                caixas(&a0, &a1, &b0, &b1)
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

/// A caixa quadrada inscrita no cilindro (lado = diâmetro / √2, aproximado por baixo).
fn caixa_inscrita(
    eixo: usize,
    centro: &[i64; 3],
    diametro: i64,
    de: i64,
    ate: i64,
) -> ([i64; 3], [i64; 3]) {
    // Meio lado = raio / √2 = diâmetro × 0,35355…; 35355 / 100000 arredonda para baixo.
    let meio = diametro.saturating_mul(35_355) / 100_000;
    let mut min = [0; 3];
    let mut max = [0; 3];
    for i in 0..3 {
        let c = centro.get(i).copied().unwrap_or(0);
        let (lo, hi) = if i == eixo {
            (de, ate)
        } else {
            (c.saturating_sub(meio), c.saturating_add(meio))
        };
        if let (Some(a), Some(b)) = (min.get_mut(i), max.get_mut(i)) {
            *a = lo;
            *b = hi;
        }
    }
    (min, max)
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
}
