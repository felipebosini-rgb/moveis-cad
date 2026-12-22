//! Desenho e apagar no modelo livre (etapa 2B, parte A): linha, retângulo, círculo e apagar. Nada de tela aqui.
//!
//! Tudo em metros `f64`, no sistema do objeto. Cada operação é uma transação: passa por `ModeloLivre::operar`, que
//! confere o resultado, e um erro deixa o modelo como estava. Desenhar solto e apagar podem deixar o sólido aberto de
//! propósito, por isso não se usa `operar_mantendo_solido`.
//!
//! O grupo onde se desenha (`Contexto`, `None` é a geometria solta) é posto em `active_group` só durante a operação, e
//! o valor de antes volta ao fim (ver `operar_desenho`). `contexto_do_desenho` diz qual grupo usar para um par de
//! pontos.
//!
//! Por cima do que o núcleo faz sozinho (`draw_line`, `add_face`, `delete`), esta camada faz três coisas:
//! - a linha parte em todo vértice do grupo que cai no interior dela (sem isso, uma linha por cima de aresta colinear
//!   fica sobreposta), e, se a linha não fez face, a cadeia de arestas soltas que ela completa vira face quando as
//!   pontas caem no contorno externo de uma face coplanar (o núcleo só acha contorno de até 14 arestas);
//! - retângulo e círculo: cada canto vira vértice (`vertex_on`), vértice que já está ao longo de um lado entra no
//!   contorno, e aresta do grupo que cruza um lado parte no cruzamento (`cruzamento`, cópia de `topology.rs`);
//! - apagar: faces e instâncias primeiro, depois as arestas (com a curva inteira, a mesma `curve` no mesmo grupo);
//!   aresta que só uma face usa, num furo dela, fecha o furo e a face fica inteira.
//!
//! Lacunas aceitas (com teste que as fixa em `tests/desenho.rs`):
//! - contorno de mais de 14 arestas que passa por fora de uma face que já usa uma das arestas não fecha;
//! - linha que liga um furo ao contorno externo não parte a face;
//! - apagar a divisória deixa partidas as arestas da borda (o núcleo não as junta de volta).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f64::consts::TAU;
use std::fmt;
use std::time::Duration;

use anyhow::anyhow;
use glam::DVec3;
use sketchcraft::model::{Id, Model, pairs};

use crate::alvos::{AlvoRef, AlvosLivres};
use crate::seguro::{ErroLivre, ModeloLivre};

/// O grupo onde se desenha: o id do grupo, ou `None` para a geometria solta (fora de grupo).
pub type Contexto = Option<u32>;

/// Menor comprimento de linha ou de lado, em metros: 0,01 mm.
pub const MENOR_MEDIDA_M: f64 = 1e-5;

/// Tolerância para um vértice cair sobre um segmento, em metros (1 µm, a do núcleo para arestas).
const TOLERANCIA_PONTO: f64 = 1e-6;

/// Menor e maior número de lados de um círculo.
pub const LADOS_MINIMOS: usize = 3;
pub const LADOS_MAXIMOS: usize = 360;

/// Motivo pelo qual uma operação de desenho foi recusada. As frases são para quem usa: nenhuma leva a mensagem em
/// inglês do núcleo.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroDesenho {
    /// Linha ou lado menor que 0,01 mm.
    Curto,
    /// Apagar sem nenhuma aresta, face ou instância na lista (só vértices, ou lista vazia).
    NadaParaApagar,
    /// Uma medida que não serve (NaN, infinito, raio não positivo, lados fora de 3 a 360, normal zero).
    Medida(&'static str),
    /// O núcleo ou a porta recusou a alteração; o modelo continua como estava.
    Nucleo(ErroLivre),
}

impl fmt::Display for ErroDesenho {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDesenho::Curto => {
                write!(
                    f,
                    "a linha ou o lado tem menos de 0,01 mm; nada foi desenhado"
                )
            }
            ErroDesenho::NadaParaApagar => write!(
                f,
                "não há nada para apagar: escolha uma aresta, uma face ou um componente"
            ),
            ErroDesenho::Medida(motivo) => write!(f, "{motivo}; nada foi desenhado"),
            // A mensagem do núcleo vem em inglês e tem os pontos do desenho: não se mostra.
            ErroDesenho::Nucleo(ErroLivre::Operacao(_)) => write!(
                f,
                "a forma pedida não cabe no modelo (os pontos ficam alinhados, fora de um plano ou sobre outra peça); o modelo continua como estava"
            ),
            ErroDesenho::Nucleo(ErroLivre::Interno(_)) => {
                write!(
                    f,
                    "falha interna ao desenhar; o modelo continua como estava"
                )
            }
            ErroDesenho::Nucleo(outro) => write!(f, "{outro}"),
        }
    }
}

