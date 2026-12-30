//! A malha de uma parede com as pontas que a junção manda (B2a). É a casca de
//! [`MalhaMundo::caixa_com_vaos_veio`], com a planta da parede da junção: cada face vai do `s_ini` ao
//! `s_fim` que a junção fechou (a espessura da parede vizinha define o canto), e os triângulos do miolo
//! dos nós entram com o trecho inteiro. A planta é a mesma da planta de situação e da planta baixa
//! (`modelo::juncao`).
//!
//! Sistema local, como em `caixa_com_vaos_veio`: x = `s` ao longo do eixo a partir do início, y = `f -
//! f[0]` (0 a espessura), z de 0 à altura. O mundo entra pelo `Transformacao` de quem chama (B2b). Tudo
//! em micrômetros inteiros até a saída.

use std::collections::HashMap;

use modelo::juncao::{AvisoDaJuncao, ParedeGeo, fatias_da_ponta, juntar};
use modelo::{Fase, Id, Parede, Projeto, Transformacao};

use crate::matematica::{V3, cruz, dot, normalizar, subtrair};

use super::contorno::{
    Casca, mm_de_um, subtrair_intervalos, trechos_de_materia, um_de_mm, z_da_borda,
};
use super::malha::{EixoLocal, MalhaMundo};

/// Quina da parede: a parede só tem faces planas, então toda mudança de direção é quina. Os 5 graus só perdoam o
/// arredondamento de uma face minúscula (B2d).
const ANGULO_DA_QUINA_DA_PAREDE_GRAUS: f64 = 5.0;

/// Um ponto da planta, em micrômetros (x, y) do sistema local.
type Ponto = (i64, i64);

/// Uma célula da planta: um polígono convexo anti-horário e os trechos de z de matéria dele.
struct Celula {
    pts: Vec<Ponto>,
    trechos: Vec<[i64; 2]>,
}

/// O ponto `p` a até 2 µm (em x e em y) de um ponto já conhecido vira esse ponto; senão, entra na lista.
fn junta_ponto(p: Ponto, conhecidos: &mut Vec<Ponto>) -> Ponto {
    if let Some(&q) = conhecidos
        .iter()
        .find(|q| (q.0 - p.0).abs() <= 2 && (q.1 - p.1).abs() <= 2)
    {
        return q;
    }
    conhecidos.push(p);
    p
}

/// O ponto `p` do mundo em planta, no sistema local da parede, em micrômetros.
fn local_um(geo: &ParedeGeo, p: (f64, f64)) -> Ponto {
    let d = (p.0 - geo.inicio.0, p.1 - geo.inicio.1);
    let x = d.0 * geo.u.0 + d.1 * geo.u.1;
    let y = d.0 * geo.n.0 + d.1 * geo.n.1 - geo.f[0];
    (um_de_mm(x), um_de_mm(y))
}

/// Tira os pontos repetidos seguidos (e o último igual ao primeiro).
fn sem_repetidos(mut pts: Vec<Ponto>) -> Vec<Ponto> {
    pts.dedup();
    while pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    pts
}

/// A célula com os pontos anti-horários, ou `None` se tem menos de 3 pontos ou área zero.
fn celula(pts: Vec<Ponto>, trechos: Vec<[i64; 2]>) -> Option<Celula> {
    let mut pts = sem_repetidos(pts);
    if pts.len() < 3 {
        return None;
    }
    let n = pts.len();
    let area2: i128 = (0..n)
        .map(|j| {
            let (a, b) = (pts[j], pts[(j + 1) % n]);
            i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)
        })
        .sum();
    if area2 == 0 {
        return None;
    }
    if area2 < 0 {
        pts.reverse();
    }
    Some(Celula { pts, trechos })
}

/// Os z de cada ponto da planta: os das bordas de todas as células que o tocam.
fn zs_por_ponto(celulas: &[Celula]) -> HashMap<Ponto, Vec<i64>> {
    let mut zs: HashMap<Ponto, Vec<i64>> = HashMap::new();
    for cel in celulas {
        for &p in &cel.pts {
            let lista = zs.entry(p).or_default();
            for &[z0, z1] in &cel.trechos {
                lista.extend([z0, z1]);
            }
        }
    }
    for lista in zs.values_mut() {
        lista.sort_unstable();
        lista.dedup();
    }
    zs
}

