//! Desenho e apagar no modelo livre (etapa 2B, parte A): linha, retângulo, círculo e apagar. Nada de tela aqui.
//!
//! Tudo em metros `f64`, no sistema do objeto. Cada operação é uma transação: passa por `ModeloLivre::operar`, que
//! confere o resultado, e um erro deixa o modelo como estava. Desenhar solto e apagar podem deixar o sólido aberto de
//! propósito, por isso não se usa `operar_mantendo_solido`.
//!
//! O grupo onde se desenha (`Contexto`, `None` é a geometria solta) é posto em `active_group` só durante a operação, e
//! o valor de antes volta ao fim (ver `operar_desenho`). `contexto_do_desenho` diz qual grupo usar para um par de
//! pontos: o do alvo que toca um grupo (face, aresta ou ponta); sem alvo, o do grupo que o ponto toca a até 1 µm (D1);
//! sem nada disso, o desenho é solto (regra A1).
//!
//! O método (etapa 2B, parte A, rodada 1; ver `celulas.rs`): linha, retângulo e círculo fazem dois passos. Primeiro
//! insere só as arestas do traço, partindo cada cruzamento e reaproveitando o que já existe; depois refaz as faces
//! de cada plano tocado pelas células do grafo de arestas. Nada de `add_face` ou `draw_line` do núcleo: eles decidiam
//! caso a caso (furo, corte, corda) e, com duas formas na mesma face, estragavam o sólido.
//!
//! - linha: também testa os planos definidos com as arestas vizinhas, para fechar uma cadeia de arestas soltas;
//! - retângulo e círculo: o plano da forma e os das faces que contêm cada lado (um retângulo em pé sobre o topo parte
//!   o topo); o círculo marca só as arestas que ele criou (`curve`), para apagar uma apagar o círculo inteiro;
//! - apagar: aresta entre duas faces coplanares do mesmo lado sai com o refazer do plano (materiais diferentes: fica o
//!   da face de maior sobreposição); as demais seguem as regras do núcleo (some a face; furo aberto fecha a face).
//! - grupo bloqueado: desenhar e apagar recusam com "o grupo está bloqueado", sem mudar nada.
//! - folgas (etapa 2C, parte A2): o plano de uma face torta (de até 10 µm de desvio) tem a folga dela, não a de 2 µm
//!   de uma face plana (ver `celulas::folga_do_plano`). A divisória e o cruzamento usam a mesma regra.
//!
//! Regra A1 (etapa 2C, parte A): sem alvo que pertença a um grupo (face, aresta ou ponta) no primeiro ou no segundo
//! ponto, o desenho é solto, mesmo com um grupo de topo único. Um contorno no piso dentro do grupo deixaria o grupo com
//! arestas de uma face só, e o sólido abriria. Com alvo, o desenho entra no grupo do alvo.
//!
//! Regra D1 (etapa 2C, parte A): a captura pode vir de outro objeto (sem alvo do objeto em edição), e o ponto ainda
//! cai sobre a caixa. Então o ponto que toca a ponta (1 µm), a aresta (1 µm) ou a face (1 µm do plano, dentro do
//! contorno e fora dos furos) de um grupo conta como alvo dele. Primeiro ponto, depois o segundo; ponta antes de aresta,
//! aresta antes de face; empate, menor id. Ponto que não toca nada fica solto, como na A1.
//!
//! Lacunas aceitas (quando há teste, ele está em `tests/desenho.rs`; a D2 e a corda só estão registradas aqui):
//! - apagar a divisória deixa partidas as arestas da borda (o núcleo não as junta de volta);
//! - um furo ligado à borda por uma linha não vira face sem furo: a linha fica como aresta solta, porque uma face sem
//!   furo não tem como guardar uma fenda.
//! - (etapa 2C, parte A) D2: o grupo de uma sequência é escolhido no primeiro trecho, e dura até a sequência acabar.
//!   Uma sequência que começa com dois pontos no ar (sem alvo) fica solta, mesmo que depois toque a caixa: ar, ar, ponta
//!   da caixa, e fecha, a face nasce solta. Duas linhas no ar, ligadas às pontas da caixa depois, não fecham face.
//! - (etapa 2C, parte A) corda solta 1 a 2 µm atrás de uma faceta torta: a linha que cruza a faceta, agora com a folga
//!   dela, pode passar a cruzar essa corda e ser puxada para ela (cilindro de raio 14 mm, semente 46: 16 arestas de uma
//!   face só, onde a base ficava fechada). Limitar a folga às arestas do mesmo plano não melhorou o total.
//! - (etapa 2C, parte A) retângulo no piso encostado numa aresta da caixa, com um lado sobre ela: o grupo fica não
//!   sólido, porque a aresta passa a ter três faces (teste em `tests/desenho.rs`). Com a aresta capturada como alvo,
//!   já era assim antes da regra D1.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;
use std::fmt;
use std::time::Duration;

use anyhow::anyhow;
use glam::{DVec2, DVec3};
use sketchcraft::geom;
use sketchcraft::model::{Edge, Group, Id, Model, pairs};

use crate::alvos::{AlvoRef, AlvosLivres};
use crate::celulas;
use crate::grupos::{Bloqueio, FiltroDeGrupo, bloqueio_do_grupo};
use crate::paralelo;
use crate::seguro::{ErroLivre, ModeloLivre};

/// O grupo onde se desenha: o id do grupo, ou `None` para a geometria solta (fora de grupo).
pub type Contexto = Option<u32>;

/// Um ponto do desenho, para escolher o grupo: o alvo que a captura pegou (`None`, se não pegou nenhum) e o ponto, em
/// metros do sistema do objeto. Sem alvo, o ponto pode ainda tocar a ponta, a aresta ou a face de um grupo (ver
/// `contexto_do_desenho`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PontoDeGrupo {
    pub alvo: Option<AlvoRef>,
    pub ponto: DVec3,
}

/// Menor comprimento de linha ou de lado, em metros: 0,01 mm.
pub const MENOR_MEDIDA_M: f64 = 1e-5;

/// Desvio máximo, em metros, de um ponto do traço para o plano de uma face que ele toca: o `PLANAR` do núcleo (10 µm).
/// Dentro disso, o ponto vai para o plano antes de entrar no modelo (ver `levar_ao_plano`).
pub const DESVIO_DE_PLANO_M: f64 = sketchcraft::model::PLANAR;