impl std::error::Error for ErroDesenho {}

/// O que um desenho deixou: as arestas e as faces que nasceram, e se o modelo mudou (`false`: nada nasceu, por
/// exemplo uma linha sobre aresta que já existe, ou um retângulo sobre face que já existe).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desenhado {
    pub arestas: Vec<u32>,
    pub faces: Vec<u32>,
    pub mudou: bool,
}

/// O que um apagar tirou do modelo: as faces, as arestas e as instâncias que deixaram de existir (inclusive as que
/// o núcleo tirou junto), e se algo saiu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Apagado {
    pub faces: Vec<u32>,
    pub arestas: Vec<u32>,
    pub instancias: Vec<u32>,
    pub mudou: bool,
}

/// Uma linha de `a` até `b` (metros, sistema do objeto) no grupo `contexto`. Ver a documentação do módulo.
pub fn desenhar_linha(
    m: &mut ModeloLivre,
    contexto: Contexto,
    a: DVec3,
    b: DVec3,
    prazo: Option<Duration>,
) -> Result<Desenhado, ErroDesenho> {
    medidas_finitas(&[a, b])?;
    if a.distance(b) < MENOR_MEDIDA_M {
        return Err(ErroDesenho::Curto);
    }
    conferir_grupo(m, contexto)?;
    operar_desenho(m, contexto, prazo, |modelo| linha(modelo, a, b))
}

/// Um retângulo pelos quatro cantos, em ordem (metros). Se já existe uma face com esse contorno, nada muda.
pub fn desenhar_retangulo(
    m: &mut ModeloLivre,
    contexto: Contexto,
    cantos: [DVec3; 4],
    prazo: Option<Duration>,
) -> Result<Desenhado, ErroDesenho> {
    medidas_finitas(&cantos)?;
    for i in 0..4 {
        if cantos[i].distance(cantos[(i + 1) % 4]) < MENOR_MEDIDA_M {
            return Err(ErroDesenho::Curto);
        }
    }
    if (cantos[1] - cantos[0])
        .cross(cantos[3] - cantos[0])
        .length_squared()
        == 0.0
    {
        return Err(ErroDesenho::Medida("os quatro cantos estão alinhados"));
    }
    conferir_grupo(m, contexto)?;
    operar_desenho(m, contexto, prazo, |modelo| {
        contorno_de_pontos(modelo, &cantos)?;
        Ok(())
    })
}

