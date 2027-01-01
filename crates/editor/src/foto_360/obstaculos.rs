//! Os obstáculos da foto 360° (regra 7): o que bloqueia o ponto de vista na faixa de altura do olho.
//!
//! - Móvel nosso (`Chapa` e `Bancada`, agrupados pelo móvel): se a caixa de algum objeto do grupo
//!   cruza a faixa, todos os objetos do grupo contam, cada um pelo fecho convexo dos vértices dele.
//! - `Parede` e `Pilar` que cruzam a faixa: fecho convexo de cada um.
//! - `Decoracao`, `ModeloLivre` e `Escada` que cruzam a faixa: células ocupadas pelos triângulos
//!   projetados. Se algum lado da caixa passa de 3000 mm, só contam os triângulos que cruzam a
//!   faixa (ver a doc do módulo).
//!
//! Tudo em planta, em mm. Puro: lê a cena e devolve números.

use std::collections::BTreeMap;

use modelo::{Id, Movel, PontoPlanta, ponto_no_poligono};
use vista3d::cena::{CenaVista, MalhaMundo, ObjetoVista, ReferenciaObjeto};

/// Um objeto com algum lado em planta acima disso é tratado como casa importada: só os
/// triângulos que cruzam a faixa contam.
pub(super) const LADO_MAXIMO_OBSTACULO_MM: f64 = 3000.0;
/// Faixa de altura que conta como obstáculo, a partir da elevação do cômodo.
pub(super) const FAIXA_BASE_MM: f64 = 300.0;
pub(super) const FAIXA_TOPO_MM: f64 = 1900.0;
/// Passo mínimo da malha de pontos do cômodo, em mm.
pub(super) const PASSO_MINIMO_MM: f64 = 100.0;
/// A malha tem no máximo cerca de 5000 células (o passo cresce com a área da caixa do contorno).
const CELULAS_DA_MALHA: f64 = 5000.0;
/// Uma célula está ocupada se o centro dela está a até este múltiplo do passo de um triângulo.
const RAIO_DA_CELULA_EM_PASSOS: f64 = 0.71;

/// A faixa de altura dos obstáculos, em mm do mundo.
#[derive(Clone, Copy)]
pub(super) struct Faixa {
    pub(super) base: f64,
    pub(super) topo: f64,
}

impl Faixa {
    /// A faixa de um cômodo de elevação `elevacao`: de `elevação + 300` a `elevação + 1900`.
    pub(super) fn do_nivel(elevacao: f64) -> Faixa {
        Faixa {
            base: elevacao + FAIXA_BASE_MM,
            topo: elevacao + FAIXA_TOPO_MM,
        }
    }
}

/// A malha de pontos de um cômodo: origem, passo e quantas colunas e linhas ela tem.
pub(super) struct Grade {
    pub(super) x0: f64,
    pub(super) y0: f64,
    pub(super) passo: f64,
    pub(super) nx: usize,
    pub(super) ny: usize,
    pub(super) centro_x: f64,
    pub(super) centro_y: f64,
}

/// Os obstáculos de uma faixa: fechos convexos, células ocupadas e, para a regra 10, os triângulos
/// das peças de lado até 3000 mm.
#[derive(Default)]
pub(super) struct Obstaculos {
    pub(super) fechos: Vec<Vec<[f64; 2]>>,
    pub(super) celulas: Vec<[f64; 2]>,
    pub(super) triangulos: Vec<[[f64; 2]; 3]>,
}

/// O papel de um tipo de objeto na conta da foto. `match` sem `_`: um tipo novo obriga a decidir.
enum Papel {
    Movel(Id<Movel>),
    Fecho,
    Malha,
    Nada,
}

