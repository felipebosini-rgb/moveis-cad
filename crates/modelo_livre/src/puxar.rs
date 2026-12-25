//! Puxar no modelo livre (etapa 2C, parte B): o cálculo, sem tela. Metros `f64`, sistema do objeto.
//!
//! O método é a soma de bordas, par ou ímpar (B1). Um volume é descrito pela sua borda, e o prisma varrido pela face
//! também. Se os dois não se atravessam, a borda do resultado (união ao puxar, diferença ao empurrar) são as faces que
//! estão em uma e só uma das duas bordas: onde coincidem, somem. Uma regra só cobre estender a caixa, rebaixo, furo
//! passante, degrau e encostar no vizinho, e não depende do sentido gravado das faces.
//!
//! Nada disso usa `Model::pushpull` do núcleo: ele não para na primeira parede, não funde quando chega ao nível do vizinho
//! e deixa linha no meio da parede (lacuna N5). E a porta é `ModeloLivre::operar`, não `operar_mantendo_solido`: a
//! conferência própria (B1, passo 6) substitui o `keep_closed`, que conta folha como parte do sólido e recusaria
//! operação legítima.
//!
//! Classificação (B2): as faces do grupo viram remendos (ligados por aresta usada exatamente duas vezes). Um remendo
//! que é o único a usar uma aresta de uso ímpar com número ímpar de vezes é folha e sai da conta, repetido até não mudar.
//! O que sobra é borda. Uma aresta de uso ímpar que sobrou com três ou mais remendos é parede interna: a peça dela não
//! entra na contagem do raio, e puxar a própria peça, ou puxar com o ponto de partida dentro da caixa dela, é recusado.
//! Material de um lado da face: a paridade dos cruzamentos de um raio que sai do ponto de partida, por três direções
//! fixas, viradas para esse lado (ímpar: há material).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::time::Duration;

use glam::{DVec2, DVec3};
use sketchcraft::geom;
use sketchcraft::model::{Edge, Face, Id, Model, pairs};

use crate::celulas;
use crate::seguro::{ErroLivre, ModeloLivre};

/// Tolerância de ponto dentro de caixa, em metros (1 µm).
const TOLERANCIA_M: f64 = 1e-6;

/// Menor distância de puxar, em metros: 0,05 mm. Menos que isso e diferente de zero é `Pequena`.
const MENOR_PUXADA_M: f64 = 5e-5;

/// Área comum mínima entre a face puxada e a alvo, em m² (o que sobra menor que isto não conta).
const AREA_COMUM_M2: f64 = 1e-10;

/// Chegar ao limite exato: distância pedida a menos de 1e-5 m dele vira o limite (com `encosta`).
const CHEGADA_M: f64 = 1e-5;

/// Folga do limite sem encosto: a altura menos 0,05 mm, nunca abaixo de zero.
const MARGEM_DO_LIMITE_M: f64 = 5e-5;

/// Direções fixas do raio de paridade, não alinhadas a eixo (normalizadas em `direcoes`).
const DIRECOES_BRUTAS: [[f64; 3]; 3] = [[0.4, 0.7, 0.6], [-0.6, 0.3, 0.74], [0.8, -0.5, 0.33]];

/// Limite de um puxar (B3): até onde a face pode ir no sentido pedido, e se a primeira coisa no caminho é uma face
/// paralela (`encosta`, contra a qual dá para chegar exato). `distancia` é a maior distância aceita: a altura exata se
/// há encosto; senão, a altura menos 0,05 mm (nunca abaixo de zero).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limite {
    pub distancia: f64,
    pub encosta: bool,
}

/// O que um puxar deixou: a face de cima (com o id da face puxada), ou `None` se ela sumiu (furo passante, ou ela
/// nivelou com um vizinho e se fundiu a ele), e se o modelo mudou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Puxado {
    pub face: Option<u32>,
    pub mudou: bool,
}

/// Motivo pelo qual um puxar foi recusado. As frases são para quem usa; o modelo fica como estava.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroPuxar {
    /// Distância menor que 0,05 mm (zero não é erro: não muda nada).
    Pequena,
    /// Passa do limite; `mm` é a maior distância aceita, em milímetros (zero: a face não pode ir para esse lado).
    Limite { mm: f64 },
    /// Puxar apagaria a peça inteira (não sobraria nenhuma face de borda dela).
    Sumiria,
    /// Face folha com material dos dois lados do ponto de partida: está dentro de um volume.
    Enterrada,
    /// Há uma parede interna na peça, e o puxar é nela ou parte dela.
    ParedeInterna,
    /// A conferência própria achou aresta com número ímpar de usos: o resultado se sobreporia.
    Sobreposto,
    /// A face não existe (mais).
    Inexistente,
    /// Medida que não serve (NaN, infinito, face sem área); o motivo em português.
    Medida(&'static str),
    /// A porta do modelo recusou a alteração (grupo bloqueado, prazo, pânico, sólido do avesso).
    Nucleo(ErroLivre),
}

/// Um valor em mm para a mensagem: até 2 casas, truncado, vírgula, sem zeros sobrando ("15,5", "720", "0,75").
fn texto_mm(mm: f64) -> String {
    // centésimos de mm, com a folga de 1e-6 mm contra erro de ponto flutuante antes de truncar
    let centesimos = ((mm * 1e6).round() / 1e4).floor() as i64;
    let (inteiro, frac) = (centesimos / 100, centesimos % 100);
    match frac {
        0 => inteiro.to_string(),
        f if f % 10 == 0 => format!("{inteiro},{}", f / 10),
        f => format!("{inteiro},{f:02}"),
    }
}

impl fmt::Display for ErroPuxar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroPuxar::Pequena => {
                write!(f, "A distância é menor que 0,05 mm; nada foi puxado")
            }
            // R8: a frase de "não pode" só quando não cabe nem a menor distância aceita (0,05 mm); acima dela, o máximo
            ErroPuxar::Limite { mm } if *mm < 0.05 => write!(
                f,
                "Esta face não pode ir para esse lado: os lados se atravessam."
            ),
            // trunca (não arredonda) em até 2 casas: o número dito nunca passa do máximo que cabe
            ErroPuxar::Limite { mm } => write!(
                f,
                "Aqui dá para puxar no máximo {} mm: depois disso a peça se atravessa.",
                texto_mm(*mm)
            ),
            ErroPuxar::Sumiria => {
                write!(f, "Puxar assim apagaria a peça inteira; nada foi puxado.")
            }
            ErroPuxar::Enterrada => write!(
                f,
                "Esta face está dentro de um volume, com material dos dois lados; nada foi puxado."
            ),
            ErroPuxar::ParedeInterna => {
                write!(
                    f,
                    "Há uma parede dentro deste volume. Apague-a antes de puxar."
                )
            }
            ErroPuxar::Sobreposto => write!(
                f,
                "O puxar se sobreporia a outra parte do modelo; nada foi puxado."
            ),
            ErroPuxar::Inexistente => write!(f, "Esta face não existe mais."),
            ErroPuxar::Medida(motivo) => write!(f, "{motivo}; nada foi puxado."),
            ErroPuxar::Nucleo(ErroLivre::Operacao(_)) => write!(
                f,
                "A forma pedida não cabe no modelo; o modelo continua como estava"
            ),
            ErroPuxar::Nucleo(ErroLivre::Interno(_)) => {
                write!(f, "Falha interna ao puxar; o modelo continua como estava")
            }
            ErroPuxar::Nucleo(ErroLivre::Inconsistente(motivo))
                if motivo == crate::desenho::MENSAGEM_GRUPO_BLOQUEADO =>
            {
                write!(f, "{motivo}; o modelo continua como estava")
            }
            ErroPuxar::Nucleo(outro) => write!(f, "{outro}"),
        }
    }
}

impl std::error::Error for ErroPuxar {}

// ----- B2: remendos, borda, folha, peças e paridade -----------------------------------------------------------------

/// A classificação das faces do grupo da face puxada (B2).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Classe {
    /// Faces de borda (o que sobra depois de tirar as folhas da conta). Inclui as das peças com parede interna.
    pub(crate) borda: BTreeSet<Id>,
    /// Faces folha: sem material de um lado e do outro (casca aberta, retângulo solto).
    pub(crate) folha: BTreeSet<Id>,
    /// Faces de peças com parede interna: não entram na contagem do raio.
    pub(crate) parede: BTreeSet<Id>,
}

fn chave(a: Id, b: Id) -> (Id, Id) {
    (a.min(b), a.max(b))
}

/// Quantas vezes cada aresta é usada pelas faces de `ids` (contando cada laço), e por quais faces.
fn usos_de_aresta(m: &Model, ids: &BTreeSet<Id>) -> HashMap<(Id, Id), Vec<Id>> {
    // cada face tem uns quatro lados: a tabela já nasce com espaço (sem refazer a tabela a cada crescimento)
    let mut usos: HashMap<(Id, Id), Vec<Id>> = HashMap::with_capacity(ids.len() * 4);
    for id in ids {
        let Some(f) = m.faces.get(id) else { continue };
        for laco in f.loops() {
            for (a, b) in pairs(laco) {
                usos.entry(chave(a, b)).or_default().push(*id);
            }
        }
    }
    usos
}

fn raiz(pais: &mut HashMap<Id, Id>, x: Id) -> Id {
    let mut x = x;
    loop {
        let p = pais[&x];
        if p == x {
            return x;
        }
        let gp = pais[&p];
        pais.insert(x, gp);
        x = gp;
    }
}

fn unir(pais: &mut HashMap<Id, Id>, a: Id, b: Id) {
    let (ra, rb) = (raiz(pais, a), raiz(pais, b));
    if ra != rb {
        pais.insert(ra.max(rb), ra.min(rb));
    }
}

/// Os remendos de `ids`: componentes ligadas por aresta usada exatamente duas vezes (dentro de `ids`).
fn remendos(m: &Model, ids: &BTreeSet<Id>) -> Vec<Vec<Id>> {
    let mut pais: HashMap<Id, Id> = ids.iter().map(|x| (*x, *x)).collect();
    for lista in usos_de_aresta(m, ids).values() {
        if let [a, b] = lista[..] {
            unir(&mut pais, a, b);
        }
    }
    let mut grupos: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    for id in ids {
        let r = raiz(&mut pais, *id);
        grupos.entry(r).or_default().push(*id);
    }
    grupos.into_values().collect()
}

/// A peça de cada face de `ids`: as faces ligadas por vértice. Devolve, por face, o menor vértice da peça (a raiz).
fn pecas(m: &Model, ids: &BTreeSet<Id>) -> HashMap<Id, Id> {
    let mut vertices: HashMap<Id, Id> = HashMap::new();
    for id in ids {
        let Some(f) = m.faces.get(id) else { continue };
        for laco in f.loops() {
            for v in laco {
                vertices.entry(*v).or_insert(*v);
            }
        }
    }
    for id in ids {
        let Some(f) = m.faces.get(id) else { continue };
        let Some(&primeiro) = f.outer.first() else {
            continue;
        };
        for laco in f.loops() {
            for v in laco {
                unir(&mut vertices, primeiro, *v);
            }
        }
    }
    let mut de_face = HashMap::new();
    for id in ids {
        let Some(f) = m.faces.get(id) else { continue };
        if let Some(&primeiro) = f.outer.first() {
            de_face.insert(*id, raiz(&mut vertices, primeiro));
        }
    }
    de_face
}

/// A caixa de cada peça (pela raiz de `pecas`), a partir dos vértices das faces de `ids`.
fn caixas_das_pecas(
    m: &Model,
    ids: &BTreeSet<Id>,
    de_face: &HashMap<Id, Id>,
) -> HashMap<Id, (DVec3, DVec3)> {
    let mut caixas: HashMap<Id, (DVec3, DVec3)> = HashMap::new();
    for id in ids {
        let (Some(f), Some(r)) = (m.faces.get(id), de_face.get(id)) else {
            continue;
        };
        for v in f.loops().flatten() {
            let p = m.p(*v);
            let c = caixas.entry(*r).or_insert((p, p));
            c.0 = c.0.min(p);
            c.1 = c.1.max(p);
        }
    }
    caixas
}