/// Um círculo (polígono de `lados` lados, de 3 a 360) no plano de `normal` por `centro`, com o primeiro vértice na
/// direção de `u` (projetada no plano). As arestas nascidas no contorno recebem a mesma `curve`, um id novo tirado
/// do contador do modelo, para que apagar uma apague o círculo inteiro.
#[allow(clippy::too_many_arguments)]
pub fn desenhar_circulo(
    m: &mut ModeloLivre,
    contexto: Contexto,
    centro: DVec3,
    normal: DVec3,
    u: DVec3,
    raio: f64,
    lados: usize,
    prazo: Option<Duration>,
) -> Result<Desenhado, ErroDesenho> {
    medidas_finitas(&[centro, normal, u])?;
    if !raio.is_finite() || raio <= 0.0 {
        return Err(ErroDesenho::Medida("o raio tem de ser maior que zero"));
    }
    if !(LADOS_MINIMOS..=LADOS_MAXIMOS).contains(&lados) {
        return Err(ErroDesenho::Medida("o círculo tem de ter de 3 a 360 lados"));
    }
    let n = normal.normalize_or_zero();
    if n == DVec3::ZERO {
        return Err(ErroDesenho::Medida("a normal do círculo é zero"));
    }
    let eixo_u = (u - n * u.dot(n)).normalize_or_zero();
    if eixo_u == DVec3::ZERO {
        return Err(ErroDesenho::Medida(
            "a direção do primeiro ponto é a própria normal",
        ));
    }
    let eixo_v = n.cross(eixo_u);
    let lado = 2.0 * raio * (std::f64::consts::PI / lados as f64).sin();
    if lado < MENOR_MEDIDA_M {
        return Err(ErroDesenho::Curto);
    }
    let pontos: Vec<DVec3> = (0..lados)
        .map(|k| {
            let t = TAU * k as f64 / lados as f64;
            centro + (eixo_u * t.cos() + eixo_v * t.sin()) * raio
        })
        .collect();
    conferir_grupo(m, contexto)?;
    operar_desenho(m, contexto, prazo, |modelo| {
        let antes: BTreeSet<Id> = modelo.edges.keys().copied().collect();
        let laco = contorno_de_pontos(modelo, &pontos)?;
        let nascidas: Vec<Id> = (0..laco.len())
            .filter_map(|i| modelo.find_edge(laco[i], laco[(i + 1) % laco.len()]))
            .filter(|id| !antes.contains(id))
            .collect();
        if !nascidas.is_empty() {
            let curva = proximo_id(modelo)?;
            for id in nascidas {
                if let Some(e) = modelo.edges.get_mut(&id) {
                    e.curve = Some(curva);
                }
            }
        }
        Ok(())
    })
}

/// Apaga os alvos (ver a documentação do módulo). Faces e instâncias saem primeiro; depois as arestas, com a curva
/// inteira. Id que já não existe é ignorado. Só vértices (ou lista vazia) dá `NadaParaApagar`.
pub fn apagar(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
) -> Result<Apagado, ErroDesenho> {
    if !alvos.iter().any(|a| !matches!(a, AlvoRef::Vertice(_))) {
        return Err(ErroDesenho::NadaParaApagar);
    }
    let mut pedidas_faces: BTreeSet<Id> = BTreeSet::new();
    let mut pedidas_arestas: BTreeSet<Id> = BTreeSet::new();
    let mut pedidas_instancias: BTreeSet<Id> = BTreeSet::new();
    for alvo in alvos {
        match alvo {
            AlvoRef::Face(id) => {
                pedidas_faces.insert(*id);
            }
            AlvoRef::Aresta(id) => {
                pedidas_arestas.insert(*id);
            }
            AlvoRef::Instancia(id) => {
                pedidas_instancias.insert(*id);
            }
            AlvoRef::Vertice(_) => {}
        }
    }
    m.operar(prazo, |modelo| {
        let antes_faces = ids(&modelo.faces);
        let antes_arestas = ids(&modelo.edges);
        let antes_instancias = ids(&modelo.instances);

        // 1. faces e instâncias que ainda existem, num passo só
        let mut primeiro: Vec<Id> = pedidas_faces
            .iter()
            .filter(|id| modelo.faces.contains_key(id))
            .copied()
            .collect();
        primeiro.extend(
            pedidas_instancias
                .iter()
                .filter(|id| modelo.instances.contains_key(id))
                .copied(),
        );
        if !primeiro.is_empty() {
            modelo.delete(&primeiro)?;
        }

        // 2. arestas: quem existe agora, com a curva inteira (mesma `curve` e mesmo grupo)
        let mut arestas: BTreeSet<Id> = pedidas_arestas
            .iter()
            .filter(|id| modelo.edges.contains_key(id))
            .copied()
            .collect();
        let mut por_curva: HashMap<(Id, Option<u32>), Vec<Id>> = HashMap::new();
        for (&id, e) in &modelo.edges {
            if let Some(c) = e.curve {
                por_curva.entry((c, e.group)).or_default().push(id);
            }
        }
        for id in arestas.clone() {
            let curva = modelo
                .edges
                .get(&id)
                .and_then(|e| e.curve.map(|c| (c, e.group)));
            if let Some(irmas) = curva.and_then(|c| por_curva.get(&c)) {
                arestas.extend(irmas.iter().copied());
            }
        }

        // 3. aresta que uma face só usa, num furo dela: o furo fecha e a face fica inteira (não some)
        let indice = indice_de_lados(modelo);
        for id in &arestas {
            let Some(e) = modelo.edges.get(id) else {
                continue;
            };
            let lado = chave(e.a, e.b);
            let quem: Vec<Id> = indice
                .get(&lado)
                .into_iter()
                .flatten()
                .copied()
                .filter(|f| {
                    modelo
                        .faces
                        .get(f)
                        .is_some_and(|face| face.loops().any(|l| tem_lado(l, lado)))
                })
                .collect();
            let [dona] = quem[..] else { continue };
            let furo = {
                let face = &modelo.faces[&dona];
                if tem_lado(&face.outer, lado) {
                    None
                } else {
                    face.holes.iter().position(|h| tem_lado(h, lado))
                }
            };
            if let (Some(i), Some(face)) = (furo, modelo.faces.get_mut(&dona)) {
                face.holes.remove(i);
            }
        }

        // 4. as arestas que ainda existem: o núcleo tira as faces que as usam, ou funde duas coplanares
        let de_arestas: Vec<Id> = arestas
            .iter()
            .filter(|id| modelo.edges.contains_key(id))
            .copied()
            .collect();
        if !de_arestas.is_empty() {
            modelo.delete(&de_arestas)?;
        }

        Ok(Apagado {
            faces: antes_faces
                .iter()
                .filter(|id| !modelo.faces.contains_key(id))
                .copied()
                .collect(),
            arestas: antes_arestas
                .iter()
                .filter(|id| !modelo.edges.contains_key(id))
                .copied()
                .collect(),
            instancias: antes_instancias
                .iter()
                .filter(|id| !modelo.instances.contains_key(id))
                .copied()
                .collect(),
            mudou: false,
        })
    })
    .map(|mut apagado| {
        apagado.mudou = !(apagado.faces.is_empty()
            && apagado.arestas.is_empty()
            && apagado.instancias.is_empty());
        apagado
    })
    .map_err(ErroDesenho::Nucleo)
}

