//! Duas usinagens que se sobrepõem na mesma peça (CH003).
//!
//! # Modelo geométrico
//!
//! A conta é em 3D no sistema local da chapa, em micrômetros inteiros:
//!
//! - **Rasgo**: caixa (retângulo do rasgo na face × profundidade).
//! - **Recorte de contorno simples**: prisma, o próprio contorno × a espessura toda (o recorte
//!   atravessa a peça). Exato. Recorte retangular alinhado aos eixos segue como caixa, e recorte
//!   de contorno que não é simples também fica com a caixa envolvente, como antes.
//! - **Rebaixo**: caixa envolvente do contorno × profundidade. Num contorno côncavo (em "L") a
//!   caixa envolvente é maior que o rebaixo: pode acusar um furo que cai no canto vazio do "L".
//!   É o único falso alarme conhecido.
//! - **Furo**: cilindro de eixo na direção do furo, da face até a profundidade (ou a peça
//!   inteira, se passante), cortado pela peça.
//!
//! Duas caixas se sobrepõem se o volume comum é positivo. Cilindro e caixa: exato (intervalo
//! comum ao longo do eixo e círculo contra retângulo no plano). Dois cilindros de mesmo
//! eixo: exato. Dois cilindros de eixos perpendiculares (furo de face contra furo de borda):
//! exato, pela conta de [`cilindros_ortogonais`].
//!
//! Prisma (recorte de contorno simples) contra caixa, cilindro ou outro prisma: exato. No plano
//! do contorno a conta é [`modelo::tem_area_comum`], e em z o intervalo comum precisa ser
//! positivo. Antes de qualquer conta, o teste rápido das caixas envolventes.
//!
//! **Encostar não é sobrepor**: volume comum zero não é achado.
//!
//! Dois limites aceitos (decisão do gerente, 29/12/2026):
//!
//! - [`modelo::tem_area_comum`] conta como nenhuma a sobreposição de 2 µm ou menos, em largura
//!   ou em altura, nos contornos. Sobreposição menor que isso não vira achado. Esse limite é da
//!   caixa da lasca (a caixa comum dos dois contornos), não da espessura dela.
//! - Furo de borda (eixo x ou y): o prisma atravessa a espessura toda, então basta a sombra do
//!   cilindro no plano do contorno, o retângulo [de, até] × [centro ± raio]. Isso supõe o
//!   centro do furo dentro da espessura. Furo com o centro fora dela não é furo da peça: é o
//!   CH002.
//!
//! **Usinagens da mesma ferragem não contam entre si** (a haste do minifix, pela borda,
//! encontra o tambor, de propósito). Usinagens de ferragens diferentes, ou de uma ferragem e
//! da receita ou do usuário, contam.

use modelo::{
    Chapa, Dimensoes, Face, Id, OrigemUsinagem, RefObjeto, Usinagem, contorno_simples,
    tem_area_comum,
};

use super::achado::Codigo;
use super::formas::{medida, metade_para_baixo, metade_para_cima, profundidade_efetiva, retangulo};
use super::saida::{Ocorrencias, Saida};
use super::texto::{descrever_usinagem, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas, objetos_da_usinagem};

/// Um sólido no sistema local da chapa, em micrômetros.
#[derive(Clone, Debug)]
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
    /// Recorte de contorno simples: o polígono no plano `x`, `y` da chapa, de `de` a `ate` em z.
    Prisma {
        contorno: Vec<[i64; 2]>,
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
            if let Usinagem::Recorte { contorno, .. } = u {
                // O recorte fica na face principal: `x` e `y` são os da chapa, e a espessura toda
                // é o intervalo em z (`min[2]` a `max[2]`).
                let pontos: Vec<[i64; 2]> = contorno
                    .iter()
                    .map(|p| [i64::from(p.x.um()), i64::from(p.y.um())])
                    .collect();
                if contorno_simples(&pontos) && !retangulo_alinhado(&pontos) {
                    return Some(Solido::Prisma {
                        contorno: pontos,
                        de: min[2],
                        ate: max[2],
                    });
                }
            }
            Some(Solido::Caixa { min, max })
        }
    }
}

/// Se o contorno é um retângulo alinhado aos eixos: quatro pontos distintos, cada um num canto
/// da caixa envolvente. Esse caso segue como caixa, como antes.
fn retangulo_alinhado(p: &[[i64; 2]]) -> bool {
    let mut distintos = p.to_vec();
    distintos.sort_unstable();
    distintos.dedup();
    if distintos.len() != 4 {
        return false;
    }
    let (lo, hi) = caixa_do_contorno(p);
    distintos
        .iter()
        .all(|q| (q[0] == lo[0] || q[0] == hi[0]) && (q[1] == lo[1] || q[1] == hi[1]))
}