/// Classifica as faces do grupo `grupo` para o puxar da face `puxada`, com o ponto de partida `partida` (B2). Recusa
/// com `ParedeInterna` se a peça da face puxada tem parede interna, ou se o ponto de partida cai na caixa de uma peça
/// que tem.
pub(crate) fn classificar(
    m: &Model,
    grupo: Option<Id>,
    puxada: Id,
    partida: DVec3,
) -> Result<Classe, ErroPuxar> {
    let todas: BTreeSet<Id> = m
        .faces
        .iter()
        .filter(|(_, f)| f.group == grupo)
        .map(|(id, _)| *id)
        .collect();
    let mut conta = todas.clone();
    // 1. folhas: o remendo que é o único a usar uma aresta de uso ímpar com número ímpar de vezes sai da conta
    loop {
        let rem = remendos(m, &conta);
        let de_remendo: HashMap<Id, usize> = rem
            .iter()
            .enumerate()
            .flat_map(|(i, r)| r.iter().map(move |f| (*f, i)))
            .collect();
        let usos = usos_de_aresta(m, &conta);
        let mut sai: BTreeSet<usize> = BTreeSet::new();
        for lista in usos.values().filter(|l| l.len() % 2 == 1) {
            let mut por: BTreeMap<usize, usize> = BTreeMap::new();
            for f in lista {
                *por.entry(de_remendo[f]).or_insert(0) += 1;
            }
            let impares: Vec<usize> = por
                .iter()
                .filter(|(_, c)| **c % 2 == 1)
                .map(|(i, _)| *i)
                .collect();
            if let &[unico] = impares.as_slice() {
                sai.insert(unico);
            }
        }
        if sai.is_empty() {
            break;
        }
        for i in sai {
            for f in &rem[i] {
                conta.remove(f);
            }
        }
    }
    // 2. paredes internas: aresta de uso ímpar que sobrou (três ou mais remendos)
    let usos = usos_de_aresta(m, &conta);
    let peca_de = pecas(m, &todas);
    let mut com_parede: BTreeSet<Id> = BTreeSet::new();
    for lista in usos.values().filter(|l| l.len() % 2 == 1) {
        for f in lista {
            com_parede.insert(peca_de[f]);
        }
    }
    let mut parede = BTreeSet::new();
    if !com_parede.is_empty() {
        let caixas = caixas_das_pecas(m, &todas, &peca_de);
        let da_puxada = peca_de[&puxada];
        for r in &com_parede {
            let dentro = caixas.get(r).is_some_and(|(lo, hi)| {
                partida.cmpge(*lo - DVec3::splat(TOLERANCIA_M)).all()
                    && partida.cmple(*hi + DVec3::splat(TOLERANCIA_M)).all()
            });
            if *r == da_puxada || dentro {
                return Err(ErroPuxar::ParedeInterna);
            }
        }
        for (f, r) in &peca_de {
            if com_parede.contains(r) && conta.contains(f) {
                parede.insert(*f);
            }
        }
    }
    let folha = todas.difference(&conta).copied().collect();
    Ok(Classe {
        borda: conta,
        folha,
        parede,
    })
}

/// Os triângulos das faces de borda que contam no raio: sem a própria face puxada e sem as peças com parede interna.
pub(crate) fn triangulos_que_contam(m: &Model, cl: &Classe, puxada: Id) -> Vec<[DVec3; 3]> {
    cl.borda
        .iter()
        .filter(|f| **f != puxada && !cl.parede.contains(f))
        .filter_map(|f| m.faces.get(f).map(|_| triangulos_da_face(m, *f)))
        .flatten()
        .collect()
}

/// Os triângulos de uma face, com os furos, CCW sobre a normal dela.
pub(crate) fn triangulos_da_face(m: &Model, id: Id) -> Vec<[DVec3; 3]> {
    let f = &m.faces[&id];
    let furos: Vec<Vec<DVec3>> = f.holes.iter().map(|h| m.pts(h)).collect();
    geom::triangulate(&m.pts(&f.outer), &furos, m.normal(id))
}

/// O ponto de partida de uma face: o centroide do maior triângulo dela (com os furos). Não é `interior_point`, que
/// ignora os furos.
pub(crate) fn ponto_de_partida(tris: &[[DVec3; 3]]) -> Option<DVec3> {
    tris.iter()
        .max_by(|a, b| geom::area(&a[..]).total_cmp(&geom::area(&b[..])))
        .map(|t| (t[0] + t[1] + t[2]) / 3.0)
}

fn direcoes() -> [DVec3; 3] {
    DIRECOES_BRUTAS.map(|d| DVec3::from_array(d).normalize())
}

/// Cruzamento de um raio de `p` na direção `d` com o triângulo `t` (Möller–Trumbore), só para frente do ponto.
fn cruza(p: DVec3, d: DVec3, t: &[DVec3; 3]) -> bool {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let h = d.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-14 {
        return false;
    }
    let f = 1.0 / a;
    let s = p - t[0];
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = f * d.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    f * e2.dot(q) > 1e-9
}

/// Se há material do lado `lado` da face (+1: o da normal `n`; -1: o contrário), por paridade: um raio de `partida` nesse
/// lado cruza as faces de borda um número ímpar de vezes se há material. Três direções fixas; vale a maioria.
pub(crate) fn lado_tem_material(tris: &[[DVec3; 3]], partida: DVec3, n: DVec3, lado: f64) -> bool {
    let votos = direcoes()
        .iter()
        .filter(|d| {
            let dir = if d.dot(n) * lado < 0.0 { -**d } else { **d };
            tris.iter().filter(|t| cruza(partida, dir, t)).count() % 2 == 1
        })
        .count();
    votos >= 2
}

// ----- B3: limite ---------------------------------------------------------------------------------------------------

/// Até onde a face pode ir no sentido pedido: `para_fora` é o sentido da normal mostrada, e `false` o contrário. A
/// primeira face do mesmo grupo (borda ou folha) que o prisma encontra limita (B3). `None`: caminho livre.
pub fn limite_do_puxar(
    m: &ModeloLivre,
    face: u32,
    para_fora: bool,
) -> Result<Option<Limite>, ErroPuxar> {
    let modelo = m.modelo();
    let f = modelo.faces.get(&face).ok_or(ErroPuxar::Inexistente)?;
    let n = modelo.normal(face);
    if n == DVec3::ZERO {
        return Err(ErroPuxar::Medida("A face não tem normal"));
    }
    let s = if para_fora { n } else { -n };
    let tris_p = triangulos_da_face(modelo, face);
    if tris_p.is_empty() {
        return Err(ErroPuxar::Medida("A face não tem área"));
    }
    let p0 = modelo.p(f.outer[0]);
    let (u, v) = geom::basis(s);
    let em2d = |p: DVec3| DVec2::new((p - p0).dot(u), (p - p0).dot(v));
    let tri2_p: Vec<[DVec2; 3]> = tris_p.iter().map(|t| ccw_2d(t.map(em2d))).collect();
    let (caixa_lo, caixa_hi) = caixa_2d(tri2_p.iter().flatten().copied());
    let contorno: Vec<Vec<DVec3>> = std::iter::once(modelo.pts(&f.outer))
        .chain(f.holes.iter().map(|h| modelo.pts(h)))
        .collect();
    let segs_2d: Vec<(DVec2, DVec2)> = contorno
        .iter()
        .flat_map(|l| (0..l.len()).map(move |i| (em2d(l[i]), em2d(l[(i + 1) % l.len()]))))
        .collect();

    let mut melhor_paralela: Option<f64> = None;
    let mut melhor_outra: Option<f64> = None;
    for (&id, g) in &modelo.faces {
        if id == face || g.group != f.group || g.outer.is_empty() {
            continue;
        }
        // a caixa 2D sem montar a lista de pontos: a maioria das faces do grupo cai fora aqui
        let (lo, hi) = caixa_2d(g.loops().flatten().map(|v| em2d(modelo.p(*v))));
        let tol = DVec2::splat(TOLERANCIA_M);
        if hi.x < caixa_lo.x - tol.x
            || lo.x > caixa_hi.x + tol.x
            || hi.y < caixa_lo.y - tol.y
            || lo.y > caixa_hi.y + tol.y
        {
            continue;
        }
        let pts_g: Vec<DVec3> = g.loops().flat_map(|l| modelo.pts(l)).collect();
        let (hmin, hmax) = pts_g
            .iter()
            .map(|p| (p - p0).dot(s))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), h| {
                (a.min(h), b.max(h))
            });
        let tris_g = triangulos_da_face(modelo, id);
        if hmax - hmin <= celulas::folga_do_plano(modelo, id) {
            // paralela: todos os vértices na mesma altura. Conta com a altura, se está na frente e se a área comum passa
            if hmin <= TOLERANCIA_M {
                continue;
            }
            let tri2_g: Vec<[DVec2; 3]> = tris_g.iter().map(|t| ccw_2d(t.map(em2d))).collect();
            if area_comum(&tri2_g, &tri2_p) > AREA_COMUM_M2 {
                melhor_paralela = Some(melhor_paralela.map_or(hmin, |h| h.min(hmin)));
            }
        } else {
            // D3: parede é a face cuja largura, na horizontal, fica na folga do plano dela (inclinação de 1 nm ou 1 µm
            // em 720 mm conta; 0,1 mm não). Uma face assim tem o contato pela borda, e não pelo lado inclinado.
            let largura = desvio_horizontal(&pts_g, modelo.normal(id), s, p0);
            let parede = largura <= celulas::folga_do_plano(modelo, id);
            let contato = if parede {
                contato_parede(&tris_g, &tri2_p, &segs_2d, p0, s, largura, &em2d)
            } else {
                contato_inclinado(&tris_g, &tri2_p, p0, s, &em2d)
            };
            if let Some(h) = contato {
                melhor_outra = Some(melhor_outra.map_or(h, |x| x.min(h)));
            }
        }
    }
    // empate (alturas a menos de 1 µm) vale a paralela: encosta, e chega exato
    let escolhido = match (melhor_paralela, melhor_outra) {
        (Some(p), Some(o)) if p <= o + TOLERANCIA_M => Some((p, true)),
        (_, Some(o)) => Some((o, false)),
        (Some(p), None) => Some((p, true)),
        (None, None) => None,
    };
    Ok(escolhido.map(|(h, encosta)| Limite {
        distancia: if encosta {
            h
        } else {
            (h - MARGEM_DO_LIMITE_M).max(0.0)
        },
        encosta,
    }))
}

/// Altura de contato de uma face inclinada: a menor altura (>= 0) do recorte dela pela face puxada, com a área comum
/// somada por face. Abaixo de 1 µm, zero.
fn contato_inclinado(
    tris_g: &[[DVec3; 3]],
    tri2_p: &[[DVec2; 3]],
    p0: DVec3,
    s: DVec3,
    em2d: &impl Fn(DVec3) -> DVec2,
) -> Option<f64> {
    let altura = |p: DVec3| (p - p0).dot(s);
    let mut area = 0.0;
    let mut menor = f64::INFINITY;
    for t in tris_g {
        let na_frente = recortar_3d(&t[..], altura);
        if na_frente.len() < 3 {
            continue;
        }
        for tp in tri2_p {
            let poli: Vec<(DVec2, DVec3)> = na_frente.iter().map(|p| (em2d(*p), *p)).collect();
            let rec = recortar_2d(poli, tp);
            let a = area_2d(&rec.iter().map(|(q, _)| *q).collect::<Vec<_>>());
            if a > 0.0 {
                // R2 (rodada 3): o pedaço com largura (2 × área / maior lado) até 1 µm não conta para a altura. É o
                // triângulo sem área da triangulação, ou o contato só pela borda.
                let lado = (0..rec.len())
                    .map(|i| rec[i].0.distance(rec[(i + 1) % rec.len()].0))
                    .fold(0.0, f64::max);
                if 2.0 * a / lado <= TOLERANCIA_M {
                    continue;
                }
                area += a;
                for (_, p) in &rec {
                    menor = menor.min(altura(*p));
                }
            }
        }
    }
    if area <= AREA_COMUM_M2 || !menor.is_finite() {
        return None;
    }
    Some(zerar_se_rente(menor))
}