/// O grupo onde se desenha, para o primeiro ponto e o segundo (ver a documentação do módulo). `None`: a geometria
/// solta. Um alvo que é componente (instância) não dá grupo.
pub fn contexto_do_desenho(
    m: &ModeloLivre,
    primeiro: Option<AlvoRef>,
    segundo: Option<AlvoRef>,
) -> Option<u32> {
    let alvos = AlvosLivres::de_modelo(m);
    let modelo = m.modelo();
    let grupo_do = |alvo: AlvoRef| -> Option<Option<u32>> {
        match alvo {
            AlvoRef::Face(id) => alvos.face(id).map(|f| f.grupo),
            AlvoRef::Aresta(id) => alvos.aresta(id).map(|a| a.grupo),
            AlvoRef::Vertice(id) => alvos
                .vertice(id)
                .and_then(|_| modelo.vertices.get(&id))
                .map(|v| v.group),
            AlvoRef::Instancia(_) => None,
        }
    };
    for alvo in [primeiro, segundo].into_iter().flatten() {
        if let Some(grupo) = grupo_do(alvo) {
            return grupo;
        }
    }
    let solta_visivel = alvos.faces.iter().any(|f| f.grupo.is_none())
        || alvos.arestas.iter().any(|a| a.grupo.is_none());
    if solta_visivel {
        return None;
    }
    let topo: Vec<u32> = modelo
        .groups
        .iter()
        .filter(|(_, g)| g.parent.is_none() && !g.hidden)
        .map(|(id, _)| *id)
        .collect();
    match topo.as_slice() {
        [unico] => Some(*unico),
        _ => None,
    }
}

// ----- as operações, dentro da transação --------------------------------------------------------------------------

