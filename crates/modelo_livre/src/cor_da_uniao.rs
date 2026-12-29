//! Cor da união exata (contratos 3d e 3d2 da entrega 3): a parte comum de duas peças de materiais diferentes fica com a
//! cor da primeira peça na ordem de `juntar`.
//!
//! O defeito: a biblioteca de união simplifica os triângulos do mesmo plano e não respeita a divisa das cores. Duas caixas
//! de 0,2 m com o topo no mesmo plano e sobrepostas 0,05 m dividem uma faixa de 0,05 × 0,2 m; a união sai com essa faixa
//! em cunha, ou toda de uma cor. O volume está certo; só a cor sai errada.
//!
//! A regra: a divisa de uma peça num plano são as arestas do contorno dela ali (as que não têm a inversa na mesma peça,
//! plano e material). Cada polígono do resultado é cortado só pelas divisas que atravessam o seu interior, e cada pedaço
//! sai com a cor do primeiro candidato (na ordem das peças) que contém o centro dele. Se todos os pedaços têm a mesma
//! cor, o polígono sai inteiro. Metros e m².

use std::collections::{BTreeSet, HashMap, HashSet};

use glam::DVec3;
use sketchcraft::csg::Poly;

use crate::uniao_exata::{PASSO_PLANO_M, ch, normal, ponto0};

/// Cosseno mínimo para duas normais valerem como a mesma (quase paralelas e no mesmo sentido).
const COSSENO_MESMA_NORMAL: f64 = 0.999999;
/// Distância (m) máxima de um ponto do polígono ao plano do candidato.
const FOLGA_PLANO_M: f64 = 1e-8;
/// Folga (m) das caixas envolventes, que precisam se tocar.
const FOLGA_CAIXA_M: f64 = 1e-6;
/// Folga (m) da divisão por uma reta: um ponto a até essa distância da reta vale para os dois lados.
const FOLGA_DIVISAO_M: f64 = 1e-9;
/// Folga (m) do corte: o trecho da divisa dentro do pedaço e o seu ponto do meio precisam passar disso.
const FOLGA_CORTE_M: f64 = 1e-7;
/// Folga (m) para o centro de um pedaço estar dentro de um candidato.
const FOLGA_CENTRO_M: f64 = 1e-9;
/// Distância (m) do ponto de corte até um vértice, abaixo da qual o vértice vale "na reta" e nenhum ponto novo nasce.
const FOLGA_VERTICE_M: f64 = 3e-5;
/// Polígonos entre duas conferências do prazo.
const PASSO_RELOGIO: usize = 256;

/// Chave de um plano: normal e distância, arredondadas em `PASSO_PLANO_M`, como em `uniao_exata`.
type ChavePlano = [i64; 4];
/// Uma aresta dirigida (a, b), em metros.
type Aresta = (DVec3, DVec3);
/// Aresta vista na divisa: peça, plano, material e os dois pontos (bit a bit).
type Vista = (usize, ChavePlano, Option<String>, [u64; 3], [u64; 3]);

/// Um polígono de entrada que vale para o resultado, com a divisa dele (as arestas que não têm a inversa na peça).
struct Candidato<'a> {
    poly: &'a Poly,
    divisa: &'a [Aresta],
}

/// Colore o resultado da união. Se todas as peças têm o mesmo material (ou nenhum), devolve `resultado` como veio. `relogio`
/// confere o prazo a cada 256 polígonos.
pub(crate) fn cores_das_pecas(
    resultado: Vec<Poly>,
    pecas: &[Vec<Poly>],
    relogio: &dyn Fn() -> anyhow::Result<()>,
) -> anyhow::Result<Vec<Poly>> {
    let materiais: BTreeSet<&Option<String>> =
        pecas.iter().flatten().map(|p| &p.material).collect();
    if materiais.len() <= 1 {
        return Ok(resultado);
    }
    let pares: Vec<(usize, &Poly)> = pecas
        .iter()
        .enumerate()
        .flat_map(|(k, peca)| peca.iter().map(move |p| (k, p)))
        .collect();
    let entrada: Vec<&Poly> = pares.iter().map(|(_, p)| *p).collect();
    let indice = indice_por_plano(&entrada);
    let divisas = divisas_de(&pares);
    let mut saida = Vec::with_capacity(resultado.len());
    for (i, p) in resultado.into_iter().enumerate() {
        if i % PASSO_RELOGIO == 0 {
            relogio()?;
        }
        let candidatos = candidatos_de(&p, &entrada, &indice, &divisas);
        saida.extend(colorir(p, &candidatos, relogio)?);
    }
    Ok(saida)
}

