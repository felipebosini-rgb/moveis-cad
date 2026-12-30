//! Veio da face pintada (etapa 2E, P8a): onde a foto do material cai em cada face do modelo livre, em milímetros.
//! O veio corre pelo lado mais comprido da face e acompanha a peça. Face plana tem um referencial só; superfície
//! dobrada (cilindro, arredondado) se desenrola como papel de parede, sem emenda entre as facetas. Só a conta: a
//! malha (`malha.rs`) leva o resultado para a cena.
//! Limite: em cilindro baixo, com altura entre a largura da faceta e o diâmetro, o veio depende do número de lados do círculo.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use glam::DVec3;
use modelo::material_do_projeto_pelo_nome;
use sketchcraft::components::WFace;
use sketchcraft::geom;
use sketchcraft::model::{Id, Model};

/// Área mínima de uma face (m²): abaixo disso ela não tem veio.
const AREA_MINIMA: f64 = 1e-12;
/// Até esse número de lados do casco entra na busca; acima, pega-se igualmente espaçados.
const LADOS_MAXIMOS: usize = 512;
/// Retângulos de área até 1,01 × a menor viram candidatos.
const FOLGA_DE_AREA: f64 = 1.01;
/// Dois candidatos com direção a menos de 5° (módulo 90°) contam como o mesmo.
const ANGULO_IGUAL: f64 = 5.0 * std::f64::consts::PI / 180.0;
/// Lado do contorno de fora a até 1° do veio (ou da perpendicular dele) conta como alinhado.
const ANGULO_ALINHADO: f64 = std::f64::consts::PI / 180.0;
/// Todos os candidatos com lado maior até 1,2 × o menor: face redonda.
const REDONDA: f64 = 1.2;
/// Lado maior até 1,02 × o menor: face quadrada.
const QUADRADA: f64 = 1.02;
/// Projeção de Z (ou de Y) no plano menor que isso: face deitada.
const DEITADA: f64 = 1e-3;
/// Área (m²) do casco que conta como "em linha": o ponto não entra.
const TOLERANCIA_DE_LINHA: f64 = 1e-12;

/// Onde a textura cai numa face: origem e os dois eixos no plano (metros, sistema do objeto).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Referencial {
    u: DVec3,
    v: DVec3,
    zero: [f64; 2],
}

impl Referencial {
    /// O ponto da textura (mm) de `p`, que está na face: ((p·u − zero[0]) e (p·v − zero[1])) em milímetros.
    pub(crate) fn uv_mm(&self, p: DVec3) -> [f32; 2] {
        [
            ((p.dot(self.u) - self.zero[0]) * 1000.0) as f32,
            ((p.dot(self.v) - self.zero[1]) * 1000.0) as f32,
        ]
    }
}

/// Uma face plana: o referencial, a normal unitária e a área (m²).
#[derive(Clone, Copy, Debug)]
struct Plana {
    r: Referencial,
    n: DVec3,
    area: f64,
}

/// Um retângulo do casco: um lado na direção `d` (2D, no plano de e1 e e2); extensão ao longo de `d` e através.
#[derive(Clone, Copy, Debug)]
struct Retangulo {
    d: [f64; 2],
    ao_longo: f64,
    atraves: f64,
}

impl Retangulo {
    fn area(&self) -> f64 {
        self.ao_longo * self.atraves
    }

    fn maior(&self) -> f64 {
        self.ao_longo.max(self.atraves)
    }

    fn menor(&self) -> f64 {
        self.ao_longo.min(self.atraves)
    }
}

/// Identidade de uma aresta macia no contorno: (grupo, a, b) com a < b.
type Chave = (Option<Id>, Id, Id);