fn papel(referencia: &ReferenciaObjeto) -> Papel {
    match referencia {
        ReferenciaObjeto::Chapa { movel, .. } | ReferenciaObjeto::Bancada { movel } => {
            Papel::Movel(*movel)
        }
        ReferenciaObjeto::Parede { .. } | ReferenciaObjeto::Pilar { .. } => Papel::Fecho,
        ReferenciaObjeto::Decoracao { .. }
        | ReferenciaObjeto::ModeloLivre { .. }
        | ReferenciaObjeto::Escada { .. } => Papel::Malha,
        ReferenciaObjeto::Ferragem { .. }
        | ReferenciaObjeto::FerragemDesenhada { .. }
        | ReferenciaObjeto::Viga { .. }
        | ReferenciaObjeto::Laje { .. }
        | ReferenciaObjeto::Cobertura { .. }
        | ReferenciaObjeto::Piso { .. }
        | ReferenciaObjeto::Forro { .. }
        | ReferenciaObjeto::Ponto { .. }
        | ReferenciaObjeto::Abertura { .. } => Papel::Nada,
    }
}

/// Se a caixa do objeto cruza a faixa: `min.z < topo && max.z > base`.
fn cruza_caixa(objeto: &ObjetoVista, faixa: Faixa) -> bool {
    objeto.caixa.min[2] < faixa.topo && objeto.caixa.max[2] > faixa.base
}

/// Se a faixa de z de um triângulo cruza a faixa de altura.
fn cruza_z(zmin: f64, zmax: f64, faixa: Faixa) -> bool {
    zmin < faixa.topo && zmax > faixa.base
}

/// Os obstáculos que cruzam a faixa (regra 7). Com `grade`, as células ocupadas são marcadas;
/// sem ela (regra 10), só fechos e triângulos.
pub(super) fn obstaculos_na_faixa(
    cena: &CenaVista,
    faixa: Faixa,
    grade: Option<&Grade>,
) -> Obstaculos {
    let mut ob = Obstaculos::default();
    let mut ocupada = grade.map_or_else(Vec::new, |g| vec![false; g.nx * g.ny]);
    let mut moveis: BTreeMap<Id<Movel>, Vec<&ObjetoVista>> = BTreeMap::new();
    for objeto in &cena.objetos {
        match papel(&objeto.referencia) {
            Papel::Movel(movel) => moveis.entry(movel).or_default().push(objeto),
            Papel::Fecho => {
                if cruza_caixa(objeto, faixa) {
                    ob.fechos.extend(fecho_do_objeto(objeto));
                }
            }
            Papel::Malha => {
                if cruza_caixa(objeto, faixa) {
                    malha_do_objeto(objeto, faixa, grade, &mut ob, &mut ocupada);
                }
            }
            Papel::Nada => {}
        }
    }
    // Móvel nosso: se algum membro cruza a faixa, todos contam (base e tampo fora da faixa também).
    for membros in moveis.values() {
        if membros.iter().any(|o| cruza_caixa(o, faixa)) {
            for objeto in membros {
                ob.fechos.extend(fecho_do_objeto(objeto));
            }
        }
    }
    if let Some(g) = grade {
        ob.celulas = g.centros_ocupados(&ocupada);
    }
    ob
}

/// O fecho convexo dos vértices finitos de um objeto, em planta. `None` se não tem vértice.
fn fecho_do_objeto(objeto: &ObjetoVista) -> Option<Vec<[f64; 2]>> {
    let pontos: Vec<[f64; 2]> = objeto
        .malha
        .posicoes
        .iter()
        .filter(|p| p.iter().all(|c| c.is_finite()))
        .map(|p| [p[0], p[1]])
        .collect();
    let fecho = fecho_convexo(&pontos);
    (!fecho.is_empty()).then_some(fecho)
}

/// Uma decoração, escada ou modelo livre que cruza a faixa: se algum lado passa de 3000 mm,
/// só os triângulos que cruzam a faixa; senão, todos. Os de lado até 3000 mm também vão para a
/// regra 10 (ponto dentro de um triângulo).
fn malha_do_objeto(
    objeto: &ObjetoVista,
    faixa: Faixa,
    grade: Option<&Grade>,
    ob: &mut Obstaculos,
    ocupada: &mut [bool],
) {
    let c = &objeto.caixa;
    let pequena = c.max[0] - c.min[0] <= LADO_MAXIMO_OBSTACULO_MM
        && c.max[1] - c.min[1] <= LADO_MAXIMO_OBSTACULO_MM;
    for t in &objeto.malha.triangulos {
        let Some(v) = vertices_finitos(&objeto.malha, t) else {
            continue;
        };
        let zmin = v.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let zmax = v.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
        if !pequena && !cruza_z(zmin, zmax, faixa) {
            continue;
        }
        let plano = v.map(|p| [p[0], p[1]]);
        if pequena {
            ob.triangulos.push(plano);
        }
        if let Some(g) = grade {
            marcar_triangulo(g, plano, ocupada);
        }
    }
}