/// Arestas dirigidas de um polígono, em ordem: (p0, p1), (p1, p2), …, (pn, p0).
fn arestas(pts: &[DVec3]) -> impl Iterator<Item = Aresta> + '_ {
    pts.iter()
        .zip(pts.iter().cycle().skip(1))
        .map(|(a, b)| (*a, *b))
}

/// Normal unitária e distância (m) do plano de `p`, ou None se ele não tem área.
fn plano_de(p: &Poly) -> Option<(DVec3, f64)> {
    let n = normal(p).try_normalize()?;
    Some((n, n.dot(ponto0(p))))
}

/// Chave do plano de normal `n` e distância `d` (m).
fn chave(n: DVec3, d: f64) -> ChavePlano {
    [
        (n.x / PASSO_PLANO_M).round() as i64,
        (n.y / PASSO_PLANO_M).round() as i64,
        (n.z / PASSO_PLANO_M).round() as i64,
        (d / PASSO_PLANO_M).round() as i64,
    ]
}

/// Chave do plano do polígono `p`, ou None se ele não tem área.
fn chave_do_poligono(p: &Poly) -> Option<ChavePlano> {
    plano_de(p).map(|(n, d)| chave(n, d))
}

/// Índice dos polígonos de `entrada` por plano: a posição de cada um em `entrada`, na chave do seu plano.
fn indice_por_plano(entrada: &[&Poly]) -> HashMap<ChavePlano, Vec<usize>> {
    let mut indice: HashMap<ChavePlano, Vec<usize>> = HashMap::new();
    for (i, p) in entrada.iter().enumerate() {
        if let Some(k) = chave_do_poligono(p) {
            indice.entry(k).or_default().push(i);
        }
    }
    indice
}

/// Para cada polígono de entrada, a sua divisa: as arestas (a, b) cuja inversa (b, a) não está em nenhum polígono da mesma
/// peça, no mesmo plano e com o mesmo material. A aresta de dentro do leque de um polígono tem a inversa e some.
fn divisas_de(pares: &[(usize, &Poly)]) -> Vec<Vec<Aresta>> {
    let mut vistas: HashSet<Vista> = HashSet::new();
    let planos: Vec<Option<ChavePlano>> = pares.iter().map(|(_, p)| chave_do_poligono(p)).collect();
    for ((k, p), plano) in pares.iter().zip(&planos) {
        let Some(plano) = plano else { continue };
        for (a, b) in arestas(&p.pts) {
            vistas.insert((*k, *plano, p.material.clone(), ch(a), ch(b)));
        }
    }
    pares
        .iter()
        .zip(&planos)
        .map(|((k, p), plano)| {
            let Some(plano) = plano else {
                return Vec::new();
            };
            arestas(&p.pts)
                .filter(|(a, b)| {
                    !vistas.contains(&(*k, *plano, p.material.clone(), ch(*b), ch(*a)))
                })
                .collect()
        })
        .collect()
}

/// Os polígonos de `entrada` que valem para `p`, na ordem das peças, com a divisa de cada um. Olha a chave do plano de `p`
/// e as 80 vizinhas.
fn candidatos_de<'a>(
    p: &Poly,
    entrada: &[&'a Poly],
    indice: &HashMap<ChavePlano, Vec<usize>>,
    divisas: &'a [Vec<Aresta>],
) -> Vec<Candidato<'a>> {
    let Some((n, d)) = plano_de(p) else {
        return Vec::new();
    };
    let [x, y, z, w] = chave(n, d);
    let mut achados: Vec<(usize, Candidato<'a>)> = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                for dw in -1..=1 {
                    let vizinha = [x + dx, y + dy, z + dz, w + dw];
                    for &i in indice.get(&vizinha).into_iter().flatten() {
                        let Some(c) = entrada.get(i).copied() else {
                            continue;
                        };
                        if e_candidato(p, c) {
                            let divisa = divisas.get(i).map_or(&[][..], |d| d.as_slice());
                            achados.push((i, Candidato { poly: c, divisa }));
                        }
                    }
                }
            }
        }
    }
    achados.sort_by_key(|(i, _)| *i);
    achados.into_iter().map(|(_, c)| c).collect()
}