/// Um referencial por face, na mesma ordem de `faces`. `None` para face sem material do projeto, ou sem área.
/// Face com id que divide aresta macia com outra face do projeto (mesmo material, mesmo grupo) forma uma superfície:
/// as facetas são desenroladas a partir da de maior área. Face sem id, ou sem vizinha, é sozinha.
pub(crate) fn referenciais(
    modelo: &Model,
    faces: &[WFace],
    nomes: &BTreeMap<&str, bool>,
) -> Vec<Option<Referencial>> {
    let planas: Vec<Option<Plana>> = faces
        .iter()
        .map(|f| {
            if e_face_do_projeto(nomes, f) {
                plana(f)
            } else {
                None
            }
        })
        .collect();
    let (chaves, ligadas) = ligacoes(modelo, faces, &planas);
    let mut saida: Vec<Option<Referencial>> = planas.iter().map(|p| p.map(|p| p.r)).collect();
    let mut vistas = vec![false; faces.len()];
    for (inicio, plana_inicio) in planas.iter().enumerate() {
        if vistas[inicio] || plana_inicio.is_none() {
            continue;
        }
        let superficie = alcancadas(&ligadas, inicio);
        for &i in &superficie {
            vistas[i] = true;
        }
        if superficie.len() < 2 {
            continue;
        }
        for (i, r) in desdobrar(modelo, faces, &planas, &chaves, &ligadas, &superficie) {
            saida[i] = Some(r);
        }
    }
    saida
}

/// Por nome de material das faces: `true` se o nome existe na tabela do modelo e é do projeto (ver
/// `modelo::material_do_projeto_pelo_nome`). Cada nome é interpretado uma vez, não por face.
pub(crate) fn nomes_do_projeto<'a>(modelo: &Model, faces: &'a [WFace]) -> BTreeMap<&'a str, bool> {
    let mut nomes = BTreeMap::new();
    for nome in faces.iter().filter_map(|f| f.material.as_deref()) {
        nomes.entry(nome).or_insert_with(|| {
            modelo.find_material(nome).is_some() && material_do_projeto_pelo_nome(nome).is_some()
        });
    }
    nomes
}

/// A face cita um material do projeto que existe na tabela do modelo (ver [`nomes_do_projeto`]).
pub(crate) fn e_face_do_projeto(nomes: &BTreeMap<&str, bool>, face: &WFace) -> bool {
    face.material
        .as_deref()
        .and_then(|nome| nomes.get(nome).copied())
        .unwrap_or(false)
}

