//! A geometria da obra: a esquadria da abertura, o cilindro do pilar, a laje e os vãos da parede.

use std::collections::HashMap;

use modelo::{Abertura, Id, LadoReferencia, Material, Parede, PontoPlanta, Projeto, Transformacao};

use crate::matematica::V3;

use super::CenaVista;
use super::malha::MalhaMundo;
use super::materiais::{
    COR_METAL, ChavesDasTexturas, ImagensDoCatalogo, aparencia_do_material, cor_da_montagem,
};
use super::tipos::{Aparencia, IdAparencia};

/// A malha da esquadria de uma abertura (PR 8), no mundo: a função pura `objetos::esquadria` no vão, com
/// o deslocamento do vão (posição e peitoril) e a transformação da parede. `None` se a abertura não é
/// porta ou janela, tem medida que a função recusa, ou não tem peça. Abertura que passa da parede sai
/// recortada no que sobra dentro dela, e a esquadria segue esse mesmo recorte.
///
/// As aparências vêm dos caches da cena: o material do detalhe (o mesmo da parede, por `por_material`);
/// sem material, branco para a folha e o vidro translúcido, como nos objetos; metal para as ferragens.
#[allow(clippy::too_many_arguments)]
pub(super) fn malha_da_esquadria(
    cena: &mut CenaVista,
    projeto: &Projeto,
    parede: &Parede,
    t: &Transformacao,
    ab: &Abertura,
    por_material: &mut HashMap<Option<Id<Material>>, IdAparencia>,
    cores: &mut HashMap<Id<Material>, [u8; 4]>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
    caches: [&mut Option<IdAparencia>; 3],
) -> Option<MalhaMundo> {
    if ab.tipo == modelo::TipoAbertura::Vao {
        return None;
    }
    // O mesmo retângulo que a parede recorta (M1 da revisão do PR 8): a esquadria ocupa o vão que a
    // parede tirou, sem tolerância própria, então não sobra buraco por fração de milímetro.
    let [x0, x1, z0, z1] =
        *recortes_da_parede(parede_comprimento(parede), parede.altura, &[ab]).first()?;
    let entrada = objetos::esquadria::EntradaDaEsquadria {
        tipo: ab.tipo,
        detalhe: ab.detalhe.as_ref(),
        largura: x1 - x0,
        altura: z1 - z0,
        espessura: parede.espessura,
        sentido: ab.sentido,
        referencia_positiva: parede.lado_referencia != LadoReferencia::Direito,
    };
    let esquadria = objetos::esquadria::esquadria(&entrada).ok()?;
    if esquadria.e_vazia() {
        return None;
    }
    let [caixilho_branco, vidro, metal] = caches;
    let material = ab.detalhe.as_ref().and_then(|d| d.material);
    let mut sopa = Vec::with_capacity(esquadria.triangulos());
    for peca in &esquadria.pecas {
        let (ap, cor) = match peca.papel {
            objetos::esquadria::Papel::Vidro => {
                let id = *vidro.get_or_insert_with(|| {
                    let mut a = Aparencia::opaca("Vidro", [204, 226, 235], 0.05, 0.0);
                    a.transparencia = 0.85;
                    cena.adicionar_aparencia(a)
                });
                (id, [204, 226, 235, 255])
            }
            objetos::esquadria::Papel::Metal => {
                let id = *metal.get_or_insert_with(|| cena.aparencia_metal());
                (id, [COR_METAL[0], COR_METAL[1], COR_METAL[2], 255])
            }
            objetos::esquadria::Papel::Marco | objetos::esquadria::Papel::Folha => {
                match material.and_then(|mat_id| projeto.obter(mat_id).map(|m| (mat_id, m))) {
                    Some((mat_id, mat)) => {
                        let id = *por_material.entry(Some(mat_id)).or_insert_with(|| {
                            let a = aparencia_do_material(cena, Some(mat), imagens, chaves);
                            cena.adicionar_aparencia(a)
                        });
                        (id, cor_da_montagem(cores, projeto, mat_id, imagens, chaves))
                    }
                    None => {
                        let id = *caixilho_branco.get_or_insert_with(|| {
                            cena.adicionar_aparencia(Aparencia::opaca(
                                "Esquadria",
                                [245, 245, 242],
                                0.6,
                                0.0,
                            ))
                        });
                        (id, [245, 245, 242, 255])
                    }
                }
            }
        };
        for tri in &peca.triangulos {
            let p = tri.map(|v| t.aplicar([v[0] + x0, v[1], v[2] + z0]));
            sopa.push((p, cor, ap));
        }
    }
    Some(MalhaMundo::de_sopa_com_aparencia(sopa))
}