/// Se `c` vale para `p`: a mesma normal, todos os pontos de `p` a até `FOLGA_PLANO_M` do plano de `c`, e caixas que se tocam.
fn e_candidato(p: &Poly, c: &Poly) -> bool {
    let np = normal(p).normalize_or_zero();
    let nc = normal(c).normalize_or_zero();
    if np.dot(nc) <= COSSENO_MESMA_NORMAL {
        return false;
    }
    let origem = ponto0(c);
    let no_plano = p
        .pts
        .iter()
        .all(|v| (*v - origem).dot(nc).abs() <= FOLGA_PLANO_M);
    no_plano && caixas_se_tocam(p, c)
}

/// Caixa envolvente (mínimo e máximo) dos pontos de `p`.
fn caixa_de(p: &Poly) -> (DVec3, DVec3) {
    p.pts.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(menor, maior), v| (menor.min(*v), maior.max(*v)),
    )
}

/// As caixas envolventes de `a` e `b` se tocam, com a folga `FOLGA_CAIXA_M`.
fn caixas_se_tocam(a: &Poly, b: &Poly) -> bool {
    let (amin, amax) = caixa_de(a);
    let (bmin, bmax) = caixa_de(b);
    let folga = DVec3::splat(FOLGA_CAIXA_M);
    amin.cmple(bmax + folga).all() && bmin.cmple(amax + folga).all()
}

/// `p` com o material `material`, pelos mesmos pontos.
fn com_material(mut p: Poly, material: Option<String>) -> Poly {
    p.material = material;
    p
}

/// Centro (média dos pontos) de um polígono ou pedaço, em metros.
fn media(pts: &[DVec3]) -> DVec3 {
    if pts.is_empty() {
        return DVec3::ZERO;
    }
    pts.iter().fold(DVec3::ZERO, |acc, v| acc + *v) / pts.len() as f64
}

/// Se o ponto está dentro do convexo `p` (com a folga `FOLGA_CENTRO_M`).
fn contem(p: &Poly, ponto: DVec3) -> bool {
    let n = normal(p).normalize_or_zero();
    arestas(&p.pts).all(|(u, v)| {
        let m = n.cross(v - u).normalize_or_zero();
        (ponto - u).dot(m) >= -FOLGA_CENTRO_M
    })
}

/// O primeiro candidato, na ordem das peças, que contém o ponto.
fn candidato_do_ponto<'b, 'a>(
    ponto: DVec3,
    candidatos: &'b [Candidato<'a>],
) -> Option<&'b Candidato<'a>> {
    candidatos.iter().find(|c| contem(c.poly, ponto))
}

/// O material do primeiro candidato que contém o centro de `pts`; sem candidato, o `padrao`.
fn cor_do_centro(
    pts: &[DVec3],
    padrao: &Option<String>,
    candidatos: &[Candidato],
) -> Option<String> {
    candidato_do_ponto(media(pts), candidatos)
        .map_or_else(|| padrao.clone(), |c| c.poly.material.clone())
}

/// O polígono `p` com as cores dos `candidatos`. Sem candidato, sai como veio. Com um material só, sai inteiro com ele. Senão,
/// é cortado pelas divisas e cada pedaço leva a cor do centro dele. Se todos os pedaços têm a mesma cor, sai inteiro. `relogio`
/// é repassado ao `repartir`.
fn colorir(
    p: Poly,
    candidatos: &[Candidato],
    relogio: &dyn Fn() -> anyhow::Result<()>,
) -> anyhow::Result<Vec<Poly>> {
    let Some(primeiro) = candidatos.first() else {
        return Ok(vec![p]);
    };
    if candidatos
        .iter()
        .all(|c| c.poly.material == primeiro.poly.material)
    {
        let material = primeiro.poly.material.clone();
        return Ok(vec![com_material(p, material)]);
    }
    let padrao = p.material.clone();
    let pedacos = repartir(&p, candidatos, relogio)?;
    let cores: Vec<Option<String>> = pedacos
        .iter()
        .map(|pts| cor_do_centro(pts, &padrao, candidatos))
        .collect();
    let Some(primeira) = cores.first().cloned() else {
        return Ok(vec![p]);
    };
    if cores.iter().all(|c| *c == primeira) {
        return Ok(vec![com_material(p, primeira)]);
    }
    let validos: Option<Vec<Poly>> = pedacos
        .into_iter()
        .zip(cores)
        .map(|(pts, cor)| Poly::new(pts, cor))
        .collect();
    Ok(match validos {
        Some(polis) => polis,
        // Um pedaço que a biblioteca de polígonos recusa: o polígono inteiro sai com a cor do seu centro, sem buraco.
        None => {
            let cor = cor_do_centro(&p.pts, &padrao, candidatos);
            vec![com_material(p, cor)]
        }
    })
}