/// O referencial de uma face plana (ver a especificação do P8a): o lado mais comprido, o casco, o retângulo de
/// menor área e as regras de desempate.
fn plana(face: &WFace) -> Option<Plana> {
    let pontos = &face.outer;
    if pontos.len() < 3 || !pontos.iter().all(|p| p.is_finite()) {
        return None;
    }
    // `geom::newell` devolve a normal unitária, sem a área; a área é metade do Newell bruto
    let bruta = geom::newell_raw(pontos);
    let comprimento = bruta.length();
    if !comprimento.is_finite() || comprimento * 0.5 < AREA_MINIMA {
        return None;
    }
    let n = bruta / comprimento;
    let e1 = lado_mais_comprido(pontos, n)?;
    let e2 = n.cross(e1);
    let projecao: Vec<[f64; 2]> = pontos.iter().map(|p| [p.dot(e1), p.dot(e2)]).collect();
    let casco = casco(projecao.clone());
    if casco.len() < 3 {
        return None;
    }
    let rets = retangulos(&casco);
    let melhor = *rets.iter().min_by(|a, b| a.area().total_cmp(&b.area()))?;
    let mut candidatos = vec![melhor];
    for r in &rets {
        if r.area() <= FOLGA_DE_AREA * melhor.area()
            && candidatos
                .iter()
                .all(|c| distancia_modulo_90(r.d, c.d) > ANGULO_IGUAL)
        {
            candidatos.push(*r);
        }
    }
    let redonda =
        candidatos.len() >= 2 && candidatos.iter().all(|c| c.maior() <= REDONDA * c.menor());
    let u = if redonda {
        // a mais em pé do plano: a projeção de Z; face deitada (projeção quase nula), a de Y
        let mut em_pe = no_plano(n, DVec3::Z);
        if em_pe.length() < DEITADA {
            em_pe = no_plano(n, DVec3::Y);
        }
        em_pe.normalize_or_zero()
    } else {
        // o que mais se alinha com o contorno, se ele for o único quase no topo; senão, o de menor lado maior
        // (empate dentro de 1e-9 m: o primeiro)
        let alinhados: Vec<f64> = candidatos
            .iter()
            .map(|c| alinhado(&projecao, c.d))
            .collect();
        let topo = alinhados.iter().copied().fold(0.0, f64::max);
        let fortes: Vec<usize> = (0..candidatos.len())
            .filter(|&i| alinhados[i] >= topo / FOLGA_DE_AREA)
            .collect();
        let mut escolhido = melhor;
        if let [unico] = fortes.as_slice() {
            escolhido = candidatos[*unico];
        } else {
            for c in candidatos.iter().skip(1) {
                if c.maior() < escolhido.maior() - 1e-9 {
                    escolhido = *c;
                }
            }
        }
        let longo = if escolhido.ao_longo >= escolhido.atraves {
            escolhido.d
        } else {
            perpendicular(escolhido.d)
        };
        let eixo_longo = no_espaco(e1, e2, longo);
        if escolhido.maior() <= QUADRADA * escolhido.menor() {
            mais_em_pe(eixo_longo, no_espaco(e1, e2, perpendicular(longo)))
        } else {
            eixo_longo
        }
    };
    let u = com_sentido(u);
    if u == DVec3::ZERO {
        return None;
    }
    let v = n.cross(u);
    let zero = [
        pontos
            .iter()
            .map(|p| p.dot(u))
            .fold(f64::INFINITY, f64::min),
        pontos
            .iter()
            .map(|p| p.dot(v))
            .fold(f64::INFINITY, f64::min),
    ];
    Some(Plana {
        r: Referencial { u, v, zero },
        n,
        area: comprimento * 0.5,
    })
}

/// A direção do lado mais comprido do contorno (o primeiro, no empate), no plano da face.
fn lado_mais_comprido(pontos: &[DVec3], n: DVec3) -> Option<DVec3> {
    let mut maior: Option<DVec3> = None;
    for (a, b) in pontos.iter().zip(pontos.iter().cycle().skip(1)) {
        let lado = *b - *a;
        if maior.is_none_or(|m| lado.length() > m.length()) {
            maior = Some(lado);
        }
    }
    let no_lado = no_plano(n, maior?);
    let c = no_lado.length();
    if c <= 0.0 {
        return None;
    }
    Some(no_lado / c)
}

/// Casco convexo (monótono de Andrew), anti-horário, sem pontos em linha.
fn casco(mut pontos: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    pontos.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pontos.dedup();
    if pontos.len() < 3 {
        return pontos;
    }
    let cruz = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut baixo: Vec<[f64; 2]> = Vec::new();
    for &p in &pontos {
        while baixo.len() >= 2
            && cruz(baixo[baixo.len() - 2], baixo[baixo.len() - 1], p) <= TOLERANCIA_DE_LINHA
        {
            baixo.pop();
        }
        baixo.push(p);
    }
    let mut cima: Vec<[f64; 2]> = Vec::new();
    for &p in pontos.iter().rev() {
        while cima.len() >= 2
            && cruz(cima[cima.len() - 2], cima[cima.len() - 1], p) <= TOLERANCIA_DE_LINHA
        {
            cima.pop();
        }
        cima.push(p);
    }
    baixo.pop();
    cima.pop();
    baixo.extend(cima);
    baixo
}