/// A coluna de vértices de um ponto da planta entre `s0` e `s1` (em z crescente), com os z de todas as
/// células que tocam o ponto.
fn coluna(p: Ponto, s0: i64, s1: i64, zs: &HashMap<Ponto, Vec<i64>>) -> Vec<V3> {
    let da_linha: &[i64] = zs.get(&p).map_or(&[], Vec::as_slice);
    z_da_borda(da_linha, s0, s1)
        .into_iter()
        .map(|z| [mm_de_um(p.0), mm_de_um(p.1), mm_de_um(z)])
        .collect()
}

/// A normal para fora de uma aresta `a`-`b` de célula anti-horária (à direita da aresta), no plano.
fn normal_da_aresta(a: Ponto, b: Ponto) -> V3 {
    let (dx, dy) = (mm_de_um(b.0 - a.0), mm_de_um(b.1 - a.1));
    let c = dx.hypot(dy);
    [dy / c, -dx / c, 0.0]
}

/// A malha de uma parede, com as pontas da junção (`geo`), os vãos (`vaos` = `[s0, s1, base, topo]` de
/// `recortes_da_parede`) e a cor. Sem comprimento, espessura ou altura positivos e finitos, a malha sai
/// vazia, sem pânico.
pub(super) fn malha_com_pontas(
    t: &Transformacao,
    geo: &ParedeGeo,
    vaos: &[[f64; 4]],
    cor: [u8; 4],
) -> MalhaMundo {
    let (c, e, h) = (geo.comprimento, geo.espessura, geo.altura);
    let numeros = [
        c,
        e,
        h,
        geo.s_ini[0],
        geo.s_ini[1],
        geo.s_fim[0],
        geo.s_fim[1],
    ];
    if !numeros.iter().all(|v| v.is_finite())
        || !(c > 0.0 && e > 0.0 && h > 0.0)
        || geo.s_ini[0] > geo.s_fim[0]
        || geo.s_ini[1] > geo.s_fim[1]
    {
        return MalhaMundo::default();
    }
    let (e_um, h_um) = (um_de_mm(e), um_de_mm(h));
    let [s0_ini, s1_ini] = [um_de_mm(geo.s_ini[0]), um_de_mm(geo.s_ini[1])];
    let [s0_fim, s1_fim] = [um_de_mm(geo.s_fim[0]), um_de_mm(geo.s_fim[1])];

    // Os vãos em µm, cortados ao comprimento e à altura da parede.
    let vaos_um: Vec<[i64; 4]> = vaos
        .iter()
        .map(|v| {
            [
                um_de_mm(v[0].clamp(0.0, c)),
                um_de_mm(v[1].clamp(0.0, c)),
                um_de_mm(v[2].clamp(0.0, h)),
                um_de_mm(v[3].clamp(0.0, h)),
            ]
        })
        .collect();

    // Linhas de x em pares (x na face 0, x na face 1): a primeira é a ponta, a última é a outra ponta, e entre
    // elas uma linha por borda de vão (sem repetir), com o x de cada face cortado pela face. Cada linha guarda
    // o x original da borda do vão (None nas pontas), para os trechos de z.
    let mut bordas: Vec<i64> = vaos_um.iter().flat_map(|v| [v[0], v[1]]).collect();
    bordas.sort_unstable();
    bordas.dedup();
    let mut linhas: Vec<((i64, i64), Option<i64>)> = vec![((s0_ini, s1_ini), None)];
    for x in bordas {
        linhas.push(((x.clamp(s0_ini, s0_fim), x.clamp(s1_ini, s1_fim)), Some(x)));
    }
    linhas.push(((s0_fim, s1_fim), None));

    // Células da planta: entre duas linhas seguidas. Entre duas bordas de vão, os trechos de z são os de
    // `trechos_de_materia` com os x originais; da ponta à borda, e da borda à ponta, o trecho inteiro.
    let inteiro_z = vec![[0, h_um]];
    let mut celulas: Vec<Celula> = Vec::new();
    for w in linhas.windows(2) {
        let ((a0, a1), oa) = w[0];
        let ((b0, b1), ob) = w[1];
        let trechos = match (oa, ob) {
            (Some(xa), Some(xb)) => trechos_de_materia(&vaos_um, xa, xb, h_um),
            _ => inteiro_z.clone(),
        };
        let pts = vec![(a0, 0), (b0, 0), (b1, e_um), (a1, e_um)];
        if let Some(cel) = celula(pts, trechos) {
            celulas.push(cel);
        }
    }

    // Os triângulos de nó (miolo de cada ponta com miolo, com o degrau, se a ponta é dona dele), pela
    // mesma função da planta, e os de `fatias_de_fora`.
    let mut triangulos_de_no: Vec<[(f64, f64); 3]> = Vec::new();
    for ponta in 0..2 {
        triangulos_de_no.extend(fatias_da_ponta(geo, ponta));
    }
    triangulos_de_no.extend(geo.fatias_de_fora.iter().copied());
    // Os pontos de nó a até 2 µm de uma quina viram a quina, e os a até 2 µm uns dos outros viram o mesmo
    // ponto. Sem isso, o arredondamento do mundo para o local, em parede inclinada, pode abrir a casca.
    let mut conhecidos: Vec<Ponto> = vec![(s0_ini, 0), (s1_ini, e_um), (s0_fim, 0), (s1_fim, e_um)];
    for tri in triangulos_de_no {
        let pts: Vec<Ponto> = tri
            .iter()
            .map(|&p| junta_ponto(local_um(geo, p), &mut conhecidos))
            .collect();
        if let Some(cel) = celula(pts, inteiro_z.clone()) {
            celulas.push(cel);
        }
    }

    // Quem é vizinho de quem: a célula do outro lado de cada aresta (sentido oposto).
    let mut do_lado: HashMap<(Ponto, Ponto), usize> = HashMap::new();
    for (k, cel) in celulas.iter().enumerate() {
        let n = cel.pts.len();
        for j in 0..n {
            do_lado.insert((cel.pts[j], cel.pts[(j + 1) % n]), k);
        }
    }
    let zs = zs_por_ponto(&celulas);

    let mut casca = Casca::novo(t, [c, e, h], EixoLocal::X);
    for cel in &celulas {
        // Tampas de baixo e de cima de cada trecho, em leque.
        for &[z0, z1] in &cel.trechos {
            for (z, fora) in [(z0, [0.0, 0.0, -1.0]), (z1, [0.0, 0.0, 1.0])] {
                let p: Vec<V3> = cel
                    .pts
                    .iter()
                    .map(|&(x, y)| [mm_de_um(x), mm_de_um(y), mm_de_um(z)])
                    .collect();
                for k in 1..p.len() - 1 {
                    casca.triangulo([p[0], p[k], p[k + 1]], fora, 2);
                }
            }
        }
        // Faces laterais: a matéria desta célula menos a da do outro lado da aresta.
        let n = cel.pts.len();
        for j in 0..n {
            let (a, b) = (cel.pts[j], cel.pts[(j + 1) % n]);
            let do_outro: &[[i64; 2]] = do_lado
                .get(&(b, a))
                .map_or(&[], |&k| celulas[k].trechos.as_slice());
            // Eixo 1 nas faces largas (sobre y = 0 ou y = espessura), eixo 0 nas laterais.
            let eixo = if a.1 == b.1 && (a.1 == 0 || a.1 == e_um) {
                1
            } else {
                0
            };
            let fora = normal_da_aresta(a, b);
            for [s0, s1] in subtrair_intervalos(&cel.trechos, do_outro) {
                let esq = coluna(a, s0, s1, &zs);
                let dir = coluna(b, s0, s1, &zs);
                casca.faixa_entre_colunas(&esq, &dir, fora, eixo);
            }
        }
    }

    let (posicoes, triangulos, uvs) = casca.em_partes();
    let normais: Vec<V3> = triangulos
        .iter()
        .map(|t3| {
            let p = |k: u32| posicoes[k as usize];
            normalizar(cruz(
                subtrair(p(t3[1]), p(t3[0])),
                subtrair(p(t3[2]), p(t3[0])),
            ))
        })
        .collect();
    let arestas = emendar_retas(&arestas_da_parede(&triangulos, &normais), &posicoes);
    MalhaMundo {
        cores: vec![cor; triangulos.len()],
        aparencias: Vec::new(),
        uvs,
        posicoes,
        triangulos,
        arestas,
    }
}