/// Corta `p` pelas divisas dos candidatos, na ordem. Cada divisa corta só os pedaços que ela atravessa (ver
/// `cortar_se_preciso`). `relogio` confere o prazo a cada 256 pedaços examinados.
fn repartir(
    p: &Poly,
    candidatos: &[Candidato],
    relogio: &dyn Fn() -> anyhow::Result<()>,
) -> anyhow::Result<Vec<Vec<DVec3>>> {
    let n = normal(p).normalize_or_zero();
    let mut pedacos: Vec<Vec<DVec3>> = vec![p.pts.clone()];
    let mut examinados: usize = 0;
    for c in candidatos {
        for &(a, b) in c.divisa {
            let mut novos = Vec::with_capacity(pedacos.len());
            for pd in pedacos {
                if examinados.is_multiple_of(PASSO_RELOGIO) {
                    relogio()?;
                }
                examinados += 1;
                novos.extend(cortar_se_preciso(pd, a, b, n));
            }
            pedacos = novos;
        }
    }
    Ok(pedacos)
}

/// Corta o convexo `pd` pela reta da divisa (a, b), com a normal `n`, só se o trecho da divisa que fica dentro de `pd` tem
/// mais de `FOLGA_CORTE_M` e o seu ponto do meio está a mais de `FOLGA_CORTE_M` de todas as arestas de `pd`. Senão, `pd`
/// volta inteiro. Um vértice a até `FOLGA_VERTICE_M` do ponto de corte da sua aresta vale "na reta", e ali não nasce ponto
/// novo. Se um lado fica inválido, não corta.
fn cortar_se_preciso(pd: Vec<DVec3>, a: DVec3, b: DVec3, n: DVec3) -> Vec<Vec<DVec3>> {
    let d = b - a;
    let m = n.cross(d).normalize_or_zero();
    if m == DVec3::ZERO {
        return vec![pd];
    }
    let Some((t0, t1)) = trecho_dentro(a, b, &pd, n) else {
        return vec![pd];
    };
    if (t1 - t0) * d.length() <= FOLGA_CORTE_M {
        return vec![pd];
    }
    let meio = a + d * ((t0 + t1) / 2.0);
    if !longe_das_arestas(meio, &pd, n) {
        return vec![pd];
    }
    let s = |v: DVec3| (v - a).dot(m);
    let pares: Vec<(DVec3, f64)> = pd.iter().map(|v| (*v, s(*v))).collect();
    let marcados = marcar_vertices(&pares);
    let lado_um = recorta(&marcados, 1.0);
    let lado_dois = recorta(&marcados, -1.0);
    if lado_valido(&lado_um) && lado_valido(&lado_dois) {
        vec![lado_um, lado_dois]
    } else {
        vec![pd]
    }
}

/// Os parâmetros (t0, t1, em [0, 1]) do trecho de `a` a `b` que fica dentro do convexo `pd`, com a folga
/// `FOLGA_DIVISAO_M`. None se não sobra trecho.
fn trecho_dentro(a: DVec3, b: DVec3, pd: &[DVec3], n: DVec3) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (u, v) in arestas(pd) {
        let m = n.cross(v - u).normalize_or_zero();
        if m == DVec3::ZERO {
            continue;
        }
        // Dentro da aresta: f(t) = c0 + c1·t ≥ −folga.
        let c0 = (a - u).dot(m) + FOLGA_DIVISAO_M;
        let c1 = (b - a).dot(m);
        if c1.abs() < 1e-15 {
            if c0 < 0.0 {
                return None;
            }
            continue;
        }
        let t = -c0 / c1;
        if c1 > 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
    }
    (t1 > t0).then_some((t0, t1))
}