/// O retângulo de cada lado do casco (com um lado nessa direção). Casco com mais de 512 lados: 512 igualmente
/// espaçados, e o lado mais comprido sempre (ele pesa mais no veio do que qualquer amostra).
fn retangulos(casco: &[[f64; 2]]) -> Vec<Retangulo> {
    let n = casco.len();
    let indices: Vec<usize> = if n > LADOS_MAXIMOS {
        let comprimento = |i: usize| {
            let (a, b) = (casco[i], casco[(i + 1) % n]);
            (b[0] - a[0]).hypot(b[1] - a[1])
        };
        let mut amostra: Vec<usize> = (0..LADOS_MAXIMOS).map(|i| i * n / LADOS_MAXIMOS).collect();
        let mais_longo = (0..n)
            .max_by(|&a, &b| comprimento(a).total_cmp(&comprimento(b)))
            .unwrap_or(0);
        if let Err(posicao) = amostra.binary_search(&mais_longo) {
            amostra.insert(posicao, mais_longo);
        }
        amostra
    } else {
        (0..n).collect()
    };
    indices
        .into_iter()
        .filter_map(|i| {
            let a = casco[i];
            let b = casco[(i + 1) % n];
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let comprimento = (dx * dx + dy * dy).sqrt();
            if comprimento <= 1e-12 {
                return None;
            }
            let d = [dx / comprimento, dy / comprimento];
            let p = perpendicular(d);
            let (mut lo_a, mut hi_a) = (f64::INFINITY, f64::NEG_INFINITY);
            let (mut lo_p, mut hi_p) = (f64::INFINITY, f64::NEG_INFINITY);
            for q in casco {
                let x = q[0] * d[0] + q[1] * d[1];
                let y = q[0] * p[0] + q[1] * p[1];
                lo_a = lo_a.min(x);
                hi_a = hi_a.max(x);
                lo_p = lo_p.min(y);
                hi_p = hi_p.max(y);
            }
            Some(Retangulo {
                d,
                ao_longo: hi_a - lo_a,
                atraves: hi_p - lo_p,
            })
        })
        .collect()
}

/// Distância de duas direções 2D, módulo 90° (um retângulo com a mesma direção girada 90° é o mesmo).
fn distancia_modulo_90(a: [f64; 2], b: [f64; 2]) -> f64 {
    let meia_volta = std::f64::consts::FRAC_PI_2;
    let ta = a[1].atan2(a[0]);
    let tb = b[1].atan2(b[0]);
    let diff = (ta - tb).rem_euclid(meia_volta);
    diff.min(meia_volta - diff)
}

/// Quanto do contorno de fora (metros) corre no veio `d` ou na perpendicular dele, a até 1°. `pontos` é o contorno
/// projetado no plano da face, na ordem original; lado de comprimento zero não conta.
fn alinhado(pontos: &[[f64; 2]], d: [f64; 2]) -> f64 {
    pontos
        .iter()
        .zip(pontos.iter().cycle().skip(1))
        .filter(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1]) > 1e-12)
        .filter(|(a, b)| distancia_modulo_90([b[0] - a[0], b[1] - a[1]], d) <= ANGULO_ALINHADO)
        .map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1]))
        .sum()
}

/// Direção 2D girada 90° (anti-horário).
fn perpendicular(d: [f64; 2]) -> [f64; 2] {
    [-d[1], d[0]]
}

/// Um vetor 2D no plano da face, em 3D.
fn no_espaco(e1: DVec3, e2: DVec3, d: [f64; 2]) -> DVec3 {
    e1 * d[0] + e2 * d[1]
}

/// A parte do vetor `v` que está no plano de normal `n`.
fn no_plano(n: DVec3, v: DVec3) -> DVec3 {
    v - n * n.dot(v)
}

/// O eixo `u` (a direção do veio) de cada face do modelo que tem um, pelo id da face. A conta de `placa.rs` usa isto
/// para dizer se o veio corre no comprimento da chapa.
pub(crate) fn direcoes(modelo: &Model) -> BTreeMap<Id, DVec3> {
    let faces = modelo.world_faces();
    let nomes = nomes_do_projeto(modelo, &faces);
    let refs = referenciais(modelo, &faces, &nomes);
    faces
        .iter()
        .zip(refs.iter())
        .filter_map(|(f, r)| Some((f.face?, r.as_ref()?.u)))
        .collect()
}