/// A caixa (em micrômetros, no sistema local da chapa) de um rasgo, rebaixo ou recorte; `None`
/// para furo ou contorno vazio. Para o prisma, é a caixa envolvente do contorno com a espessura.
pub(super) fn caixa_local(u: &Usinagem, d: Dimensoes) -> Option<([i64; 3], [i64; 3])> {
    match (u, solido(u, d)?) {
        (Usinagem::Furo { .. }, _) | (_, Solido::Cilindro { .. }) => None,
        (_, s) => Some(envolvente(&s)),
    }
}

/// Caixa envolvente do sólido, em micrômetros. O cilindro usa o raio arredondado para cima: a
/// caixa nunca fica menor que o sólido, então serve de teste rápido.
fn envolvente(s: &Solido) -> ([i64; 3], [i64; 3]) {
    match s {
        Solido::Caixa { min, max } => (*min, *max),
        Solido::Prisma { contorno, de, ate } => {
            let (lo, hi) = caixa_do_contorno(contorno);
            ([lo[0], lo[1], *de], [hi[0], hi[1], *ate])
        }
        Solido::Cilindro {
            eixo,
            centro,
            diametro,
            de,
            ate,
        } => {
            let raio = diametro.saturating_add(1) / 2;
            let lo: [i64; 3] = std::array::from_fn(|i| {
                if i == *eixo {
                    *de
                } else {
                    centro[i].saturating_sub(raio)
                }
            });
            let hi: [i64; 3] = std::array::from_fn(|i| {
                if i == *eixo {
                    *ate
                } else {
                    centro[i].saturating_add(raio)
                }
            });
            (lo, hi)
        }
    }
}

/// Canto mínimo e máximo de um contorno, no plano (`x`, `y`).
fn caixa_do_contorno(p: &[[i64; 2]]) -> ([i64; 2], [i64; 2]) {
    let lo = [
        p.iter().map(|q| q[0]).min().unwrap_or(0),
        p.iter().map(|q| q[1]).min().unwrap_or(0),
    ];
    let hi = [
        p.iter().map(|q| q[0]).max().unwrap_or(0),
        p.iter().map(|q| q[1]).max().unwrap_or(0),
    ];
    (lo, hi)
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

/// Se dois sólidos têm volume comum. Antes da conta exata, o teste rápido das caixas envolventes:
/// se elas não se cruzam, os sólidos também não.
fn se_sobrepoem(a: &Solido, b: &Solido) -> bool {
    let (ea, eb) = (envolvente(a), envolvente(b));
    caixas(&ea.0, &ea.1, &eb.0, &eb.1) && se_sobrepoem_exato(a, b)
}

fn se_sobrepoem_exato(a: &Solido, b: &Solido) -> bool {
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
        (
            Solido::Prisma {
                contorno: pa,
                de: da,
                ate: aa,
            },
            Solido::Prisma {
                contorno: pb,
                de: db,
                ate: ab,
            },
        ) => intervalo_comum(*da, *aa, *db, *ab) > 0 && tem_area_comum(pa, pb),
        (Solido::Prisma { contorno, de, ate }, Solido::Caixa { min, max })
        | (Solido::Caixa { min, max }, Solido::Prisma { contorno, de, ate }) => {
            prisma_e_caixa(contorno, (*de, *ate), min, max)
        }
        (
            Solido::Prisma { contorno, de, ate },
            Solido::Cilindro {
                eixo,
                centro,
                diametro,
                de: cde,
                ate: cate,
            },
        )
        | (
            Solido::Cilindro {
                eixo,
                centro,
                diametro,
                de: cde,
                ate: cate,
            },
            Solido::Prisma { contorno, de, ate },
        ) => prisma_e_cilindro(
            contorno,
            (*de, *ate),
            *eixo,
            centro,
            *diametro,
            (*cde, *cate),
        ),
    }
}

/// Prisma contra caixa: o retângulo da caixa no plano do contorno, e o intervalo comum em z.
fn prisma_e_caixa(
    contorno: &[[i64; 2]],
    (de, ate): (i64, i64),
    min: &[i64; 3],
    max: &[i64; 3],
) -> bool {
    if intervalo_comum(de, ate, min[2], max[2]) <= 0 {
        return false;
    }
    tem_area_comum(
        contorno,
        &retangulo_no_plano([min[0], min[1]], [max[0], max[1]]),
    )
}