/// Os três vértices de um triângulo, se todos existem e são finitos.
fn vertices_finitos(malha: &MalhaMundo, t: &[u32; 3]) -> Option<[[f64; 3]; 3]> {
    let mut v = [[0.0; 3]; 3];
    for (k, &i) in t.iter().enumerate() {
        let p = malha.posicoes.get(i as usize)?;
        if !p.iter().all(|c| c.is_finite()) {
            return None;
        }
        v[k] = *p;
    }
    Some(v)
}

/// Marca as células cujo centro está a até `0,71 passo` do triângulo projetado em planta.
fn marcar_triangulo(g: &Grade, tri: [[f64; 2]; 3], ocupada: &mut [bool]) {
    if g.nx == 0 || g.ny == 0 {
        return;
    }
    let x_min = tri.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let x_max = tri.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    let y_min = tri.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let y_max = tri.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    let margem = RAIO_DA_CELULA_EM_PASSOS * g.passo;
    let (i0, i1) = faixa_de_indices(x_min - g.passo, x_max + g.passo, g.x0, g.passo, g.nx);
    let (j0, j1) = faixa_de_indices(y_min - g.passo, y_max + g.passo, g.y0, g.passo, g.ny);
    for j in j0..=j1 {
        for i in i0..=i1 {
            let c = g.centro(i, j);
            if distancia_ponto_triangulo(c, tri) <= margem {
                ocupada[j * g.nx + i] = true;
            }
        }
    }
}

/// Os índices (dentro de `0..n`) das células que podem ter centro entre `a` e `b`. Sobra uma
/// célula de folga: a distância exata é conferida depois.
fn faixa_de_indices(a: f64, b: f64, origem: f64, passo: f64, n: usize) -> (usize, usize) {
    let ultimo = n as i64 - 1;
    let lo = (((a - origem) / passo).floor() as i64).clamp(0, ultimo);
    let hi = (((b - origem) / passo).floor() as i64).clamp(0, ultimo);
    (lo as usize, hi as usize)
}

impl Grade {
    /// A malha do contorno: passo `max(100, sqrt(área da caixa / 5000))`, e os centros em
    /// `min + passo/2 + i*passo`.
    pub(super) fn do_contorno(contorno: &[PontoPlanta]) -> Grade {
        let x0 = contorno.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let x1 = contorno
            .iter()
            .map(|p| p.x)
            .fold(f64::NEG_INFINITY, f64::max);
        let y0 = contorno.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let y1 = contorno
            .iter()
            .map(|p| p.y)
            .fold(f64::NEG_INFINITY, f64::max);
        let area = (x1 - x0) * (y1 - y0);
        let passo = PASSO_MINIMO_MM.max((area / CELULAS_DA_MALHA).sqrt());
        Grade {
            x0,
            y0,
            passo,
            nx: contar_pontos(x1 - x0, passo),
            ny: contar_pontos(y1 - y0, passo),
            centro_x: (x0 + x1) / 2.0,
            centro_y: (y0 + y1) / 2.0,
        }
    }

    /// O centro da célula `(i, j)`.
    pub(super) fn centro(&self, i: usize, j: usize) -> [f64; 2] {
        [
            self.x0 + self.passo / 2.0 + i as f64 * self.passo,
            self.y0 + self.passo / 2.0 + j as f64 * self.passo,
        ]
    }

    /// Os centros dentro do contorno, por linha.
    pub(super) fn pontos_dentro(&self, contorno: &[PontoPlanta]) -> Vec<[f64; 2]> {
        let mut pontos = Vec::new();
        for j in 0..self.ny {
            for i in 0..self.nx {
                let c = self.centro(i, j);
                if ponto_no_poligono(PontoPlanta { x: c[0], y: c[1] }, contorno) {
                    pontos.push(c);
                }
            }
        }
        pontos
    }