/// O mais em pé dos dois: compara |z|; diferença menor que 1e-6, |y|; depois |x|.
pub(crate) fn mais_em_pe(a: DVec3, b: DVec3) -> DVec3 {
    for (x, y) in [
        (a.z.abs(), b.z.abs()),
        (a.y.abs(), b.y.abs()),
        (a.x.abs(), b.x.abs()),
    ] {
        if (x - y).abs() >= 1e-6 {
            return if x > y { a } else { b };
        }
    }
    a
}

/// O sentido da direção: z > 0; se z é quase zero, y > 0; se y também, x > 0.
pub(crate) fn com_sentido(d: DVec3) -> DVec3 {
    let s = if d.z.abs() >= 1e-6 {
        d.z
    } else if d.y.abs() >= 1e-6 {
        d.y
    } else {
        d.x
    };
    if s < 0.0 { -d } else { d }
}

fn chave(grupo: Option<Id>, a: Id, b: Id) -> Chave {
    (grupo, a.min(b), a.max(b))
}

fn ponto(modelo: &Model, vertice: Id) -> Option<DVec3> {
    modelo
        .vertices
        .get(&vertice)
        .map(|v| v.p)
        .filter(|p| p.is_finite())
}

fn id_da(face: &WFace) -> Id {
    face.face.unwrap_or(Id::MAX)
}

/// As arestas macias de cada face do projeto (com id) e as vizinhas: as faces com o mesmo material e o mesmo grupo
/// que dividem uma dessas arestas, em ordem de id. Só faces com área entram.
fn ligacoes(
    modelo: &Model,
    faces: &[WFace],
    planas: &[Option<Plana>],
) -> (Vec<BTreeSet<Chave>>, Vec<Vec<usize>>) {
    let macias: BTreeSet<Chave> = modelo
        .edges
        .values()
        .filter(|e| e.soft)
        .map(|e| chave(e.group, e.a, e.b))
        .collect();
    let mut chaves: Vec<BTreeSet<Chave>> = vec![BTreeSet::new(); faces.len()];
    for (i, (face, plana)) in faces.iter().zip(planas).enumerate() {
        if plana.is_none() {
            continue;
        }
        let Some(mf) = face.face.and_then(|id| modelo.faces.get(&id)) else {
            continue;
        };
        for (&a, &b) in mf.outer.iter().zip(mf.outer.iter().cycle().skip(1)) {
            let c = chave(mf.group, a, b);
            if macias.contains(&c) {
                chaves[i].insert(c);
            }
        }
    }
    let mut por_chave: BTreeMap<Chave, Vec<usize>> = BTreeMap::new();
    for (i, cs) in chaves.iter().enumerate() {
        for c in cs {
            por_chave.entry(*c).or_default().push(i);
        }
    }
    let mut ligadas: Vec<Vec<usize>> = vec![Vec::new(); faces.len()];
    for indices in por_chave.values() {
        for &a in indices {
            for &b in indices {
                if a != b && faces[a].material == faces[b].material {
                    ligadas[a].push(b);
                }
            }
        }
    }
    for l in ligadas.iter_mut() {
        l.sort_by_key(|&j| id_da(&faces[j]));
        l.dedup();
    }
    (chaves, ligadas)
}

/// A superfície de `inicio`: as faces alcançadas por aresta macia, em ordem de índice.
fn alcancadas(ligadas: &[Vec<usize>], inicio: usize) -> Vec<usize> {
    let mut vistas: BTreeSet<usize> = BTreeSet::from([inicio]);
    let mut fila = VecDeque::from([inicio]);
    while let Some(f) = fila.pop_front() {
        for &g in &ligadas[f] {
            if vistas.insert(g) {
                fila.push_back(g);
            }
        }
    }
    vistas.into_iter().collect()
}