/// Os triângulos da malha cuja normal (unitária) tem produto escalar maior que 0,999 com `normal`. A face
/// larga da parede entra inteira; a ponta em esquadria de 45 graus não entra. (Com 0,5, a ponta entraria.)
pub(super) fn faces_da_parede(malha: &MalhaMundo, normal: V3) -> Vec<usize> {
    let n = normalizar(normal);
    (0..malha.triangulos.len())
        .filter(|&i| {
            let t3 = malha.triangulos[i];
            let p = |k: u32| malha.posicoes[k as usize];
            let nt = normalizar(cruz(
                subtrair(p(t3[1]), p(t3[0])),
                subtrair(p(t3[2]), p(t3[0])),
            ));
            dot(nt, n) > 0.999
        })
        .collect()
}

/// O que o 3D faz com as paredes que serão demolidas. `Contam`: a demolida entra na junção. `NaoContam`: ela
/// fica escondida, então a vizinha escondida não conta, e a ponta da parede fica reta, sem buraco nem bico.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParedesADemolir {
    Contam,
    NaoContam,
}

/// As geometrias das paredes do projeto com as pontas que a junção manda, por id. Agrupa por nível
/// (`nivel_da_parede`, ou o mais baixo, se a parede não tem nível) e junta cada grupo, na ordem de `Id`.
/// A parede recusada por `ParedeGeo::nova` (altura até 1e-6, por exemplo) fica fora do mapa. Com `NaoContam`,
/// a parede de `Fase::Demolir` entra no mapa, reta, e não participa da junção das outras. Os avisos da junção
/// são da planta e ficam de fora.
pub(super) fn paredes_juntas(
    projeto: &Projeto,
    a_demolir: ParedesADemolir,
) -> HashMap<Id<Parede>, ParedeGeo> {
    let mut ordem: Vec<(Id<Parede>, &Parede)> = projeto.paredes().iter().collect();
    ordem.sort_by_key(|(id, _)| *id);
    let mut mapa: HashMap<Id<Parede>, ParedeGeo> = HashMap::new();
    let mut grupos: HashMap<Option<Id<modelo::Nivel>>, Vec<ParedeGeo>> = HashMap::new();
    for (id, parede) in ordem {
        if parede.altura.is_nan() || parede.altura <= 1e-6 {
            continue;
        }
        let Ok(geo) = ParedeGeo::nova(id, parede) else {
            continue;
        };
        if parede.fase == Fase::Demolir && a_demolir == ParedesADemolir::NaoContam {
            mapa.insert(id, geo);
            continue;
        }
        let nivel = projeto
            .vista()
            .nivel_da_parede(parede)
            .or(projeto.vista().nivel_mais_baixo());
        grupos.entry(nivel).or_default().push(geo);
    }
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    for mut grupo in grupos.into_values() {
        juntar(&mut grupo, &mut avisos);
        for g in grupo {
            mapa.insert(g.id, g);
        }
    }
    mapa
}