/// Roda `f` com `active_group` = `contexto`, e devolve o que nasceu. O valor de antes do grupo volta ao fim (se o grupo
/// sumiu, `None`).
fn operar_desenho(
    m: &mut ModeloLivre,
    contexto: Contexto,
    prazo: Option<Duration>,
    f: impl FnOnce(&mut Model) -> anyhow::Result<()>,
) -> Result<Desenhado, ErroDesenho> {
    m.operar(prazo, |modelo| {
        let grupo_antes = modelo.active_group;
        let arestas_antes = ids(&modelo.edges);
        let faces_antes = ids(&modelo.faces);
        modelo.active_group = contexto;
        let feito = f(modelo);
        modelo.active_group = match grupo_antes {
            Some(g) if modelo.groups.contains_key(&g) => Some(g),
            _ => None,
        };
        feito?;
        let arestas: Vec<u32> = modelo
            .edges
            .keys()
            .filter(|id| !arestas_antes.contains(id))
            .copied()
            .collect();
        let faces: Vec<u32> = modelo
            .faces
            .keys()
            .filter(|id| !faces_antes.contains(id))
            .copied()
            .collect();
        let mudou = !arestas.is_empty() || !faces.is_empty();
        Ok(Desenhado {
            arestas,
            faces,
            mudou,
        })
    })
    .map_err(ErroDesenho::Nucleo)
}

/// A linha de `a` a `b`: parte nos vértices do grupo que caem no interior dela, desenha cada pedaço pelo núcleo e,
/// se nenhuma face nasceu, tenta fechar a cadeia de arestas soltas que ela completa.
fn linha(modelo: &mut Model, a: DVec3, b: DVec3) -> anyhow::Result<()> {
    let grupo = modelo.active_group;
    let eixo = b - a;
    let mut no_meio: Vec<(f64, DVec3)> = modelo
        .vertices
        .values()
        .filter(|v| v.group == grupo)
        .filter_map(|v| {
            let t = (v.p - a).dot(eixo) / eixo.length_squared();
            (t > 1e-9 && t < 1.0 - 1e-9 && (a + eixo * t).distance(v.p) < TOLERANCIA_PONTO)
                .then_some((t, v.p))
        })
        .collect();
    no_meio.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut pontos = vec![a];
    pontos.extend(no_meio.into_iter().map(|(_, p)| p));
    pontos.push(b);

    let faces_antes: BTreeSet<Id> = ids(&modelo.faces);
    let mut do_traco: Vec<Id> = Vec::new();
    for w in pontos.windows(2) {
        do_traco.extend(modelo.draw_line(w[0], w[1])?.edges);
    }
    let fez_face = modelo.faces.keys().any(|id| !faces_antes.contains(id));
    if !fez_face {
        completar_contorno(modelo, grupo, &do_traco);
    }
    Ok(())
}

/// Retângulo ou círculo: os cantos viram vértices (`vertex_on`), as arestas do grupo que cruzam um lado partem no
/// cruzamento, os vértices que já estão ao longo de um lado entram no contorno, e a face é feita com `add_face`.
/// Devolve o contorno (ids dos vértices, na ordem).
fn contorno_de_pontos(modelo: &mut Model, pontos: &[DVec3]) -> anyhow::Result<Vec<Id>> {
    let grupo = modelo.active_group;
    let n = pontos.len();
    let cantos: Vec<Id> = pontos.iter().map(|p| modelo.vertex_on(*p)).collect();

    // cruzamentos: uma aresta do grupo que corta um lado, sem vértice no cruzamento, parte nos dois
    let mut cruzamentos: Vec<DVec3> = Vec::new();
    for i in 0..n {
        let (p, q) = (pontos[i], pontos[(i + 1) % n]);
        for e in modelo.edges.values().filter(|e| e.group == grupo) {
            if let Some((_, x)) = cruzamento(p, q, modelo.p(e.a), modelo.p(e.b)) {
                cruzamentos.push(x);
            }
        }
    }
    for x in cruzamentos {
        modelo.vertex_on(x);
    }

    let mut laco: Vec<Id> = Vec::with_capacity(n);
    for i in 0..n {
        laco.push(cantos[i]);
        let (p, q) = (modelo.p(cantos[i]), modelo.p(cantos[(i + 1) % n]));
        let eixo = q - p;
        let mut ao_longo: Vec<(f64, Id)> = modelo
            .vertices
            .iter()
            .filter(|(id, v)| v.group == grupo && !cantos.contains(id))
            .filter_map(|(&id, v)| {
                let t = (v.p - p).dot(eixo) / eixo.length_squared();
                (t > 1e-9 && t < 1.0 - 1e-9 && (p + eixo * t).distance(v.p) < TOLERANCIA_PONTO)
                    .then_some((t, id))
            })
            .collect();
        ao_longo.sort_by(|x, y| x.0.total_cmp(&y.0));
        laco.extend(ao_longo.into_iter().map(|(_, id)| id));
    }
    modelo.add_face(laco.clone())?;
    Ok(laco)
}