    /// Os centros das células marcadas.
    pub(super) fn centros_ocupados(&self, ocupada: &[bool]) -> Vec<[f64; 2]> {
        let mut centros = Vec::new();
        for j in 0..self.ny {
            for i in 0..self.nx {
                if ocupada[j * self.nx + i] {
                    centros.push(self.centro(i, j));
                }
            }
        }
        centros
    }
}

/// Quantos centros `passo/2 + i*passo` cabem até `lado`.
fn contar_pontos(lado: f64, passo: f64) -> usize {
    if lado.is_finite() && lado >= passo / 2.0 {
        ((lado - passo / 2.0) / passo).floor() as usize + 1
    } else {
        0
    }
}

/// O fecho convexo (cadeia monótona de Andrew), em ordem anti-horária. Pontos repetidos e não
/// finitos saem. Com 1 ou 2 pontos distintos, devolve esses pontos; com pontos em linha, os dois
/// extremos.
pub(super) fn fecho_convexo(pontos: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut p: Vec<[f64; 2]> = pontos
        .iter()
        .copied()
        .filter(|q| q[0].is_finite() && q[1].is_finite())
        .collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() <= 2 {
        return p;
    }
    let mut inferior: Vec<[f64; 2]> = Vec::new();
    for &q in &p {
        while inferior.len() >= 2 && cruz_do_vertice(&inferior, q) <= 0.0 {
            inferior.pop();
        }
        inferior.push(q);
    }
    let mut superior: Vec<[f64; 2]> = Vec::new();
    for &q in p.iter().rev() {
        while superior.len() >= 2 && cruz_do_vertice(&superior, q) <= 0.0 {
            superior.pop();
        }
        superior.push(q);
    }
    inferior.pop();
    superior.pop();
    inferior.extend(superior);
    inferior
}

/// O produto vetorial do último segmento da cadeia com o segmento até `q`.
fn cruz_do_vertice(cadeia: &[[f64; 2]], q: [f64; 2]) -> f64 {
    let n = cadeia.len();
    cruz(sub(cadeia[n - 1], cadeia[n - 2]), sub(q, cadeia[n - 2]))
}

/// A distância de um ponto a um fecho: zero dentro ou na borda; fora, a menor distância às
/// arestas. Com 1 ponto, a distância a ele; com 2, a distância ao segmento.
pub(super) fn distancia_ao_fecho(fecho: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let n = fecho.len();
    match n {
        0 => f64::INFINITY,
        1 => (p[0] - fecho[0][0]).hypot(p[1] - fecho[0][1]),
        2 => distancia_a_segmento(fecho[0], fecho[1], p),
        _ => {
            let dentro =
                (0..n).all(|i| cruz(sub(fecho[(i + 1) % n], fecho[i]), sub(p, fecho[i])) >= 0.0);
            if dentro {
                0.0
            } else {
                (0..n)
                    .map(|i| distancia_a_segmento(fecho[i], fecho[(i + 1) % n], p))
                    .fold(f64::INFINITY, f64::min)
            }
        }
    }
}

/// A distância de um ponto a um segmento em planta.
pub(super) fn distancia_a_segmento(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let comprimento2 = dx * dx + dy * dy;
    let t = if comprimento2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / comprimento2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

/// A distância de um ponto a um triângulo em planta: zero dentro ou na borda, senão a menor às
/// arestas.
pub(super) fn distancia_ponto_triangulo(p: [f64; 2], t: [[f64; 2]; 3]) -> f64 {
    let area2 = cruz(sub(t[1], t[0]), sub(t[2], t[0]));
    if area2.abs() > 1e-9 {
        let s = [
            cruz(sub(t[1], t[0]), sub(p, t[0])),
            cruz(sub(t[2], t[1]), sub(p, t[1])),
            cruz(sub(t[0], t[2]), sub(p, t[2])),
        ];
        if s.iter().all(|&v| v >= 0.0) || s.iter().all(|&v| v <= 0.0) {
            return 0.0;
        }
    }
    distancia_a_segmento(t[0], t[1], p)
        .min(distancia_a_segmento(t[1], t[2], p))
        .min(distancia_a_segmento(t[2], t[0], p))
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn cruz(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