/// Quanto a face se afasta da vertical, na horizontal: a largura dos seus vértices na direção horizontal da normal (`n`
/// sem a componente na direção `s`). Face vertical: zero. Face paralela à direção (normal na direção de `s`): infinito,
/// que não é parede.
fn desvio_horizontal(pts: &[DVec3], n: DVec3, s: DVec3, p0: DVec3) -> f64 {
    let w = (n - s * n.dot(s)).normalize_or_zero();
    if w == DVec3::ZERO {
        return f64::INFINITY;
    }
    let (lo, hi) = pts
        .iter()
        .map(|p| (*p - p0).dot(w))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(x), b.max(x))
        });
    hi - lo
}

/// Um triângulo 2D mais fino que 1 µm (a altura até o lado mais longo) não conta: é o sliver que a triangulação solta.
fn triangulo_fino(t: &[DVec2; 3]) -> bool {
    let a = area_2d(&t[..]);
    let lado = (t[1] - t[0])
        .length()
        .max((t[2] - t[1]).length())
        .max((t[0] - t[2]).length());
    lado <= 0.0 || 2.0 * a / lado < TOLERANCIA_M
}

/// Está `q` dentro da face (contorno e furos juntos, por paridade do raio)? `segs` tem os lados de todos os laços.
fn dentro_da_face_2d(q: DVec2, segs: &[(DVec2, DVec2)]) -> bool {
    let cruzamentos = segs
        .iter()
        .filter(|(a, b)| (a.y > q.y) != (b.y > q.y))
        .filter(|(a, b)| q.x < a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y))
        .count();
    cruzamentos % 2 == 1
}

/// Altura de contato de uma parede (face paralela à direção): cada triângulo é cortado pelos prismas verticais dos
/// triângulos da face puxada, e conta o pedaço cujo centro cai dentro da face puxada (por paridade, fora dos furos) e a
/// mais de 1 µm da borda dela (B2). Triângulo fino não conta. A altura é a menor dos vértices do pedaço, se ele está na
/// frente.
fn contato_parede(
    tris_g: &[[DVec3; 3]],
    tri2_p: &[[DVec2; 3]],
    segs_2d: &[(DVec2, DVec2)],
    p0: DVec3,
    s: DVec3,
    largura: f64,
    em2d: &impl Fn(DVec3) -> DVec2,
) -> Option<f64> {
    let altura = |p: DVec3| (p - p0).dot(s);
    let mut menor = f64::INFINITY;
    for t in tris_g {
        for tp in tri2_p {
            if triangulo_fino(tp) {
                continue;
            }
            let mut poli: Vec<DVec3> = t.to_vec();
            for i in 0..3 {
                let (a, b) = (tp[i], tp[(i + 1) % 3]);
                poli = recortar_3d(&poli, |p| {
                    let q = em2d(p);
                    (b - a).perp_dot(q - a)
                });
                if poli.len() < 3 {
                    break;
                }
            }
            if poli.len() < 3 {
                continue;
            }
            let centro = em2d(poli.iter().copied().sum::<DVec3>() / poli.len() as f64);
            // R9: a parede inclinada dentro da folga do plano (até 2 µm) encosta na própria borda, com um pedaço estreito
            // ao longo dela: a margem é a largura da parede na horizontal (o desvio), além de 1 µm. Numa parede
            // torta a largura passa de 10 µm: a margem para nos 2 µm da folga, senão a parede entraria no prisma
            if !dentro_da_face_2d(centro, segs_2d)
                || distancia_ao_contorno(centro, segs_2d)
                    <= TOLERANCIA_M + largura.min(FOLGA_LATERAL_M)
            {
                continue;
            }
            let (hmin, hmax) = poli
                .iter()
                .map(|p| altura(*p))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), h| {
                    (a.min(h), b.max(h))
                });
            if hmax <= TOLERANCIA_M {
                continue;
            }
            menor = menor.min(hmin);
        }
    }
    if !menor.is_finite() {
        return None;
    }
    Some(zerar_se_rente(menor))
}