/// Fecha, se der, a cadeia de arestas soltas que as arestas de `nascidas` completam (ver a documentação do módulo).
/// Nada muda se não der: a linha fica como linha.
fn completar_contorno(modelo: &mut Model, grupo: Option<Id>, nascidas: &[Id]) {
    let usados: HashSet<(Id, Id)> = modelo
        .faces
        .values()
        .flat_map(|f| f.loops().flat_map(|l| pairs(l)).collect::<Vec<_>>())
        .map(|(a, b)| chave(a, b))
        .collect();
    let mut soltas: HashMap<Id, (Id, Id)> = HashMap::new();
    let mut vizinhos: HashMap<Id, Vec<Id>> = HashMap::new();
    for (&id, e) in &modelo.edges {
        if e.group == grupo && !usados.contains(&chave(e.a, e.b)) {
            soltas.insert(id, (e.a, e.b));
            vizinhos.entry(e.a).or_default().push(e.b);
            vizinhos.entry(e.b).or_default().push(e.a);
        }
    }
    for id in nascidas {
        let Some(&(a, b)) = soltas.get(id) else {
            continue;
        };
        if fechar_cadeia(modelo, &vizinhos, a, b) {
            return;
        }
    }
}

/// A cadeia que passa pela aresta soltas `a`-`b`: anda para os dois lados enquanto o vértice tem exatamente duas
/// arestas soltas. Se volta ao começo, é um laço, e vira face. Se não, as pontas têm de cair no contorno externo de
/// uma mesma face coplanar, com a cadeia passando por dentro dela; então a face é partida com a cadeia mais um dos
/// dois lados do contorno. Devolve `true` se uma face nasceu.
fn fechar_cadeia(modelo: &mut Model, vizinhos: &HashMap<Id, Vec<Id>>, a: Id, b: Id) -> bool {
    let (frente, fechou) = andar(vizinhos, a, a, b);
    if fechou {
        let mut laco = vec![a];
        laco.extend(&frente[..frente.len() - 1]);
        return tentar_face(modelo, laco);
    }
    let (tras, _) = andar(vizinhos, b, b, a);
    let cadeia: Vec<Id> = tras.iter().rev().chain(frente.iter()).copied().collect();
    if cadeia.len() < 3 {
        return false;
    }
    let (p, q) = (cadeia[0], cadeia[cadeia.len() - 1]);
    if p == q {
        return false;
    }
    let interior: Vec<Id> = cadeia[1..cadeia.len() - 1].to_vec();
    let candidatas: Vec<Id> = modelo
        .faces
        .iter()
        .filter(|(_, f)| f.outer.contains(&p) && f.outer.contains(&q))
        .map(|(&id, _)| id)
        .collect();
    for fid in candidatas {
        let contorno = modelo.faces[&fid].outer.clone();
        if interior.iter().any(|v| contorno.contains(v)) {
            continue;
        }
        let normal = modelo.normal(fid);
        let p0 = modelo.p(contorno[0]);
        if cadeia
            .iter()
            .any(|v| (modelo.p(*v) - p0).dot(normal).abs() > 1e-6)
        {
            continue;
        }
        if !interior.iter().all(|v| modelo.contains(fid, modelo.p(*v))) {
            continue;
        }
        // os dois arcos do contorno entre `q` e `p`: o que anda para a frente de `q` e o que anda para trás
        let k = contorno.len();
        let Some(iq) = contorno.iter().position(|v| *v == q) else {
            continue;
        };
        let arco_direto: Vec<Id> = (1..k)
            .map(|j| contorno[(iq + j) % k])
            .take_while(|v| *v != p)
            .collect();
        let arco_volta: Vec<Id> = (1..k)
            .map(|j| contorno[(iq + k - j) % k])
            .take_while(|v| *v != p)
            .collect();
        for arco in [arco_direto, arco_volta] {
            let mut laco = cadeia.clone();
            laco.extend(arco);
            if tentar_face(modelo, laco) {
                return true;
            }
        }
    }
    false
}