/// Distância para dar um ponto como sobre um vértice ou aresta já existente, em metros (1 µm).
const TOLERANCIA_DE_ARESTA_M: f64 = 1e-6;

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
    /// Contorno paralelo que não cabe no contorno (etapa 2C, parte D): lados que se encontram, cruzamento ou menos de
    /// três lados.
    NaoCabe,
    /// Apagar um grupo que tem uma peça bloqueada dentro dele (um grupo de dentro, ou uma etiqueta bloqueada).
    PecaBloqueadaNoGrupo,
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
            ErroDesenho::NaoCabe => write!(f, "Essa distância não cabe neste contorno."),
            ErroDesenho::PecaBloqueadaNoGrupo => write!(f, "Há uma peça bloqueada no grupo."),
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
            ErroDesenho::Nucleo(ErroLivre::Inconsistente(motivo))
                if motivo == MENSAGEM_GRUPO_BLOQUEADO =>
            {
                write!(f, "{motivo}; o modelo continua como estava")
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
    /// Os grupos pedidos (`AlvoRef::Grupo`) que existiam e saíram, em ordem.
    pub grupos: Vec<u32>,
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
    let ab = levar_ao_plano_de_todos(m.modelo(), contexto, &[a, b]);
    let (a, b) = (ab[0], ab[1]);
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
    let levados = levar_ao_plano_de_todos(m.modelo(), contexto, &cantos);
    let cantos = [levados[0], levados[1], levados[2], levados[3]];
    operar_desenho(m, contexto, prazo, |modelo| {
        contorno(modelo, &cantos)?;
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
    let pontos = levar_ao_plano_de_todos(m.modelo(), contexto, &pontos);
    operar_desenho(m, contexto, prazo, |modelo| {
        let traco = contorno(modelo, &pontos)?;
        let nascidas = traco.nascidas;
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

/// Um contorno a refazer numa cópia (`copiar`): os pontos já na posição nova. `curva`: o laço é de uma curva que a
/// matriz preserva, e as arestas nascidas recebem uma `curve` nova, como em `desenhar_circulo`.
#[derive(Debug, Clone)]
pub(crate) struct ContornoDaCopia {
    pub pontos: Vec<DVec3>,
    pub curva: bool,
}

/// O grupo onde se refaz a cópia de uma forma: o grupo de origem `origem` se algum ponto toca a origem (e o filtro a
/// deixa); senão, o grupo do primeiro ponto que toca outra coisa. `Some(None)` é a geometria solta; `None`, que nada
/// que o filtro deixa foi tocado. Entidade que o filtro não permite é ignorada, e a procura segue entre as outras do
/// mesmo ponto: não se olha o vencedor para depois recusá-lo.
pub(crate) fn contexto_dos_pontos(
    modelo: &Model,
    alvos: &AlvosLivres,
    origem: Contexto,
    pontos: &[DVec3],
    filtro: FiltroDeGrupo,
) -> Option<Contexto> {
    if pontos
        .iter()
        .any(|p| grupo_tocado(modelo, alvos, *p, Some(origem), filtro).is_some())
    {
        return Some(origem);
    }
    pontos
        .iter()
        .find_map(|p| grupo_tocado(modelo, alvos, *p, None, filtro))
}

/// Refaz, no grupo `contexto`, contornos e linhas que uma cópia leva para outra posição. Confere as medidas e o grupo,
/// leva os pontos ao plano de quem toca, e grava tudo numa só operação: se uma falha, nada muda.
pub(crate) fn desenhar_formas(
    m: &mut ModeloLivre,
    contexto: Contexto,
    contornos: &[ContornoDaCopia],
    linhas: &[[DVec3; 2]],
    prazo: Option<Duration>,
) -> Result<Desenhado, ErroDesenho> {
    for c in contornos {
        medidas_finitas(&c.pontos)?;
        for i in 0..c.pontos.len() {
            if c.pontos[i].distance(c.pontos[(i + 1) % c.pontos.len()]) < MENOR_MEDIDA_M {
                return Err(ErroDesenho::Curto);
            }
        }
    }
    for l in linhas {
        medidas_finitas(l)?;
        if l[0].distance(l[1]) < MENOR_MEDIDA_M {
            return Err(ErroDesenho::Curto);
        }
    }
    conferir_grupo(m, contexto)?;
    let contornos: Vec<ContornoDaCopia> = contornos
        .iter()
        .map(|c| ContornoDaCopia {
            pontos: levar_ao_plano_de_todos(m.modelo(), contexto, &c.pontos),
            curva: c.curva,
        })
        .collect();
    let linhas: Vec<Vec<DVec3>> = linhas
        .iter()
        .map(|l| levar_ao_plano_de_todos(m.modelo(), contexto, l))
        .collect();
    operar_desenho(m, contexto, prazo, |modelo| {
        sketchcraft::deadline::poll_now();
        for c in &contornos {
            sketchcraft::deadline::poll();
            let traco = contorno(modelo, &c.pontos)?;
            if c.curva && !traco.nascidas.is_empty() {
                let curva = proximo_id(modelo)?;
                for id in traco.nascidas {
                    if let Some(e) = modelo.edges.get_mut(&id) {
                        e.curve = Some(curva);
                    }
                }
            }
        }
        for l in &linhas {
            sketchcraft::deadline::poll();
            linha(modelo, l[0], l[1])?;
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
    for alvo in alvos {
        let grupo = match alvo {
            AlvoRef::Face(id) => m.modelo().faces.get(id).map(|f| f.group),
            AlvoRef::Aresta(id) => m.modelo().edges.get(id).map(|e| e.group),
            _ => None,
        };
        if grupo.is_some_and(|g| m.modelo().locked_by(g).is_some()) {
            return Err(erro_grupo_bloqueado());
        }
    }
    // um grupo pedido: o próprio grupo bloqueado, ou uma peça bloqueada dentro dele, recusa tudo antes de mudar
    for alvo in alvos {
        if let AlvoRef::Grupo(id) = alvo {
            match bloqueio_do_grupo(m.modelo(), *id) {
                Some(Bloqueio::Grupo) => return Err(erro_grupo_bloqueado()),
                Some(Bloqueio::PecaDentro) => return Err(ErroDesenho::PecaBloqueadaNoGrupo),
                None => {}
            }
        }
    }
    let mut pedidas_faces: BTreeSet<Id> = BTreeSet::new();
    let mut pedidas_arestas: BTreeSet<Id> = BTreeSet::new();
    let mut pedidas_instancias: BTreeSet<Id> = BTreeSet::new();
    let mut pedidos_grupos: BTreeSet<Id> = BTreeSet::new();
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
            AlvoRef::Grupo(id) => {
                if m.modelo().groups.contains_key(id) {
                    pedidos_grupos.insert(*id);
                }
            }
            AlvoRef::Vertice(_) => {}
        }
    }
    m.operar(prazo, |modelo| {
        let antes_faces = ids(&modelo.faces);
        let antes_arestas = ids(&modelo.edges);
        let antes_instancias = ids(&modelo.instances);
        let macias = macias_entre_faces(modelo);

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
        // os grupos pedidos saem com tudo o que há dentro deles (o oculto também): o núcleo tira a árvore inteira
        primeiro.extend(
            pedidos_grupos
                .iter()
                .filter(|id| modelo.groups.contains_key(id))
                .copied(),
        );
        if !primeiro.is_empty() {
            modelo.delete(&primeiro)?;
            // o núcleo recusa classe de id que já não é grupo nem instância: a classe de quem saiu sai junto
            crate::grupos::tirar_orfaos(modelo);
        }
        let grupos: Vec<u32> = pedidos_grupos
            .iter()
            .filter(|id| !modelo.groups.contains_key(id))
            .copied()
            .collect();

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

        // 4. as arestas que ainda existem: entre duas coplanares do mesmo lado, o plano é refeito; as outras, o núcleo
        // tira as faces que as usam
        let mut divisorias: Vec<Id> = Vec::new();
        let mut outras: Vec<Id> = Vec::new();
        for id in arestas.iter().filter(|id| modelo.edges.contains_key(id)) {
            if e_divisoria(modelo, *id) {
                divisorias.push(*id);
            } else {
                outras.push(*id);
            }
        }
        if !outras.is_empty() {
            modelo.delete(&outras)?;
        }
        if !divisorias.is_empty() {
            tirar_divisorias(modelo, &divisorias)?;
            modelo.gc();
        }
        acertar_macias(modelo, &macias);

        let faces: Vec<u32> = antes_faces
            .iter()
            .filter(|id| !modelo.faces.contains_key(id))
            .copied()
            .collect();
        let arestas: Vec<u32> = antes_arestas
            .iter()
            .filter(|id| !modelo.edges.contains_key(id))
            .copied()
            .collect();
        let instancias: Vec<u32> = antes_instancias
            .iter()
            .filter(|id| !modelo.instances.contains_key(id))
            .copied()
            .collect();
        let mudou =
            !(faces.is_empty() && arestas.is_empty() && instancias.is_empty() && grupos.is_empty());
        Ok(Apagado {
            faces,
            arestas,
            instancias,
            grupos,
            mudou,
        })
    })
    .map_err(ErroDesenho::Nucleo)
}

/// As arestas macias que são lado de duas faces ou mais.
fn macias_entre_faces(modelo: &Model) -> Vec<Id> {
    if !modelo.edges.values().any(|e| e.soft) {
        return Vec::new();
    }
    let indice = indice_de_lados(modelo);
    let entre = |e: &Edge| indice.get(&chave(e.a, e.b)).is_some_and(|f| f.len() >= 2);
    modelo
        .edges
        .iter()
        .filter(|(_, e)| e.soft && entre(e))
        .map(|(id, _)| *id)
        .collect()
}

/// A aresta macia não se vê nem se escolhe: só vale entre duas faces. Das que valiam (`macias`), a que ficou com uma face
/// é a borda dela, e aparece; a que ficou sem nenhuma sai (senão seria uma linha solta que ninguém acha para apagar).
fn acertar_macias(modelo: &mut Model, macias: &[Id]) {
    if macias.is_empty() {
        return;
    }
    let indice = indice_de_lados(modelo);
    let mut sairam = false;
    for id in macias {
        let Some(e) = modelo.edges.get_mut(id) else {
            continue;
        };
        match indice.get(&chave(e.a, e.b)).map_or(0, Vec::len) {
            0 => {
                modelo.edges.remove(id);
                sairam = true;
            }
            1 => e.soft = false,
            _ => {}
        }
    }
    if sairam {
        modelo.gc();
    }
}

/// O grupo onde se desenha, para o primeiro ponto e o segundo (ver a documentação do módulo). `None`: a geometria
/// solta. Um alvo que é componente (instância) não dá grupo. Um alvo que pertence a um grupo (face, aresta ou ponta)
/// dá o grupo. Sem alvo, o ponto conta se toca a ponta, a aresta ou a face de um grupo a até 1 µm (D1, etapa 2C, parte
/// A): a captura veio de outro objeto, mas o ponto cai sobre a caixa. Primeiro ponto, depois o segundo; o primeiro que
/// decide vale. Ponto que não toca nada é solto, e sem nenhum ponto tocado o desenho é solto (A1).
pub fn contexto_do_desenho(
    m: &ModeloLivre,
    primeiro: PontoDeGrupo,
    segundo: PontoDeGrupo,
) -> Option<u32> {
    contexto_do_desenho_com(m, &AlvosLivres::de_modelo(m), primeiro, segundo)
}

/// `contexto_do_desenho` com os alvos de `m` já montados (o cache da sessão os guarda junto do modelo). `alvos` tem
/// de ser os alvos de `m`; a função não confere.
pub fn contexto_do_desenho_com(
    m: &ModeloLivre,
    alvos: &AlvosLivres,
    primeiro: PontoDeGrupo,
    segundo: PontoDeGrupo,
) -> Option<u32> {
    match lugar_do_desenho(m, alvos, primeiro, segundo, FiltroDeGrupo::Tudo) {
        LugarDoDesenho::Grupo(grupo) => grupo,
        // Com `Tudo` nada fica de fora: a peça nova só nasce com `Aberto`.
        LugarDoDesenho::PecaNovaEm(_) => None,
    }
}

/// Onde nasce um desenho, para o filtro de grupo (G5a). `Grupo(g)`: o grupo que o desenho entra (`None`, a geometria
/// solta). `PecaNovaEm(p)`: uma peça nova, filha de P, que só sai com `Aberto(p)` quando nenhum ponto toca nada que o
/// filtro deixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LugarDoDesenho {
    Grupo(Contexto),
    PecaNovaEm(u32),
}

/// O lugar do desenho para o primeiro e o segundo ponto, com o filtro de grupo. Para cada ponto: o grupo do alvo, se
/// há alvo e o filtro o deixa; senão, o que o ponto toca e o filtro deixa (ver `contexto_do_desenho`). O primeiro que
/// decide vale. `Tudo` dá o mesmo que `contexto_do_desenho_com`.
pub fn lugar_do_desenho(
    m: &ModeloLivre,
    alvos: &AlvosLivres,
    primeiro: PontoDeGrupo,
    segundo: PontoDeGrupo,
    filtro: FiltroDeGrupo,
) -> LugarDoDesenho {
    let modelo = m.modelo();
    let grupo_do = |alvo: AlvoRef| -> Option<Option<u32>> {
        match alvo {
            AlvoRef::Face(id) => alvos.face(id).map(|f| f.grupo),
            AlvoRef::Aresta(id) => alvos.aresta(id).map(|a| a.grupo),
            AlvoRef::Vertice(id) => alvos
                .vertice(id)
                .and_then(|_| modelo.vertices.get(&id))
                .map(|v| v.group),
            AlvoRef::Instancia(_) | AlvoRef::Grupo(_) => None,
        }
    };
    for ponto in [primeiro, segundo] {
        let decidido = match ponto.alvo.and_then(grupo_do) {
            Some(grupo) if filtro.permite(&alvos.grupos, grupo) => Some(grupo),
            _ => grupo_tocado(modelo, alvos, ponto.ponto, None, filtro),
        };
        if let Some(grupo) = decidido {
            return LugarDoDesenho::Grupo(grupo);
        }
    }
    match filtro {
        FiltroDeGrupo::Aberto(p) => LugarDoDesenho::PecaNovaEm(p),
        FiltroDeGrupo::Tudo | FiltroDeGrupo::NenhumAberto => LugarDoDesenho::Grupo(None),
    }
}

/// Cria a peça "Peça", filha do grupo do usuário `p`: é onde nasce o desenho no ar dentro de P (G5a). Com P bloqueado
/// ou que não existe, recusa e o modelo fica como estava.
pub fn criar_peca_em(
    m: &mut ModeloLivre,
    p: u32,
    prazo: Option<Duration>,
) -> Result<u32, ErroDesenho> {
    conferir_grupo(m, Some(p))?;
    m.operar(prazo, |r| {
        let id = celulas::proximo_id(r)?;
        r.groups.insert(
            id,
            Group {
                name: "Peça".to_string(),
                parent: Some(p),
                ..Default::default()
            },
        );
        Ok(id)
    })
    .map_err(ErroDesenho::Nucleo)
}

/// O grupo que um ponto sem alvo toca (D1): a ponta a até 1 µm, senão a aresta a até 1 µm, senão a face (a até 1 µm do
/// plano, dentro do contorno e fora dos furos). Dentro de cada tipo, vale o menor id. `None` (por fora): não toca nada
/// que o filtro deixa. Com `so` (um grupo), só a ponta, a aresta e a face desse grupo contam. `filtro` tira o que ele não permite; `Tudo` não tira nada.
fn grupo_tocado(
    modelo: &Model,
    alvos: &AlvosLivres,
    p: DVec3,
    so: Option<Contexto>,
    filtro: FiltroDeGrupo,
) -> Option<Option<u32>> {
    let serve = |g: Contexto| so.is_none_or(|s| s == g) && filtro.permite(&alvos.grupos, g);
    let ponta = alvos
        .vertices
        .iter()
        .filter(|v| v.ponto.distance(p) <= TOLERANCIA_DE_ARESTA_M)
        .filter(|v| modelo.vertices.get(&v.id).is_some_and(|x| serve(x.group)))
        .map(|v| v.id)
        .min();
    if let Some(id) = ponta {
        return modelo.vertices.get(&id).map(|v| v.group);
    }
    let aresta = alvos
        .arestas_escolheveis()
        .filter(|a| serve(a.grupo) && ponto_no_segmento(p, a.a, a.b).0 <= TOLERANCIA_DE_ARESTA_M)
        .min_by_key(|a| a.id);
    if let Some(a) = aresta {
        return Some(a.grupo);
    }
    alvos
        .faces
        .iter()
        .filter(|f| {
            serve(f.grupo)
                && f.triangulos
                    .iter()
                    .any(|t| toca_triangulo(p, t, TOLERANCIA_DE_ARESTA_M))
        })
        .min_by_key(|f| f.id)
        .map(|f| f.grupo)
}

/// Se `p` está a até `tol` do triângulo `t`: no plano dele (a menos de `tol`) e dentro das três arestas, com a borda
/// contada.
fn toca_triangulo(p: DVec3, t: &[DVec3; 3], tol: f64) -> bool {
    let normal = (t[1] - t[0]).cross(t[2] - t[0]);
    let comprimento = normal.length();
    if comprimento == 0.0 {
        return false;
    }
    let n = normal / comprimento;
    let altura = (p - t[0]).dot(n);
    if altura.abs() > tol {
        return false;
    }
    let q = p - n * altura;
    (0..3).all(|i| {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        let e = b - a;
        e.cross(q - a).dot(n) / e.length() >= -tol
    })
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

/// Leva cada ponto para o que ele toca no grupo, se for o caso (ver a documentação do módulo), com o modelo como está:
/// - a até 1 µm de um vértice do grupo: o próprio vértice;
/// - a até 1 µm de uma aresta do grupo: o ponto mais próximo dela (a aresta vale, não o ponto); se já está nela a
///   menos de 1 pm, fica como veio (a conta de quem capturou a aresta sai exata);
/// - a até `DESVIO_DE_PLANO_M` do plano de uma face do grupo, e dentro do contorno dela (fora dos furos): o pé da
///   perpendicular no plano. Entre as faces que servem, vale a de plano mais próximo (empate: a de id menor).
///
/// Ponto de fora de tudo fica como está.
///
/// O modelo é varrido uma vez: só entram na conta os vértices, arestas e faces que algum ponto pode tocar (a caixa
/// dos pontos com uma folga de tolerância). Um círculo de 360 lados não varre as 20 mil entidades 360 vezes. O resultado
/// é o de levar um ponto de cada vez (o teste diferencial em `testes_de_levar` confere).
fn levar_ao_plano_de_todos(modelo: &Model, contexto: Contexto, pontos: &[DVec3]) -> Vec<DVec3> {
    if pontos.is_empty() {
        return Vec::new();
    }
    let (lo, hi) = pontos.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    // A folga cobre cada teste: o vértice (1 µm), a aresta (1 µm) e o plano da face (`DESVIO_DE_PLANO_M`).
    let folga = DESVIO_DE_PLANO_M
        .max(TOLERANCIA_DE_ARESTA_M)
        .max(sketchcraft::model::WELD);
    let perto = Perto::do_modelo(
        modelo,
        contexto,
        lo - DVec3::splat(folga),
        hi + DVec3::splat(folga),
    );
    pontos.iter().map(|p| perto.levar(*p)).collect()
}

/// O que um ponto pode tocar no grupo, já filtrado pela caixa dos pontos (na ordem do modelo, como `levar_ao_plano`
/// varria). Cada face leva o contorno e os furos já no plano dela (a base em 2D não muda de um ponto para outro).
struct Perto {
    vertices: Vec<DVec3>,
    arestas: Vec<(DVec3, DVec3)>,
    faces: Vec<FacePerto>,
}

struct FacePerto {
    id: Id,
    /// O primeiro ponto do contorno é o do plano; `n` é a normal do contorno.
    primeiro: DVec3,
    n: DVec3,
    u: DVec3,
    v: DVec3,
    contorno: Vec<glam::DVec2>,
    furos: Vec<Vec<glam::DVec2>>,
}

impl Perto {
    fn do_modelo(modelo: &Model, contexto: Contexto, lo: DVec3, hi: DVec3) -> Perto {
        let dentro = |q: DVec3| q.cmpge(lo).all() && q.cmple(hi).all();
        let no_grupo = |g: Option<Id>| g == contexto;
        let vertices = modelo
            .vertices
            .values()
            .filter(|v| no_grupo(v.group) && dentro(v.p))
            .map(|v| v.p)
            .collect();
        let arestas = modelo
            .edges
            .values()
            .filter(|e| no_grupo(e.group))
            .map(|e| (modelo.p(e.a), modelo.p(e.b)))
            .filter(|(a, b)| {
                // A caixa do segmento cruza a dos pontos (o segmento toca um ponto só se a caixa dele cruza).
                a.min(*b).cmple(hi).all() && a.max(*b).cmpge(lo).all()
            })
            .collect();
        let mut faces = Vec::new();
        for (&id, face) in &modelo.faces {
            if !no_grupo(face.group) || face.outer.len() < 3 {
                continue;
            }
            let contorno = modelo.pts(&face.outer);
            let (min, max) = contorno.iter().fold(
                (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                |(a, b), p| (a.min(*p), b.max(*p)),
            );
            if !(min.cmple(hi).all() && max.cmpge(lo).all()) {
                continue;
            }
            let n = geom::newell(&contorno);
            if n == DVec3::ZERO {
                continue;
            }
            let (u, v) = geom::basis(n);
            let furos = face
                .holes
                .iter()
                .map(|h| geom::to2d(&modelo.pts(h), u, v))
                .collect();
            faces.push(FacePerto {
                id,
                primeiro: contorno[0],
                n,
                u,
                v,
                contorno: geom::to2d(&contorno, u, v),
                furos,
            });
        }
        Perto {
            vertices,
            arestas,
            faces,
        }
    }

    /// `levar_ao_plano` para um ponto, com as mesmas regras e na mesma ordem de desempate.
    fn levar(&self, p: DVec3) -> DVec3 {
        for v in &self.vertices {
            if v.distance(p) < sketchcraft::model::WELD {
                return *v;
            }
        }
        let mut melhor_aresta: Option<(f64, DVec3)> = None;
        for (a, b) in &self.arestas {
            let (d, perto) = ponto_no_segmento(p, *a, *b);
            if d < TOLERANCIA_DE_ARESTA_M && melhor_aresta.is_none_or(|(d0, _)| d < d0) {
                melhor_aresta = Some((d, perto));
            }
        }
        if let Some((d, perto)) = melhor_aresta {
            // Ponto que já está na aresta (a conta do editor, a menos de arredondamento) entra como veio, bit a bit.
            return if d < 1e-12 { p } else { perto };
        }
        let mut melhor: Option<(f64, Id, DVec3)> = None;
        for f in &self.faces {
            let desvio = (p - f.primeiro).dot(f.n);
            if desvio.abs() > DESVIO_DE_PLANO_M {
                continue;
            }
            let q = p - f.n * desvio;
            let q2 = geom::to2d(&[q], f.u, f.v)[0];
            if !geom::inside_or_on(q2, &f.contorno) {
                continue;
            }
            if f.furos.iter().any(|h| geom::inside(q2, h)) {
                continue;
            }
            let melhor_ate_aqui = melhor.is_none_or(|(d, g, _)| (desvio.abs(), f.id) < (d, g));
            if melhor_ate_aqui {
                melhor = Some((desvio.abs(), f.id, q));
            }
        }
        melhor.map_or(p, |(_, _, q)| q)
    }
}

/// A distância de `p` ao segmento de `a` a `b`, e o ponto do segmento mais próximo dele.
fn ponto_no_segmento(p: DVec3, a: DVec3, b: DVec3) -> (f64, DVec3) {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 == 0.0 {
        0.0
    } else {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    };
    let perto = a + ab * t;
    (p.distance(perto), perto)
}

/// A linha de `a` a `b`: insere o traço e refaz os planos que ele pode fechar ou partir (ver a documentação do módulo).
fn linha(modelo: &mut Model, a: DVec3, b: DVec3) -> anyhow::Result<()> {
    let (traco, grade) = celulas::inserir_traco(modelo, &[a, b], false)?;
    let planos = celulas::planos(modelo, &grade, &traco, None, true);
    refazer_planos(modelo, &planos, &traco)
}

/// Retângulo ou círculo: insere o contorno fechado e refaz o plano da forma e os das faces que contêm cada lado.
/// Devolve o traço (com as arestas que nasceram).
fn contorno(modelo: &mut Model, pontos: &[DVec3]) -> anyhow::Result<celulas::Traco> {
    let (traco, grade) = celulas::inserir_traco(modelo, pontos, true)?;
    let normal = geom::newell(pontos).normalize_or_zero();
    let planos = celulas::planos(modelo, &grade, &traco, Some((pontos[0], normal)), false);
    refazer_planos(modelo, &planos, &traco)?;
    Ok(traco)
}

/// Refaz cada plano da lista, uma vez.
fn refazer_planos(
    modelo: &mut Model,
    planos: &[celulas::Plano],
    traco: &celulas::Traco,
) -> anyhow::Result<()> {
    for plano in planos {
        celulas::refazer_plano(modelo, plano, traco)?;
    }
    Ok(())
}

/// Frase da recusa para grupo bloqueado (desenhar e apagar): o núcleo não a tem, então ela vai como `Inconsistente`
/// e o `Display` abaixo a mostra sem o texto do núcleo.
pub(crate) const MENSAGEM_GRUPO_BLOQUEADO: &str = "o grupo está bloqueado";

/// Recusa para grupo bloqueado: a mesma frase para desenhar e para apagar, antes de qualquer mudança.
fn erro_grupo_bloqueado() -> ErroDesenho {
    ErroDesenho::Nucleo(ErroLivre::Inconsistente(
        MENSAGEM_GRUPO_BLOQUEADO.to_string(),
    ))
}

/// Apagar a aresta `e`, quando ela separa duas faces coplanares do mesmo lado (e não é de borda de uma face só).
///
/// Coplanares é o ângulo entre as normais menor que 1e-9 (cosseno), e todos os vértices de cada face a no máximo a
/// folga de plano da outra (`celulas::folga_do_plano`, 2 µm numa face plana). Só o ângulo não basta: a 0,5 grau,
/// 1 grau ou 2,5 grau, duas águas têm cosseno acima de 0,999 e não são uma face. A divisória as juntaria em uma
/// só, deixando a aresta.
fn e_divisoria(modelo: &Model, e: Id) -> bool {
    let Some(ed) = modelo.edges.get(&e) else {
        return false;
    };
    let faces = modelo.faces_using_edge(ed.a, ed.b);
    match faces[..] {
        [f1, f2] => {
            let (n1, n2) = (
                modelo.normal(f1).normalize_or_zero(),
                modelo.normal(f2).normalize_or_zero(),
            );
            n1.dot(n2) > 1.0 - 1e-9
                && todos_no_plano_da_outra(modelo, f1, f2, n2)
                && todos_no_plano_da_outra(modelo, f2, f1, n1)
        }
        _ => false,
    }
}

/// Os vértices de `de` (de fora e dos furos) estão a no máximo a folga de plano de `sobre` do plano dela, de normal
/// `n_sobre` (um ponto dela é o plano).
fn todos_no_plano_da_outra(modelo: &Model, de: Id, sobre: Id, n_sobre: DVec3) -> bool {
    let Some(base) = modelo
        .faces
        .get(&sobre)
        .and_then(|f| f.outer.first())
        .map(|v| modelo.p(*v))
    else {
        return false;
    };
    let Some(face) = modelo.faces.get(&de) else {
        return false;
    };
    let folga = celulas::folga_do_plano(modelo, sobre);
    face.loops().all(|laco| {
        laco.iter()
            .all(|v| (modelo.p(*v) - base).dot(n_sobre).abs() <= folga)
    })
}

/// Tira as divisórias (arestas de `divisorias`, todas entre faces coplanares do mesmo lado) e refaz cada plano uma
/// vez, no grupo da aresta (o grupo ativo é posto em cada uma e volta ao fim). O plano é o da primeira face que usa a
/// aresta; uma aresta sem face só sai.
fn tirar_divisorias(modelo: &mut Model, divisorias: &[Id]) -> anyhow::Result<()> {
    let mut planos: Vec<(Option<Id>, celulas::Plano)> = Vec::new();
    let mut tocados = BTreeSet::new();
    for e in divisorias {
        let Some(ed) = modelo.edges.get(e).cloned() else {
            continue;
        };
        tocados.insert(ed.a);
        tocados.insert(ed.b);
        let Some(&f) = modelo.faces_using_edge(ed.a, ed.b).first() else {
            continue;
        };
        let n = modelo.normal(f).normalize_or_zero();
        let p0 = modelo.p(modelo.faces[&f].outer[0]);
        let folga = celulas::folga_do_plano(modelo, f);
        match planos.iter_mut().find(|(g1, pl)| {
            *g1 == ed.group && pl.n.dot(n).abs() > 1.0 - 1e-9 && (p0 - pl.p0).dot(pl.n).abs() < 1e-6
        }) {
            // o mesmo plano de outra divisória: vale a maior folga
            Some((_, pl)) => pl.folga = pl.folga.max(folga),
            None => planos.push((ed.group, celulas::Plano { p0, n, folga })),
        }
    }
    for e in divisorias {
        modelo.edges.remove(e);
    }
    // o traço vazio: as células só mudam pelos vértices tocados (as pontas das divisórias)
    let mut vazio = celulas::Traco::vazio();
    vazio.tocados = tocados;
    let antes = modelo.active_group;
    for (grupo, plano) in planos {
        modelo.active_group = grupo;
        celulas::refazer_plano(modelo, &plano, &vazio)?;
    }
    modelo.active_group = antes;
    Ok(())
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

// ----- contorno paralelo (etapa 2C, parte D) -------------------------------------------------------------------------

/// Contorno paralelo de `face` (só o contorno externo; os furos não entram): o contorno deslocado `distancia` metros,
/// para dentro se positiva e para fora se negativa. Grava com o mesmo caminho do retângulo (`contorno`), no grupo da
/// face. Cada lado anda paralelo; cada canto é a interseção dos lados vizinhos. As arestas de uma curva ganham uma
/// `curve` nova por curva de origem, para que apagar uma apague a curva inteira.
///
/// Recusa (`NaoCabe`) quando a distância não cabe no contorno (ver `paralelo.rs`). Distância menor que 0,01 mm não é
/// desenho: recusa com `Medida`.
pub fn contorno_paralelo(
    m: &mut ModeloLivre,
    face: Id,
    distancia: f64,
    prazo: Option<Duration>,
) -> Result<Desenhado, ErroDesenho> {
    if !distancia.is_finite() {
        return Err(ErroDesenho::Medida(
            "há uma medida que não é um número (NaN ou infinito)",
        ));
    }
    if distancia.abs() < MENOR_MEDIDA_M {
        return Err(ErroDesenho::Medida("a distância é menor que 0,01 mm"));
    }
    let (contexto, pontos_e_origens, curvas_de_entrada) = {
        let modelo = m.modelo();
        let f = modelo.faces.get(&face).ok_or_else(sem_face)?;
        let contorno_entrada = modelo.pts(&f.outer);
        let deslocado = deslocar_contorno(&contorno_entrada, distancia)?;
        let curvas = curvas_das_arestas(modelo, &f.outer);
        (f.group, deslocado, curvas)
    };
    conferir_grupo(m, contexto)?;
    let curva_do_lado: Vec<Option<Id>> = pontos_e_origens
        .origens
        .iter()
        .map(|k| curvas_de_entrada[*k])
        .collect();
    let pontos = pontos_e_origens.pontos;
    operar_desenho(m, contexto, prazo, |modelo| {
        let traco = contorno(modelo, &pontos)?;
        // Meio de cada aresta nova: ela está sobre um lado do contorno deslocado (ou sobre um pedaço dele).
        let meios: Vec<(Id, DVec3)> = traco
            .nascidas
            .iter()
            .filter_map(|id| {
                let e = modelo.edges.get(id)?;
                Some((*id, (modelo.p(e.a) + modelo.p(e.b)) * 0.5))
            })
            .collect();
        let mut curva_nova: BTreeMap<Id, Id> = BTreeMap::new();
        for (id, meio) in meios {
            let lado = (0..pontos.len()).find(|j| {
                ponto_no_segmento(meio, pontos[*j], pontos[(*j + 1) % pontos.len()]).0
                    < TOLERANCIA_DE_ARESTA_M
            });
            let Some(origem) = lado.and_then(|j| curva_do_lado[j]) else {
                continue;
            };
            let curva = match curva_nova.get(&origem) {
                Some(c) => *c,
                None => {
                    let c = proximo_id(modelo)?;
                    curva_nova.insert(origem, c);
                    c
                }
            };
            if let Some(e) = modelo.edges.get_mut(&id) {
                e.curve = Some(curva);
            }
        }
        Ok(())
    })
}

/// Os pontos do contorno paralelo de `face` (ver `contorno_paralelo`), em metros, na ordem dos lados. A prévia e a
/// gravação usam esta mesma conta.
pub fn pontos_do_contorno_paralelo(
    m: &ModeloLivre,
    face: Id,
    distancia: f64,
) -> Result<Vec<DVec3>, ErroDesenho> {
    let modelo = m.modelo();
    let f = modelo.faces.get(&face).ok_or_else(sem_face)?;
    Ok(deslocar_contorno(&modelo.pts(&f.outer), distancia)?.pontos)
}

/// O mesmo que `pontos_do_contorno_paralelo`, para um contorno já tirado do modelo (`contorno`, na ordem dos lados, em
/// metros). É o que a tela guarda ao pegar a face, para a prévia não refazer a cópia do modelo a cada movimento.
pub fn pontos_do_contorno_paralelo_de(
    contorno: &[DVec3],
    distancia: f64,
) -> Result<Vec<DVec3>, ErroDesenho> {
    Ok(deslocar_contorno(contorno, distancia)?.pontos)
}

/// A distância de `ponto` ao contorno externo `contorno` (na ordem dos lados, metros), no plano dele: sem sinal, e se o
/// ponto está dentro. `None` se o contorno não tem três pontos ou não tem plano.
pub fn distancia_ao_contorno(contorno: &[DVec3], ponto: DVec3) -> Option<(f64, bool)> {
    let n = contorno.len();
    if n < 3 {
        return None;
    }
    let normal = geom::newell(contorno);
    if normal == DVec3::ZERO {
        return None;
    }
    let (u, v) = geom::basis(normal);
    let poli = geom::to2d(contorno, u, v);
    let q = geom::to2d(&[ponto], u, v)[0];
    let perto = (0..n)
        .map(|i| distancia_2d_ao_segmento(q, poli[i], poli[(i + 1) % n]))
        .fold(f64::INFINITY, f64::min);
    perto.is_finite().then(|| (perto, geom::inside(q, &poli)))
}

/// Os pontos deslocados de um contorno, e o índice do lado de origem de cada um.
struct Deslocado {
    pontos: Vec<DVec3>,
    origens: Vec<usize>,
}

/// A conta do contorno paralelo, no plano do contorno: o plano é o da normal de Newell, a origem é o primeiro vértice.
fn deslocar_contorno(contorno: &[DVec3], distancia: f64) -> Result<Deslocado, ErroDesenho> {
    if !distancia.is_finite() || !contorno.iter().all(|p| p.is_finite()) {
        return Err(ErroDesenho::Medida(
            "há uma medida que não é um número (NaN ou infinito)",
        ));
    }
    if contorno.len() < 3 {
        return Err(ErroDesenho::NaoCabe);
    }
    let normal = geom::newell(contorno);
    if normal == DVec3::ZERO {
        return Err(ErroDesenho::NaoCabe);
    }
    let (u, v) = geom::basis(normal);
    let o = contorno[0];
    let plano: Vec<DVec2> = contorno
        .iter()
        .map(|p| {
            let r = *p - o;
            DVec2::new(r.dot(u), r.dot(v))
        })
        .collect();
    let saida = paralelo::deslocar(&plano, distancia).map_err(|_| ErroDesenho::NaoCabe)?;
    // Um lado de até 1 µm não chega ao modelo: o núcleo solda as pontas dele, e o contorno gravado não seria o da
    // prévia (um quadrado de 1 µm virava uma aresta perdida; um círculo de 360 lados, um de 60).
    let n = saida.len();
    if (0..n).any(|i| saida[i].0.distance(saida[(i + 1) % n].0) <= 2.0 * TOLERANCIA_DE_ARESTA_M) {
        return Err(ErroDesenho::NaoCabe);
    }
    Ok(Deslocado {
        pontos: saida.iter().map(|(q, _)| o + u * q.x + v * q.y).collect(),
        origens: saida.iter().map(|(_, k)| *k).collect(),
    })
}

/// A curva de cada lado do contorno (`contorno` são os ids dos vértices, na ordem), `None` nos lados retos.
fn curvas_das_arestas(modelo: &Model, contorno: &[Id]) -> Vec<Option<Id>> {
    let n = contorno.len();
    let mut curva_de: HashMap<(Id, Id), Id> = HashMap::new();
    for e in modelo.edges.values() {
        if let Some(c) = e.curve {
            curva_de.insert(chave(e.a, e.b), c);
        }
    }
    (0..n)
        .map(|k| {
            curva_de
                .get(&chave(contorno[k], contorno[(k + 1) % n]))
                .copied()
        })
        .collect()
}

/// Distância de `q` ao segmento `a`-`b`, no plano (2D).
fn distancia_2d_ao_segmento(q: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 == 0.0 {
        0.0
    } else {
        ((q - a).dot(ab) / len2).clamp(0.0, 1.0)
    };
    q.distance(a + ab * t)
}

/// A face que não existe mais (o id não está no modelo).
fn sem_face() -> ErroDesenho {
    ErroDesenho::Nucleo(ErroLivre::Inconsistente(
        "a face escolhida não existe mais".to_string(),
    ))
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
        _ if m.modelo().locked_by(contexto).is_some() => Err(erro_grupo_bloqueado()),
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

#[cfg(test)]
mod testes_de_levar {
    //! `levar_ao_plano_de_todos` tem de dar o mesmo que levar cada ponto com `levar_ao_plano_antigo`, a versão que
    //! varria o modelo inteiro por ponto (guardada aqui só como referência do teste diferencial).
    use super::*;

    /// A versão antiga, verbatim: varre vértices, arestas e faces do modelo para cada ponto.
    fn levar_ao_plano_antigo(modelo: &Model, contexto: Contexto, p: DVec3) -> DVec3 {
        let no_grupo = |g: Option<Id>| g == contexto;
        for v in modelo.vertices.values() {
            if no_grupo(v.group) && v.p.distance(p) < sketchcraft::model::WELD {
                return v.p;
            }
        }
        let mut melhor_aresta: Option<(f64, DVec3)> = None;
        for e in modelo.edges.values().filter(|e| no_grupo(e.group)) {
            let (a, b) = (modelo.p(e.a), modelo.p(e.b));
            let (d, perto) = ponto_no_segmento(p, a, b);
            if d < TOLERANCIA_DE_ARESTA_M && melhor_aresta.is_none_or(|(d0, _)| d < d0) {
                melhor_aresta = Some((d, perto));
            }
        }
        if let Some((d, perto)) = melhor_aresta {
            return if d < 1e-12 { p } else { perto };
        }
        let mut melhor: Option<(f64, Id, DVec3)> = None;
        for (&f, face) in &modelo.faces {
            if !no_grupo(face.group) || face.outer.len() < 3 {
                continue;
            }
            let contorno = modelo.pts(&face.outer);
            let n = geom::newell(&contorno);
            if n == DVec3::ZERO {
                continue;
            }
            let desvio = (p - contorno[0]).dot(n);
            if desvio.abs() > DESVIO_DE_PLANO_M {
                continue;
            }
            let q = p - n * desvio;
            let (u, v) = geom::basis(n);
            let q2 = geom::to2d(&[q], u, v)[0];
            if !geom::inside_or_on(q2, &geom::to2d(&contorno, u, v)) {
                continue;
            }
            let em_furo = face
                .holes
                .iter()
                .any(|h| geom::inside(q2, &geom::to2d(&modelo.pts(h), u, v)));
            if em_furo {
                continue;
            }
            let melhor_ate_aqui = melhor.is_none_or(|(d, g, _)| (desvio.abs(), f) < (d, g));
            if melhor_ate_aqui {
                melhor = Some((desvio.abs(), f, q));
            }
        }
        melhor.map_or(p, |(_, _, q)| q)
    }

    /// Gerador pseudoaleatório (xorshift): a mesma sequência em toda rodada.
    struct Sorteio(u64);
    impl Sorteio {
        fn prox(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        /// Um número em [0, k).
        fn ate(&mut self, k: u64) -> u64 {
            (self.prox() >> 11) % k
        }
        /// Um número em [0, 1).
        fn real(&mut self) -> f64 {
            (self.prox() >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    #[test]
    fn mesmo_resultado_que_levar_um_a_um_em_modelos_com_linhas_e_faces() {
        // Um plano com linhas e retângulos em grade de 5 cm, e pontos em grade, na grade com desvio de 1 µm e de
        // 5 µm, e pontos soltos: os casos de vértice, de aresta, de face, de furo e de fora de tudo.
        for semente in 0..12u64 {
            let mut r = Sorteio(semente * 7919 + 13);
            let mut m = ModeloLivre::novo();
            for _ in 0..14 {
                let (a, b) = (r.ate(12) as f64 * 0.05, r.ate(12) as f64 * 0.05);
                let (c, d) = (r.ate(12) as f64 * 0.05, r.ate(12) as f64 * 0.05);
                let _ = super::desenhar_linha(
                    &mut m,
                    None,
                    DVec3::new(a, b, 0.0),
                    DVec3::new(c, d, 0.0),
                    None,
                );
            }
            for _ in 0..4 {
                let (x, y) = (r.ate(12) as f64 * 0.05, r.ate(12) as f64 * 0.05);
                let _ = super::desenhar_retangulo(
                    &mut m,
                    None,
                    [
                        DVec3::new(x, y, 0.0),
                        DVec3::new(x + 0.1, y, 0.0),
                        DVec3::new(x + 0.1, y + 0.1, 0.0),
                        DVec3::new(x, y + 0.1, 0.0),
                    ],
                    None,
                );
            }
            let mut pontos = Vec::new();
            for _ in 0..200 {
                let base = DVec3::new(r.ate(12) as f64 * 0.05, r.ate(12) as f64 * 0.05, 0.0);
                let desvio = [0.0, 1e-6, -1e-6, 5e-6, -5e-6, 2e-5][r.ate(6) as usize];
                let livre = DVec3::new(
                    r.real() * 0.7 - 0.05,
                    r.real() * 0.7 - 0.05,
                    r.real() * 1e-4,
                );
                let p = match r.ate(3) {
                    0 => base + DVec3::new(0.0, 0.0, desvio),
                    1 => base + DVec3::new(desvio, 0.0, 0.0),
                    _ => livre,
                };
                pontos.push(p);
            }
            let um_a_um: Vec<DVec3> = pontos
                .iter()
                .map(|p| levar_ao_plano_antigo(m.modelo(), None, *p))
                .collect();
            let de_uma_vez = levar_ao_plano_de_todos(m.modelo(), None, &pontos);
            assert_eq!(de_uma_vez.len(), um_a_um.len());
            for (i, (novo, velho)) in de_uma_vez.iter().zip(&um_a_um).enumerate() {
                assert!(
                    novo.to_array().map(f64::to_bits) == velho.to_array().map(f64::to_bits),
                    "semente {semente}, ponto {i} {:?}: de uma vez {novo:?}, um a um {velho:?}",
                    pontos[i]
                );
            }
        }
    }

    #[test]
    fn mesmo_resultado_em_faces_inclinadas_dentro_de_um_grupo() {
        // Caixas (faces em seis direções) giradas em torno de um eixo qualquer, num grupo, com um retângulo e um
        // círculo desenhados numa face; ao lado, uma caixa igual em outro grupo, que não pode puxar ponto nenhum. Os
        // pontos caem perto de vértices, arestas, faces e do furo, com desvio de 0 a 12 micrômetros em qualquer direção.
        let mut levados = 0;
        for semente in 0..12u64 {
            let mut r = Sorteio(semente * 6007 + 29);
            let eixo = DVec3::new(r.real() - 0.5, r.real() - 0.5, r.real() + 0.1).normalize();
            // Uma em três sem giro: na face reta, a caixa dela não tem espessura, e só a folga do filtro a acha.
            let angulo = if semente % 3 == 0 {
                0.0
            } else {
                r.real() * 3.0
            };
            let giro = glam::DQuat::from_axis_angle(eixo, angulo);
            let q =
                |x: f64, y: f64, z: f64| giro * DVec3::new(x, y, z) + DVec3::new(0.4, -0.2, 0.1);
            let caixa = |x: f64| {
                sketchcraft::csg::prism(
                    &[
                        q(x, 0.0, 0.0),
                        q(x + 0.6, 0.0, 0.0),
                        q(x + 0.6, 0.4, 0.0),
                        q(x, 0.4, 0.0),
                    ],
                    giro * DVec3::new(0.0, 0.0, 0.75),
                    None,
                )
            };
            let mut m = ModeloLivre::novo();
            let g = m
                .operar(None, |md| {
                    let g = sketchcraft::csg::to_group(md, &caixa(0.0), "A")?;
                    sketchcraft::csg::to_group(md, &caixa(0.6), "B")?;
                    Ok(g)
                })
                .expect("caixas");
            super::desenhar_retangulo(
                &mut m,
                Some(g),
                [
                    q(0.1, 0.1, 0.75),
                    q(0.3, 0.1, 0.75),
                    q(0.3, 0.3, 0.75),
                    q(0.1, 0.3, 0.75),
                ],
                None,
            )
            .expect("retângulo");
            let _ = super::desenhar_circulo(
                &mut m,
                Some(g),
                q(0.45, 0.2, 0.75),
                giro * DVec3::Z,
                giro * DVec3::X,
                0.08,
                24,
                None,
            );
            // lotes pequenos e grandes: a caixa do lote muda, o resultado de cada ponto não
            for lote in [1usize, 1, 1, 1, 3, 60] {
                let pontos: Vec<DVec3> = (0..lote)
                    .map(|_| {
                        let (x, y, z) = (
                            r.ate(25) as f64 * 0.05,
                            r.ate(9) as f64 * 0.05,
                            r.ate(16) as f64 * 0.05,
                        );
                        let na_face = match r.ate(4) {
                            // um canto de uma das duas caixas
                            3 => q(
                                r.ate(3) as f64 * 0.6,
                                r.ate(2) as f64 * 0.4,
                                r.ate(2) as f64 * 0.75,
                            ),
                            0 => q(x, y, 0.75),
                            1 => q(x, 0.0, z),
                            _ => q(0.6, y, z),
                        };
                        let d = DVec3::new(r.real() - 0.5, r.real() - 0.5, r.real() - 0.5)
                            .normalize_or_zero();
                        na_face + d * [0.0, 0.5e-6, 1.5e-6, 5e-6, 9.99e-6, 12e-6][r.ate(6) as usize]
                    })
                    .collect();
                let de_uma_vez = levar_ao_plano_de_todos(m.modelo(), Some(g), &pontos);
                for (p, novo) in pontos.iter().zip(&de_uma_vez) {
                    let velho = levar_ao_plano_antigo(m.modelo(), Some(g), *p);
                    levados += usize::from(velho != *p);
                    assert_eq!(
                        novo.to_array().map(f64::to_bits),
                        velho.to_array().map(f64::to_bits),
                        "semente {semente}, lote {lote}, ponto {p:?}"
                    );
                }
            }
        }
        assert!(
            levados > 200,
            "só {levados} pontos foram levados: a prova ficaria fraca"
        );
    }

    #[test]
    fn sem_pontos_nao_ha_o_que_levar() {
        let m = ModeloLivre::novo();
        assert!(levar_ao_plano_de_todos(m.modelo(), None, &[]).is_empty());
    }
}