/// O comprimento do eixo da parede (do início ao fim), em mm.
fn parede_comprimento(parede: &Parede) -> f64 {
    (parede.fim.x - parede.inicio.x).hypot(parede.fim.y - parede.inicio.y)
}

pub(super) fn malha_cilindro(
    base: V3,
    raio: f64,
    altura: f64,
    lados: usize,
    cor: [u8; 4],
    ap: IdAparencia,
) -> MalhaMundo {
    let [cx, cy, z0] = base;
    if !raio.is_finite() || raio <= 0.0 || !altura.is_finite() || altura <= 0.0 || lados < 3 {
        return MalhaMundo::default();
    }
    let z1 = z0 + altura;
    let mut sopa: Vec<([V3; 3], [u8; 4], IdAparencia)> = Vec::with_capacity(lados * 4);
    let ponto = |i: usize, z: f64| -> V3 {
        let ang = 2.0 * std::f64::consts::PI * (i as f64) / (lados as f64);
        let (sin, cos) = ang.sin_cos();
        [cx + raio * cos, cy + raio * sin, z]
    };
    let centro_inf = [cx, cy, z0];
    let centro_sup = [cx, cy, z1];
    for i in 0..lados {
        let j = (i + 1) % lados;
        let a0 = ponto(i, z0);
        let b0 = ponto(j, z0);
        let a1 = ponto(i, z1);
        let b1 = ponto(j, z1);
        // Tampo inferior (-Z)
        sopa.push(([centro_inf, b0, a0], cor, ap));
        // Tampo superior (+Z)
        sopa.push(([centro_sup, a1, b1], cor, ap));
        // Lateral (para fora)
        sopa.push(([a0, b0, b1], cor, ap));
        sopa.push(([a0, b1, a1], cor, ap));
    }
    MalhaMundo::de_sopa_com_aparencia(sopa)
}

fn area_assinada_2d(pts: &[PontoPlanta]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut a = 0.0;
    for i in 0..n {
        let p = pts[i];
        let q = pts[(i + 1) % n];
        a += p.x * q.y - q.x * p.y;
    }
    a * 0.5
}

/// Triangula anéis fechados em 2D pela regra par-ímpar usando varredura por trapézios horizontais.
fn triangular_aneis_2d(aneis: &[&[PontoPlanta]]) -> Vec<[PontoPlanta; 3]> {
    struct Aresta {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    }
    let mut arestas = Vec::new();
    let mut ys = Vec::new();
    for anel in aneis {
        let n = anel.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let (a, b) = (anel[i], anel[(i + 1) % n]);
            if !(a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite()) {
                return Vec::new();
            }
            if (a.y - b.y).abs() <= 1e-12 {
                continue;
            }
            let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
            arestas.push(Aresta {
                x0: a.x,
                y0: a.y,
                x1: b.x,
                y1: b.y,
            });
            ys.push(a.y);
            ys.push(b.y);
        }
    }
    if arestas.is_empty() {
        return Vec::new();
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() <= 1e-12);
    arestas.sort_by(|p, q| p.y0.total_cmp(&q.y0));
    let mut saida = Vec::new();
    let mut ativas: Vec<usize> = Vec::new();
    let mut proxima = 0usize;
    let mut cruzamentos: Vec<(f64, f64, f64)> = Vec::new();
    for w in ys.windows(2) {
        let (y0, y1) = (w[0], w[1]);
        if y1 - y0 <= 1e-12 {
            continue;
        }
        while proxima < arestas.len() && arestas[proxima].y0 <= y0 + 1e-12 {
            ativas.push(proxima);
            proxima += 1;
        }
        ativas.retain(|&i| arestas[i].y1 >= y1 - 1e-12);
        if ativas.len() < 2 {
            continue;
        }
        let ym = (y0 + y1) * 0.5;
        cruzamentos.clear();
        for &i in &ativas {
            let a = &arestas[i];
            let dy = a.y1 - a.y0;
            let em = |y: f64| a.x0 + (a.x1 - a.x0) * (y - a.y0) / dy;
            cruzamentos.push((em(ym), em(y0), em(y1)));
        }
        cruzamentos.sort_by(|p, q| p.0.total_cmp(&q.0));
        for par in cruzamentos.as_chunks::<2>().0 {
            let (e, d) = (par[0], par[1]);
            let a = PontoPlanta::novo(e.1, y0);
            let b = PontoPlanta::novo(d.1, y0);
            let c = PontoPlanta::novo(d.2, y1);
            let f = PontoPlanta::novo(e.2, y1);
            saida.push([a, b, c]);
            saida.push([a, c, f]);
        }
    }
    saida
}