/// Menor distância de `p` aos segmentos de um contorno.
fn distancia_ao_contorno(p: DVec2, segs: &[(DVec2, DVec2)]) -> f64 {
    segs.iter()
        .map(|(a, b)| {
            let ab = *b - *a;
            let t = ((p - *a).dot(ab) / ab.length_squared().max(1e-300)).clamp(0.0, 1.0);
            (*a + ab * t).distance(p)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Altura de até 1 µm conta como zero (o limite é zero).
fn zerar_se_rente(h: f64) -> f64 {
    if h <= TOLERANCIA_M { 0.0 } else { h }
}

/// Área comum (soma por face: cada par de triângulos recortado) entre dois conjuntos de triângulos 2D.
fn area_comum(tris_a: &[[DVec2; 3]], tris_b: &[[DVec2; 3]]) -> f64 {
    let mut total = 0.0;
    for ta in tris_a {
        for tb in tris_b {
            let poli: Vec<(DVec2, DVec3)> = ta.iter().map(|q| (*q, DVec3::ZERO)).collect();
            let rec = recortar_2d(poli, tb);
            total += area_2d(&rec.iter().map(|(q, _)| *q).collect::<Vec<_>>());
        }
    }
    total
}

/// Triângulo 2D com voltas anti-horárias (troca dois vértices se vier no sentido contrário).
fn ccw_2d(t: [DVec2; 3]) -> [DVec2; 3] {
    let a = (t[1] - t[0]).perp_dot(t[2] - t[0]);
    if a < 0.0 { [t[0], t[2], t[1]] } else { t }
}

/// Caixa (mínimo e máximo) de pontos 2D.
fn caixa_2d(pontos: impl Iterator<Item = DVec2>) -> (DVec2, DVec2) {
    pontos.fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    )
}

/// Área de um polígono 2D (valor absoluto).
fn area_2d(poli: &[DVec2]) -> f64 {
    let n = poli.len();
    if n < 3 {
        return 0.0;
    }
    ((0..n)
        .map(|i| poli[i].perp_dot(poli[(i + 1) % n]))
        .sum::<f64>()
        * 0.5)
        .abs()
}

/// Sutherland–Hodgman em 3D: a parte do polígono com `g >= 0` (g linear sobre o plano do polígono).
fn recortar_3d(poli: &[DVec3], g: impl Fn(DVec3) -> f64) -> Vec<DVec3> {
    let n = poli.len();
    let mut saida = Vec::with_capacity(n + 2);
    for i in 0..n {
        let (a, b) = (poli[i], poli[(i + 1) % n]);
        let (ga, gb) = (g(a), g(b));
        if ga >= 0.0 {
            saida.push(a);
        }
        if (ga >= 0.0) != (gb >= 0.0) {
            saida.push(a + (b - a) * (ga / (ga - gb)));
        }
    }
    saida
}

/// Sutherland–Hodgman em 2D contra um triângulo CCW: o polígono (com o ponto 3D de cada vértice, interpolado junto)
/// dentro dele.
fn recortar_2d(mut poli: Vec<(DVec2, DVec3)>, tri: &[DVec2; 3]) -> Vec<(DVec2, DVec3)> {
    for i in 0..3 {
        let (a, b) = (tri[i], tri[(i + 1) % 3]);
        let g = |q: DVec2| (b - a).perp_dot(q - a);
        let n = poli.len();
        if n == 0 {
            break;
        }
        let mut saida = Vec::with_capacity(n + 1);
        for j in 0..n {
            let (pa, pb) = (poli[j], poli[(j + 1) % n]);
            let (ga, gb) = (g(pa.0), g(pb.0));
            if ga >= 0.0 {
                saida.push(pa);
            }
            if (ga >= 0.0) != (gb >= 0.0) {
                let t = ga / (ga - gb);
                saida.push((pa.0.lerp(pb.0, t), pa.1.lerp(pb.1, t)));
            }
        }
        poli = saida;
    }
    poli
}

// ----- B1 e B4: a soma de bordas, na porta -------------------------------------------------------------------------

/// Folga de plano das faces laterais do prisma: a de uma face plana (2 µm).
const FOLGA_LATERAL_M: f64 = 2e-6;

/// Um puxar de `distancia` (com sinal: positiva no sentido da normal mostrada), já conferido contra o limite (B3).
/// Recusa o que não cabe (B4) e confere o resultado dentro da porta: `operar` deixa o modelo como estava se falhar.
pub fn puxar(
    m: &mut ModeloLivre,
    face: u32,
    distancia: f64,
    prazo: Option<Duration>,
) -> Result<Puxado, ErroPuxar> {
    if !distancia.is_finite() {
        return Err(ErroPuxar::Medida(
            "Há uma medida que não é um número (NaN ou infinito)",
        ));
    }
    let grupo = m
        .modelo()
        .faces
        .get(&face)
        .ok_or(ErroPuxar::Inexistente)?
        .group;
    if m.modelo().locked_by(grupo).is_some() {
        return Err(ErroPuxar::Nucleo(ErroLivre::Inconsistente(
            crate::desenho::MENSAGEM_GRUPO_BLOQUEADO.to_string(),
        )));
    }
    if distancia == 0.0 {
        return Ok(Puxado {
            face: Some(face),
            mudou: false,
        });
    }
    let pedida = distancia.abs();
    if pedida < MENOR_PUXADA_M {
        return Err(ErroPuxar::Pequena);
    }
    let alcance = match limite_do_puxar(m, face, distancia > 0.0)? {
        None => pedida,
        Some(l) => {
            let teto = if l.encosta {
                l.distancia + CHEGADA_M
            } else {
                l.distancia
            };
            if pedida > teto {
                return Err(ErroPuxar::Limite {
                    mm: mm_do_limite(l.distancia),
                });
            }
            if l.encosta && pedida >= l.distancia - CHEGADA_M {
                l.distancia
            } else {
                pedida
            }
        }
    };
    let d = distancia.signum() * alcance;
    let mut erro: Option<ErroPuxar> = None;
    let mut feito: Option<Puxado> = None;
    let r = m.operar(prazo, |modelo| match aplicar(modelo, face, d) {
        Ok(p) => {
            feito = Some(p);
            Ok(())
        }
        Err(e) => {
            let msg = e.to_string();
            erro = Some(e);
            Err(anyhow::anyhow!(msg))
        }
    });
    match r {
        Ok(()) => Ok(feito.unwrap_or(Puxado {
            face: None,
            mudou: true,
        })),
        Err(e) => Err(erro.unwrap_or(ErroPuxar::Nucleo(e))),
    }
}

/// O que um puxar criou e mexeu, para a limpeza (B5) e a conferência (B1, passo 6).
#[derive(Default)]
struct Mudancas {
    /// faces que nasceram com id novo (do prisma, ou pedaço de face antiga com id novo)
    novas: BTreeSet<Id>,
    /// todas as faces criadas ou refeitas (o id da face antiga, se o pedaço o reusou, também entra)
    tocadas: BTreeSet<Id>,
    /// arestas das faces que saíram ou foram refeitas (o laço de antes)
    chaves: BTreeSet<(Id, Id)>,
    /// os pedaços do topo (D1, R1): as faces que nasceram na região do topo, e a que as absorveu na fusão
    topo: BTreeSet<Id>,
}

/// Uma região de face do prisma: contorno e furos (3D, no plano dela), o sentido das faces que nascem nela (para fora do
/// resultado), o molde dos atributos e se é o topo.
struct Regiao {
    contorno: Vec<DVec3>,
    furos: Vec<Vec<DVec3>>,
    normal: DVec3,
    molde: Face,
}

/// Um plano do prisma, com as regiões coplanares dele.
struct PlanoPrisma {
    plano: celulas::Plano,
    regioes: Vec<Regiao>,
}

/// Uma célula do plano, com a decisão: a região do prisma que a cobre (se há) e o dono antigo (se há).
struct CelulaPuxada {
    fora: Vec<Id>,
    furos: Vec<Vec<Id>>,
    regiao: Option<usize>,
    dono: Option<Id>,
}

fn nucleo(e: anyhow::Error) -> ErroPuxar {
    ErroPuxar::Nucleo(ErroLivre::Operacao(format!("{e:#}")))
}

fn proximo_id(modelo: &mut Model) -> Result<Id, ErroPuxar> {
    let id = modelo
        .next_id
        .checked_add(1)
        .ok_or_else(|| nucleo(anyhow::anyhow!("sem id livre no modelo")))?;
    modelo.next_id = id;
    Ok(id)
}

/// Todos os usos de arestas do modelo (todos os grupos).
fn usos_de_todas(modelo: &Model, grupo: Option<Id>) -> HashMap<(Id, Id), Vec<Id>> {
    let ids: BTreeSet<Id> = modelo
        .faces
        .iter()
        .filter(|(_, f)| f.group == grupo)
        .map(|(id, _)| *id)
        .collect();
    usos_de_aresta(modelo, &ids)
}

/// A soma de bordas: classifica (B2), monta o prisma, refaz os planos, funde o que coincide (B5) e confere. Chamada
/// dentro de `ModeloLivre::operar`: um erro devolve o modelo como estava.
fn aplicar(modelo: &mut Model, face: Id, d: f64) -> Result<Puxado, ErroPuxar> {
    let f = modelo
        .faces
        .get(&face)
        .cloned()
        .ok_or(ErroPuxar::Inexistente)?;
    let grupo = f.group;
    let n = modelo.normal(face);
    let tris = triangulos_da_face(modelo, face);
    let partida = ponto_de_partida(&tris).ok_or(ErroPuxar::Medida("A face não tem área"))?;
    let cl = classificar(modelo, grupo, face, partida)?;
    let contam = triangulos_que_contam(modelo, &cl, face);
    let folha_antiga = cl.folha.contains(&face);
    if folha_antiga
        && lado_tem_material(&contam, partida, n, 1.0)
        && lado_tem_material(&contam, partida, n, -1.0)
    {
        return Err(ErroPuxar::Enterrada);
    }
    // uniao (soma o prisma) se a face é folha ou se do lado do movimento não há material; senão, diferença
    let uniao = folha_antiga || !lado_tem_material(&contam, partida, n, d.signum());
    // quem é folha agora: a classe de antes, com os ids reaproveitados e os pedaços das folhas tratados em `refazer_no_plano`
    let mut folha: BTreeSet<Id> = cl.folha.clone();

    // a peça da face puxada, e se ela tinha borda (para o Sumiria)
    let todas: BTreeSet<Id> = modelo
        .faces
        .iter()
        .filter(|(_, g)| g.group == grupo)
        .map(|(id, _)| *id)
        .collect();
    let de_peca = pecas(modelo, &todas);
    let raiz = de_peca[&face];
    let peca: BTreeSet<Id> = todas
        .iter()
        .filter(|g| de_peca.get(g) == Some(&raiz))
        .copied()
        .collect();
    let tinha_borda = peca.iter().any(|g| cl.borda.contains(g));

    let antigas: BTreeSet<Id> = modelo
        .faces
        .keys()
        .copied()
        .filter(|x| *x != face)
        .collect();
    let arestas_antes: BTreeSet<Id> = modelo.edges.keys().copied().collect();
    // B3: as linhas soltas (sem face) do grupo, antes da operação. O que delas nascer depois (pedaços, partidas) fica.
    let soltas_antes: Vec<(DVec3, DVec3)> = {
        let usos = usos_de_todas(modelo, grupo);
        modelo
            .edges
            .values()
            .filter(|e| e.group == grupo && usos.get(&chave(e.a, e.b)).is_none_or(|l| l.is_empty()))
            .map(|e| (modelo.p(e.a), modelo.p(e.b)))
            .collect()
    };
    let vertices_antes: BTreeSet<Id> = modelo.vertices.keys().copied().collect();
    let base_chaves: BTreeSet<(Id, Id)> = f
        .loops()
        .flat_map(|l| pairs(l).map(|(a, b)| chave(a, b)).collect::<Vec<_>>())
        .collect();
    // B4: as arestas (com atributos) que tocam um vértice da base, antes da operação: a vertical nova que continua uma
    // delas herda o que ela tem
    let vertices_da_base: BTreeSet<Id> = f.loops().flatten().copied().collect();
    let arestas_vertice_antes: Vec<(Id, Edge)> = modelo
        .edges
        .values()
        .filter(|e| vertices_da_base.contains(&e.a) || vertices_da_base.contains(&e.b))
        .map(|e| {
            let v = if vertices_da_base.contains(&e.a) {
                e.a
            } else {
                e.b
            };
            (v, e.clone())
        })
        .collect();

    // 1. o prisma: contorno de cima e furos, e uma aresta vertical por vértice do contorno (um grafo só)
    let s = n * d.signum();
    let deslocar = n * d;
    let base_ids: Vec<Vec<Id>> = f.loops().cloned().collect();
    let base: Vec<Vec<DVec3>> = base_ids.iter().map(|l| modelo.pts(l)).collect();
    let topo: Vec<Vec<DVec3>> = base
        .iter()
        .map(|l| l.iter().map(|q| *q + deslocar).collect())
        .collect();
    // D5: a grade do Puxar tem lado do tamanho do prisma e guarda só o que toca a caixa dele (com a margem)
    let (lo, hi) = base.iter().chain(topo.iter()).flatten().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), q| (lo.min(*q), hi.max(*q)),
    );
    let lado_da_grade = ((hi - lo).max_element() / 16.0).clamp(0.001, celulas::LADO_CELULA);
    let mut grade = celulas::Grade::do_grupo_com_lado(modelo, grupo, lado_da_grade, Some((lo, hi)));
    // as faces do grupo não mudam nesta etapa: os planos valem para todos os traços dela
    // (D4) só os planos que passam pela caixa do prisma: os traços do prisma não os enxergam de outro jeito, e o
    // grupo pode ter milhares de faces
    let mut planos_g = celulas::planos_do_grupo(modelo, grupo);
    planos_g.retain(|pl| plano_passa_na_caixa(pl, lo, hi));
    // as arestas do prisma (B1): o contorno da base (já existente) e os lados que os traços do topo e das verticais
    // deixaram, já partidos pelos vértices que caem sobre eles. Só por essas arestas a limpeza funde (B1).
    let mut prisma: BTreeSet<(Id, Id)> = base_chaves.clone();
    let mut pares_do_topo: BTreeSet<(Id, Id)> = BTreeSet::new();
    for laco in &topo {
        let t = celulas::inserir_traco_com_planos(modelo, &mut grade, laco, true, &planos_g)
            .map_err(nucleo)?;
        prisma.extend(t.pares.iter().copied());
        pares_do_topo.extend(t.pares.iter().copied());
    }
    for (bl, tl) in base.iter().zip(&topo) {
        for i in 0..bl.len() {
            let t = celulas::inserir_traco_com_planos(
                modelo,
                &mut grade,
                &[bl[i], tl[i]],
                false,
                &planos_g,
            )
            .map_err(nucleo)?;
            prisma.extend(t.pares.iter().copied());
        }
    }

    // 2. as regiões e os planos do prisma
    let sinal = if uniao { 1.0 } else { -1.0 };
    let folga_face = celulas::folga_do_plano(modelo, face);
    // o rótulo (`tex`) da face puxada vai para o topo e a base do prisma (D9)
    let molde = Face {
        outer: Vec::new(),
        holes: Vec::new(),
        material: f.material.clone(),
        group: grupo,
        hidden: f.hidden,
        tex: f.tex.clone(),
        ..Default::default()
    };
    // as faces do grupo, com normal e pontos: a checagem de faces velhas por plano não recalcula nada. O pedaço com id novo
    // de uma face partida num plano entra nela: num plano quase igual (dentro da folga), ele ainda é uma face velha
    let mut info: Vec<(Id, DVec3, Vec<DVec3>)> = modelo
        .faces
        .iter()
        .filter(|(_, f)| f.group == grupo && f.outer.len() >= 3)
        .map(|(id, f)| (*id, modelo.normal(*id), modelo.pts(&f.outer)))
        .collect();
    let mut planos: Vec<PlanoPrisma> = vec![
        PlanoPrisma {
            plano: celulas::Plano {
                p0: base[0][0],
                n,
                folga: folga_face,
            },
            regioes: vec![Regiao {
                contorno: base[0].clone(),
                furos: base[1..].to_vec(),
                normal: -s * sinal,
                molde: molde.clone(),
            }],
        },
        PlanoPrisma {
            plano: celulas::Plano {
                p0: topo[0][0],
                n,
                folga: folga_face,
            },
            regioes: vec![Regiao {
                contorno: topo[0].clone(),
                furos: topo[1..].to_vec(),
                normal: s * sinal,
                molde: molde.clone(),
            }],
        },
    ];
    // as faces de cada aresta do grupo, uma vez (a busca por aresta varre o modelo)
    let usos_antes = usos_de_todas(modelo, grupo);
    for ((bl, tl), ids) in base.iter().zip(&topo).zip(&base_ids) {
        let m_ = bl.len();
        for i in 0..m_ {
            let (a, b) = (bl[i], bl[(i + 1) % m_]);
            let nl = (b - a).cross(n).normalize();
            let molde_lado = molde_do_lado(
                modelo,
                face,
                &f,
                grupo,
                &usos_antes,
                ids[i],
                ids[(i + 1) % m_],
                nl,
            );
            let regiao = Regiao {
                contorno: vec![a, b, tl[(i + 1) % m_], tl[i]],
                furos: Vec::new(),
                normal: nl * sinal,
                molde: molde_lado,
            };
            let igual = planos.iter_mut().skip(2).find(|pl| {
                pl.plano.n.dot(nl).abs() > 1.0 - 1e-9
                    && (a - pl.plano.p0).dot(pl.plano.n).abs() < FOLGA_LATERAL_M
            });
            match igual {
                Some(pl) => pl.regioes.push(regiao),
                None => planos.push(PlanoPrisma {
                    plano: celulas::Plano {
                        p0: a,
                        n: nl,
                        folga: FOLGA_LATERAL_M,
                    },
                    regioes: vec![regiao],
                }),
            }
        }
    }

    // 3. cada plano: as células, e o que cada uma vira (B1, passo 3)
    let mut mudou = Mudancas::default();
    // esta etapa só troca faces: as arestas do grupo valem para todos os planos (com 360 lados são 362 planos)
    let arestas = celulas::arestas_do_grupo(modelo, grupo);
    for (i, pr) in planos.iter().enumerate() {
        let antes = mudou.novas.clone();
        refazer_no_plano(
            modelo, grupo, pr, &arestas, &mut info, &mut folha, &mut mudou,
        )?;
        // o plano 1 é o do topo: só o que nasceu na região dele é topo (R1: a sobra de uma folha do mesmo plano não é)
        if i == 1 {
            mudou.topo = mudou.novas.difference(&antes).copied().collect();
        }
    }
    // 3b. curva e suavização do prisma (B4), antes de juntar vértices (B5)
    atributos_do_prisma(
        modelo,
        &base_ids,
        &base_chaves,
        &pares_do_topo,
        &topo,
        n,
        &arestas_vertice_antes,
    );

    // arestas que tinham face e ficaram sem nenhuma, e as do prisma que não ganharam face: saem (B5)
    let mut candidatas: BTreeSet<(Id, Id)> = mudou.chaves.clone();
    for (id, e) in &modelo.edges {
        if !arestas_antes.contains(id) {
            candidatas.insert(chave(e.a, e.b));
        }
    }
    tirar_arestas_sem_face(modelo, grupo, &candidatas, &soltas_antes);

    // 4. a limpeza: funde o que coincide e tira os vértices que ficaram retos
    let mut vertices_base: BTreeSet<Id> = BTreeSet::new();
    for laco in f.loops() {
        vertices_base.extend(laco.iter().copied());
    }
    fundir(
        modelo,
        grupo,
        &mut mudou,
        &antigas,
        &arestas_antes,
        &base_chaves,
        &prisma,
        &soltas_antes,
        (base[0][0], n),
    )?;
    let mut candidatos_v: BTreeSet<Id> = vertices_base;
    // os vértices das arestas que saíram (de faces que foram refeitas ou tiradas) também podem ter ficado sem uso
    for (a, b) in &mudou.chaves {
        candidatos_v.insert(*a);
        candidatos_v.insert(*b);
    }
    for id in &mudou.tocadas {
        if let Some(fc) = modelo.faces.get(id) {
            candidatos_v.extend(fc.outer.iter().copied());
        }
    }
    retirar_retos(modelo, grupo, &candidatos_v);
    // vértice novo ou do contorno antigo que nenhuma aresta usa mais: sai (sem ele, o contorno voltaria com 12 em vez de 8)
    let usados: BTreeSet<Id> = modelo.edges.values().flat_map(|e| [e.a, e.b]).collect();
    let orfaos: Vec<Id> = modelo
        .vertices
        .keys()
        .filter(|v| !vertices_antes.contains(v) || candidatos_v.contains(v))
        .filter(|v| !usados.contains(v))
        .copied()
        .collect();
    for v in orfaos {
        modelo.vertices.remove(&v);
    }

    // o topo: o maior pedaço dele (depois da limpeza, que pode ter juntado pedaços) leva o id da face puxada (D1)
    let topo_final = levar_id_do_topo(modelo, &mut mudou, face, topo[0][0], n, s * sinal)?;

    // 5. Sumiria: a peça não pode ficar sem nenhuma face de borda
    let vivas: Vec<Id> = peca
        .iter()
        .chain(mudou.novas.iter())
        .filter(|id| modelo.faces.contains_key(id))
        .copied()
        .collect();
    if tinha_borda && vivas.iter().all(|id| folha.contains(id)) {
        return Err(ErroPuxar::Sumiria);
    }

    // 6. conferência própria: toda aresta das faces que nasceram, saíram ou foram partidas tem uso par, sem contar folhas
    let usos = usos_de_todas(modelo, grupo);
    let mut conferir: BTreeSet<(Id, Id)> = mudou.chaves.clone();
    for id in &mudou.tocadas {
        if let Some(fc) = modelo.faces.get(id) {
            for l in fc.loops() {
                conferir.extend(pairs(l).map(|(a, b)| chave(a, b)));
            }
        }
    }
    for k in &conferir {
        let n_borda = usos
            .get(k)
            .map_or(0, |l| l.iter().filter(|id| !folha.contains(id)).count());
        if n_borda % 2 == 1 {
            // R6: a aresta ímpar é de uma peça com parede interna, que o prisma toca: a frase certa é a da parede
            if usos[k].iter().any(|id| cl.parede.contains(id)) {
                return Err(ErroPuxar::ParedeInterna);
            }
            return Err(ErroPuxar::Sobreposto);
        }
    }

    Ok(Puxado {
        face: topo_final.filter(|id| modelo.faces.contains_key(id)),
        mudou: true,
    })
}

