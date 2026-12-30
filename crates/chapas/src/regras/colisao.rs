//! Colisão entre usinagens de uma chapa e conferência de que a usinagem cabe na peça.
//!
//! Usado pelo desvio de colisão do motor (a ferragem de menor prioridade desliza pelo passo
//! de 32 mm) e disponível para as verificações.

use modelo::{Dimensoes, Face, Medida, Ponto2, Usinagem};

/// A face do lado oposto da peça (mesmas coordenadas `(x, y)`, ver [`modelo::usinagem`]).
pub const fn face_oposta(f: Face) -> Face {
    match f {
        Face::Principal => Face::Verso,
        Face::Verso => Face::Principal,
        Face::C1 => Face::C2,
        Face::C2 => Face::C1,
        Face::L1 => Face::L2,
        Face::L2 => Face::L1,
    }
}

fn f(m: Medida) -> f64 {
    f64::from(m.um())
}

/// Distância (em micrômetros) do ponto ao segmento.
fn distancia_ao_segmento(p: (f64, f64), a: Ponto2, b: Ponto2) -> f64 {
    let (ax, ay, bx, by) = (f(a.x), f(a.y), f(b.x), f(b.y));
    let (dx, dy) = (bx - ax, by - ay);
    let comp2 = dx * dx + dy * dy;
    let t = if comp2 > 0.0 {
        (((p.0 - ax) * dx + (p.1 - ay) * dy) / comp2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (qx, qy) = (ax + t * dx, ay + t * dy);
    ((p.0 - qx).powi(2) + (p.1 - qy).powi(2)).sqrt()
}

/// Furo visto como círculo numa face.
struct Circulo {
    face: Face,
    centro: (f64, f64),
    raio: f64,
    profundidade: Medida,
    passante: bool,
}

fn como_furo(u: &Usinagem) -> Option<Circulo> {
    match u {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            profundidade,
            passante,
            ..
        } => Some(Circulo {
            face: *face,
            centro: (f(*x), f(*y)),
            raio: f(*diametro) / 2.0,
            profundidade: *profundidade,
            passante: *passante,
        }),
        _ => None,
    }
}

/// Se as duas usinagens da mesma chapa ocupam o mesmo lugar.
///
/// - Dois furos na mesma face colidem quando os círculos se sobrepõem (encostar não conta).
/// - Dois furos em faces opostas colidem quando os círculos se sobrepõem e as profundidades
///   somadas passam da espessura atravessada (um furo encontra o outro por dentro). Furo
///   passante colide com qualquer furo sobreposto da face oposta.
/// - Furo e rasgo: a mesma conta, com a distância do centro ao eixo do rasgo.
/// - Em qualquer combinação (furo de face contra furo de borda, rasgo, rebaixo, recorte),
///   também colidem quando os sólidos se sobrepõem pelo modelo da verificação `CH003`
///   (cilindros, caixas e recortes de contorno simples no sistema local da chapa): o motor nunca
///   aceita o que ela acusaria.
///
/// O motor não compara recorte com ferragem: o recorte não entra em `ocupacao` (em
/// `motor/ferragens.rs`), só as usinagens da ferragem. Quem o puser ali sobe `VERSAO_MOTOR`.
pub fn colidem(a: &Usinagem, b: &Usinagem, d: Dimensoes) -> bool {
    colidem_na_face(a, b, d) || crate::verificacao::sobreposicao::usinagens_se_sobrepoem(a, b, d)
}

fn colidem_na_face(a: &Usinagem, b: &Usinagem, d: Dimensoes) -> bool {
    match (a, b) {
        (Usinagem::Furo { .. }, Usinagem::Furo { .. }) => {
            let (Some(fa), Some(fb)) = (como_furo(a), como_furo(b)) else {
                return false;
            };
            let dist =
                ((fa.centro.0 - fb.centro.0).powi(2) + (fa.centro.1 - fb.centro.1).powi(2)).sqrt();
            if dist >= fa.raio + fb.raio {
                return false;
            }
            se_encontram(&fa, fb.face, fb.profundidade, fb.passante, d)
        }
        (Usinagem::Furo { .. }, Usinagem::Rasgo { .. }) => furo_e_rasgo(a, b, d),
        (Usinagem::Rasgo { .. }, Usinagem::Furo { .. }) => furo_e_rasgo(b, a, d),
        _ => false,
    }
}

fn se_encontram(a: &Circulo, fb: Face, pb: Medida, passante_b: bool, d: Dimensoes) -> bool {
    if a.face == fb {
        true
    } else if face_oposta(a.face) == fb {
        a.passante || passante_b || a.profundidade + pb > a.face.espessura_atravessada(d)
    } else {
        false
    }
}

fn furo_e_rasgo(furo: &Usinagem, rasgo: &Usinagem, d: Dimensoes) -> bool {
    let (
        Some(c),
        Usinagem::Rasgo {
            face: fr,
            de,
            ate,
            largura,
            profundidade,
            ..
        },
    ) = (como_furo(furo), rasgo)
    else {
        return false;
    };
    if distancia_ao_segmento(c.centro, *de, *ate) >= c.raio + f(*largura) / 2.0 {
        return false;
    }
    se_encontram(&c, *fr, *profundidade, false, d)
}

/// Se a usinagem cabe na peça: o furo inteiro (centro ± raio) dentro da face e, se não for
/// passante, mais raso que a espessura atravessada; o rasgo com o eixo dentro da face, a
/// largura dentro da face e mais raso que a espessura; rebaixo e recorte com os pontos dentro.
pub fn dentro_da_peca(u: &Usinagem, d: Dimensoes) -> bool {
    let cabe = |face: Face, x: Medida, y: Medida, folga: Medida| {
        let (fx, fy) = face.tamanho(d);
        x - folga >= Medida::ZERO && x + folga <= fx && y - folga >= Medida::ZERO && y + folga <= fy
    };
    match u {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            profundidade,
            passante,
            ..
        } => {
            let raio = Medida::de_um(diametro.um() / 2);
            cabe(*face, *x, *y, raio)
                && (*passante || *profundidade < face.espessura_atravessada(d))
                && *profundidade > Medida::ZERO
        }
        Usinagem::Rasgo {
            face,
            de,
            ate,
            largura,
            profundidade,
            ..
        } => {
            let meia = Medida::de_um(largura.um() / 2);
            let (fx, fy) = face.tamanho(d);
            let ponto_ok =
                |p: &Ponto2| p.x >= Medida::ZERO && p.x <= fx && p.y >= Medida::ZERO && p.y <= fy;
            let banda_ok = if de.y == ate.y {
                de.y - meia >= Medida::ZERO && de.y + meia <= fy
            } else if de.x == ate.x {
                de.x - meia >= Medida::ZERO && de.x + meia <= fx
            } else {
                true
            };
            ponto_ok(de)
                && ponto_ok(ate)
                && banda_ok
                && *profundidade < face.espessura_atravessada(d)
        }
        Usinagem::Rebaixo {
            face,
            contorno,
            profundidade,
            ..
        } => {
            contorno.iter().all(|p| cabe(*face, p.x, p.y, Medida::ZERO))
                && *profundidade < face.espessura_atravessada(d)
        }
        Usinagem::Recorte { contorno, .. } => contorno
            .iter()
            .all(|p| cabe(Face::Principal, p.x, p.y, Medida::ZERO)),
    }
}