/// Anda pela cadeia de arestas soltas a partir de `de` (que veio de `vindo`), enquanto o vértice tem exatamente duas.
/// Devolve os vértices, começando por `de`, e se a caminhada chegou a `fechar`.
fn andar(vizinhos: &HashMap<Id, Vec<Id>>, fechar: Id, vindo: Id, de: Id) -> (Vec<Id>, bool) {
    let mut trilha = vec![de];
    let (mut anterior, mut atual) = (vindo, de);
    while atual != fechar {
        let Some(lista) = vizinhos.get(&atual) else {
            break;
        };
        if lista.len() != 2 {
            break;
        }
        let Some(&proximo) = lista.iter().find(|&&v| v != anterior) else {
            break;
        };
        if trilha.len() > vizinhos.len() {
            break;
        }
        trilha.push(proximo);
        anterior = atual;
        atual = proximo;
    }
    (trilha, atual == fechar)
}

/// Tenta fazer a face pelo laço (num clone, para que um erro não deixe o modelo pela metade). `true` se deu.
fn tentar_face(modelo: &mut Model, laco: Vec<Id>) -> bool {
    let mut copia = modelo.clone();
    if copia.add_face(laco).is_ok() {
        *modelo = copia;
        true
    } else {
        false
    }
}

/// Um id novo do contador do modelo (o mesmo que o núcleo usa para vértices, arestas e faces; `max_own_id` o conta).
fn proximo_id(modelo: &mut Model) -> anyhow::Result<Id> {
    let id = modelo
        .next_id
        .checked_add(1)
        .ok_or_else(|| anyhow!("sem id livre no modelo"))?;
    modelo.next_id = id;
    Ok(id)
}

// ----- auxiliares ----------------------------------------------------------------------------------------------

fn medidas_finitas(pontos: &[DVec3]) -> Result<(), ErroDesenho> {
    if pontos.iter().all(|p| p.is_finite()) {
        Ok(())
    } else {
        Err(ErroDesenho::Medida(
            "há uma medida que não é um número (NaN ou infinito)",
        ))
    }
}

fn conferir_grupo(m: &ModeloLivre, contexto: Contexto) -> Result<(), ErroDesenho> {
    match contexto {
        Some(g) if !m.modelo().groups.contains_key(&g) => Err(ErroDesenho::Nucleo(
            ErroLivre::Inconsistente("o grupo escolhido não existe mais".to_string()),
        )),
        _ => Ok(()),
    }
}

fn ids<V>(mapa: &BTreeMap<Id, V>) -> BTreeSet<Id> {
    mapa.keys().copied().collect()
}

fn chave(a: Id, b: Id) -> (Id, Id) {
    (a.min(b), a.max(b))
}

fn tem_lado(laco: &[Id], lado: (Id, Id)) -> bool {
    pairs(laco).any(|(x, y)| chave(x, y) == lado)
}

/// Para cada lado (par de vértices sem ordem), as faces que o usam (contorno ou furo).
fn indice_de_lados(modelo: &Model) -> HashMap<(Id, Id), Vec<Id>> {
    let mut indice: HashMap<(Id, Id), Vec<Id>> = HashMap::new();
    for (&id, f) in &modelo.faces {
        for l in f.loops() {
            for (a, b) in pairs(l) {
                indice.entry(chave(a, b)).or_default().push(id);
            }
        }
    }
    indice
}

/// Onde a reta de `p` a `q` corta a reta de `a` a `b`, no interior das duas (cópia de `topology::crossing`, que é
/// `pub(crate)` no núcleo). Devolve o parâmetro ao longo de `p`-`q` e o ponto.
fn cruzamento(p: DVec3, q: DVec3, a: DVec3, b: DVec3) -> Option<(f64, DVec3)> {
    let (d1, d2, r) = (q - p, b - a, p - a);
    let (aa, ee, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (c, bb) = (d1.dot(r), d1.dot(d2));
    let den = aa * ee - bb * bb;
    if den.abs() < 1e-12 {
        return None;
    }
    let t = (bb * f - c * ee) / den;
    let s = (bb * t + f) / ee;
    let tol = 1e-9;
    if t <= tol || t >= 1.0 - tol || s < -tol || s > 1.0 + tol {
        return None;
    }
    let (x, y) = (p + d1 * t, a + d2 * s);
    (x.distance(y) < 1e-6).then_some((t, x))
}