/// Curva e suavização do prisma (B4). Antes de juntar vértices (B5):
/// - a aresta de cima de cada lado de curva da base ganha uma curva nova, uma por curva da base (contorno e furos);
/// - os lados novos que vêm de curva ficam suaves (`soften_smooth`);
/// - a vertical nova que continua uma aresta antiga alinhada (que chega no mesmo vértice da base) herda `soft`, `hidden`,
///   `seam` e `curve` dela; assim, puxar 10 vezes 10 mm dá o mesmo que 100 mm.
fn atributos_do_prisma(
    modelo: &mut Model,
    base_ids: &[Vec<Id>],
    base_chaves: &BTreeSet<(Id, Id)>,
    pares_do_topo: &BTreeSet<(Id, Id)>,
    topo: &[Vec<DVec3>],
    n: DVec3,
    arestas_vertice_antes: &[(Id, Edge)],
) {
    let alinhada = |modelo: &Model, a: Id, b: Id| {
        (modelo.p(a) - modelo.p(b)).normalize_or_zero().dot(n).abs() > 1.0 - 1e-9
    };
    // a curva de cada aresta da base (pelo seu par de vértices)
    let mut curva_da_base: HashMap<(Id, Id), Id> = HashMap::new();
    for e in modelo.edges.values() {
        let k = chave(e.a, e.b);
        if let (true, Some(c)) = (base_chaves.contains(&k), e.curve) {
            curva_da_base.insert(k, c);
        }
    }
    // cada lado do topo (de tl[i] a tl[i+1]) e a curva da base que ele continua
    let mut lados_de_curva: Vec<(DVec3, DVec3, Id)> = Vec::new();
    for (ids, pts) in base_ids.iter().zip(topo) {
        let m_ = ids.len();
        for i in 0..m_ {
            let k = chave(ids[i], ids[(i + 1) % m_]);
            if let Some(&c) = curva_da_base.get(&k) {
                lados_de_curva.push((pts[i], pts[(i + 1) % m_], c));
            }
        }
    }
    if !lados_de_curva.is_empty() {
        // as arestas do topo sobre cada lado de curva: uma curva nova por curva da base
        let mut curva_nova: BTreeMap<Id, Id> = BTreeMap::new();
        let mut com_curva: Vec<(Id, Id)> = Vec::new();
        let id_da_chave: HashMap<(Id, Id), Id> = modelo
            .edges
            .iter()
            .filter(|(_, e)| pares_do_topo.contains(&chave(e.a, e.b)))
            .map(|(id, e)| (chave(e.a, e.b), *id))
            .collect();
        for &(a, b) in pares_do_topo {
            let Some(&id) = id_da_chave.get(&(a, b)) else {
                continue;
            };
            let (pa, pb) = (modelo.p(a), modelo.p(b));
            let meio = (pa + pb) * 0.5;
            let lado = lados_de_curva.iter().find(|(x, y, _)| {
                distancia_ao_segmento(pa, *x, *y) <= TOLERANCIA_M
                    && distancia_ao_segmento(pb, *x, *y) <= TOLERANCIA_M
                    && distancia_ao_segmento(meio, *x, *y) <= TOLERANCIA_M
            });
            if let Some((_, _, c)) = lado {
                let nova = *curva_nova.entry(*c).or_insert_with(|| {
                    let x = modelo.next_id.saturating_add(1);
                    modelo.next_id = x;
                    x
                });
                if let Some(e) = modelo.edges.get_mut(&id) {
                    e.curve = Some(nova);
                }
                com_curva.push((a, b));
            }
        }
        // os lados novos que vêm de curva: suaves
        let mut lados: BTreeSet<Id> = BTreeSet::new();
        if !com_curva.is_empty() {
            let ids: BTreeSet<Id> = modelo.faces.keys().copied().collect();
            let usos = usos_de_aresta(modelo, &ids);
            for (a, b) in &com_curva {
                lados.extend(usos.get(&chave(*a, *b)).into_iter().flatten().copied());
            }
        }
        let lados: Vec<Id> = lados.into_iter().collect();
        modelo.soften_smooth(&lados);
    }
    // a vertical nova que continua uma aresta antiga alinhada herda o que ela tem
    let mut incidentes: HashMap<Id, Vec<Id>> = HashMap::new();
    for (id, e) in &modelo.edges {
        incidentes.entry(e.a).or_default().push(*id);
        incidentes.entry(e.b).or_default().push(*id);
    }
    for v in base_ids.iter().flatten().copied().collect::<BTreeSet<Id>>() {
        let antigas_do_vertice: Vec<&Edge> = arestas_vertice_antes
            .iter()
            .filter(|(w, e)| *w == v && !base_chaves.contains(&chave(e.a, e.b)))
            .map(|(_, e)| e)
            .filter(|e| alinhada(modelo, e.a, e.b))
            .collect();
        if antigas_do_vertice.is_empty() {
            continue;
        }
        let soft = antigas_do_vertice.iter().any(|e| e.soft);
        let hidden = antigas_do_vertice.iter().any(|e| e.hidden);
        let seam = antigas_do_vertice.iter().any(|e| e.seam);
        let curve = antigas_do_vertice.iter().find_map(|e| e.curve);
        let ja_existiam: BTreeSet<(Id, Id)> = arestas_vertice_antes
            .iter()
            .filter(|(w, _)| *w == v)
            .map(|(_, e)| chave(e.a, e.b))
            .collect();
        let novas: Vec<Id> = incidentes
            .get(&v)
            .map(|ids| ids.as_slice())
            .unwrap_or_default()
            .iter()
            .filter(|id| {
                let e = &modelo.edges[*id];
                let k = chave(e.a, e.b);
                !ja_existiam.contains(&k) && !base_chaves.contains(&k) && alinhada(modelo, e.a, e.b)
            })
            .copied()
            .collect();
        for id in novas {
            if let Some(e) = modelo.edges.get_mut(&id) {
                e.soft |= soft;
                e.hidden |= hidden;
                e.seam |= seam;
                if e.curve.is_none() {
                    e.curve = curve;
                }
            }
        }
    }
}

/// O topo do prisma (D1): as faces desta operação que estão no plano do topo, com o sentido dele, são os pedaços do topo.
/// O maior (por área; empate, o menor id) passa a ter o id da face puxada. Devolve esse id, ou `None` se não há topo.
fn levar_id_do_topo(
    modelo: &mut Model,
    mudou: &mut Mudancas,
    face: Id,
    ponto_do_topo: DVec3,
    n: DVec3,
    sentido_do_topo: DVec3,
) -> Result<Option<Id>, ErroPuxar> {
    let candidatas: BTreeSet<Id> = mudou
        .topo
        .iter()
        .copied()
        .filter(|id| modelo.faces.contains_key(id))
        .collect();
    let no_topo = |modelo: &Model, id: &Id| {
        let f = &modelo.faces[id];
        let normal = modelo.normal(*id);
        let folga = celulas::folga_do_plano(modelo, *id);
        normal.dot(sentido_do_topo) > 0.5
            && f.loops()
                .flatten()
                .all(|v| (modelo.p(*v) - ponto_do_topo).dot(n).abs() < folga)
    };
    let maior = candidatas
        .iter()
        .filter(|id| no_topo(modelo, id))
        .max_by(|a, b| {
            area_da_face(modelo, **a)
                .total_cmp(&area_da_face(modelo, **b))
                .then(b.cmp(a))
        })
        .copied();
    let Some(maior) = maior else {
        return Ok(None);
    };
    if maior != face {
        // a face puxada pode ter sido reusada por um pedaço que não é o topo: esse pedaço troca de id
        if let Some(outra) = modelo.faces.remove(&face) {
            let nid = proximo_id(modelo)?;
            modelo.faces.insert(nid, outra);
            if mudou.novas.remove(&face) {
                mudou.novas.insert(nid);
            }
            if mudou.tocadas.remove(&face) {
                mudou.tocadas.insert(nid);
            }
        }
        if let Some(peca) = modelo.faces.remove(&maior) {
            modelo.faces.insert(face, peca);
        }
        if mudou.novas.remove(&maior) {
            mudou.novas.insert(face);
        }
        if mudou.tocadas.remove(&maior) {
            mudou.tocadas.insert(face);
        }
    }
    Ok(Some(face))
}