/// Uma laje (piso, forro ou teto) sobre um contorno, em milímetros. `contorno` é a planta em mm (o
/// primeiro ponto não se repete no fim) e `aberturas` são anéis furados, também em mm. `z0` e `z1` são
/// as cotas de baixo e de cima em mm do mundo, com Z para cima. `cor` é RGBA (0 a 255) e `ap` é o
/// [`IdAparencia`] (0 = sem aparência). Devolve a malha em mm do mundo; vazia se o contorno tem menos
/// de 3 pontos, não tem área ou `z1 <= z0`.
pub fn malha_laje(
    contorno: &[PontoPlanta],
    aberturas: &[Vec<PontoPlanta>],
    z0: f64,
    z1: f64,
    cor: [u8; 4],
    ap: IdAparencia,
) -> MalhaMundo {
    if contorno.len() < 3 || z1 <= z0 {
        return MalhaMundo::default();
    }
    let mut aneis: Vec<&[PontoPlanta]> = Vec::with_capacity(1 + aberturas.len());
    aneis.push(contorno);
    for ab in aberturas {
        if ab.len() >= 3 {
            aneis.push(ab.as_slice());
        }
    }
    let tris_2d = triangular_aneis_2d(&aneis);
    if tris_2d.is_empty() {
        return MalhaMundo::default();
    }
    let mut sopa: Vec<([V3; 3], [u8; 4], IdAparencia)> = Vec::new();
    for [p0, p1, p2] in tris_2d {
        let cross = (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y);
        if cross.abs() <= 1e-9 {
            continue;
        }
        let (q1, q2) = if cross > 0.0 { (p1, p2) } else { (p2, p1) };
        // Topo (+Z)
        sopa.push((
            [[p0.x, p0.y, z1], [q1.x, q1.y, z1], [q2.x, q2.y, z1]],
            cor,
            ap,
        ));
        // Base (-Z)
        sopa.push((
            [[p0.x, p0.y, z0], [q2.x, q2.y, z0], [q1.x, q1.y, z0]],
            cor,
            ap,
        ));
    }
    let mut adicionar_parede = |anel: &[PontoPlanta], anti_horario: bool| {
        let area = area_assinada_2d(anel);
        let inverter = if anti_horario { area < 0.0 } else { area > 0.0 };
        let n = anel.len();
        for i in 0..n {
            let (pa, pb) = if inverter {
                (anel[(i + 1) % n], anel[i])
            } else {
                (anel[i], anel[(i + 1) % n])
            };
            let a0 = [pa.x, pa.y, z0];
            let b0 = [pb.x, pb.y, z0];
            let a1 = [pa.x, pa.y, z1];
            let b1 = [pb.x, pb.y, z1];
            sopa.push(([a0, b0, b1], cor, ap));
            sopa.push(([a0, b1, a1], cor, ap));
        }
    };
    adicionar_parede(contorno, true);
    for ab in aberturas {
        if ab.len() >= 3 {
            adicionar_parede(ab, false);
        }
    }
    MalhaMundo::de_sopa_com_aparencia(sopa)
}

/// Os vãos de uma parede, no plano dela, para [`MalhaMundo::caixa_com_vaos_veio`]: `[s0, s1, base,
/// topo]`, com `s` ao longo do eixo (a partir do início) e `z` acima da base da parede, já cortados
/// ao comprimento e à altura da parede. Abertura com número que não é finito, sem largura ou altura
/// positivas, ou sem trecho dentro da parede, não recorta: nunca se inventa medida. A marca "A
/// DEFINIR" de altura ou de peitoril não muda nada aqui: vale a medida gravada no modelo (a que o
/// perfil deu, a mesma que o quantitativo usa).
pub(super) fn recortes_da_parede(
    comprimento: f64,
    altura: f64,
    aberturas: &[&Abertura],
) -> Vec<[f64; 4]> {
    let mut vaos = Vec::new();
    for ab in aberturas {
        let numeros = [ab.posicao, ab.largura, ab.altura, ab.peitoril];
        if !numeros.iter().all(|v| v.is_finite()) || ab.largura <= 0.0 || ab.altura <= 0.0 {
            continue;
        }
        let s0 = ab.posicao.max(0.0);
        let s1 = (ab.posicao + ab.largura).min(comprimento);
        let base = ab.peitoril.max(0.0);
        let topo = (ab.peitoril + ab.altura).min(altura);
        if s1 - s0 <= 1e-6 || topo - base <= 1e-6 {
            continue;
        }
        vaos.push([s0, s1, base, topo]);
    }
    vaos
}