/// Se o ponto está a mais de `FOLGA_CORTE_M` de todas as retas das arestas de `pd`.
fn longe_das_arestas(ponto: DVec3, pd: &[DVec3], n: DVec3) -> bool {
    arestas(pd).all(|(u, v)| {
        let m = n.cross(v - u).normalize_or_zero();
        m == DVec3::ZERO || (ponto - u).dot(m).abs() > FOLGA_CORTE_M
    })
}

/// Se a aresta de valores `sa` e `sb` cruza a reta: um ponto de cada lado, com a folga `FOLGA_DIVISAO_M`.
fn cruza(sa: f64, sb: f64) -> bool {
    (sa > FOLGA_DIVISAO_M && sb < -FOLGA_DIVISAO_M)
        || (sa < -FOLGA_DIVISAO_M && sb > FOLGA_DIVISAO_M)
}

/// Um vértice a até `FOLGA_VERTICE_M` do ponto de corte da sua aresta passa a valer 0 (na reta). Só olha a aresta e os
/// valores da reta: o polígono vizinho, dividido pela mesma aresta, marca do mesmo jeito.
fn marcar_vertices(pares: &[(DVec3, f64)]) -> Vec<(DVec3, f64)> {
    let mut saida = pares.to_vec();
    let n = pares.len();
    for (i, (&(a, sa), &(b, sb))) in pares.iter().zip(pares.iter().cycle().skip(1)).enumerate() {
        if !cruza(sa, sb) {
            continue;
        }
        let t = sa / (sa - sb);
        let comprimento = (b - a).length();
        let alvo = if t * comprimento <= FOLGA_VERTICE_M {
            Some(i)
        } else if (1.0 - t) * comprimento <= FOLGA_VERTICE_M {
            Some((i + 1) % n)
        } else {
            None
        };
        if let Some(p) = alvo.and_then(|k| saida.get_mut(k)) {
            p.1 = 0.0;
        }
    }
    saida
}

/// Os pontos de `pares` com o valor vezes `sinal` ≥ −`FOLGA_DIVISAO_M`, e, em cada aresta que cruza a reta, o ponto de
/// corte por interpolação. Um ponto dentro da folga vale para os dois lados.
fn recorta(pares: &[(DVec3, f64)], sinal: f64) -> Vec<DVec3> {
    let mut saida = Vec::with_capacity(pares.len() + 2);
    for (&(a, va), &(b, vb)) in pares.iter().zip(pares.iter().cycle().skip(1)) {
        let (sa, sb) = (sinal * va, sinal * vb);
        if sa >= -FOLGA_DIVISAO_M {
            saida.push(a);
        }
        if cruza(sa, sb) {
            saida.push(a + (b - a) * (sa / (sa - sb)));
        }
    }
    saida
}

/// Um lado do corte vale se tem três pontos distintos e área.
fn lado_valido(pts: &[DVec3]) -> bool {
    let distintos: HashSet<[u64; 3]> = pts.iter().map(|v| ch(*v)).collect();
    distintos.len() >= 3 && valido(pts)
}