/// Desenrola a superfície a partir da faceta de maior área (empate: menor id), em largura. Devolve o referencial das
/// facetas que entraram, já com a textura começando em 0 nos cantos da superfície inteira.
fn desdobrar(
    modelo: &Model,
    faces: &[WFace],
    planas: &[Option<Plana>],
    chaves: &[BTreeSet<Chave>],
    ligadas: &[Vec<usize>],
    superficie: &[usize],
) -> Vec<(usize, Referencial)> {
    // a partida é a de maior área; entre as de área quase igual (1e-6, ruído do arredondamento), a de menor id:
    // sem isso, a escolha mudaria com o deslocamento da peça
    let maior = superficie
        .iter()
        .filter_map(|&i| planas[i].map(|p| p.area))
        .fold(0.0, f64::max);
    let Some(partida) = superficie
        .iter()
        .copied()
        .filter(|&i| planas[i].is_some_and(|p| p.area >= maior * (1.0 - 1e-6)))
        .min_by_key(|&i| id_da(&faces[i]))
    else {
        return Vec::new();
    };
    let Some(plana_partida) = planas[partida] else {
        return Vec::new();
    };
    // o referencial de partida é o da face plana, com a origem em 0 por ora
    let mut r0 = plana_partida.r;
    r0.zero = [0.0, 0.0];
    let mut prontas: BTreeMap<usize, Referencial> = BTreeMap::from([(partida, r0)]);
    let mut fila = VecDeque::from([partida]);
    while let Some(f) = fila.pop_front() {
        let Some(rf) = prontas.get(&f).copied() else {
            continue;
        };
        for &g in &ligadas[f] {
            if prontas.contains_key(&g) {
                continue;
            }
            if let Some(rg) = dobra(modelo, planas, chaves, &rf, f, g) {
                prontas.insert(g, rg);
                fila.push_back(g);
            }
        }
    }
    // a textura começa em 0: desconta o menor u e o menor v dos cantos da superfície inteira
    let mut min_u = f64::INFINITY;
    let mut min_v = f64::INFINITY;
    for (i, r) in &prontas {
        for p in &faces[*i].outer {
            min_u = min_u.min(p.dot(r.u) - r.zero[0]);
            min_v = min_v.min(p.dot(r.v) - r.zero[1]);
        }
    }
    for r in prontas.values_mut() {
        r.zero[0] += min_u;
        r.zero[1] += min_v;
    }
    prontas.into_iter().collect()
}

/// O referencial da faceta `g` dobrada a partir da `f` (pronta, com `rf`), pela aresta comum mais comprida (empate:
/// a de menor chave). A folha gira em volta da dobra: `e` mantém o ângulo com o veio dos dois lados.
fn dobra(
    modelo: &Model,
    planas: &[Option<Plana>],
    chaves: &[BTreeSet<Chave>],
    rf: &Referencial,
    f: usize,
    g: usize,
) -> Option<Referencial> {
    let plana_g = planas[g]?;
    let mut melhor: Option<(f64, DVec3, DVec3)> = None;
    for &(_, a, b) in chaves[f].intersection(&chaves[g]) {
        let (Some(pa), Some(pb)) = (ponto(modelo, a), ponto(modelo, b)) else {
            continue;
        };
        let c = (pb - pa).length();
        if c <= 1e-12 {
            continue;
        }
        if melhor.is_none_or(|(m, _, _)| c > m + 1e-9) {
            melhor = Some((c, pa, pb));
        }
    }
    let (_, pa, pb) = melhor?;
    let e = (pb - pa).normalize();
    let w = plana_g.n.cross(e);
    let c = e.dot(rf.u);
    let s = e.dot(rf.v);
    let u = e * c - w * s;
    let v = plana_g.n.cross(u);
    // `a` tem em `g` o mesmo (u, v) que tinha em `f`
    let zero = [
        pa.dot(u) - (pa.dot(rf.u) - rf.zero[0]),
        pa.dot(v) - (pa.dot(rf.v) - rf.zero[1]),
    ];
    Some(Referencial { u, v, zero })
}