/// A malha de uma parede. Sem ponta de junção (sem geometria, ou com as pontas em `[0, 0]` e `[c, c]`, sem
/// miolo e sem fatia de fora), é a caixa com vãos de sempre. Senão é a de `malha_com_pontas`; se esta sai
/// vazia, volta à caixa: a parede nunca some.
pub(super) fn malha_da_parede(
    t: &Transformacao,
    geo: Option<&ParedeGeo>,
    parede: &Parede,
    comprimento: f64,
    vaos: &[[f64; 4]],
    cor: [u8; 4],
) -> MalhaMundo {
    let caixa = || {
        MalhaMundo::caixa_com_vaos_veio(
            t,
            comprimento,
            parede.espessura,
            parede.altura,
            vaos,
            cor,
            EixoLocal::X,
        )
    };
    let Some(g) = geo else {
        return caixa();
    };
    let tol = 5e-4;
    let reta = g.s_ini[0].abs() < tol
        && g.s_ini[1].abs() < tol
        && (g.s_fim[0] - comprimento).abs() < tol
        && (g.s_fim[1] - comprimento).abs() < tol
        && g.miolo.iter().all(Option::is_none)
        && g.fatias_de_fora.is_empty();
    if reta {
        return caixa();
    }
    let m = malha_com_pontas(t, g, vaos, cor);
    if m.triangulos.is_empty() { caixa() } else { m }
}