/// Se os pontos formam um polígono que `Poly::new` aceita (três ou mais pontos e área).
fn valido(pts: &[DVec3]) -> bool {
    Poly::new(pts.to_vec(), None).is_some()
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::BTreeMap;

    use sketchcraft::csg;

    /// Área (m²) de um polígono convexo de pontos em ordem, pelo leque a partir do primeiro ponto.
    fn area(pts: &[DVec3]) -> f64 {
        let Some(o) = pts.first() else {
            return 0.0;
        };
        let soma = pts
            .iter()
            .zip(pts.iter().skip(1))
            .skip(1)
            .map(|(a, b)| (*a - *o).cross(*b - *o))
            .fold(DVec3::ZERO, |acc, v| acc + v);
        0.5 * soma.length()
    }

    /// Retângulo de `x0..x1` × `y0..y1` (m) no plano `z`, em sentido anti-horário visto de cima (normal +Z).
    fn retangulo(x0: f64, x1: f64, y0: f64, y1: f64, z: f64) -> Vec<DVec3> {
        vec![
            DVec3::new(x0, y0, z),
            DVec3::new(x1, y0, z),
            DVec3::new(x1, y1, z),
            DVec3::new(x0, y1, z),
        ]
    }

    /// Polígono de `n` lados de raio `r` (m) em volta de `c`, no plano z = `c.z`, anti-horário visto de cima.
    fn disco(c: DVec3, r: f64, n: usize) -> Vec<DVec3> {
        (0..n)
            .map(|k| {
                let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
                DVec3::new(c.x + r * a.cos(), c.y + r * a.sin(), c.z)
            })
            .collect()
    }

    fn poli(pts: Vec<DVec3>, material: Option<&str>) -> Poly {
        Poly::new(pts, material.map(str::to_string)).expect("polígono válido")
    }

    /// Área (m²) de cada material, somada.
    fn area_por_material(polis: &[Poly]) -> BTreeMap<String, f64> {
        let mut soma: BTreeMap<String, f64> = BTreeMap::new();
        for p in polis {
            let material = p.material.clone().unwrap_or_default();
            *soma.entry(material).or_insert(0.0) += area(&p.pts);
        }
        soma
    }

    #[test]
    fn quadrado_cortado_ao_meio_por_uma_reta() {
        let quadrado = retangulo(0.0, 1.0, 0.0, 1.0, 0.0);
        let n = DVec3::Z;
        let pedacos = cortar_se_preciso(
            quadrado,
            DVec3::new(0.5, -1.0, 0.0),
            DVec3::new(0.5, 2.0, 0.0),
            n,
        );
        assert_eq!(pedacos.len(), 2, "a reta no meio corta em dois");
        for pd in &pedacos {
            assert!((area(pd) - 0.5).abs() <= 1e-12, "área: {}", area(pd));
        }
    }

    #[test]
    fn reta_encostada_na_borda_nao_corta() {
        let quadrado = retangulo(0.0, 1.0, 0.0, 1.0, 0.0);
        let pedacos = cortar_se_preciso(
            quadrado.clone(),
            DVec3::new(1.0, -1.0, 0.0),
            DVec3::new(1.0, 2.0, 0.0),
            DVec3::Z,
        );
        assert_eq!(pedacos, vec![quadrado], "a divisa na borda não corta nada");
    }

    /// Um disco vermelho de 180 lados e raio 0,2 m no centro de um quadrado azul de 1 m, sendo o quadrado o próprio
    /// polígono de `P`. Ordem (disco, quadrado): o disco ganha a sua área, o quadrado o resto, e a soma dá a área de P.
    #[test]
    fn disco_no_quadrado_separa_as_duas_cores() {
        let quadrado = poli(retangulo(0.0, 1.0, 0.0, 1.0, 0.0), Some("azul"));
        let circulo = poli(disco(DVec3::new(0.5, 0.5, 0.0), 0.2, 180), Some("vermelho"));
        let arestas_do_disco: Vec<Aresta> = arestas(&circulo.pts).collect();
        let arestas_do_quadrado: Vec<Aresta> = arestas(&quadrado.pts).collect();
        let candidatos = [
            Candidato {
                poly: &circulo,
                divisa: &arestas_do_disco,
            },
            Candidato {
                poly: &quadrado,
                divisa: &arestas_do_quadrado,
            },
        ];
        let sem_prazo = || -> anyhow::Result<()> { Ok(()) };
        let saida = colorir(quadrado.clone(), &candidatos, &sem_prazo).expect("cor");
        let areas = area_por_material(&saida);
        let vermelho = areas.get("vermelho").copied().unwrap_or(0.0);
        let azul = areas.get("azul").copied().unwrap_or(0.0);
        let area_disco = area(&circulo.pts);
        assert!(
            (vermelho - area_disco).abs() <= 1e-12,
            "vermelho {vermelho} m² contra {area_disco} m²"
        );
        assert!(
            (azul - (1.0 - area_disco)).abs() <= 1e-12,
            "azul {azul} m² contra {} m²",
            1.0 - area_disco
        );
        assert!(
            (vermelho + azul - 1.0).abs() <= 1e-12,
            "soma {} m² contra 1 m²",
            vermelho + azul
        );
    }

    /// Quadrado de 1 m cortado pela reta y = c + 1e-3·x. Com c = 2e-5 m (0,02 mm do canto (0,0)), o canto vale na reta e
    /// nenhum ponto novo nasce perto dele. Com c = 5e-5 m (0,05 mm), nasce um ponto a 5e-5 m do canto.
    #[test]
    fn reta_perto_de_canto_so_cria_ponto_longe_da_folga() {
        for (c, esperado) in [(2e-5, 0usize), (5e-5, 1usize)] {
            let quadrado = retangulo(0.0, 1.0, 0.0, 1.0, 0.0);
            let a = DVec3::new(-1.0, c - 1e-3, 0.0);
            let b = DVec3::new(2.0, c + 2e-3, 0.0);
            let pedacos = cortar_se_preciso(quadrado, a, b, DVec3::Z);
            assert_eq!(pedacos.len(), 2, "c = {c}: a reta corta o quadrado");
            let perto: std::collections::HashSet<[u64; 3]> = pedacos
                .iter()
                .flatten()
                .filter(|v| v.length() > 1e-12 && v.length() <= 1e-4)
                .map(|v| ch(*v))
                .collect();
            assert_eq!(
                perto.len(),
                esperado,
                "c = {c}: pontos novos perto do canto"
            );
        }
    }

    /// As duas caixas do defeito: azul em 0 a 0,2 m e vermelha de 0,15 a 0,35 m em x, topos em z = 0,2 m. A união crua
    /// (sem cor) é o topo em dois triângulos, sem divisa de cor. Com a cor certa: azul 0,04 m², vermelho 0,03 m².
    #[test]
    fn as_duas_caixas_do_defeito_dao_area_certa_por_material() {
        let azul = csg::prism(
            &retangulo(0.0, 0.2, 0.0, 0.2, 0.0),
            DVec3::Z * 0.2,
            Some("azul".to_string()),
        );
        let vermelho = csg::prism(
            &retangulo(0.15, 0.35, 0.0, 0.2, 0.0),
            DVec3::Z * 0.2,
            Some("vermelho".to_string()),
        );
        let pecas = vec![azul, vermelho];
        let t1 = poli(
            vec![
                DVec3::new(0.0, 0.0, 0.2),
                DVec3::new(0.35, 0.0, 0.2),
                DVec3::new(0.35, 0.2, 0.2),
            ],
            None,
        );
        let t2 = poli(
            vec![
                DVec3::new(0.0, 0.0, 0.2),
                DVec3::new(0.35, 0.2, 0.2),
                DVec3::new(0.0, 0.2, 0.2),
            ],
            None,
        );
        let sem_prazo = || -> anyhow::Result<()> { Ok(()) };
        let saida = cores_das_pecas(vec![t1, t2], &pecas, &sem_prazo).expect("cores");
        let areas = area_por_material(&saida);
        let azul_area = areas.get("azul").copied().unwrap_or(0.0);
        let vermelho_area = areas.get("vermelho").copied().unwrap_or(0.0);
        assert!((azul_area - 0.04).abs() <= 1e-9, "azul: {azul_area} m²");
        assert!(
            (vermelho_area - 0.03).abs() <= 1e-9,
            "vermelho: {vermelho_area} m²"
        );
        assert!(
            (azul_area + vermelho_area - 0.07).abs() <= 1e-9,
            "soma: {} m²",
            azul_area + vermelho_area
        );
    }

    #[test]
    fn material_unico_devolve_os_mesmos_poligonos() {
        let azul = csg::prism(
            &retangulo(0.0, 0.2, 0.0, 0.2, 0.0),
            DVec3::Z * 0.2,
            Some("azul".to_string()),
        );
        let pecas = vec![azul.clone(), azul];
        let resultado = vec![
            poli(
                vec![
                    DVec3::new(0.0, 0.0, 0.2),
                    DVec3::new(0.35, 0.0, 0.2),
                    DVec3::new(0.35, 0.2, 0.2),
                ],
                None,
            ),
            poli(
                vec![
                    DVec3::new(0.0, 0.0, 0.2),
                    DVec3::new(0.35, 0.2, 0.2),
                    DVec3::new(0.0, 0.2, 0.2),
                ],
                None,
            ),
        ];
        let esperado: Vec<(Vec<DVec3>, Option<String>)> = resultado
            .iter()
            .map(|p| (p.pts.clone(), p.material.clone()))
            .collect();
        let sem_prazo = || -> anyhow::Result<()> { Ok(()) };
        let saida = cores_das_pecas(resultado, &pecas, &sem_prazo).expect("cores");
        let obtido: Vec<(Vec<DVec3>, Option<String>)> =
            saida.into_iter().map(|p| (p.pts, p.material)).collect();
        assert_eq!(obtido, esperado, "material único: nada muda");
    }
}