/// O molde de uma face lateral do prisma: o material é o da face coplanar vizinha pela aresta da base (se há), senão o
/// da face puxada.
#[allow(clippy::too_many_arguments)]
fn molde_do_lado(
    modelo: &Model,
    face: Id,
    f: &Face,
    grupo: Option<Id>,
    usos: &HashMap<(Id, Id), Vec<Id>>,
    a: Id,
    b: Id,
    nl: DVec3,
) -> Face {
    let vizinha = usos
        .get(&chave(a, b))
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|id| *id != face)
        .filter(|id| modelo.faces[id].group == grupo)
        .find(|id| {
            let g = &modelo.faces[id];
            let n_g = modelo.normal(*id);
            n_g.dot(nl).abs() > 1.0 - 1e-9
                && (modelo.p(a) - modelo.p(g.outer[0])).dot(n_g).abs() < FOLGA_LATERAL_M
        });
    let material = match vizinha {
        Some(id) => modelo.faces[&id].material.clone(),
        None => f.material.clone(),
    };
    Face {
        outer: Vec::new(),
        holes: Vec::new(),
        material,
        group: grupo,
        hidden: f.hidden,
        ..Default::default()
    }
}

/// Está o ponto `q` (no plano do prisma, com a base de `pl`) dentro da região (contorno, sem os furos)?
fn dentro_da_regiao(r: &Regiao, q: DVec3, pl: &celulas::Plano) -> bool {
    let (u, v) = geom::basis(pl.n);
    let em2d = |p: DVec3| DVec2::new((p - pl.p0).dot(u), (p - pl.p0).dot(v));
    let qq = em2d(q);
    let contorno: Vec<DVec2> = r.contorno.iter().map(|p| em2d(*p)).collect();
    geom::inside(qq, &contorno)
        && !r.furos.iter().any(|h| {
            let h2: Vec<DVec2> = h.iter().map(|p| em2d(*p)).collect();
            geom::inside(qq, &h2)
        })
}

/// Faz as células de um plano do prisma: cada célula coberta pela região dele tem o que B1 manda (borda sai, nada
/// nasce, folha dá lugar ao prisma); célula sem região fica com o dono como está.
fn refazer_no_plano(
    modelo: &mut Model,
    grupo: Option<Id>,
    pr: &PlanoPrisma,
    arestas: &[celulas::ArestaNoEspaco],
    info: &mut Vec<(Id, DVec3, Vec<DVec3>)>,
    folha: &mut BTreeSet<Id>,
    mudou: &mut Mudancas,
) -> Result<(), ErroPuxar> {
    let pl = &pr.plano;
    let cels = celulas::celulas_do_plano(arestas, pl);
    // as faces do grupo, com normal e pontos (`info`, calculados uma vez por operação): sem varrer o modelo inteiro
    let velhas: Vec<Id> = info
        .iter()
        .filter(|(id, _, _)| modelo.faces.contains_key(id))
        .filter(|(_, n, pts)| {
            n.dot(pl.n).abs() > 0.5 && pts.iter().all(|q| (*q - pl.p0).dot(pl.n).abs() < pl.folga)
        })
        .map(|(id, _, _)| *id)
        .collect();
    let mut decisoes: Vec<CelulaPuxada> = Vec::new();
    for c in &cels {
        let furos: Vec<Vec<DVec3>> = c.furos.iter().map(|h| modelo.pts(h)).collect();
        let tris = geom::triangulate(&modelo.pts(&c.fora), &furos, pl.n);
        let Some(amostra) = ponto_de_partida(&tris) else {
            continue;
        };
        let regiao = pr
            .regioes
            .iter()
            .position(|r| dentro_da_regiao(r, amostra, pl));
        // D2: duas faces antigas de borda cobrindo a mesma célula são faces sobrepostas: a operação não é feita
        let donos: Vec<Id> = velhas
            .iter()
            .copied()
            .filter(|id| modelo.contains(*id, amostra))
            .collect();
        if donos.len() >= 2 {
            return Err(ErroPuxar::Sobreposto);
        }
        let dono = donos.first().copied();
        if regiao.is_none() && dono.is_none() {
            continue;
        }
        decisoes.push(CelulaPuxada {
            fora: c.fora.clone(),
            furos: c.furos.clone(),
            regiao,
            dono,
        });
    }

    // células sem dono que a região cobre: nascem
    for c in decisoes.iter().filter(|c| c.dono.is_none()) {
        let r = &pr.regioes[c.regiao.expect("sem dono, a célula tem região")];
        nascer(modelo, grupo, &c.fora, &c.furos, r, mudou)?;
    }

    // células com dono: o dono sai (se algo mudou nele), e as peças dele voltam conforme B1
    let mut por_dono: BTreeMap<Id, Vec<&CelulaPuxada>> = BTreeMap::new();
    for c in &decisoes {
        if let Some(o) = c.dono {
            por_dono.entry(o).or_default().push(c);
        }
    }
    for (o, pecas_do_dono) in por_dono {
        let antiga = modelo.faces[&o].clone();
        let normal_o = modelo.normal(o);
        let so_dono = pecas_do_dono.iter().all(|c| c.regiao.is_none());
        if so_dono && pecas_do_dono.len() == 1 && mesmo_contorno(&antiga, pecas_do_dono[0]) {
            continue;
        }
        // a face vai ser refeita: se era folha, os pedaços que sobrarem continuam folha (B2)
        let era_folha = folha.remove(&o);
        for l in antiga.loops() {
            mudou.chaves.extend(pairs(l).map(|(a, b)| chave(a, b)));
        }
        modelo.faces.remove(&o);
        let mut sem_regiao: Vec<&CelulaPuxada> = pecas_do_dono
            .iter()
            .copied()
            .filter(|c| c.regiao.is_none())
            .collect();
        sem_regiao.sort_by(|a, b| {
            area_da_celula(modelo, b)
                .total_cmp(&area_da_celula(modelo, a))
                .then(a.fora.cmp(&b.fora))
        });
        for (i, c) in sem_regiao.iter().enumerate() {
            let id = if i == 0 { o } else { proximo_id(modelo)? };
            let (outer, holes) = orientada(modelo, c.fora.clone(), c.furos.clone(), normal_o);
            let fc = Face {
                outer,
                holes,
                material: antiga.material.clone(),
                group: grupo,
                hidden: antiga.hidden,
                tex: antiga.tex.clone(),
                ..Default::default()
            };
            modelo.faces.insert(id, fc);
            mudou.tocadas.insert(id);
            if i > 0 {
                info.push((id, normal_o, modelo.pts(&c.fora)));
            }
            if era_folha {
                folha.insert(id);
            }
        }
        if era_folha {
            for c in pecas_do_dono.iter().filter(|c| c.regiao.is_some()) {
                let r = &pr.regioes[c.regiao.expect("tem região")];
                nascer(modelo, grupo, &c.fora, &c.furos, r, mudou)?;
            }
        }
    }
    Ok(())
}

/// A célula é a mesma face antiga (mesmo contorno e mesmos furos)?
fn mesmo_contorno(antiga: &Face, c: &CelulaPuxada) -> bool {
    let conj = |l: &[Id]| l.iter().copied().collect::<BTreeSet<Id>>();
    conj(&antiga.outer) == conj(&c.fora)
        && antiga
            .holes
            .iter()
            .map(|h| conj(h))
            .collect::<BTreeSet<_>>()
            == c.furos.iter().map(|h| conj(h)).collect::<BTreeSet<_>>()
}

fn area_da_celula(modelo: &Model, c: &CelulaPuxada) -> f64 {
    geom::area(&modelo.pts(&c.fora))
        - c.furos
            .iter()
            .map(|h| geom::area(&modelo.pts(h)))
            .sum::<f64>()
}

/// Orienta o contorno e os furos para o sentido `normal` (o contorno anti-horário sobre a normal, e os furos com o
/// sentido contrário, como o núcleo guarda).
fn orientada(
    modelo: &Model,
    outer: Vec<Id>,
    holes: Vec<Vec<Id>>,
    normal: DVec3,
) -> (Vec<Id>, Vec<Vec<Id>>) {
    if geom::newell_raw(&modelo.pts(&outer)).dot(normal) < 0.0 {
        let mut o = outer;
        o.reverse();
        let hs = holes
            .into_iter()
            .map(|mut h| {
                h.reverse();
                h
            })
            .collect();
        (o, hs)
    } else {
        (outer, holes)
    }
}

/// Distância de `p` ao segmento `a`-`b`.
fn distancia_ao_segmento(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-300)).clamp(0.0, 1.0);
    (a + ab * t).distance(p)
}

/// Tira as arestas das `candidatas` que não têm mais nenhuma face (B5). Uma aresta que está sobre uma linha solta que já
/// existia antes (`soltas`, B3) fica: é pedaço dela, partido pela operação, ainda que esteja fora do prisma.
fn tirar_arestas_sem_face(
    modelo: &mut Model,
    grupo: Option<Id>,
    candidatas: &BTreeSet<(Id, Id)>,
    soltas: &[(DVec3, DVec3)],
) {
    let usos = usos_de_todas(modelo, grupo);
    let sem_face: BTreeSet<(Id, Id)> = candidatas
        .iter()
        .filter(|k| usos.get(*k).is_none_or(|l| l.is_empty()))
        .copied()
        .collect();
    if sem_face.is_empty() {
        return;
    }
    let ids: Vec<Id> = modelo
        .edges
        .iter()
        .filter(|(_, e)| sem_face.contains(&chave(e.a, e.b)))
        .filter(|(_, e)| {
            let (pa, pb) = (modelo.p(e.a), modelo.p(e.b));
            !soltas.iter().any(|(sa, sb)| {
                distancia_ao_segmento(pa, *sa, *sb) <= TOLERANCIA_M
                    && distancia_ao_segmento(pb, *sa, *sb) <= TOLERANCIA_M
            })
        })
        .map(|(id, _)| *id)
        .collect();
    for id in ids {
        modelo.edges.remove(&id);
    }
}

/// O limite em milímetros para a mensagem: sem o ruído de ponto flutuante (1 nm) e truncado em milésimo de milímetro, para
/// que o número dito nunca passe do que cabe.
fn mm_do_limite(metros: f64) -> f64 {
    // em nanômetros inteiros: truncar 2,03 mm em ponto flutuante daria 2,029
    ((metros * 1e9).round() / 1e3).floor() / 1e3
}

/// Se o plano (com a sua folga) passa por alguma parte da caixa de `lo` a `hi`: os cantos da caixa de um lado e do
/// outro dele.
fn plano_passa_na_caixa(pl: &celulas::Plano, lo: DVec3, hi: DVec3) -> bool {
    let (mut dmin, mut dmax) = (f64::MAX, f64::MIN);
    for i in 0..8 {
        let canto = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let d = (canto - pl.p0).dot(pl.n);
        dmin = dmin.min(d);
        dmax = dmax.max(d);
    }
    dmin <= pl.folga && dmax >= -pl.folga
}