/// As arestas da parede: a fronteira da casca e as quinas. Com as normais para fora, a quina existe quando o
/// produto escalar COM SINAL das normais das duas faces é menor que cos(`ANGULO_DA_QUINA_DA_PAREDE_GRAUS`). Com o módulo (como
/// em `arestas_de`), a face larga de um canto agudo de menos de 60 graus virava plana e a vertical sumia (B2c).
fn arestas_da_parede(triangulos: &[[u32; 3]], normais: &[V3]) -> Vec<[u32; 2]> {
    let limite = ANGULO_DA_QUINA_DA_PAREDE_GRAUS.to_radians().cos();
    // aresta -> (quantas faces, normal da primeira, é quina?)
    let mut mapa: HashMap<(u32, u32), (u32, V3, bool)> = HashMap::new();
    for (t, n) in triangulos.iter().zip(normais) {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let chave = (a.min(b), a.max(b));
            let e = mapa.entry(chave).or_insert((0, *n, false));
            if e.0 > 0 && dot(e.1, *n) < limite {
                e.2 = true;
            }
            e.0 += 1;
        }
    }
    let mut r: Vec<[u32; 2]> = mapa
        .into_iter()
        .filter(|(_, (n, _, quina))| *n != 2 || *quina)
        .map(|((a, b), _)| [a, b])
        .collect();
    r.sort_unstable();
    r
}

/// Emenda as arestas em linha reta: enquanto houver um vértice com duas arestas que saem dele em sentidos opostos
/// (o produto escalar das direções unitárias é menor que -0,999999), troca as duas por uma só entre as pontas de
/// fora. Vértice por vértice, na ordem do índice, até não sobrar par (um vértice pode emendar mais de um par).
/// Uma aresta emendada volta ao mapa das suas pontas. Não cria aresta de comprimento zero; a saída é ordenada e
/// sem repetição. Só mexe nas arestas: vértices e triângulos ficam (B2d).
fn emendar_retas(arestas: &[[u32; 2]], posicoes: &[V3]) -> Vec<[u32; 2]> {
    let mut vivas: Vec<Option<[u32; 2]>> = arestas.iter().map(|a| Some(*a)).collect();
    let mut do_vertice: Vec<Vec<usize>> = vec![Vec::new(); posicoes.len()];
    for (k, a) in arestas.iter().enumerate() {
        for v in *a {
            do_vertice[v as usize].push(k);
        }
    }
    let direcao =
        |v: u32, outro: u32| normalizar(subtrair(posicoes[outro as usize], posicoes[v as usize]));
    let mut mudou = true;
    while mudou {
        mudou = false;
        for v in 0..posicoes.len() {
            loop {
                let incidentes: Vec<usize> = do_vertice[v]
                    .iter()
                    .copied()
                    .filter(|&k| vivas[k].is_some())
                    .collect();
                let mut par: Option<(usize, usize)> = None;
                'busca: for (ii, &i) in incidentes.iter().enumerate() {
                    for &j in &incidentes[ii + 1..] {
                        let (ai, aj) = (vivas[i].expect("viva"), vivas[j].expect("viva"));
                        let oi = if ai[0] as usize == v { ai[1] } else { ai[0] };
                        let oj = if aj[0] as usize == v { aj[1] } else { aj[0] };
                        if oi != oj
                            && dot(direcao(v as u32, oi), direcao(v as u32, oj)) < -0.999_999
                        {
                            par = Some((i, j));
                            break 'busca;
                        }
                    }
                }
                let Some((i, j)) = par else {
                    break;
                };
                let ai = vivas[i].expect("viva");
                let aj = vivas[j].expect("viva");
                let oi = if ai[0] as usize == v { ai[1] } else { ai[0] };
                let oj = if aj[0] as usize == v { aj[1] } else { aj[0] };
                vivas[i] = None;
                vivas[j] = None;
                let nova = vivas.len();
                vivas.push(Some([oi, oj]));
                do_vertice[oi as usize].push(nova);
                do_vertice[oj as usize].push(nova);
                mudou = true;
            }
        }
    }
    let mut r: Vec<[u32; 2]> = vivas
        .into_iter()
        .flatten()
        .map(|a| if a[0] <= a[1] { a } else { [a[1], a[0]] })
        .filter(|a| a[0] != a[1])
        .collect();
    r.sort_unstable();
    r.dedup();
    r
}