/// Prisma contra cilindro.
///
/// - Eixo z (furo de face): o intervalo em z tem que ser positivo e o círculo tem que invadir o
///   polígono ([`circulo_invade_poligono`]).
/// - Eixo x ou y (furo de borda): o prisma atravessa a espessura toda, então basta a sombra do
///   cilindro no plano do contorno, o retângulo [de, até] × [centro ± raio], ter área comum com o
///   polígono; e o intervalo em z do cilindro (centro ± raio) tem que ser positivo. Isso supõe o
///   centro do furo dentro da espessura (furo fora dela é CH002). O raio é meio micrômetro: tudo
///   em dobro dos dois lados, para ficar em inteiros.
fn prisma_e_cilindro(
    contorno: &[[i64; 2]],
    (de, ate): (i64, i64),
    eixo: usize,
    centro: &[i64; 3],
    diametro: i64,
    (cde, cate): (i64, i64),
) -> bool {
    if eixo == 2 {
        return intervalo_comum(de, ate, cde, cate) > 0
            && circulo_invade_poligono([centro[0], centro[1]], diametro, contorno);
    }
    let (zc0, zc1) = (2 * centro[2] - diametro, 2 * centro[2] + diametro);
    if intervalo_comum(2 * de, 2 * ate, zc0, zc1) <= 0 {
        return false;
    }
    let dobro: Vec<[i64; 2]> = contorno.iter().map(|q| [2 * q[0], 2 * q[1]]).collect();
    let lo: [i64; 2] = std::array::from_fn(|i| {
        if i == eixo {
            2 * cde
        } else {
            2 * centro[i] - diametro
        }
    });
    let hi: [i64; 2] = std::array::from_fn(|i| {
        if i == eixo {
            2 * cate
        } else {
            2 * centro[i] + diametro
        }
    });
    tem_area_comum(&dobro, &retangulo_no_plano(lo, hi))
}

fn retangulo_no_plano(lo: [i64; 2], hi: [i64; 2]) -> [[i64; 2]; 4] {
    [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ]
}

/// O círculo (centro `c`, diâmetro `diametro`) tem área comum com o polígono simples `p`: o
/// centro está dentro dele, ou alguma aresta chega a menos de um raio do centro.
fn circulo_invade_poligono(c: [i64; 2], diametro: i64, p: &[[i64; 2]]) -> bool {
    if ponto_dentro(c, p) {
        return true;
    }
    let n = p.len();
    (0..n).any(|i| aresta_entra_no_raio(c, p[i], p[(i + 1) % n], diametro))
}

/// Se o ponto está dentro do polígono (regra do cruzamento, em inteiros: sem dividir, o sinal do
/// produto vetorial diz de que lado da aresta o ponto fica). Vale para qualquer orientação.
fn ponto_dentro(c: [i64; 2], p: &[[i64; 2]]) -> bool {
    let mut dentro = false;
    for (a, b) in p.iter().zip(p.iter().cycle().skip(1)) {
        let (a, b) = (*a, *b);
        if (a[1] > c[1]) != (b[1] > c[1]) {
            let s = produto_vetorial(a, b, c);
            if s != 0 && ((b[1] > a[1]) == (s > 0)) {
                dentro = !dentro;
            }
        }
    }
    dentro
}

/// `(b − a) × (c − a)`: positivo se `c` fica à esquerda de `a` para `b`.
fn produto_vetorial(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> i128 {
    let (ax, ay) = (i128::from(a[0]), i128::from(a[1]));
    let (ux, uy) = (i128::from(b[0]) - ax, i128::from(b[1]) - ay);
    let (vx, vy) = (i128::from(c[0]) - ax, i128::from(c[1]) - ay);
    ux * vy - uy * vx
}

/// Se a aresta `a`–`b` chega a menos de um raio (`diametro / 2`) do centro `c`, em `4·dist² <
/// d²`, sem dividir: a distância ao segmento sai do produto escalar (extremos) ou do vetorial
/// sobre o comprimento (meio da aresta).
fn aresta_entra_no_raio(c: [i64; 2], a: [i64; 2], b: [i64; 2], diametro: i64) -> bool {
    let d2 = i128::from(diametro) * i128::from(diametro);
    let ab = (
        i128::from(b[0]) - i128::from(a[0]),
        i128::from(b[1]) - i128::from(a[1]),
    );
    let ac = (
        i128::from(c[0]) - i128::from(a[0]),
        i128::from(c[1]) - i128::from(a[1]),
    );
    let comp2 = ab.0 * ab.0 + ab.1 * ab.1;
    let produto = ab.0 * ac.0 + ab.1 * ac.1;
    if produto <= 0 {
        return 4 * (ac.0 * ac.0 + ac.1 * ac.1) < d2;
    }
    if produto >= comp2 {
        let bc = (ac.0 - ab.0, ac.1 - ab.1);
        return 4 * (bc.0 * bc.0 + bc.1 * bc.1) < d2;
    }
    let cr = ab.0 * ac.1 - ab.1 * ac.0;
    // Com coordenadas no limite da `Medida`, `cr²` e `d²·comp²` passam de i128. Nesse caso
    // absurdo a resposta é "sobrepõe" (as caixas envolventes já se cruzam): sem pânico e sem
    // deixar passar uma sobreposição.
    match (
        cr.checked_mul(cr).and_then(|q| q.checked_mul(4)),
        d2.checked_mul(comp2),
    ) {
        (Some(esq), Some(dir)) => esq < dir,
        _ => true,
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