/// Uma face nova de uma região do prisma: id novo, sentido e molde da região.
fn nascer(
    modelo: &mut Model,
    grupo: Option<Id>,
    fora: &[Id],
    furos: &[Vec<Id>],
    r: &Regiao,
    mudou: &mut Mudancas,
) -> Result<(), ErroPuxar> {
    let id = proximo_id(modelo)?;
    let (outer, holes) = orientada(modelo, fora.to_vec(), furos.to_vec(), r.normal);
    modelo.faces.insert(
        id,
        Face {
            outer,
            holes,
            material: r.molde.material.clone(),
            group: grupo,
            hidden: r.molde.hidden,
            tex: r.molde.tex.clone(),
            ..Default::default()
        },
    );
    mudou.novas.insert(id);
    mudou.tocadas.insert(id);
    Ok(())
}

/// A união de duas faces coplanares pelo contorno: as arestas que as duas têm em comum (com sentidos contrários) saem, e
/// o que sobra tem de ser um laço só e simples. `None` se não é (dois laços, ou um vértice que repete): nada se funde.
/// Devolve o laço e as chaves das arestas que saíram.
/// Um laço de contorno e as arestas (chaves) que a união tirou.
type Laco = (Vec<Id>, Vec<(Id, Id)>);

fn unir_contornos(c1: &[Id], c2: &[Id]) -> Option<Laco> {
    let d1: Vec<(Id, Id)> = pairs(c1).collect();
    let d2: Vec<(Id, Id)> = pairs(c2).collect();
    let s1: BTreeSet<(Id, Id)> = d1.iter().copied().collect();
    let s2: BTreeSet<(Id, Id)> = d2.iter().copied().collect();
    let mut comum: Vec<(Id, Id)> = Vec::new();
    let mut restante: Vec<(Id, Id)> = Vec::new();
    for &(a, b) in &d1 {
        if s2.contains(&(b, a)) {
            comum.push(chave(a, b));
        } else {
            restante.push((a, b));
        }
    }
    for &(a, b) in &d2 {
        if !s1.contains(&(b, a)) {
            restante.push((a, b));
        }
    }
    if restante.is_empty() {
        return None;
    }
    let mut proximo: BTreeMap<Id, Id> = BTreeMap::new();
    for &(a, b) in &restante {
        if proximo.insert(a, b).is_some() {
            return None;
        }
    }
    let inicio = restante[0].0;
    let mut laco = vec![inicio];
    let mut atual = *proximo.get(&inicio)?;
    while atual != inicio {
        laco.push(atual);
        if laco.len() > restante.len() {
            return None;
        }
        atual = *proximo.get(&atual)?;
    }
    if laco.len() != restante.len() {
        return None;
    }
    Some((laco, comum))
}

/// Dois laços com os mesmos vértices (o mesmo contorno, no sentido que for).
fn mesmo_laco(a: &[Id], b: &[Id]) -> bool {
    a.len() == b.len() && a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
}

/// A área de uma face (contorno menos furos), pelo núcleo.
fn area_da_face(modelo: &Model, id: Id) -> f64 {
    let f = &modelo.faces[&id];
    geom::area(&modelo.pts(&f.outer))
        - f.holes
            .iter()
            .map(|h| geom::area(&modelo.pts(h)))
            .sum::<f64>()
}

/// Funde as faces coplanares do mesmo lado e material que dividem uma aresta, quando pelo menos uma é nova (B5). A
/// aresta vertical entre dois lados novos não sai se, no vértice da base, chega uma divisória antiga desse plano.
#[allow(clippy::too_many_arguments)]
fn fundir(
    modelo: &mut Model,
    grupo: Option<Id>,
    mudou: &mut Mudancas,
    antigas: &BTreeSet<Id>,
    arestas_antes: &BTreeSet<Id>,
    base_chaves: &BTreeSet<(Id, Id)>,
    prisma: &BTreeSet<(Id, Id)>,
    soltas: &[(DVec3, DVec3)],
    plano: (DVec3, DVec3),
) -> Result<(), ErroPuxar> {
    let (p0, n) = plano;
    // R4: os usos do grupo são montados uma vez e mantidos a cada junção (antes, o grupo inteiro era varrido de novo a
    // cada junção); o índice de arestas por par de vértices troca a varredura de `modelo.edges` a cada junção.
    let mut usos = usos_de_todas(modelo, grupo);
    let mut arestas_id: HashMap<(Id, Id), Vec<Id>> = HashMap::new();
    for (id, e) in &modelo.edges {
        arestas_id.entry(chave(e.a, e.b)).or_default().push(*id);
    }
    loop {
        debug_assert!(
            usos == usos_de_todas(modelo, grupo),
            "os usos mantidos na junção diferem da conta do grupo"
        );
        // B1: só junta por aresta do prisma (contorno da face puxada, ou lado novo). Uma divisória antiga, que não é do
        // prisma, fica, mesmo que as duas faces dela sejam novas.
        let mut chaves: Vec<(u8, (Id, Id))> = prisma
            .iter()
            .filter(|k| usos.contains_key(k))
            .map(|k| (if base_chaves.contains(k) { 0 } else { 1 }, *k))
            .collect();
        chaves.sort();
        let mut feito = false;
        for (_, k) in chaves {
            let lista = &usos[&k];
            let &[f1, f2] = lista.as_slice() else {
                continue;
            };
            let tocada_na_operacao = mudou.tocadas.contains(&f1) || mudou.tocadas.contains(&f2);
            if f1 == f2
                || !(mudou.novas.contains(&f1)
                    || mudou.novas.contains(&f2)
                    || (tocada_na_operacao && mudou.chaves.contains(&k)))
            {
                continue;
            }
            let (a1, a2) = (&modelo.faces[&f1], &modelo.faces[&f2]);
            if a1.group != grupo || a2.group != grupo || a1.material != a2.material {
                continue;
            }
            let (n1, n2) = (modelo.normal(f1), modelo.normal(f2));
            if n1.dot(n2) <= 1.0 - 1e-9 {
                continue;
            }
            if (modelo.p(a2.outer[0]) - modelo.p(a1.outer[0]))
                .dot(n1)
                .abs()
                > FOLGA_LATERAL_M.max(celulas::folga_do_plano(modelo, f1))
            {
                continue;
            }
            if mudou.novas.contains(&f1) && mudou.novas.contains(&f2) {
                let (a, b) = k;
                let vertical =
                    (modelo.p(b) - modelo.p(a)).normalize_or_zero().dot(n).abs() > 1.0 - 1e-9;
                if vertical {
                    let v = if (modelo.p(a) - p0).dot(n) <= (modelo.p(b) - p0).dot(n) {
                        a
                    } else {
                        b
                    };
                    let plano_p = modelo.p(a1.outer[0]);
                    // B3: a divisória que chega em `v` protege a aresta; uma linha solta que já existia também conta,
                    // e a própria aresta k conta se ela é pedaço de uma linha solta (o prisma passa por cima dela)
                    let sobre_solta = |a: Id, b: Id| {
                        let (pa, pb) = (modelo.p(a), modelo.p(b));
                        soltas.iter().any(|(sa, sb)| {
                            distancia_ao_segmento(pa, *sa, *sb) <= TOLERANCIA_M
                                && distancia_ao_segmento(pb, *sa, *sb) <= TOLERANCIA_M
                        })
                    };
                    let protegida = sobre_solta(k.0, k.1)
                        || modelo.edges.iter().any(|(g_id, g)| {
                            let kg = chave(g.a, g.b);
                            (g.a == v || g.b == v)
                                && kg != k
                                && !base_chaves.contains(&kg)
                                && (arestas_antes.contains(g_id) || sobre_solta(g.a, g.b))
                                && [g.a, g.b].iter().all(|x| {
                                    (modelo.p(*x) - plano_p).dot(n1).abs() < FOLGA_LATERAL_M
                                })
                        });
                    if protegida {
                        continue;
                    }
                }
            }
            // D8: a face com furo fecha pelo furo quando a outra tem exatamente o laço dele (o ressalto nivelado):
            // a aresta do furo é a comum, e o furo some. Sem furo fechado, a união pelo contorno, e só com a aresta
            // do contorno dos dois quando há furo (como antes).
            let furo_de_1 = a1.holes.iter().position(|h| mesmo_laco(h, &a2.outer));
            let furo_de_2 = a2.holes.iter().position(|h| mesmo_laco(h, &a1.outer));
            let pelo_furo = furo_de_1.is_some() || furo_de_2.is_some();
            if !pelo_furo && (!a1.holes.is_empty() || !a2.holes.is_empty()) {
                let no_contorno = |c: &[Id]| pairs(c).any(|(x, y)| chave(x, y) == k);
                if !no_contorno(&a1.outer) || !no_contorno(&a2.outer) {
                    continue;
                }
            }
            // o contorno do resultado e as arestas comuns: pelo furo, é o laço do furo; senão, a união pelo contorno
            let (contorno, comum): (Vec<Id>, Vec<(Id, Id)>) = if pelo_furo {
                let laco = match furo_de_1 {
                    Some(i) => a1.holes[i].clone(),
                    None => a2.holes[furo_de_2.unwrap_or(0)].clone(),
                };
                let outer = if furo_de_1.is_some() {
                    a1.outer.clone()
                } else {
                    a2.outer.clone()
                };
                (outer, pairs(&laco).map(|(x, y)| chave(x, y)).collect())
            } else {
                let Some((contorno, comum)) = unir_contornos(&a1.outer, &a2.outer) else {
                    continue;
                };
                (contorno, comum)
            };
            // B1: toda aresta comum às duas faces tem de ser do prisma e ter exatamente 2 usos (contando folhas)
            let tudo_do_prisma = comum
                .iter()
                .all(|c| prisma.contains(c) && usos.get(c).is_some_and(|l| l.len() == 2));
            if !tudo_do_prisma {
                continue;
            }
            // o id que fica: o da face que já existia antes; entre duas antigas (ou duas novas), a de maior área (D8/B5)
            let (manter, sair) = {
                let velha = |x: &Id| antigas.contains(x);
                let (m1, m2) = (velha(&f1), velha(&f2));
                if m1 != m2 {
                    if m1 { (f1, f2) } else { (f2, f1) }
                } else {
                    let (a_1, a_2) = (area_da_face(modelo, f1), area_da_face(modelo, f2));
                    if a_1 > a_2 || (a_1 == a_2 && f1 < f2) {
                        (f1, f2)
                    } else {
                        (f2, f1)
                    }
                }
            };
            // os furos do resultado: os da que tinha o furo (sem o que a outra tampa) e os da outra
            let holes: Vec<Vec<Id>> = match (pelo_furo, furo_de_1, furo_de_2) {
                (true, Some(i), _) => {
                    let mut h = a1.holes.clone();
                    h.remove(i);
                    h.extend(a2.holes.clone());
                    h
                }
                (true, None, Some(i)) => {
                    let mut h = a2.holes.clone();
                    h.remove(i);
                    h.extend(a1.holes.clone());
                    h
                }
                _ => {
                    let mut h: Vec<Vec<Id>> = modelo.faces[&manter].holes.clone();
                    h.extend(modelo.faces[&sair].holes.clone());
                    h
                }
            };
            let sair_chaves: Vec<(Id, Id)> = modelo.faces[&sair]
                .loops()
                .flat_map(|l| pairs(l).map(|(x, y)| chave(x, y)).collect::<Vec<_>>())
                .collect();
            if let Some(fm) = modelo.faces.get_mut(&manter) {
                fm.outer = contorno;
                fm.holes = holes;
            }
            modelo.faces.remove(&sair);
            for c in &comum {
                for id in arestas_id.remove(c).unwrap_or_default() {
                    modelo.edges.remove(&id);
                }
                usos.remove(c);
            }
            // as arestas de `sair` que sobram passam a ser de `manter` (a lista de usos continua em ordem de face)
            for c in &sair_chaves {
                if let Some(lista) = usos.get_mut(c) {
                    for x in lista.iter_mut().filter(|x| **x == sair) {
                        *x = manter;
                    }
                    lista.sort();
                }
            }
            mudou.novas.remove(&sair);
            mudou.tocadas.remove(&sair);
            if mudou.topo.remove(&sair) {
                mudou.topo.insert(manter);
            }
            if !antigas.contains(&manter) {
                mudou.novas.insert(manter);
            } else {
                mudou.novas.remove(&manter);
            }
            mudou.tocadas.insert(manter);
            feito = true;
            break;
        }
        if !feito {
            return Ok(());
        }
    }
}

/// Tira os vértices que ficaram no meio de uma reta com só duas arestas, de mesmos atributos: as duas viram uma (B5).
/// Só em vértices de face (com laço), para não mexer em linha solta.
pub(crate) fn retirar_retos(modelo: &mut Model, grupo: Option<Id>, candidatos: &BTreeSet<Id>) {
    // incidência das arestas e das faces do grupo, uma vez; cada retirada a mantém (sem refazer o modelo inteiro a cada
    // vértice tirado: com um círculo de 360 lados isso era quadrático)
    let mut incid: HashMap<Id, Vec<Id>> = HashMap::new();
    for (id, e) in &modelo.edges {
        incid.entry(e.a).or_default().push(*id);
        incid.entry(e.b).or_default().push(*id);
    }
    let mut faces_de: HashMap<Id, Vec<Id>> = HashMap::new();
    for (fid, f) in modelo.faces.iter().filter(|(_, f)| f.group == grupo) {
        for l in f.loops() {
            for v in l {
                let lista = faces_de.entry(*v).or_default();
                if lista.last() != Some(fid) {
                    lista.push(*fid);
                }
            }
        }
    }
    // a passada repete enquanto alguma retirada, porque ela pode deixar outro vértice reto
    loop {
        let mut feito = false;
        for &v in candidatos {
            if !modelo.vertices.contains_key(&v) {
                continue;
            }
            let incidentes: Vec<Id> = incid.get(&v).cloned().unwrap_or_default();
            let &[e1, e2] = incidentes.as_slice() else {
                continue;
            };
            let (ea, eb) = (modelo.edges[&e1].clone(), modelo.edges[&e2].clone());
            let p = if ea.a == v { ea.b } else { ea.a };
            let q = if eb.a == v { eb.b } else { eb.a };
            if p == q {
                continue;
            }
            let (dp, dq) = (modelo.p(p) - modelo.p(v), modelo.p(q) - modelo.p(v));
            if dp.normalize_or_zero().dot(dq.normalize_or_zero()) > -1.0 + 1e-9 {
                continue;
            }
            if (ea.soft, ea.hidden, ea.seam, ea.curve, ea.group)
                != (eb.soft, eb.hidden, eb.seam, eb.curve, eb.group)
            {
                continue;
            }
            let usa: Vec<Id> = faces_de.get(&v).cloned().unwrap_or_default();
            if usa.is_empty() {
                continue;
            }
            let reto = usa.iter().all(|fid| {
                modelo.faces[fid].loops().all(|l| {
                    let k = l.len();
                    (0..k).filter(|&i| l[i] == v).all(|i| {
                        let (x, y) = (l[(i + k - 1) % k], l[(i + 1) % k]);
                        (x == p && y == q) || (x == q && y == p)
                    })
                })
            });
            if !reto {
                continue;
            }
            for fid in &usa {
                if let Some(fc) = modelo.faces.get_mut(fid) {
                    for l in std::iter::once(&mut fc.outer).chain(fc.holes.iter_mut()) {
                        l.retain(|x| *x != v);
                    }
                }
            }
            if let Some(e) = modelo.edges.get_mut(&e1) {
                e.a = p;
                e.b = q;
            }
            modelo.edges.remove(&e2);
            modelo.vertices.remove(&v);
            // e1 passa a ligar p e q: q troca e2 por e1 na incidência
            incid.remove(&v);
            if let Some(lista) = incid.get_mut(&q) {
                for x in lista.iter_mut().filter(|x| **x == e2) {
                    *x = e1;
                }
            }
            faces_de.remove(&v);
            feito = true;
        }
        if !feito {
            return;
        }
    }
}

#[cfg(test)]
mod testes_de_classificacao {
    //! B2: remendos, folha, borda, peças e paridade. Cada caso monta o modelo com as mesmas peças do modelo livre.
    use super::*;
    use crate::alvos::AlvoRef;
    use crate::desenho;
    use glam::DVec3 as V;
    use sketchcraft::csg;

    fn p(x: f64, y: f64, z: f64) -> V {
        V::new(x, y, z)
    }

    fn rect(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<V> {
        vec![
            p(x, y, z),
            p(x + w, y, z),
            p(x + w, y + h, z),
            p(x, y + h, z),
        ]
    }

    /// Uma caixa de 0,6 x 0,56 x 0,72 m no grupo `g` (ou no solto, se `g` é `None`).
    fn caixa(m: &mut ModeloLivre) -> Id {
        let polys = csg::prism(&rect(0.0, 0.0, 0.6, 0.56, 0.0), p(0.0, 0.0, 0.72), None);
        m.operar(None, |m| csg::to_group(m, &polys, "c"))
            .expect("a caixa entra")
    }

    fn faces_do_grupo(m: &ModeloLivre, g: Option<Id>) -> BTreeSet<Id> {
        m.modelo()
            .faces
            .iter()
            .filter(|(_, f)| f.group == g)
            .map(|(id, _)| *id)
            .collect()
    }

    fn face_com_centro(m: &ModeloLivre, c: V) -> Id {
        *m.modelo()
            .faces
            .keys()
            .min_by(|a, b| {
                m.modelo()
                    .center(**a)
                    .distance(c)
                    .total_cmp(&m.modelo().center(**b).distance(c))
            })
            .expect("uma face")
    }

    #[test]
    fn caixa_inteira_e_so_borda() {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        let faces = faces_do_grupo(&m, Some(g));
        assert_eq!(faces.len(), 6);
        let topo = face_com_centro(&m, p(0.3, 0.28, 0.72));
        let partida = ponto_de_partida(&triangulos_da_face(m.modelo(), topo)).expect("ponto");
        let cl = classificar(m.modelo(), Some(g), topo, partida).expect("classifica");
        assert_eq!(cl.borda, faces, "todas as faces da caixa são de borda");
        assert!(cl.folha.is_empty());
        assert!(cl.parede.is_empty());
    }

    #[test]
    fn retangulo_solto_e_folha() {
        let mut m = ModeloLivre::novo();
        let cantos = [
            p(0.0, 0.0, 0.0),
            p(0.6, 0.0, 0.0),
            p(0.6, 0.4, 0.0),
            p(0.0, 0.4, 0.0),
        ];
        desenho::desenhar_retangulo(&mut m, None, cantos, None).expect("retângulo");
        let id = face_com_centro(&m, p(0.3, 0.2, 0.0));
        let partida = ponto_de_partida(&triangulos_da_face(m.modelo(), id)).expect("ponto");
        let cl = classificar(m.modelo(), None, id, partida).expect("classifica");
        assert!(cl.borda.is_empty(), "o retângulo solto não tem borda");
        assert_eq!(cl.folha, BTreeSet::from([id]));
    }

    #[test]
    fn caixa_sem_tampo_e_folha_inteira() {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        let topo = face_com_centro(&m, p(0.3, 0.28, 0.72));
        desenho::apagar(&mut m, &[AlvoRef::Face(topo)], None).expect("apaga o tampo");
        let faces = faces_do_grupo(&m, Some(g));
        assert_eq!(faces.len(), 5);
        let parede = face_com_centro(&m, p(0.0, 0.28, 0.36));
        let partida = ponto_de_partida(&triangulos_da_face(m.modelo(), parede)).expect("ponto");
        let cl = classificar(m.modelo(), Some(g), parede, partida).expect("classifica");
        assert!(cl.borda.is_empty(), "a casca aberta é folha: {cl:?}");
        assert_eq!(cl.folha, faces);
    }

    #[test]
    fn anel_solto_com_miolo_e_folha_inteiro() {
        let mut m = ModeloLivre::novo();
        desenho::desenhar_retangulo(
            &mut m,
            None,
            [
                p(0.0, 0.0, 0.0),
                p(0.6, 0.0, 0.0),
                p(0.6, 0.6, 0.0),
                p(0.0, 0.6, 0.0),
            ],
            None,
        )
        .expect("externo");
        desenho::desenhar_retangulo(
            &mut m,
            None,
            [
                p(0.2, 0.2, 0.0),
                p(0.4, 0.2, 0.0),
                p(0.4, 0.4, 0.0),
                p(0.2, 0.4, 0.0),
            ],
            None,
        )
        .expect("miolo");
        let faces = faces_do_grupo(&m, None);
        assert_eq!(faces.len(), 2, "anel com furo e miolo");
        let anel = face_com_centro(&m, p(0.1, 0.1, 0.0));
        let partida = ponto_de_partida(&triangulos_da_face(m.modelo(), anel)).expect("ponto");
        let cl = classificar(m.modelo(), None, anel, partida).expect("classifica");
        assert!(cl.borda.is_empty(), "o anel solto é folha: {cl:?}");
        assert_eq!(cl.folha, faces);
    }

    #[test]
    fn topo_da_caixa_tem_material_so_do_lado_de_dentro() {
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        let topo = face_com_centro(&m, p(0.3, 0.28, 0.72));
        let tris_todas =
            triangulos_que_contam(m.modelo(), &classificar_de(&m, Some(g), topo), topo);
        let partida = ponto_de_partida(&triangulos_da_face(m.modelo(), topo)).expect("ponto");
        assert!(
            !lado_tem_material(&tris_todas, partida, p(0.0, 0.0, 1.0), 1.0),
            "acima do topo não há material"
        );
        assert!(
            lado_tem_material(&tris_todas, partida, p(0.0, 0.0, 1.0), -1.0),
            "abaixo do topo há material"
        );
    }

    #[test]
    fn retangulo_dentro_da_caixa_e_folha_com_material_dos_dois_lados() {
        // o retângulo entra no grupo da caixa: grupos diferentes não se enxergam, então só o grupo dele conta
        let mut m = ModeloLivre::novo();
        let g = caixa(&mut m);
        desenho::desenhar_retangulo(
            &mut m,
            Some(g),
            [
                p(0.1, 0.1, 0.36),
                p(0.5, 0.1, 0.36),
                p(0.5, 0.4, 0.36),
                p(0.1, 0.4, 0.36),
            ],
            None,
        )
        .expect("no meio");
        let meio = face_com_centro(&m, p(0.3, 0.25, 0.36));
        let tris = triangulos_da_face(m.modelo(), meio);
        let partida = ponto_de_partida(&tris).expect("ponto");
        let cl = classificar(m.modelo(), Some(g), meio, partida).expect("classifica");
        assert_eq!(
            cl.folha,
            BTreeSet::from([meio]),
            "o retângulo solto é folha"
        );
        let contam = triangulos_que_contam(m.modelo(), &cl, meio);
        assert!(
            lado_tem_material(&contam, partida, p(0.0, 0.0, 1.0), 1.0),
            "material acima"
        );
        assert!(
            lado_tem_material(&contam, partida, p(0.0, 0.0, 1.0), -1.0),
            "material abaixo"
        );
        assert_eq!(
            faces_do_grupo(&m, Some(g)).len(),
            7,
            "a caixa e o retângulo"
        );
    }

    /// A classificação de um grupo, com a face puxada e o seu ponto de partida (para os testes de paridade).
    fn classificar_de(m: &ModeloLivre, g: Option<Id>, puxada: Id) -> Classe {
        let partida = ponto_de_partida(&triangulos_da_face(m.modelo(), puxada)).expect("ponto");
        classificar(m.modelo(), g, puxada, partida).expect("classifica")
    }
}
