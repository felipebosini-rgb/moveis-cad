//! Transformar (etapa 2D, parte B): o cálculo de mover, girar e escalar o que está escolhido, recusando o que estragaria
//! a peça. Nada de tela aqui.
//!
//! Tudo em metros `f64`, no sistema do objeto, com a matriz `DMat4`. Não se usa `Model::transform`, `rotate`, `scale`,
//! `duplicate` nem `array` do núcleo: eles não veem contato, trituram a face rígida e aceitam o que estraga. A
//! conferência é deste módulo (regra B7, a da sonda E) e roda **dentro** da porta `operar_mantendo_solido`, antes de a
//! primeira posição ser escrita. Assim a porta recusa o que ficaria aberto ou do avesso, e esta função recusa o resto.
//!
//! Grupos não se enxergam: cada grupo é conferido sozinho, e vale tudo ou nada. Peça inteira com volume que chega
//! perto de outra peça do mesmo grupo passa para grupo próprio (B9), em vez de ser recusada ou fundida.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::time::Duration;

use anyhow::anyhow;
use glam::{DMat4, DVec2, DVec3};
use sketchcraft::clock::Instant;
use sketchcraft::deadline;
use sketchcraft::geom;
use sketchcraft::model::{Edge, Face, Group, Id, Model, Vertex};

use crate::alvos::{AlvoRef, AlvosLivres};
use crate::celulas;
use crate::desenho::{
    Contexto, ContornoDaCopia, ErroDesenho, MENSAGEM_GRUPO_BLOQUEADO, contexto_dos_pontos,
    desenhar_formas,
};
use crate::grupos::{Bloqueio, FiltroDeGrupo, GruposDoUsuario, bloqueio_do_grupo, expandir_grupo};
use crate::seguro::{ErroLivre, ModeloLivre, abaixo_do_minimo, largura};

/// Aresta mais curta que isto some (B4), e a caixa de poda cresce por isto (B7).
pub const MENOR_MEDIDA_M: f64 = 1e-5;
/// ε do briefing: 1 µm. Distância entre dois triângulos que não partilham canto, e o teto da regra de encostar.
const EPS: f64 = 1e-6;
/// Tolerância para um canto cair sobre um lado da triangulação (passada conforme, B7): 0,1 µm.
const SOBRE_LADO: f64 = 1e-7;
/// Triângulo com área menor que isto, nas posições novas, não entra na conferência.
const AREA_MINIMA_TRI: f64 = 1e-12;
/// Desvio das posições novas abaixo do qual a face continua plana (B6).
const PLANO_NOVO: f64 = 1e-6;

/// Motivo pelo qual a transformação foi recusada. O `Display` são as frases da lista do C7 do plano (a tela mostra o
/// erro por `to_string()`).
#[derive(Debug, Clone, PartialEq)]
pub enum ErroTransformar {
    /// Nenhum alvo válido (todos sumiram, ou a escolha estava vazia).
    NadaEscolhido,
    /// A matriz tem número que não é finito, não é afim, é singular ou tem colunas fora de 1e-6..1e6.
    MatrizInvalida,
    /// Uma aresta ou uma face ficaria sem tamanho.
    Colapsa,
    /// Uma face sem furo deixaria de ser plana e não dá para dobrá-la (parte F): a diagonal já é aresta do modelo.
    Entorta,
    /// Uma face com furo deixaria de ser plana.
    EntortaComFuro,
    /// Espelho de só uma parte da peça.
    EspelhoParcial,
    /// A peça encostaria em outra parte do desenho, ou a atravessaria.
    Encosta,
    /// A peça ficaria do avesso (volume negativo).
    Avesso,
    /// Uma linha solta, apoiada numa face que muda de forma, ficaria para trás ou por dentro da peça.
    LinhaSolta,
    /// Só linhas soltas (com as pontas) andam, e uma delas encostaria numa face que não anda: no lugar de `Encosta`.
    LinhaNaFace,
    /// A cópia ficaria exatamente no lugar do original: nenhum ponto anda pela matriz.
    NoMesmoLugar,
    /// Algo dentro de um grupo pedido inteiro (`copiar_com`) está bloqueado.
    PecaBloqueadaNoGrupo,
    /// Erro da porta (prazo, sólido aberto, bloqueio, etc.), com a frase do `ErroLivre`.
    Livre(ErroLivre),
}

impl fmt::Display for ErroTransformar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroTransformar::NadaEscolhido => {
                write!(f, "Nada escolhido para transformar. Nada foi alterado.")
            }
            ErroTransformar::MatrizInvalida => write!(f, "Essa medida não serve."),
            ErroTransformar::Colapsa => write!(
                f,
                "Uma aresta ou uma face ficaria sem tamanho. Nada foi alterado."
            ),
            ErroTransformar::Entorta => write!(
                f,
                "Uma face deixaria de ser plana. Mova noutra direção, ou escolha a peça inteira. Nada foi alterado."
            ),
            ErroTransformar::EntortaComFuro => write!(
                f,
                "Face com furo ou desenho não dobra. Escolha a peça inteira ou use Empurrar/Puxar no desenho. Nada foi alterado."
            ),
            ErroTransformar::EspelhoParcial => write!(
                f,
                "Não dá para espelhar só uma parte: escolha a peça inteira."
            ),
            ErroTransformar::Encosta => write!(
                f,
                "Encostaria em outra parte do desenho, ou a atravessaria. Nada foi alterado."
            ),
            ErroTransformar::Avesso => {
                write!(f, "A peça ficaria do avesso. Nada foi alterado.")
            }
            ErroTransformar::LinhaSolta => write!(
                f,
                "Há uma linha solta presa à peça ou sobre uma face que mudaria de forma. Apague a linha ou complete o desenho antes."
            ),
            ErroTransformar::LinhaNaFace => write!(
                f,
                "Uma linha solta não pode ser movida por cima de uma face. Apague a linha e desenhe de novo no lugar certo. Nada foi alterado."
            ),
            ErroTransformar::NoMesmoLugar => write!(f, "A cópia ficaria em cima do original."),
            ErroTransformar::PecaBloqueadaNoGrupo => write!(f, "Há uma peça bloqueada no grupo."),
            // As mesmas frases do Puxar: a mensagem do núcleo vem em inglês e não se mostra.
            ErroTransformar::Livre(ErroLivre::Operacao(_)) => write!(
                f,
                "A forma pedida não cabe no modelo; o modelo continua como estava"
            ),
            ErroTransformar::Livre(ErroLivre::Interno(_)) => {
                write!(f, "Falha interna; o modelo continua como estava")
            }
            ErroTransformar::Livre(ErroLivre::Inconsistente(motivo))
                if motivo == MENSAGEM_GRUPO_BLOQUEADO =>
            {
                write!(f, "{motivo}; o modelo continua como estava")
            }
            ErroTransformar::Livre(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErroTransformar {}

/// O resultado de uma transformação gravada.
#[derive(Debug, Clone, PartialEq)]
pub struct Transformado {
    /// Se algo foi gravado (false: a matriz não move nada e nenhuma instância foi escolhida).
    pub mudou: bool,
    /// Quantas peças foram para grupo próprio (B9).
    pub separadas: usize,
    /// Quantas faces deixariam de ser planas e viraram triângulos (parte F).
    pub dobradas: usize,
    /// Os alvos de entrada que ainda existem.
    pub alvos: Vec<AlvoRef>,
}

/// O resultado de uma cópia gravada (`copiar`).
#[derive(Debug, Clone, PartialEq)]
pub struct Copiado {
    /// Se algo nasceu. Falso só quando o que se copia já existe igual no lugar.
    pub mudou: bool,
    /// O que nasceu: as faces novas (sem as arestas delas), as linhas novas e as instâncias novas.
    /// Com `grupos`, traz também o oculto dos grupos copiados. Os pais novos saem em `grupos`, não aqui.
    pub alvos: Vec<AlvoRef>,
    /// Os pais novos dos grupos pedidos inteiros, na ordem de `OpcoesDaCopia::grupos`. Pedido sem nada dentro, em nenhum
    /// nível, é pulado: a lista pode ser menor que a pedida, e quem precisa do par de cada um não deve casar por posição.
    pub grupos: Vec<u32>,
}

/// O que a cópia leva além da escolha: o filtro de grupo (ver `FiltroDeGrupo`) e os grupos do usuário inteiros que se
/// copiam, cada um com o que há dentro (ver `copiar_com`). O padrão é a cópia de sempre: tudo, nenhum grupo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpcoesDaCopia<'a> {
    pub filtro: FiltroDeGrupo,
    pub grupos: &'a [u32],
}

/// A prévia de uma transformação: as arestas inteiras e esticadas, com a posição **antiga** de cada ponta e a marca de
/// se ela anda (a matriz é aplicada só às pontas que andam, pela tela).
#[derive(Debug, Clone, PartialEq)]
pub struct Previa {
    pub segmentos: Vec<([DVec3; 2], [bool; 2])>,
    /// Passou de 2000 segmentos: fica só a caixa envolvente do que anda (12 arestas).
    pub resumida: bool,
}

/// Limite da prévia completa; acima dele, só a caixa.
const LIMITE_DA_PREVIA: usize = 2000;

/// Classe de uma face ou aresta: nenhum vértice anda (parada), todos andam (inteira) ou só alguns (esticada).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Classe {
    Parada,
    Esticada,
    Inteira,
}

fn classe_de(ids: &[Id], vm: &BTreeSet<Id>) -> Classe {
    let k = ids.iter().filter(|v| vm.contains(v)).count();
    if k == 0 {
        Classe::Parada
    } else if k == ids.len() {
        Classe::Inteira
    } else {
        Classe::Esticada
    }
}

/// O que está escolhido, depois de conferir que cada alvo existe.
#[derive(Default)]
struct Escolha {
    faces: BTreeSet<Id>,
    arestas: BTreeSet<Id>,
    vertices: BTreeSet<Id>,
    instancias: BTreeSet<Id>,
}

impl Escolha {
    fn de(m: &Model, alvos: &[AlvoRef]) -> Self {
        let mut e = Escolha::default();
        for alvo in alvos {
            match *alvo {
                AlvoRef::Face(id) if m.faces.contains_key(&id) => {
                    e.faces.insert(id);
                }
                AlvoRef::Aresta(id) if m.edges.contains_key(&id) => {
                    e.arestas.insert(id);
                }
                AlvoRef::Vertice(id) if m.vertices.contains_key(&id) => {
                    e.vertices.insert(id);
                }
                AlvoRef::Instancia(id) if m.instances.contains_key(&id) => {
                    e.instancias.insert(id);
                }
                _ => {}
            }
        }
        e
    }

    fn vazia(&self) -> bool {
        self.faces.is_empty()
            && self.arestas.is_empty()
            && self.vertices.is_empty()
            && self.instancias.is_empty()
    }

    /// Vm: os vértices de todos os laços das faces escolhidas, as duas pontas das arestas e os vértices escolhidos.
    fn vm(&self, m: &Model) -> BTreeSet<Id> {
        let mut vm = BTreeSet::new();
        for f in &self.faces {
            if let Some(face) = m.faces.get(f) {
                for laco in face.loops() {
                    vm.extend(laco.iter().copied());
                }
            }
        }
        for e in &self.arestas {
            if let Some(ed) = m.edges.get(e) {
                vm.insert(ed.a);
                vm.insert(ed.b);
            }
        }
        vm.extend(self.vertices.iter().copied());
        vm
    }
}

/// Posições antigas e novas (depois da matriz `t`, aplicada só a Vm).
struct Plano<'a> {
    m: &'a Model,
    t: DMat4,
    vm: BTreeSet<Id>,
    /// As faces que entortariam, já em triângulos (F1). Vazio até o B6.
    dobras: BTreeMap<Id, Vec<[Id; 3]>>,
}

impl Plano<'_> {
    fn po(&self, v: Id) -> DVec3 {
        self.m.vertices.get(&v).map_or(DVec3::ZERO, |x| x.p)
    }

    fn pn(&self, v: Id) -> DVec3 {
        let p = self.po(v);
        if self.vm.contains(&v) {
            self.t.transform_point3(p)
        } else {
            p
        }
    }

    fn anda(&self, v: Id) -> bool {
        self.vm.contains(&v)
    }

    fn pts_o(&self, ids: &[Id]) -> Vec<DVec3> {
        ids.iter().map(|v| self.po(*v)).collect()
    }

    fn pts_n(&self, ids: &[Id]) -> Vec<DVec3> {
        ids.iter().map(|v| self.pn(*v)).collect()
    }

    fn classe_face(&self, f: &Face) -> Classe {
        let todos: Vec<Id> = f.loops().flatten().copied().collect();
        classe_de(&todos, &self.vm)
    }

    fn classe_aresta(&self, e: &Edge) -> Classe {
        classe_de(&[e.a, e.b], &self.vm)
    }
}

// ----------------------------------------------------------------------------------------------------- a matriz (B2)

/// Matriz aceitável: tudo finito, última linha (0, 0, 0, 1), |determinante| ≥ 1e-9 e colunas de 1e-6 a 1e6.
fn matriz_valida(t: &DMat4) -> bool {
    let colunas = [t.x_axis, t.y_axis, t.z_axis, t.w_axis];
    if colunas
        .iter()
        .any(|c| !(c.x.is_finite() && c.y.is_finite() && c.z.is_finite() && c.w.is_finite()))
    {
        return false;
    }
    let ultima = [t.x_axis.w, t.y_axis.w, t.z_axis.w, t.w_axis.w];
    if ultima[0].abs() > 1e-9
        || ultima[1].abs() > 1e-9
        || ultima[2].abs() > 1e-9
        || (ultima[3] - 1.0).abs() > 1e-9
    {
        return false;
    }
    let (x, y, z) = (
        t.x_axis.truncate(),
        t.y_axis.truncate(),
        t.z_axis.truncate(),
    );
    if x.dot(y.cross(z)).abs() < 1e-9 {
        return false;
    }
    [x, y, z].iter().all(|c| (1e-6..=1e6).contains(&c.length()))
}

fn determinante3(t: &DMat4) -> f64 {
    t.x_axis
        .truncate()
        .dot(t.y_axis.truncate().cross(t.z_axis.truncate()))
}

/// Translação, giro ou escala uniforme (B10): as três colunas com o mesmo comprimento e dois a dois perpendiculares.
fn rigida_ou_uniforme(t: &DMat4) -> bool {
    let c = [
        t.x_axis.truncate(),
        t.y_axis.truncate(),
        t.z_axis.truncate(),
    ];
    let l = c.map(|v| v.length());
    if l[0] == 0.0 {
        return false;
    }
    let mesmo = (l[1] - l[0]).abs() <= 1e-9 * l[0] && (l[2] - l[0]).abs() <= 1e-9 * l[0];
    let perpendiculares = [(0, 1), (0, 2), (1, 2)]
        .iter()
        .all(|(i, j)| (c[*i].dot(c[*j]) / (l[*i] * l[*j])).abs() < 1e-9);
    mesmo && perpendiculares
}

// --------------------------------------------------------------------------------------------- pares e distâncias

/// Ponto a segmento (distância).
fn pt_seg(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    let l2 = d.length_squared();
    if l2 == 0.0 {
        return p.distance(a);
    }
    p.distance(a + d * ((p - a).dot(d) / l2).clamp(0.0, 1.0))
}

/// Segmento a segmento (distância).
fn seg_seg(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> f64 {
    let mut melhor = pt_seg(a, c, d)
        .min(pt_seg(b, c, d))
        .min(pt_seg(c, a, b))
        .min(pt_seg(d, a, b));
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, uv, vv, uw, vw) = (u.dot(u), u.dot(v), v.dot(v), u.dot(w), v.dot(w));
    let den = uu * vv - uv * uv;
    if den > 1e-12 * uu * vv {
        let (s, t) = ((uv * vw - vv * uw) / den, (uu * vw - uv * uw) / den);
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            melhor = melhor.min((a + u * s).distance(c + v * t));
        }
    }
    melhor
}

/// Ponto a triângulo (distância): no plano se cai dentro, senão a menor distância às bordas.
fn pt_tri(p: DVec3, t: &[DVec3; 3]) -> f64 {
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    let borda = pt_seg(p, t[0], t[1])
        .min(pt_seg(p, t[1], t[2]))
        .min(pt_seg(p, t[2], t[0]));
    let l = n.length();
    if l == 0.0 {
        return borda;
    }
    let n = n / l;
    let d = (p - t[0]).dot(n);
    let q = p - n * d;
    let dentro = (0..3).all(|i| (t[(i + 1) % 3] - t[i]).cross(q - t[i]).dot(n) >= 0.0);
    if dentro { d.abs() } else { borda }
}

/// Segmento a triângulo: zero se fura o triângulo; senão a menor entre as pontas e os lados.
fn seg_tri(a: DVec3, b: DVec3, t: &[DVec3; 3]) -> f64 {
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    let (d0, d1) = ((a - t[0]).dot(n), (b - t[0]).dot(n));
    if d0 * d1 < 0.0 {
        let q = a + (b - a) * (d0 / (d0 - d1));
        if (0..3).all(|i| (t[(i + 1) % 3] - t[i]).cross(q - t[i]).dot(n) >= 0.0) {
            return 0.0;
        }
    }
    let mut melhor = pt_tri(a, t).min(pt_tri(b, t));
    for i in 0..3 {
        melhor = melhor.min(seg_seg(a, b, t[i], t[(i + 1) % 3]));
    }
    melhor
}

/// Triângulo a triângulo (distância mínima).
fn tri_tri(x: &[DVec3; 3], y: &[DVec3; 3]) -> f64 {
    let mut melhor = f64::MAX;
    for i in 0..3 {
        melhor = melhor
            .min(seg_tri(x[i], x[(i + 1) % 3], y))
            .min(seg_tri(y[i], y[(i + 1) % 3], x));
    }
    melhor
}

/// Um par de triângulos encosta (B7): sem canto comum, pela distância; com um canto, pelos lados opostos; com uma
/// aresta, pelas perpendiculares (as duas faces dobradas uma sobre a outra, ou um lado sem altura).
fn tri_encosta(ids_a: &[Id], ids_b: &[Id], x: &[DVec3; 3], y: &[DVec3; 3]) -> bool {
    let comuns: Vec<Id> = ids_a
        .iter()
        .copied()
        .filter(|v| ids_b.contains(v))
        .collect();
    match comuns.len() {
        0 => tri_tri(x, y) <= EPS,
        1 => {
            let c = comuns[0];
            let oa: Vec<DVec3> = (0..3).filter(|k| ids_a[*k] != c).map(|k| x[k]).collect();
            let ob: Vec<DVec3> = (0..3).filter(|k| ids_b[*k] != c).map(|k| y[k]).collect();
            seg_tri(oa[0], oa[1], y) <= EPS || seg_tri(ob[0], ob[1], x) <= EPS
        }
        2 => {
            let pos = |v: Id| -> DVec3 {
                let k = ids_a.iter().position(|q| *q == v).unwrap_or(0);
                x[k]
            };
            let e0 = pos(comuns[0]);
            let e1 = pos(comuns[1]);
            let pa = (0..3)
                .find(|k| !comuns.contains(&ids_a[*k]))
                .map_or(DVec3::ZERO, |k| x[k]);
            let pb = (0..3)
                .find(|k| !comuns.contains(&ids_b[*k]))
                .map_or(DVec3::ZERO, |k| y[k]);
            let e = (e1 - e0).normalize_or_zero();
            let ha = (pa - e0) - e * (pa - e0).dot(e);
            let hb = (pb - e0) - e * (pb - e0).dot(e);
            let (la, lb) = (ha.length(), hb.length());
            if la == 0.0 || lb == 0.0 {
                return true;
            }
            ha.dot(hb) > 0.0 && (ha / la).cross(hb / lb).length() * la.min(lb) <= EPS
        }
        _ => true,
    }
}

// ------------------------------------------------------------------------------------------ triangulação conforme

/// Se `p` cai sobre o lado (a, b), a menos de `SOBRE_LADO`, estritamente entre as pontas.
fn sobre_lado(p: DVec3, a: DVec3, b: DVec3) -> bool {
    let d = b - a;
    let l2 = d.length_squared();
    if l2 == 0.0 {
        return false;
    }
    let s = (p - a).dot(d) / l2;
    s > 0.0 && s < 1.0 && p.distance(a + d * s) <= SOBRE_LADO
}

/// Passada conforme (B7): tira o triângulo com canto repetido, o que tem o canto oposto sobre um lado, e divide o que
/// tem outro canto da face sobre um lado. Repete até nada mudar, nas mesmas posições em que triangulou.
fn conformar(tris: Vec<[Id; 3]>, ids: &[Id], pos: &impl Fn(Id) -> DVec3) -> Vec<[Id; 3]> {
    let mut t: Vec<[Id; 3]> = tris
        .into_iter()
        .filter(|x| x[0] != x[1] && x[1] != x[2] && x[2] != x[0])
        .collect();
    loop {
        let mut mudou = false;
        let mut saida = Vec::with_capacity(t.len());
        for tri in t {
            deadline::poll();
            let p = tri.map(pos);
            let sobre_oposto = (0..3).any(|k| sobre_lado(p[(k + 2) % 3], p[k], p[(k + 1) % 3]));
            if sobre_oposto {
                mudou = true;
                continue;
            }
            let mut dividido = None;
            'busca: for k in 0..3 {
                let (a, b, o) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
                let (pa, pb) = (pos(a), pos(b));
                for &c in ids {
                    if c == a || c == b || c == o {
                        continue;
                    }
                    if sobre_lado(pos(c), pa, pb) {
                        dividido = Some((a, b, o, c));
                        break 'busca;
                    }
                }
            }
            match dividido {
                Some((a, b, o, c)) => {
                    saida.push([a, c, o]);
                    saida.push([c, b, o]);
                    mudou = true;
                }
                None => saida.push(tri),
            }
        }
        t = saida;
        if !mudou {
            return t;
        }
    }
}

/// Triângulos conformes de uma face, com os ids dos cantos. `novo`: nas posições novas (face esticada); senão, nas
/// antigas (parada ou inteira). A triangulação é levada aos ids pela posição (bits).
fn triangulos_da_face(
    pl: &Plano,
    face: &Face,
    novo: bool,
) -> Result<Vec<[Id; 3]>, ErroTransformar> {
    let pos = |v: Id| if novo { pl.pn(v) } else { pl.po(v) };
    let ids: Vec<Id> = face.loops().flatten().copied().collect();
    let exterior: Vec<DVec3> = face.outer.iter().map(|v| pos(*v)).collect();
    let furos: Vec<Vec<DVec3>> = face
        .holes
        .iter()
        .map(|h| h.iter().map(|v| pos(*v)).collect())
        .collect();
    let n = geom::newell(&exterior);
    if n == DVec3::ZERO {
        return Err(ErroTransformar::Colapsa);
    }
    let tris = geom::triangulate(&exterior, &furos, n);
    let chave = |q: DVec3| [q.x.to_bits(), q.y.to_bits(), q.z.to_bits()];
    let mut mapa: HashMap<[u64; 3], Id> = HashMap::new();
    for v in &ids {
        mapa.entry(chave(pos(*v))).or_insert(*v);
    }
    let mut saida = Vec::with_capacity(tris.len());
    for t in tris {
        deadline::poll();
        let mut ii = [0; 3];
        for k in 0..3 {
            ii[k] = *mapa.get(&chave(t[k])).ok_or_else(|| {
                ErroTransformar::Livre(ErroLivre::Inconsistente(
                    "a triangulação não confere com os cantos da face".to_string(),
                ))
            })?;
        }
        saida.push(ii);
    }
    Ok(conformar(saida, &ids, &pos))
}

// --------------------------------------------------------------------------------------------- B6: face esticada

/// Face esticada (B6): as posições novas continuam plano? Se sim (`true`), tem de continuar um polígono válido. Se não, a
/// face entortaria: sem furo, `false` (quem chama a dobra); com furo, `EntortaComFuro`.
fn checar_esticada(pl: &Plano, face: &Face) -> Result<bool, ErroTransformar> {
    let ext_o = pl.pts_o(&face.outer);
    let ext_n = pl.pts_n(&face.outer);
    let fur_o: Vec<Vec<DVec3>> = face.holes.iter().map(|h| pl.pts_o(h)).collect();
    let fur_n: Vec<Vec<DVec3>> = face.holes.iter().map(|h| pl.pts_n(h)).collect();
    let no = geom::newell(&ext_o);
    let nn = geom::newell(&ext_n);
    if nn == DVec3::ZERO {
        return Err(ErroTransformar::Colapsa);
    }
    let desvio = |pts: Vec<DVec3>, n: DVec3, p0: DVec3| {
        pts.iter()
            .map(|q| (*q - p0).dot(n).abs())
            .fold(0.0_f64, f64::max)
    };
    let todos_o: Vec<DVec3> = ext_o
        .iter()
        .chain(fur_o.iter().flatten())
        .copied()
        .collect();
    let todos_n: Vec<DVec3> = ext_n
        .iter()
        .chain(fur_n.iter().flatten())
        .copied()
        .collect();
    let dev_o = desvio(todos_o, no, ext_o[0]);
    let dev_n = desvio(todos_n, nn, ext_n[0]);
    if !(dev_n <= PLANO_NOVO || dev_n <= dev_o) {
        return if face.holes.is_empty() {
            Ok(false)
        } else {
            Err(ErroTransformar::EntortaComFuro)
        };
    }
    // (a) lados que não partilham canto não podem passar a menos de ε um do outro
    let lados: Vec<(Id, Id)> = face
        .loops()
        .flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()])))
        .collect();
    for i in 0..lados.len() {
        deadline::poll();
        for j in i + 1..lados.len() {
            let ((a, b), (c, d)) = (lados[i], lados[j]);
            if a == c || a == d || b == c || b == d {
                continue;
            }
            if seg_seg(pl.pn(a), pl.pn(b), pl.pn(c), pl.pn(d)) < EPS {
                return Err(ErroTransformar::Encosta);
            }
        }
    }
    // (b) cada furo: um canto dentro do contorno e fora dos outros furos. O canto que o furo partilha com o outro laço
    // (dois retângulos desenhados canto a canto) está na borda dele, e não diz nada: vale o primeiro que não é comum
    let canto_proprio = |h: &[Id], outro: &[Id]| {
        let k = h.iter().position(|v| !outro.contains(v)).unwrap_or(0);
        pl.pn(h[k])
    };
    let (bu, bv) = geom::basis(nn);
    let contorno2 = geom::to2d(&ext_n, bu, bv);
    for (hi, h) in face.holes.iter().enumerate() {
        deadline::poll();
        let dentro = |outro: &[Id], laco2: &[DVec2]| {
            geom::inside(geom::to2d(&[canto_proprio(h, outro)], bu, bv)[0], laco2)
        };
        if !dentro(&face.outer, &contorno2) {
            return Err(ErroTransformar::Encosta);
        }
        for (hj, g) in face.holes.iter().enumerate() {
            if hi != hj && dentro(g, &geom::to2d(&fur_n[hj], bu, bv)) {
                return Err(ErroTransformar::Encosta);
            }
        }
    }
    // (c) cada furo gira junto com o contorno: os sinais de Newell (nova · antiga) são iguais e nenhum é zero
    let so = nn.dot(no);
    for (hi, h) in fur_n.iter().enumerate() {
        let sh = geom::newell(h).dot(geom::newell(&fur_o[hi]));
        if sh == 0.0 || so == 0.0 || sh.signum() != so.signum() {
            return Err(ErroTransformar::Encosta);
        }
    }
    Ok(true)
}

/// Dobra (F1): os triângulos de uma face sem furo que entortaria, pelas posições antigas.
fn dobrar(pl: &Plano, face: &Face) -> Result<Vec<[Id; 3]>, ErroTransformar> {
    let tris = triangulos_da_face(pl, face, false)?;
    let n = face.outer.len();
    let mut usos: BTreeMap<(Id, Id), usize> = BTreeMap::new();
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *usos.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let lados: BTreeSet<(Id, Id)> = (0..n)
        .map(|i| {
            let (a, b) = (face.outer[i], face.outer[(i + 1) % n]);
            (a.min(b), a.max(b))
        })
        .collect();
    let certa = tris.len() + 2 == n
        && lados.iter().all(|l| usos.get(l) == Some(&1))
        && usos
            .iter()
            .all(|(l, k)| *k == if lados.contains(l) { 1 } else { 2 });
    if !certa {
        return Err(ErroTransformar::Entorta);
    }
    for t in &tris {
        if abaixo_do_minimo(largura(&pl.pts_n(t))) {
            return Err(ErroTransformar::Colapsa);
        }
    }
    Ok(tris)
}

/// Os lados de dentro de uma face dobrada (F3), sem repetir.
fn lados_de_dentro(tris: &[[Id; 3]]) -> BTreeSet<(Id, Id)> {
    let mut vistos = BTreeSet::new();
    let mut dentro = BTreeSet::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let par = (a.min(b), a.max(b));
            if !vistos.insert(par) {
                dentro.insert(par);
            }
        }
    }
    dentro
}

// ---------------------------------------------------------------------------------- B1: linhas soltas apoiadas

/// Arestas que nenhuma face usa.
fn pares_usados(m: &Model) -> BTreeSet<(Id, Id)> {
    let mut usados = BTreeSet::new();
    for face in m.faces.values() {
        for laco in face.loops() {
            for i in 0..laco.len() {
                let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                usados.insert((a.min(b), a.max(b)));
            }
        }
    }
    usados
}

pub(crate) fn arestas_soltas(m: &Model) -> Vec<Id> {
    let usados = pares_usados(m);
    m.edges
        .iter()
        .filter(|(_, e)| !usados.contains(&(e.a.min(e.b), e.a.max(e.b))))
        .map(|(id, _)| *id)
        .collect()
}

/// Vm com as pontas de toda aresta solta apoiada numa face inteira, uma vez só (a linha desenhada anda com a face).
fn vm_com_linhas_apoiadas(m: &Model, mut vm: BTreeSet<Id>, soltas: &[Id]) -> BTreeSet<Id> {
    if soltas.is_empty() {
        return vm;
    }
    let inteiras: Vec<Id> = m
        .faces
        .iter()
        .filter(|(_, f)| f.loops().flatten().all(|v| vm.contains(v)))
        .map(|(id, _)| *id)
        .collect();
    for (e, _) in apoiadas(m, soltas, &inteiras) {
        if let Some(ed) = m.edges.get(&e) {
            vm.insert(ed.a);
            vm.insert(ed.b);
        }
    }
    vm
}

/// Pares (aresta solta, face) em que as duas pontas, nas posições antigas, ficam a até a folga do plano da face **de
/// algum triângulo dela**. Não basta o plano: uma linha noutra peça da mesma altura, ou no mesmo chão, está no plano da
/// face e não tem nada com ela. Só faces do mesmo grupo da aresta, e no máximo uma face por aresta.
pub(crate) fn apoiadas(m: &Model, soltas: &[Id], faces: &[Id]) -> Vec<(Id, Id)> {
    if soltas.is_empty() {
        return Vec::new();
    }
    let mut pendentes: Vec<(Id, Option<Id>, [DVec3; 2])> = soltas
        .iter()
        .filter_map(|e| {
            let ed = m.edges.get(e)?;
            let (a, b) = (m.vertices.get(&ed.a)?, m.vertices.get(&ed.b)?);
            Some((*e, ed.group, [a.p, b.p]))
        })
        .collect();
    let mut saida = Vec::new();
    for f in faces {
        deadline::poll();
        let Some(face) = m.faces.get(f) else { continue };
        let ext = m.pts(&face.outer);
        // a caixa da face, com folga de sobra: a triangulação só é feita se alguma linha cabe nela
        let caixa = caixa_inflada(&ext);
        let folga = celulas::folga_do_plano(m, *f);
        let perto = |q: DVec3| {
            let sobra = DVec3::splat(folga);
            q.cmpge(caixa.0 - sobra).all() && q.cmple(caixa.1 + sobra).all()
        };
        let mut tris: Option<Vec<[DVec3; 3]>> = None;
        pendentes.retain(|(e, grupo, pontas)| {
            if *grupo != face.group || !pontas.iter().all(|q| perto(*q)) {
                return true;
            }
            let tris = tris.get_or_insert_with(|| {
                let furos: Vec<Vec<DVec3>> = face.holes.iter().map(|h| m.pts(h)).collect();
                geom::triangulate(&ext, &furos, geom::newell(&ext))
            });
            let sobre = pontas
                .iter()
                .all(|q| tris.iter().any(|t| pt_tri(*q, t) <= folga));
            if sobre {
                saida.push((*e, *f));
            }
            !sobre
        });
        if pendentes.is_empty() {
            break;
        }
    }
    saida
}

// ------------------------------------------------------------------------------------------- B5: peças e volume

/// Uma peça: faces do mesmo grupo ligadas por vértices comuns (aresta solta não liga).
pub(crate) struct Peca {
    pub(crate) faces: Vec<Id>,
    pub(crate) vertices: BTreeSet<Id>,
    pub(crate) grupo: Option<Id>,
}

pub(crate) fn raiz(pai: &mut [usize], mut x: usize) -> usize {
    while pai[x] != x {
        pai[x] = pai[pai[x]];
        x = pai[x];
    }
    x
}

fn pecas(m: &Model) -> Vec<Peca> {
    pecas_de(m, m.faces.keys().copied().collect())
}

/// As peças só das faces `ids` (a união pelos vértices comuns é entre elas).
pub(crate) fn pecas_de(m: &Model, ids: Vec<Id>) -> Vec<Peca> {
    let mut pai: Vec<usize> = (0..ids.len()).collect();
    let mut dono: HashMap<(Option<Id>, Id), usize> = HashMap::new();
    for (i, f) in ids.iter().enumerate() {
        let face = &m.faces[f];
        for v in face.loops().flatten() {
            match dono.get(&(face.group, *v)) {
                Some(&j) => {
                    let (a, b) = (raiz(&mut pai, i), raiz(&mut pai, j));
                    pai[a] = b;
                }
                None => {
                    dono.insert((face.group, *v), i);
                }
            }
        }
    }
    let mut por_raiz: BTreeMap<usize, Peca> = BTreeMap::new();
    for (i, f) in ids.iter().enumerate() {
        let r = raiz(&mut pai, i);
        let face = &m.faces[f];
        let p = por_raiz.entry(r).or_insert_with(|| Peca {
            faces: Vec::new(),
            vertices: BTreeSet::new(),
            grupo: face.group,
        });
        p.faces.push(*f);
        p.vertices.extend(face.loops().flatten().copied());
    }
    por_raiz.into_values().collect()
}

/// Peça com volume: os vértices não cabem todos na folga do plano de uma face só (posições antigas).
fn tem_volume(pl: &Plano, p: &Peca) -> bool {
    let verts: Vec<DVec3> = p.vertices.iter().map(|v| pl.po(*v)).collect();
    for f in &p.faces {
        let Some(face) = pl.m.faces.get(f) else {
            continue;
        };
        let ext = pl.pts_o(&face.outer);
        let n = geom::newell(&ext);
        if n == DVec3::ZERO {
            continue;
        }
        let folga = celulas::folga_do_plano(pl.m, *f);
        let p0 = ext[0];
        if verts.iter().all(|q| (*q - p0).dot(n).abs() <= folga) {
            return false;
        }
    }
    true
}

/// Peça fechada: toda aresta dela é lado de exatamente duas faces.
fn fechada(m: &Model, p: &Peca) -> bool {
    let mut usos: BTreeMap<(Id, Id), usize> = BTreeMap::new();
    for f in &p.faces {
        let Some(face) = m.faces.get(f) else { continue };
        for laco in face.loops() {
            for i in 0..laco.len() {
                let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                *usos.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    !usos.is_empty() && usos.values().all(|n| *n == 2)
}

/// Volume com sinal de uma peça (soma dos tetraedros dos triângulos), com as posições dadas.
fn volume(faces: &[&Face], pos: impl Fn(Id) -> DVec3) -> f64 {
    let mut total = 0.0;
    for face in faces {
        let ext: Vec<DVec3> = face.outer.iter().map(|v| pos(*v)).collect();
        let furos: Vec<Vec<DVec3>> = face
            .holes
            .iter()
            .map(|h| h.iter().map(|v| pos(*v)).collect())
            .collect();
        let n = geom::newell(&ext);
        if n == DVec3::ZERO {
            continue;
        }
        for t in geom::triangulate(&ext, &furos, n) {
            total += t[0].dot(t[1].cross(t[2])) / 6.0;
        }
    }
    total
}

// ------------------------------------------------------------------------------------ B7: encostar ou atravessar

/// Um triângulo (3 ids) ou um segmento (2 ids, aresta solta) na conferência.
struct Item {
    ids: Vec<Id>,
    face: Option<Id>,
    classe: Classe,
    lo: DVec3,
    hi: DVec3,
}

pub(crate) fn caixa_inflada(pts: &[DVec3]) -> (DVec3, DVec3) {
    let f = DVec3::splat(MENOR_MEDIDA_M);
    let lo = pts.iter().fold(DVec3::splat(f64::MAX), |a, p| a.min(*p));
    let hi = pts.iter().fold(DVec3::splat(f64::MIN), |a, p| a.max(*p));
    (lo - f, hi + f)
}

pub(crate) fn caixas_cruzam(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}

/// Se a aresta solta, nas posições antigas, já ficava a até a folga do plano desse triângulo (então é `LinhaSolta`: a
/// linha já tocava a face, e a frase manda apagar a linha).
fn linha_ja_tocava(pl: &Plano, tri: &[Id], face: Id, seg: &[Id]) -> bool {
    let t = [pl.po(tri[0]), pl.po(tri[1]), pl.po(tri[2])];
    seg_tri(pl.po(seg[0]), pl.po(seg[1]), &t) <= celulas::folga_do_plano(pl.m, face)
}

/// Dois triângulos com dois cantos comuns, em que a aresta comum não é lado das duas faces: ela é uma diagonal de uma
/// delas, ou seja, o lado de uma face cai no meio da outra, com as pontas em cantos dela. Conta se antes não era assim.
fn deita_no_meio(pl: &Plano, a: &Item, b: &Item) -> bool {
    let comuns: Vec<Id> = a
        .ids
        .iter()
        .copied()
        .filter(|v| b.ids.contains(v))
        .collect();
    let (&[p, q], Some(fa), Some(fb)) = (&comuns[..], a.face, b.face) else {
        return false;
    };
    let meio = (pl.po(p) + pl.po(q)) * 0.5;
    [fa, fb].iter().any(|f| {
        let Some(face) = pl.m.faces.get(f) else {
            return false;
        };
        let lado = face.loops().any(|l| {
            (0..l.len()).any(|i| {
                let par = (l[i], l[(i + 1) % l.len()]);
                par == (p, q) || par == (q, p)
            })
        });
        if lado {
            return false;
        }
        let ext = pl.pts_o(&face.outer);
        let furos: Vec<Vec<DVec3>> = face.holes.iter().map(|h| pl.pts_o(h)).collect();
        let folga = celulas::folga_do_plano(pl.m, *f);
        !geom::triangulate(&ext, &furos, geom::newell(&ext))
            .iter()
            .any(|t| pt_tri(meio, t) <= folga)
    })
}

/// Uma linha solta toca um triângulo. Sem ponta comum, pela distância. Com uma ponta comum, a linha deitada no triângulo
/// além desse canto: a outra ponta cai nele, ou a linha passa do lado oposto.
fn linha_toca(seg: &[Id], tri: &[Id], pos: &impl Fn(Id) -> DVec3) -> bool {
    let (a, b) = (pos(seg[0]), pos(seg[1]));
    let t = [pos(tri[0]), pos(tri[1]), pos(tri[2])];
    let k = |v: Id| tri.iter().position(|x| *x == v);
    let (canto, outra) = match (k(seg[0]), k(seg[1])) {
        (None, None) => return seg_tri(a, b, &t) <= EPS,
        (Some(_), Some(_)) => return false,
        (Some(k), None) => (k, b),
        (None, Some(k)) => (k, a),
    };
    pt_tri(outra, &t) <= EPS || seg_seg(a, b, t[(canto + 1) % 3], t[(canto + 2) % 3]) <= EPS
}

/// Duas linhas soltas se tocam: pela distância, ou, com uma ponta comum, uma deitada sobre a outra.
fn linhas_se_tocam(a: &[Id], b: &[Id], pos: &impl Fn(Id) -> DVec3) -> bool {
    let Some(canto) = a.iter().copied().find(|v| b.contains(v)) else {
        return seg_seg(pos(a[0]), pos(a[1]), pos(b[0]), pos(b[1])) <= EPS;
    };
    let outra = |s: &[Id]| pos(if s[0] == canto { s[1] } else { s[0] });
    let (c, p, q) = (pos(canto), outra(a), outra(b));
    (p - c).dot(q - c) > 0.0 && pt_seg(p, c, q).min(pt_seg(q, c, p)) <= EPS
}

/// Como `linha_toca`, sem contar o pé da linha: a ponta de `pes` que só pousa no triângulo, com a outra fora do plano dele.
fn linha_passa(seg: &[Id], tri: &[Id], pos: &impl Fn(Id) -> DVec3, pes: &[Id]) -> bool {
    let t = [pos(tri[0]), pos(tri[1]), pos(tri[2])];
    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    let inclinada = (pos(seg[1]) - pos(seg[0])).dot(n).abs() > EPS;
    let so_pousa = inclinada && pes.iter().any(|v| pt_tri(pos(*v), &t) <= EPS);
    !so_pousa && linha_toca(seg, tri, pos)
}

/// A linha solta que a peça inteira leva só por uma ponta (a outra fica): ela estica, e a peça pode passar por cima dela
/// ou das linhas que a acompanham. Nada disso entra no B7, e a peça não pode ir para grupo próprio sem a linha: se a linha
/// passa a tocar a peça além da ponta que anda com ela, é `LinhaSolta`. A que já atravessava essa face continua.
fn conferir_linhas_presas(
    pl: &Plano,
    soltas: &[Id],
    cheias: &BTreeSet<Id>,
    acompanham: &BTreeSet<Id>,
) -> Result<(), ErroTransformar> {
    let (antigas, novas) = (|v: Id| pl.po(v), |v: Id| pl.pn(v));
    for e in soltas {
        let Some(ed) = pl.m.edges.get(e) else {
            continue;
        };
        if pl.classe_aresta(ed) != Classe::Esticada {
            continue;
        }
        let seg = [ed.a, ed.b];
        let presa = [if pl.anda(ed.a) { ed.a } else { ed.b }];
        let caixa = caixa_inflada(&pl.pts_n(&seg));
        for f in cheias {
            deadline::poll();
            let Some(face) = pl.m.faces.get(f).filter(|x| x.group == ed.group) else {
                continue;
            };
            if !caixas_cruzam(caixa_inflada(&pl.pts_n(&face.outer)), caixa) {
                continue;
            }
            let tris = triangulos_da_face(pl, face, false)?;
            if tris.iter().any(|t| linha_passa(&seg, t, &novas, &presa))
                && !tris.iter().any(|t| linha_passa(&seg, t, &antigas, &seg))
            {
                return Err(ErroTransformar::LinhaSolta);
            }
        }
        for outra in acompanham.iter().filter_map(|x| pl.m.edges.get(x)) {
            deadline::poll();
            if outra.group == ed.group && linhas_se_tocam(&seg, &[outra.a, outra.b], &novas) {
                return Err(ErroTransformar::LinhaSolta);
            }
        }
    }
    Ok(())
}

/// O erro de um par de itens, se encostam ou atravessam (ou `LinhaSolta`). Pares que não se conferem devolvem None.
/// `pura`: só linhas soltas andam (nenhuma face, nenhuma instância); então uma linha que anda e encosta numa face é
/// `LinhaNaFace`, e não `LinhaSolta` nem `Encosta`.
fn erro_do_par(pl: &Plano, a: &Item, b: &Item, pura: bool) -> Option<ErroTransformar> {
    if matches!(
        (a.classe, b.classe),
        (Classe::Parada, Classe::Parada) | (Classe::Inteira, Classe::Inteira)
    ) {
        return None;
    }
    if matches!((a.face, b.face), (Some(fa), Some(fb)) if fa == fb && !pl.dobras.contains_key(&fa))
    {
        return None;
    }
    let na: Vec<DVec3> = a.ids.iter().map(|v| pl.pn(*v)).collect();
    let nb: Vec<DVec3> = b.ids.iter().map(|v| pl.pn(*v)).collect();
    match (a.ids.len(), b.ids.len()) {
        (3, 3) => {
            let x = [na[0], na[1], na[2]];
            let y = [nb[0], nb[1], nb[2]];
            if tri_encosta(&a.ids, &b.ids, &x, &y) || deita_no_meio(pl, a, b) {
                Some(ErroTransformar::Encosta)
            } else {
                None
            }
        }
        (2, 2) => {
            linhas_se_tocam(&a.ids, &b.ids, &|v| pl.pn(v)).then_some(ErroTransformar::Encosta)
        }
        (ta, _) => {
            // um é triângulo e o outro, segmento (aresta solta)
            let (tri_ids, seg_ids, face_tri) = if ta == 3 {
                (&a.ids, &b.ids, a.face)
            } else {
                (&b.ids, &a.ids, b.face)
            };
            if !linha_toca(seg_ids, tri_ids, &|v| pl.pn(v)) {
                return None;
            }
            if pura {
                return Some(ErroTransformar::LinhaNaFace);
            }
            let face = face_tri.unwrap_or(0);
            if linha_ja_tocava(pl, tri_ids, face, seg_ids) {
                Some(ErroTransformar::LinhaSolta)
            } else {
                Some(ErroTransformar::Encosta)
            }
        }
    }
}

/// B7 de um grupo: os triângulos das faces que mudam, os das paradas que cruzam a caixa do que mudou, e as arestas
/// soltas; depois, os pares que se conferem, com poda por x.
fn conferir_grupo(
    m: &Model,
    pl: &Plano,
    faces: &[Id],
    soltas: &[Id],
    excluidas: &BTreeSet<Id>,
    pura: bool,
) -> Result<(), ErroTransformar> {
    let mut itens: Vec<Item> = Vec::new();
    let mut mudanca: Option<(DVec3, DVec3)> = None;
    let mut paradas: Vec<Id> = Vec::new();
    let amplia = |c: &mut Option<(DVec3, DVec3)>, pts: &[DVec3]| {
        for p in pts {
            *c = Some(match *c {
                None => (*p, *p),
                Some((lo, hi)) => (lo.min(*p), hi.max(*p)),
            });
        }
    };
    for f in faces {
        if excluidas.contains(f) {
            continue;
        }
        let face = &m.faces[f];
        match pl.classe_face(face) {
            Classe::Parada => paradas.push(*f),
            cl => {
                let tris = match pl.dobras.get(f) {
                    Some(tris) => tris.clone(),
                    None => triangulos_da_face(pl, face, cl == Classe::Esticada)?,
                };
                for t in tris {
                    deadline::poll();
                    let pts: Vec<DVec3> = t.iter().map(|v| pl.pn(*v)).collect();
                    if (pts[1] - pts[0]).cross(pts[2] - pts[0]).length() < AREA_MINIMA_TRI {
                        continue;
                    }
                    let antes: Vec<DVec3> = t.iter().map(|v| pl.po(*v)).collect();
                    amplia(&mut mudanca, &pts);
                    amplia(&mut mudanca, &antes);
                    let (lo, hi) = caixa_inflada(&pts);
                    itens.push(Item {
                        ids: t.to_vec(),
                        face: Some(*f),
                        classe: cl,
                        lo,
                        hi,
                    });
                }
            }
        }
    }
    let mut soltas_paradas: Vec<Id> = Vec::new();
    for e in soltas {
        let Some(ed) = m.edges.get(e) else { continue };
        let ids = [ed.a, ed.b];
        match pl.classe_aresta(ed) {
            Classe::Parada => soltas_paradas.push(*e),
            cl => {
                let pts = [pl.pn(ed.a), pl.pn(ed.b)];
                let antes = [pl.po(ed.a), pl.po(ed.b)];
                amplia(&mut mudanca, &pts);
                amplia(&mut mudanca, &antes);
                let (lo, hi) = caixa_inflada(&pts);
                itens.push(Item {
                    ids: ids.to_vec(),
                    face: None,
                    classe: cl,
                    lo,
                    hi,
                });
            }
        }
    }
    let Some(caixa) = mudanca else {
        return Ok(());
    };
    let caixa = (
        caixa.0 - DVec3::splat(MENOR_MEDIDA_M),
        caixa.1 + DVec3::splat(MENOR_MEDIDA_M),
    );
    // paradas que cruzam a caixa do que mudou: só essas entram
    for f in paradas {
        let face = &m.faces[&f];
        let ids: Vec<Id> = face.loops().flatten().copied().collect();
        let pts = pl.pts_o(&ids);
        if !caixas_cruzam(caixa_inflada(&pts), caixa) {
            continue;
        }
        for t in triangulos_da_face(pl, face, false)? {
            deadline::poll();
            let pts: Vec<DVec3> = t.iter().map(|v| pl.pn(*v)).collect();
            if (pts[1] - pts[0]).cross(pts[2] - pts[0]).length() < AREA_MINIMA_TRI {
                continue;
            }
            let (lo, hi) = caixa_inflada(&pts);
            itens.push(Item {
                ids: t.to_vec(),
                face: Some(f),
                classe: Classe::Parada,
                lo,
                hi,
            });
        }
    }
    for e in soltas_paradas {
        let Some(ed) = m.edges.get(&e) else { continue };
        let pts = [pl.po(ed.a), pl.po(ed.b)];
        if caixas_cruzam(caixa_inflada(&pts), caixa) {
            let npts = [pl.pn(ed.a), pl.pn(ed.b)];
            let (lo, hi) = caixa_inflada(&npts);
            itens.push(Item {
                ids: vec![ed.a, ed.b],
                face: None,
                classe: Classe::Parada,
                lo,
                hi,
            });
        }
    }
    // poda por x: para cada item, só os que começam antes do fim dele
    itens.sort_by(|a, b| a.lo.x.total_cmp(&b.lo.x));
    for i in 0..itens.len() {
        for j in i + 1..itens.len() {
            if itens[j].lo.x > itens[i].hi.x {
                break;
            }
            deadline::poll();
            let (a, b) = (&itens[i], &itens[j]);
            if a.lo.y > b.hi.y || b.lo.y > a.hi.y || a.lo.z > b.hi.z || b.lo.z > a.hi.z {
                continue;
            }
            if let Some(erro) = erro_do_par(pl, a, b, pura) {
                return Err(erro);
            }
        }
    }
    Ok(())
}

// --------------------------------------------------------------------------------------------------- a transformação

/// O que a conferência decidiu e a gravação precisa: espelho, peças que mudam de grupo, curvas a soltar.
struct Calculo {
    espelho: bool,
    separar: Vec<Separacao>,
    curvas: Vec<Id>,
    dobras: BTreeMap<Id, Vec<[Id; 3]>>,
}

/// Peças que vão para um grupo próprio (B9): as faces e os vértices delas, e as arestas soltas que acompanham.
pub(crate) struct Separacao {
    pub(crate) faces: Vec<Id>,
    pub(crate) vertices: BTreeSet<Id>,
    pub(crate) arestas: Vec<Id>,
    pub(crate) origem: Option<Id>,
}

fn analisar(
    m: &Model,
    esc: &Escolha,
    t: DMat4,
) -> Result<(Calculo, BTreeSet<Id>), ErroTransformar> {
    let vm0 = esc.vm(m);
    let soltas = arestas_soltas(m);
    let vm = vm_com_linhas_apoiadas(m, vm0, &soltas);
    let mut pl = Plano {
        m,
        t,
        vm: vm.clone(),
        dobras: BTreeMap::new(),
    };
    let espelho = determinante3(&t) < 0.0;
    // B3: espelho só vale para a peça inteira
    if espelho {
        let faces_esticadas = m
            .faces
            .values()
            .any(|f| pl.classe_face(f) == Classe::Esticada);
        let arestas_esticadas = m
            .edges
            .values()
            .any(|e| pl.classe_aresta(e) == Classe::Esticada);
        if faces_esticadas || arestas_esticadas {
            return Err(ErroTransformar::EspelhoParcial);
        }
    }
    // B4: aresta que some
    for e in m.edges.values() {
        if (pl.anda(e.a) || pl.anda(e.b)) && pl.pn(e.a).distance(pl.pn(e.b)) < MENOR_MEDIDA_M {
            return Err(ErroTransformar::Colapsa);
        }
    }
    // B1 (final): aresta solta apoiada numa face esticada, ou numa inteira com ponta fora de Vm
    let esticadas: Vec<Id> = m
        .faces
        .iter()
        .filter(|(_, f)| pl.classe_face(f) == Classe::Esticada)
        .map(|(id, _)| *id)
        .collect();
    if !apoiadas(m, &soltas, &esticadas).is_empty() {
        return Err(ErroTransformar::LinhaSolta);
    }
    let inteiras: Vec<Id> = m
        .faces
        .iter()
        .filter(|(_, f)| pl.classe_face(f) == Classe::Inteira)
        .map(|(id, _)| *id)
        .collect();
    for (e, _) in apoiadas(m, &soltas, &inteiras) {
        if m.edges
            .get(&e)
            .is_some_and(|ed| !(pl.anda(ed.a) && pl.anda(ed.b)))
        {
            return Err(ErroTransformar::LinhaSolta);
        }
    }
    // B5: peças; as inteiras com volume saem da conferência e só andam (B9)
    let pecas = pecas(m);
    let mut cheias: Vec<usize> = Vec::new();
    for (i, p) in pecas.iter().enumerate() {
        if p.vertices.iter().all(|v| pl.anda(*v)) && tem_volume(&pl, p) {
            cheias.push(i);
        }
    }
    let excluidas: BTreeSet<Id> = cheias
        .iter()
        .flat_map(|i| pecas[*i].faces.iter().copied())
        .collect();
    // as soltas com as duas pontas em Vm que tocam uma peça cheia acompanham ela (e as cheias ligadas por elas viram uma)
    let mut dono_de_vertice: HashMap<Id, usize> = HashMap::new();
    for (k, i) in cheias.iter().enumerate() {
        for v in &pecas[*i].vertices {
            dono_de_vertice.insert(*v, k);
        }
    }
    let mut pai: Vec<usize> = (0..cheias.len()).collect();
    let mut acompanha: Vec<(Id, usize)> = Vec::new();
    let ambas_em_vm: Vec<Id> = soltas
        .iter()
        .copied()
        .filter(|e| {
            m.edges
                .get(e)
                .is_some_and(|ed| pl.anda(ed.a) && pl.anda(ed.b))
        })
        .collect();
    // peça cheia (índice em `cheias`) de cada face cheia
    let mut peca_da_face: BTreeMap<Id, usize> = BTreeMap::new();
    for (k, i) in cheias.iter().enumerate() {
        for f in &pecas[*i].faces {
            peca_da_face.insert(*f, k);
        }
    }
    // uma vez, as arestas soltas com as duas pontas em Vm que se apoiam numa peça cheia
    let apoio_cheio: BTreeMap<Id, usize> = apoiadas(
        m,
        &ambas_em_vm,
        &excluidas.iter().copied().collect::<Vec<_>>(),
    )
    .into_iter()
    .filter_map(|(e, f)| peca_da_face.get(&f).map(|k| (e, *k)))
    .collect();
    for e in &ambas_em_vm {
        let Some(ed) = m.edges.get(e) else { continue };
        let mut tocados: Vec<usize> = Vec::new();
        for v in [ed.a, ed.b] {
            if let Some(k) = dono_de_vertice.get(&v) {
                tocados.push(*k);
            }
        }
        if let Some(k) = apoio_cheio.get(e) {
            tocados.push(*k);
        }
        if let Some(primeiro) = tocados.first().copied() {
            for k in &tocados {
                let (a, b) = (raiz(&mut pai, primeiro), raiz(&mut pai, *k));
                pai[a] = b;
            }
            acompanha.push((*e, primeiro));
        }
    }
    // e a solta ligada a uma que acompanha vai junto (uma cadeia de linhas): senão, na troca de grupo, o ponto comum
    // ficaria num grupo e a linha noutro
    let mut acompanham: BTreeSet<Id> = acompanha.iter().map(|(e, _)| *e).collect();
    let mut dono_na_cadeia: HashMap<Id, usize> = HashMap::new();
    let mut novas = acompanha.clone();
    while !novas.is_empty() {
        for (e, k) in novas.drain(..) {
            for v in m.edges.get(&e).map_or([0; 2], |ed| [ed.a, ed.b]) {
                let outro = *dono_na_cadeia.entry(v).or_insert(k);
                let (a, b) = (raiz(&mut pai, outro), raiz(&mut pai, k));
                pai[a] = b;
            }
        }
        for e in &ambas_em_vm {
            deadline::poll();
            let Some(ed) = m.edges.get(e).filter(|_| !acompanham.contains(e)) else {
                continue;
            };
            if let Some(k) = [ed.a, ed.b].iter().find_map(|v| dono_na_cadeia.get(v)) {
                novas.push((*e, *k));
                acompanham.insert(*e);
            }
        }
        acompanha.extend(novas.iter().copied());
    }
    // B6: faces esticadas (fora das peças cheias); a que entortaria é dobrada aqui, antes de conferir (F1)
    let mut dobras: BTreeMap<Id, Vec<[Id; 3]>> = BTreeMap::new();
    for f in m.faces.keys() {
        if excluidas.contains(f) {
            continue;
        }
        let face = &m.faces[f];
        if pl.classe_face(face) == Classe::Esticada && !checar_esticada(&pl, face)? {
            dobras.insert(*f, dobrar(&pl, face)?);
        }
    }
    // a diagonal que já é aresta do modelo não pode nascer de novo
    let mut diagonais: BTreeSet<(Id, Id)> = BTreeSet::new();
    for tris in dobras.values() {
        diagonais.extend(lados_de_dentro(tris));
    }
    if !diagonais.is_empty()
        && m.edges
            .values()
            .any(|e| diagonais.contains(&(e.a.min(e.b), e.a.max(e.b))))
    {
        return Err(ErroTransformar::Entorta);
    }
    pl.dobras = dobras;
    // B7: encostar ou atravessar, grupo a grupo
    let mut grupos: BTreeMap<Option<Id>, (Vec<Id>, Vec<Id>)> = BTreeMap::new();
    for (f, face) in &m.faces {
        grupos.entry(face.group).or_default().0.push(*f);
    }
    for e in &soltas {
        if acompanham.contains(e) {
            continue;
        }
        if let Some(ed) = m.edges.get(e) {
            grupos.entry(ed.group).or_default().1.push(*e);
        }
    }
    let excl_b7: BTreeSet<Id> = excluidas.clone();
    // pura: só linhas soltas (com as pontas) andam; nenhuma face tem canto em Vm
    let pontas_soltas: BTreeSet<Id> = soltas
        .iter()
        .filter_map(|e| m.edges.get(e))
        .flat_map(|ed| [ed.a, ed.b])
        .collect();
    let pura = esc.faces.is_empty()
        && esc.instancias.is_empty()
        && vm.iter().all(|v| pontas_soltas.contains(v))
        && m.faces
            .values()
            .all(|f| f.loops().flatten().all(|v| !vm.contains(v)));
    for (faces_g, soltas_g) in grupos.values() {
        conferir_grupo(m, &pl, faces_g, soltas_g, &excl_b7, pura)?;
    }
    // e a linha que a peça cheia leva só por uma ponta, contra a própria peça
    conferir_linhas_presas(&pl, &soltas, &excluidas, &acompanham)?;
    // B8: peça fechada com face esticada que era positiva e agora não é
    for (k, p) in pecas.iter().enumerate() {
        if cheias.contains(&k) || !fechada(m, p) {
            continue;
        }
        let tem_esticada = p.faces.iter().any(|f| {
            m.faces
                .get(f)
                .is_some_and(|face| pl.classe_face(face) == Classe::Esticada)
        });
        if !tem_esticada {
            continue;
        }
        let faces: Vec<&Face> = p.faces.iter().filter_map(|f| m.faces.get(f)).collect();
        let antes = volume(&faces, |v| pl.po(v));
        if antes <= 0.0 {
            continue;
        }
        // a face dobrada conta pelos triângulos dela, e não pelo plano
        let planas: Vec<&Face> = p
            .faces
            .iter()
            .filter(|f| !pl.dobras.contains_key(f))
            .filter_map(|f| m.faces.get(f))
            .collect();
        let das_dobras: f64 = p
            .faces
            .iter()
            .filter_map(|f| pl.dobras.get(f))
            .flatten()
            .map(|t| pl.pn(t[0]).dot(pl.pn(t[1]).cross(pl.pn(t[2]))) / 6.0)
            .sum();
        let depois = volume(&planas, |v| pl.pn(v)) + das_dobras;
        if depois <= 0.0 {
            return Err(ErroTransformar::Avesso);
        }
    }
    // B9: peças cheias (ligadas por aresta solta, uma só) que chegam perto de peça não inteira do mesmo grupo
    let caixa_pn = |p: &Peca| -> (DVec3, DVec3) {
        let pts: Vec<DVec3> = p.vertices.iter().map(|v| pl.pn(*v)).collect();
        caixa_inflada(&pts)
    };
    let mut super_pecas: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, idx) in cheias.iter().enumerate() {
        let r = raiz(&mut pai, k);
        super_pecas.entry(r).or_default().push(*idx);
    }
    let mut arestas_por_raiz: BTreeMap<usize, Vec<Id>> = BTreeMap::new();
    for (e, k) in &acompanha {
        let r = raiz(&mut pai, *k);
        arestas_por_raiz.entry(r).or_default().push(*e);
    }
    // só as peças que não andam inteiras: as inteiras (com ou sem volume) andaram com a mesma matriz
    let mut caixas_nao: Vec<((DVec3, DVec3), Option<Id>)> = pecas
        .iter()
        .filter(|p| !p.vertices.iter().all(|v| pl.anda(*v)))
        .map(|p| (caixa_pn(p), p.grupo))
        .collect();
    // a linha solta parada também conta na caixa: a peça que chega perto dela vai para grupo próprio, e a linha fica no
    // grupo antigo (a linha que prende a peça já deu `LinhaSolta` acima)
    for e in &soltas {
        let Some(ed) = m.edges.get(e) else { continue };
        if pl.classe_aresta(ed) == Classe::Parada {
            caixas_nao.push((caixa_inflada(&[pl.pn(ed.a), pl.pn(ed.b)]), ed.group));
        }
    }
    let mut separar: Vec<Separacao> = Vec::new();
    for (r, membros) in &super_pecas {
        let grupo = pecas[membros[0]].grupo;
        let mut caixa_s: Option<(DVec3, DVec3)> = None;
        for i in membros {
            let c = caixa_pn(&pecas[*i]);
            caixa_s = Some(match caixa_s {
                None => c,
                Some((lo, hi)) => (lo.min(c.0), hi.max(c.1)),
            });
        }
        // as linhas que acompanham contam na caixa: elas não passam pelo B7
        let arestas: Vec<Id> = arestas_por_raiz.get(r).cloned().unwrap_or_default();
        let pontas: BTreeSet<Id> = arestas
            .iter()
            .filter_map(|e| m.edges.get(e))
            .flat_map(|ed| [ed.a, ed.b])
            .collect();
        for v in &pontas {
            let c = caixa_inflada(&[pl.pn(*v)]);
            caixa_s = caixa_s.map(|(lo, hi)| (lo.min(c.0), hi.max(c.1)));
        }
        let Some(caixa_s) = caixa_s else { continue };
        let cruza = caixas_nao
            .iter()
            .any(|(c, g)| *g == grupo && caixas_cruzam(caixa_s, *c));
        if !cruza {
            continue;
        }
        let mut vertices: BTreeSet<Id> = membros
            .iter()
            .flat_map(|i| pecas[*i].vertices.iter().copied())
            .collect();
        vertices.extend(pontas);
        // B9: aresta solta que prende o que troca de grupo ao que não troca (uma ponta parada, ou presa a um desenho que
        // fica): LinhaSolta. Nada pode ficar com um ponto em cada grupo
        let vai: BTreeSet<Id> = arestas.iter().copied().collect();
        let presa_por_aresta = soltas
            .iter()
            .filter(|e| !vai.contains(e))
            .filter_map(|e| m.edges.get(e))
            .any(|ed| vertices.contains(&ed.a) || vertices.contains(&ed.b));
        let presa_por_face = pecas
            .iter()
            .enumerate()
            .any(|(i, p)| !membros.contains(&i) && p.vertices.iter().any(|v| vertices.contains(v)));
        if presa_por_aresta || presa_por_face {
            return Err(ErroTransformar::LinhaSolta);
        }
        separar.push(Separacao {
            faces: membros
                .iter()
                .flat_map(|i| pecas[*i].faces.iter().copied())
                .collect(),
            vertices,
            arestas,
            origem: grupo,
        });
    }
    // B10: curva que deixa de ser curva (aresta de fora de Vm, ou matriz que não é rígida nem uniforme)
    let rigida = rigida_ou_uniforme(&t);
    let mut curvas_tocadas: BTreeSet<Id> = BTreeSet::new();
    for e in m.edges.values() {
        if let Some(c) = e.curve.filter(|_| pl.anda(e.a) || pl.anda(e.b)) {
            curvas_tocadas.insert(c);
        }
    }
    let mut curvas: Vec<Id> = Vec::new();
    for c in curvas_tocadas {
        let inteira = m
            .edges
            .values()
            .filter(|e| e.curve == Some(c))
            .all(|e| pl.anda(e.a) && pl.anda(e.b));
        if !(rigida && inteira) {
            curvas.push(c);
        }
    }
    Ok((
        Calculo {
            espelho,
            separar,
            curvas,
            dobras: pl.dobras,
        },
        vm,
    ))
}

/// Põe a peça `sep` num grupo novo (B9): cria o grupo a partir da origem e passa para ele as faces, as arestas das
/// faces (só as do grupo de origem), as arestas soltas e os vértices. Devolve o id do grupo novo.
pub(crate) fn por_em_grupo_novo(r: &mut Model, sep: &Separacao) -> anyhow::Result<Id> {
    let novo_id = celulas::proximo_id(r)?;
    let grupo = grupo_novo_a_partir_de(r, sep.origem);
    r.groups.insert(novo_id, grupo);
    let pares: BTreeSet<(Id, Id)> = {
        let mut p = BTreeSet::new();
        for f in &sep.faces {
            if let Some(face) = r.faces.get(f) {
                for laco in face.loops() {
                    for i in 0..laco.len() {
                        let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                        p.insert((a.min(b), a.max(b)));
                    }
                }
            }
        }
        p
    };
    for f in &sep.faces {
        if let Some(face) = r.faces.get_mut(f) {
            face.group = Some(novo_id);
        }
    }
    let ids_arestas: Vec<Id> = r
        .edges
        .iter()
        .filter(|(_, e)| e.group == sep.origem && pares.contains(&(e.a.min(e.b), e.a.max(e.b))))
        .map(|(id, _)| *id)
        .collect();
    for id in ids_arestas.iter().chain(sep.arestas.iter()) {
        if let Some(e) = r.edges.get_mut(id) {
            e.group = Some(novo_id);
        }
    }
    let mut vertices = sep.vertices.clone();
    for e in &sep.arestas {
        if let Some(ed) = r.edges.get(e) {
            vertices.insert(ed.a);
            vertices.insert(ed.b);
        }
    }
    for v in vertices {
        if let Some(vertice) = r.vertices.get_mut(&v) {
            vertice.group = Some(novo_id);
        }
    }
    Ok(novo_id)
}

/// Aplica a transformação no rascunho da porta: posições, espelho, curvas, grupos e instâncias. Devolve as peças que
/// foram para grupo próprio.
fn aplicar(
    rascunho: &mut Model,
    esc: &Escolha,
    t: DMat4,
    calculo: &Calculo,
    vm: &BTreeSet<Id>,
) -> Result<usize, ErroTransformar> {
    for v in vm {
        if let Some(vertice) = rascunho.vertices.get_mut(v) {
            vertice.p = t.transform_point3(vertice.p);
        }
    }
    if calculo.espelho {
        let inteiras: Vec<Id> = rascunho
            .faces
            .iter()
            .filter(|(_, f)| f.loops().flatten().all(|v| vm.contains(v)))
            .map(|(id, _)| *id)
            .collect();
        for id in inteiras {
            if let Some(face) = rascunho.faces.get_mut(&id) {
                // o do núcleo: leva junto o que é por canto (textura, cores)
                face.reverse();
            }
        }
    }
    for e in rascunho.edges.values_mut() {
        if e.curve.is_some_and(|c| calculo.curvas.contains(&c)) {
            e.curve = None;
        }
    }
    for (f, tris) in &calculo.dobras {
        gravar_dobra(rascunho, *f, tris)?;
    }
    let mut separadas = 0;
    for sep in &calculo.separar {
        por_em_grupo_novo(rascunho, sep)
            .map_err(|e| ErroTransformar::Livre(ErroLivre::Operacao(format!("{e:#}"))))?;
        separadas += 1;
    }
    for i in &esc.instancias {
        if let Some(inst) = rascunho.instances.get_mut(i) {
            inst.transform = t * inst.transform;
        }
    }
    Ok(separadas)
}

/// Troca a face `f` pelos triângulos dela (F3): o primeiro fica com o id da face, e cada lado de dentro vira aresta macia.
fn gravar_dobra(r: &mut Model, f: Id, tris: &[[Id; 3]]) -> Result<(), ErroTransformar> {
    let falha = |e: anyhow::Error| ErroTransformar::Livre(ErroLivre::Operacao(format!("{e:#}")));
    let Some(face) = r.faces.get(&f).cloned() else {
        return Err(ErroTransformar::Livre(ErroLivre::Inconsistente(
            "a face a dobrar não está no modelo".to_string(),
        )));
    };
    for (k, t) in tris.iter().enumerate() {
        deadline::poll();
        let id = if k == 0 {
            f
        } else {
            celulas::proximo_id(r).map_err(falha)?
        };
        r.faces.insert(
            id,
            Face {
                outer: t.to_vec(),
                holes: Vec::new(),
                uv: None,
                vcol: None,
                uv2: None,
                ..face.clone()
            },
        );
    }
    for (a, b) in lados_de_dentro(tris) {
        let id = celulas::proximo_id(r).map_err(falha)?;
        r.edges.insert(
            id,
            Edge {
                a,
                b,
                soft: true,
                group: face.group,
                ..Default::default()
            },
        );
    }
    Ok(())
}

/// Conferência e gravação, no rascunho da porta: primeiro tudo o que recusa, depois a escrita.
fn executar(
    rascunho: &mut Model,
    esc: &Escolha,
    t: DMat4,
) -> Result<(usize, usize), ErroTransformar> {
    let (calculo, vm_final) = analisar(rascunho, esc, t)?;
    let separadas = aplicar(rascunho, esc, t, &calculo, &vm_final)?;
    Ok((separadas, calculo.dobras.len()))
}

fn existe(m: &Model, alvo: AlvoRef) -> bool {
    match alvo {
        AlvoRef::Face(id) => m.faces.contains_key(&id),
        AlvoRef::Aresta(id) => m.edges.contains_key(&id),
        AlvoRef::Vertice(id) => m.vertices.contains_key(&id),
        AlvoRef::Instancia(id) => m.instances.contains_key(&id),
        AlvoRef::Grupo(id) => m.groups.contains_key(&id),
    }
}

/// Mover, girar ou escalar o que está escolhido pela matriz `t` (no sistema do objeto). Confere a matriz, o bloqueio, e
/// todas as regras (B1 a B10) antes de gravar; a gravação passa pela porta `operar_mantendo_solido`. Um erro deixa o
/// modelo como estava.
pub fn transformar(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    t: DMat4,
    prazo: Option<Duration>,
) -> Result<Transformado, ErroTransformar> {
    // um grupo na lista não é expandido aqui: quem chama o expande antes
    if alvos.iter().any(|a| matches!(a, AlvoRef::Grupo(_))) {
        return Err(ErroTransformar::Livre(ErroLivre::Inconsistente(
            "grupo sem expandir".to_string(),
        )));
    }
    let modelo = m.modelo();
    let esc = Escolha::de(modelo, alvos);
    if esc.vazia() {
        return Err(ErroTransformar::NadaEscolhido);
    }
    let vm = esc.vm(modelo);
    // bloqueio: grupo de qualquer face que tenha um canto em Vm, de cada ponto que anda, e de cada aresta e
    // instância escolhida
    let mut grupos_tocados: BTreeSet<Option<Id>> = BTreeSet::new();
    for face in modelo.faces.values() {
        if face.loops().flatten().any(|v| vm.contains(v)) {
            grupos_tocados.insert(face.group);
        }
    }
    for e in &esc.arestas {
        if let Some(ed) = modelo.edges.get(e) {
            grupos_tocados.insert(ed.group);
        }
    }
    for v in &vm {
        if let Some(x) = modelo.vertices.get(v) {
            grupos_tocados.insert(x.group);
        }
    }
    for i in &esc.instancias {
        if let Some(inst) = modelo.instances.get(i) {
            grupos_tocados.insert(inst.parent);
        }
    }
    if grupos_tocados
        .iter()
        .any(|g| modelo.locked_by(*g).is_some())
    {
        return Err(ErroTransformar::Livre(ErroLivre::Inconsistente(
            MENSAGEM_GRUPO_BLOQUEADO.to_string(),
        )));
    }
    if !matriz_valida(&t) {
        return Err(ErroTransformar::MatrizInvalida);
    }
    let anda = vm.iter().any(|v| {
        modelo
            .vertices
            .get(v)
            .is_some_and(|x| (t.transform_point3(x.p) - x.p).length() > 1e-9)
    });
    if !anda && esc.instancias.is_empty() {
        return Ok(Transformado {
            mudou: false,
            separadas: 0,
            dobradas: 0,
            alvos: alvos
                .iter()
                .copied()
                .filter(|a| existe(modelo, *a))
                .collect(),
        });
    }
    let mut erro: Option<ErroTransformar> = None;
    let mut feito: Option<(usize, usize)> = None;
    let r = m.operar_mantendo_solido(prazo, |rascunho| {
        deadline::poll_now();
        match executar(rascunho, &esc, t) {
            Ok(contas) => {
                feito = Some(contas);
                Ok(())
            }
            Err(e) => {
                let msg = e.to_string();
                erro = Some(e);
                Err(anyhow!(msg))
            }
        }
    });
    if let Some(e) = erro {
        return Err(e);
    }
    match r {
        Ok(()) => Ok(Transformado {
            mudou: true,
            separadas: feito.unwrap_or_default().0,
            dobradas: feito.unwrap_or_default().1,
            alvos: alvos
                .iter()
                .copied()
                .filter(|a| existe(m.modelo(), *a))
                .collect(),
        }),
        Err(ErroLivre::SolidoAvesso { .. }) => Err(ErroTransformar::Avesso),
        Err(outro) => Err(ErroTransformar::Livre(outro)),
    }
}

/// Copia o que está escolhido, na matriz `t`, e deixa o original onde está. A cópia de sempre: `copiar_com` com as opções
/// padrão.
pub fn copiar(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    t: DMat4,
    prazo: Option<Duration>,
) -> Result<Copiado, ErroTransformar> {
    copiar_com(m, alvos, t, OpcoesDaCopia::default(), prazo)
}

/// Copia a escolha (`alvos`) por `t`. Cada grupo de `opcoes.grupos` (grupo do usuário de cima) se copia inteiro: vira um
/// grupo novo com a árvore e o que há dentro, e as peças dele vão para o par delas. `opcoes.filtro` diz em que grupos a
/// parte plana pode entrar; o que não entra vira grupo novo (com `Aberto`) ou fica solto.
/// Recusa, nesta ordem, com o modelo igual: `Aberto(p)` com `p` que não é grupo do usuário (`Inconsistente`, "o grupo
/// escolhido não existe mais"); id de `opcoes.grupos` que não é grupo do usuário de cima (`Inconsistente`, "grupo sem
/// expandir"); grupo pedido bloqueado (a frase de grupo bloqueado) ou peça bloqueada dentro dele
/// (`PecaBloqueadaNoGrupo`); nada escolhido (vértice não conta); grupo bloqueado na escolha; matriz inválida; e cópia que
/// cai no mesmo lugar (`NoMesmoLugar`). Tudo é feito numa cópia do modelo, gravada só no fim pela porta `operar` (sem
/// conferir a cópia contra o resto).
pub fn copiar_com(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    t: DMat4,
    opcoes: OpcoesDaCopia<'_>,
    prazo: Option<Duration>,
) -> Result<Copiado, ErroTransformar> {
    // o prazo é da operação toda: cada passo recebe o que sobrou (C3)
    let inicio = Instant::now();
    // o grupo que o filtro nomeia tem de existir ainda: recusa antes de tudo, com o modelo igual
    let do_usuario = GruposDoUsuario::de_modelo(m.modelo());
    if let FiltroDeGrupo::Aberto(p) = opcoes.filtro
        && do_usuario.grupo(p).is_none()
    {
        return Err(ErroTransformar::Livre(ErroLivre::Inconsistente(
            "o grupo escolhido não existe mais".to_string(),
        )));
    }
    // um grupo na lista não é expandido aqui: quem chama o expande antes
    if alvos.iter().any(|a| matches!(a, AlvoRef::Grupo(_))) {
        return Err(ErroTransformar::Livre(ErroLivre::Inconsistente(
            "grupo sem expandir".to_string(),
        )));
    }
    // os grupos pedidos, sem repetir: cada um tem de ser grupo do usuário de cima, e nenhum pode estar bloqueado
    let mut pedidos: Vec<u32> = Vec::new();
    for g in opcoes.grupos {
        if do_usuario.grupo(*g).is_none() {
            return Err(ErroTransformar::Livre(ErroLivre::Inconsistente(
                "grupo sem expandir".to_string(),
            )));
        }
        if !pedidos.contains(g) {
            pedidos.push(*g);
        }
    }
    for g in &pedidos {
        match bloqueio_do_grupo(m.modelo(), *g) {
            Some(Bloqueio::Grupo) => {
                return Err(ErroTransformar::Livre(ErroLivre::Inconsistente(
                    MENSAGEM_GRUPO_BLOQUEADO.to_string(),
                )));
            }
            Some(Bloqueio::PecaDentro) => return Err(ErroTransformar::PecaBloqueadaNoGrupo),
            None => {}
        }
    }
    let mut todos: Vec<AlvoRef> = alvos.to_vec();
    for g in &pedidos {
        todos.extend(expandir_grupo(m.modelo(), *g));
    }
    let alvos: &[AlvoRef] = &todos;
    let modelo = m.modelo();
    let mut esc = Escolha::de(modelo, alvos);
    esc.vertices.clear();
    if esc.vazia() {
        return Err(ErroTransformar::NadaEscolhido);
    }
    let grupos: BTreeSet<Option<Id>> = esc
        .faces
        .iter()
        .filter_map(|f| modelo.faces.get(f).map(|x| x.group))
        .chain(
            esc.arestas
                .iter()
                .filter_map(|e| modelo.edges.get(e).map(|x| x.group)),
        )
        .chain(
            esc.instancias
                .iter()
                .filter_map(|i| modelo.instances.get(i).map(|x| x.parent)),
        )
        .collect();
    if grupos.iter().any(|g| modelo.locked_by(*g).is_some()) {
        return Err(ErroTransformar::Livre(ErroLivre::Inconsistente(
            MENSAGEM_GRUPO_BLOQUEADO.to_string(),
        )));
    }
    if !matriz_valida(&t) {
        return Err(ErroTransformar::MatrizInvalida);
    }
    // Algum ponto da escolha tem de andar: os vértices de Vm e, em cada instância, a origem e as pontas dos eixos.
    let vm = esc.vm(modelo);
    let mut pontos: Vec<DVec3> = vm
        .iter()
        .filter_map(|v| modelo.vertices.get(v).map(|x| x.p))
        .collect();
    for i in &esc.instancias {
        if let Some(inst) = modelo.instances.get(i) {
            pontos.extend(
                [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z]
                    .map(|q| inst.transform.transform_point3(q)),
            );
        }
    }
    if !pontos
        .iter()
        .any(|p| (t.transform_point3(*p) - *p).length() > 1e-9)
    {
        return Err(ErroTransformar::NoMesmoLugar);
    }
    // Cada grupo a espelhar com geometria própria vai inteiro num volume só: a parte plana dele é clonada, não
    // desenhada de novo (uma moldura com furo nasce com o furo, e um contorno sem face segue sem face).
    let a_espelhar = grupos_a_espelhar(modelo, &pedidos);
    let mut do_grupo_inteiro_faces: BTreeSet<Id> = BTreeSet::new();
    let mut do_grupo_inteiro_arestas: BTreeSet<Id> = BTreeSet::new();
    let mut volumes_de_grupo: Vec<Volume> = Vec::new();
    // as faces e as arestas de cada grupo a espelhar, juntadas numa passada só (e não varrendo o modelo por grupo)
    let a_espelhar_set: BTreeSet<Id> = a_espelhar.iter().copied().collect();
    let mut de_cada_grupo: BTreeMap<Id, (Vec<Id>, Vec<Id>)> = BTreeMap::new();
    for (id, f) in &modelo.faces {
        if let Some(g) = f.group.filter(|g| a_espelhar_set.contains(g)) {
            de_cada_grupo.entry(g).or_default().0.push(*id);
        }
    }
    for (id, e) in &modelo.edges {
        if let Some(g) = e.group.filter(|g| a_espelhar_set.contains(g)) {
            de_cada_grupo.entry(g).or_default().1.push(*id);
        }
    }
    for h in &a_espelhar {
        // sem entrada: o grupo não tem face nem aresta, e não vira volume
        let Some((faces, arestas)) = de_cada_grupo.remove(h) else {
            continue;
        };
        do_grupo_inteiro_faces.extend(faces.iter().copied());
        do_grupo_inteiro_arestas.extend(arestas.iter().copied());
        volumes_de_grupo.push(Volume {
            faces,
            soltas: arestas,
            origem: Some(*h),
            inteiro: true,
        });
    }
    // uma aresta de grupo inteiro que a cópia encolhe abaixo da menor medida: a cópia toda é recusada, como `Colapsa`
    // numa aresta de volume (nada foi gravado ainda, o modelo fica igual)
    for v in &volumes_de_grupo {
        for e in &v.soltas {
            let Some(ed) = modelo.edges.get(e) else {
                continue;
            };
            let pontas: Vec<DVec3> = [ed.a, ed.b]
                .iter()
                .filter_map(|x| modelo.vertices.get(x))
                .map(|x| t.transform_point3(x.p))
                .collect();
            if let [a, b] = pontas.as_slice()
                && a.distance(*b) < MENOR_MEDIDA_M
            {
                return Err(ErroTransformar::Colapsa);
            }
        }
    }
    esc.faces.retain(|f| !do_grupo_inteiro_faces.contains(f));
    esc.arestas
        .retain(|e| !do_grupo_inteiro_arestas.contains(e));
    let rigida = rigida_ou_uniforme(&t);
    let espelho = determinante3(&t) < 0.0;
    let pl = Plano {
        m: modelo,
        t,
        vm,
        dobras: BTreeMap::new(),
    };
    let (cheios, planos): (Vec<Peca>, Vec<Peca>) =
        pecas_de(modelo, esc.faces.iter().copied().collect())
            .into_iter()
            .partition(|p| tem_volume(&pl, p));
    // as arestas de grupo inteiro vão no volume dele, e não entram aqui de novo
    let todas_soltas: Vec<Id> = arestas_soltas(modelo)
        .into_iter()
        .filter(|e| !do_grupo_inteiro_arestas.contains(e))
        .collect();
    let mut volumes: Vec<Volume> = Vec::new();
    // arestas soltas que algum volume levou (as que um desenho não pode pegar de novo)
    let mut levadas: BTreeSet<Id> = BTreeSet::new();
    for p in &cheios {
        let mut soltas: BTreeSet<Id> = apoiadas(modelo, &todas_soltas, &p.faces)
            .into_iter()
            .map(|(e, _)| e)
            .collect();
        for e in &todas_soltas {
            let Some(ed) = modelo.edges.get(e) else {
                continue;
            };
            if esc.arestas.contains(e)
                && ed.group == p.grupo
                && p.vertices.contains(&ed.a)
                && p.vertices.contains(&ed.b)
            {
                soltas.insert(*e);
            }
        }
        levadas.extend(soltas.iter().copied());
        volumes.push(Volume {
            faces: p.faces.clone(),
            soltas: soltas.into_iter().collect(),
            origem: p.grupo,
            inteiro: false,
        });
    }
    volumes.extend(volumes_de_grupo);
    // As soltas desenhadas sobre uma face plana escolhida vão com ela, escolhidas ou não, como no volume e como a prévia
    // mostra: a aresta e a face em que ela se apoia.
    let faces_planas: Vec<Id> = planos.iter().flat_map(|p| p.faces.clone()).collect();
    let apoio: BTreeMap<Id, Id> = apoiadas(modelo, &todas_soltas, &faces_planas)
        .into_iter()
        .collect();
    let mut lados: BTreeSet<(Option<Id>, Id, Id)> = BTreeSet::new();
    for f in &esc.faces {
        let Some(face) = modelo.faces.get(f) else {
            continue;
        };
        for laco in face.loops() {
            for i in 0..laco.len() {
                let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                lados.insert((face.group, a.min(b), a.max(b)));
            }
        }
    }
    // Arestas que sobram: nem lado de face escolhida, nem levadas por um volume. Uma volta fechada de um mesmo círculo
    // vira um contorno só; o resto é linha.
    let candidatas: BTreeSet<Id> = esc.arestas.iter().chain(apoio.keys()).copied().collect();
    let sozinhas: Vec<Id> = candidatas
        .into_iter()
        .filter(|e| {
            let Some(ed) = modelo.edges.get(e) else {
                return false;
            };
            !levadas.contains(e) && !lados.contains(&(ed.group, ed.a.min(ed.b), ed.a.max(ed.b)))
        })
        .collect();
    let mut por_curva: BTreeMap<(Option<Id>, Id), Vec<Id>> = BTreeMap::new();
    for e in &sozinhas {
        let Some(ed) = modelo.edges.get(e) else {
            continue;
        };
        if let Some(curva) = ed.curve {
            por_curva.entry((ed.group, curva)).or_default().push(*e);
        }
    }
    let mut voltas: Vec<Volta> = Vec::new();
    for ((grupo, _), arestas) in por_curva {
        if let Some(pontos) = volta_fechada(modelo, &arestas) {
            voltas.push(Volta {
                grupo,
                arestas,
                pontos,
            });
        }
    }
    let em_volta: BTreeSet<Id> = voltas
        .iter()
        .flat_map(|v| v.arestas.iter().copied())
        .collect();
    let linhas_soltas: Vec<Id> = sozinhas
        .into_iter()
        .filter(|e| !em_volta.contains(e))
        .collect();
    // Componentes: conjuntos planos, voltas e linhas que se tocam por um vértice comum. Cada um vira um desenho.
    let (np, nv) = (planos.len(), voltas.len());
    let n = np + nv + linhas_soltas.len();
    let mut pai: Vec<usize> = (0..n).collect();
    let mut dono: HashMap<Id, usize> = HashMap::new();
    for k in 0..n {
        let vs: Vec<Id> = if k < np {
            planos[k].vertices.iter().copied().collect()
        } else if k < np + nv {
            voltas[k - np].pontos.clone()
        } else {
            match modelo.edges.get(&linhas_soltas[k - np - nv]) {
                Some(ed) => vec![ed.a, ed.b],
                None => Vec::new(),
            }
        };
        for v in vs {
            let o = *dono.entry(v).or_insert(k);
            let (a, b) = (raiz(&mut pai, o), raiz(&mut pai, k));
            pai[a] = b;
        }
    }
    // a linha apoiada numa face plana é do desenho dela, mesmo sem vértice comum
    let plano_da_face: HashMap<Id, usize> = planos
        .iter()
        .enumerate()
        .flat_map(|(k, p)| p.faces.iter().map(move |f| (*f, k)))
        .collect();
    for (i, e) in linhas_soltas.iter().enumerate() {
        if let Some(o) = apoio.get(e).and_then(|f| plano_da_face.get(f)) {
            let (a, b) = (raiz(&mut pai, *o), raiz(&mut pai, np + nv + i));
            pai[a] = b;
        }
    }
    // o desenho preso por um vértice a um volume copiado (uma haste no canto da peça) vai para o grupo novo dele
    let volume_do_vertice: HashMap<Id, usize> = cheios
        .iter()
        .enumerate()
        .flat_map(|(k, p)| p.vertices.iter().map(move |v| (*v, k)))
        .collect();
    let mut volume_do_desenho: BTreeMap<usize, usize> = BTreeMap::new();
    for (v, k) in &dono {
        if let Some(volume) = volume_do_vertice.get(v) {
            let r = raiz(&mut pai, *k);
            let menor = volume_do_desenho.entry(r).or_insert(*volume);
            *menor = (*menor).min(*volume);
        }
    }
    // a curva de cada aresta, pelo par de vértices: diz se um laço plano inteiro é de uma curva só
    let curva_de: HashMap<(Id, Id), Option<Id>> = if planos.is_empty() {
        HashMap::new()
    } else {
        modelo
            .edges
            .values()
            .map(|e| ((e.a.min(e.b), e.a.max(e.b)), e.curve))
            .collect()
    };
    // tudo o que se copia anda inteiro, também a linha apoiada, que não está em Vm
    let novo = |v: Id| t.transform_point3(pl.po(v));
    let mut desenhos: BTreeMap<usize, Desenho> = BTreeMap::new();
    for k in 0..n {
        let r = raiz(&mut pai, k);
        let d = desenhos.entry(r).or_default();
        d.volume = volume_do_desenho.get(&r).copied();
        if k < np {
            d.origem = planos[k].grupo;
            for f in &planos[k].faces {
                let Some(face) = modelo.faces.get(f) else {
                    continue;
                };
                for laco in face.loops() {
                    let cs: BTreeSet<Option<Id>> = (0..laco.len())
                        .map(|i| {
                            let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                            curva_de.get(&(a.min(b), a.max(b))).copied().flatten()
                        })
                        .collect();
                    let curva = rigida && cs.len() == 1 && !cs.contains(&None);
                    d.contornos.push(ContornoDaCopia {
                        pontos: laco.iter().map(|v| novo(*v)).collect(),
                        curva,
                    });
                }
                // a face de origem: a normal que a cópia deve ter (com o sinal do espelho) e o material dela
                let contorno: Vec<DVec3> = face.outer.iter().map(|v| novo(*v)).collect();
                let normal = geom::newell(&contorno);
                d.faces.push(FaceDeOrigem {
                    furos: face
                        .holes
                        .iter()
                        .map(|h| h.iter().map(|v| novo(*v)).collect())
                        .collect(),
                    normal: if espelho { -normal } else { normal },
                    material: face.material.clone(),
                    contorno,
                });
            }
        } else if k < np + nv {
            let v = &voltas[k - np];
            d.origem = v.grupo;
            d.contornos.push(ContornoDaCopia {
                pontos: v.pontos.iter().map(|x| novo(*x)).collect(),
                curva: rigida,
            });
        } else {
            let Some(ed) = modelo.edges.get(&linhas_soltas[k - np - nv]) else {
                continue;
            };
            d.origem = ed.group;
            d.linhas.push([novo(ed.a), novo(ed.b)]);
        }
    }
    let instancias: Vec<Id> = esc.instancias.iter().copied().collect();
    let mut c = m.clone();
    let (mut nasceu, grupos_dos_volumes, par) = c
        .operar(restante(inicio, prazo), |r| {
            deadline::poll_now();
            // o espelho sai antes de tudo: volume e instância de um grupo pedido vão para o par dele
            let par = espelhar_grupos(r, &a_espelhar)?;
            let mut feitos = Vec::new();
            let mut grupos = Vec::with_capacity(volumes.len());
            for v in &volumes {
                let destino = v.origem.and_then(|g| par.get(&g).copied());
                grupos.push(copiar_volume(
                    r,
                    v,
                    t,
                    espelho,
                    rigida,
                    &mut feitos,
                    destino,
                )?);
            }
            for i in &instancias {
                deadline::poll();
                let Some(mut inst) = r.instances.get(i).cloned() else {
                    continue;
                };
                inst.transform = t * inst.transform;
                if let Some(novo) = inst.parent.and_then(|g| par.get(&g).copied()) {
                    inst.parent = Some(novo);
                }
                let id = celulas::proximo_id(r)?;
                r.instances.insert(id, inst);
                feitos.push(AlvoRef::Instancia(id));
            }
            Ok((feitos, grupos, par))
        })
        .map_err(ErroTransformar::Livre)?;
    let mut mudou = !nasceu.is_empty();
    if !desenhos.is_empty() {
        // o grupo de cada desenho sai do modelo que já tem os volumes novos
        let vivos = AlvosLivres::de_modelo(&c);
        let filtro = opcoes.filtro;
        // cada desenho com o grupo dele; `None` é o que o filtro não deixa tocar (sai solto, ou num grupo novo se `Aberto`)
        let mut itens: Vec<(Desenho, Contexto)> = Vec::new();
        let mut sem_grupo: Vec<usize> = Vec::new();
        for d in desenhos.into_values() {
            let pontos: Vec<DVec3> = d
                .contornos
                .iter()
                .flat_map(|x| x.pontos.iter().copied())
                .chain(d.linhas.iter().flatten().copied())
                .collect();
            // a geometria dos grupos pedidos já foi clonada, então nenhum desenho vem deles
            let ctx: Option<Contexto> = match d.volume {
                Some(k) => Some(Some(grupos_dos_volumes[k])),
                None => contexto_dos_pontos(c.modelo(), &vivos, d.origem, &pontos, filtro),
            };
            match ctx {
                Some(ctx) => itens.push((d, ctx)),
                None => {
                    sem_grupo.push(itens.len());
                    itens.push((d, None));
                }
            }
        }
        // com `Aberto(p)`, tudo o que não toca nada permitido vai para um grupo novo "Peça", filho de p, por cópia (C2)
        if let FiltroDeGrupo::Aberto(p) = filtro
            && !sem_grupo.is_empty()
        {
            let novo = c
                .operar(restante(inicio, prazo), |r| {
                    deadline::poll();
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
                .map_err(ErroTransformar::Livre)?;
            for i in &sem_grupo {
                itens[*i].1 = Some(novo);
            }
        }
        let mut por_contexto: BTreeMap<Contexto, PorContexto> = BTreeMap::new();
        for (d, ctx) in itens {
            let grupo = por_contexto.entry(ctx).or_default();
            grupo.contornos.extend(d.contornos);
            grupo.linhas.extend(d.linhas);
            grupo.faces.extend(d.faces);
        }
        for (ctx, grupo) in por_contexto {
            let PorContexto {
                contornos,
                linhas,
                faces: origens,
            } = grupo;
            let antes: HashMap<Id, Face> = c
                .modelo()
                .faces
                .iter()
                .filter(|(_, f)| f.group == ctx)
                .map(|(id, f)| (*id, f.clone()))
                .collect();
            let r = desenhar_formas(&mut c, ctx, &contornos, &linhas, restante(inicio, prazo))
                .map_err(|e| match e {
                    ErroDesenho::Nucleo(e) => ErroTransformar::Livre(e),
                    _ => ErroTransformar::Colapsa,
                })?;
            mudou |= r.mudou;
            // material e lado das faces que têm origem: a leitura e a gravação saem na mesma operação, e só se há origem
            let mudancas = if origens.is_empty() {
                Vec::new()
            } else {
                c.operar(restante(inicio, prazo), |modelo| {
                    let mudancas = mudancas_da_copia(modelo, ctx, &antes, &origens);
                    for mu in &mudancas {
                        deadline::poll();
                        let face = modelo
                            .faces
                            .get_mut(&mu.face)
                            .ok_or_else(|| anyhow!("face da cópia sumiu"))?;
                        if let Some(nome) = &mu.material {
                            // a rodada anterior pode ter deixado a entrada sem uso e a tirado da cópia: volta a do original
                            if !modelo.materials.contains_key(nome)
                                && let Some(entrada) = m.modelo().materials.get(nome)
                            {
                                modelo.materials.insert(nome.clone(), entrada.clone());
                            }
                            face.material = Some(nome.clone());
                            face.tex = None;
                            face.uv = None;
                            face.uv2 = None;
                            face.vcol = None;
                        }
                        if mu.virar {
                            face.reverse();
                        }
                    }
                    Ok(mudancas)
                })
                .map_err(ErroTransformar::Livre)?
            };
            mudou |= mudancas.iter().any(|mu| mu.material.is_some());
            // alvos: faces nascidas com o contorno de fora sobre os lados dos contornos; arestas nascidas com as duas
            // pontas sobre uma linha
            let md = c.modelo();
            let lados_dos_contornos: Vec<[DVec3; 2]> = contornos
                .iter()
                .flat_map(|x| {
                    (0..x.pontos.len())
                        .map(|i| [x.pontos[i], x.pontos[(i + 1) % x.pontos.len()]])
                        .collect::<Vec<_>>()
                })
                .collect();
            let sobre = |q: DVec3| {
                lados_dos_contornos
                    .iter()
                    .any(|l| pt_seg(q, l[0], l[1]) <= EPS)
            };
            // a face nova ou recortada (uma das partes fica com o id da antiga) que está sobre os lados de um contorno, ou
            // dentro dele: a cópia que cai em parte sobre outro desenho vem inteira
            for (f, face) in &md.faces {
                deadline::poll();
                if face.group != ctx
                    || antes
                        .get(f)
                        .is_some_and(|a| a.outer == face.outer && a.holes == face.holes)
                {
                    continue;
                }
                let nova = !antes.contains_key(f);
                if (nova && face.outer.iter().all(|v| sobre(md.vertices[v].p)))
                    || contornos.iter().any(|x| face_dentro(md, face, &x.pontos))
                {
                    nasceu.push(AlvoRef::Face(*f));
                }
            }
            for e in &r.arestas {
                let Some(ed) = md.edges.get(e) else {
                    continue;
                };
                let (a, b) = (md.vertices[&ed.a].p, md.vertices[&ed.b].p);
                if linhas
                    .iter()
                    .any(|l| pt_seg(a, l[0], l[1]) <= EPS && pt_seg(b, l[0], l[1]) <= EPS)
                {
                    nasceu.push(AlvoRef::Aresta(*e));
                }
            }
            // a face que mudou de material também é alvo, uma vez só
            for mu in mudancas.iter().filter(|mu| mu.material.is_some()) {
                if !nasceu.contains(&AlvoRef::Face(mu.face)) {
                    nasceu.push(AlvoRef::Face(mu.face));
                }
            }
        }
    }
    *m = c;
    Ok(Copiado {
        mudou,
        alvos: nasceu,
        grupos: pedidos.iter().filter_map(|g| par.get(g).copied()).collect(),
    })
}

/// O prazo que sobra para um passo da cópia: o prazo é da operação toda, não de cada `operar` (zero se já acabou).
fn restante(inicio: Instant, prazo: Option<Duration>) -> Option<Duration> {
    prazo.map(|d| d.saturating_sub(inicio.elapsed()))
}

/// Se a face está dentro do contorno (no plano dele). O desenho parte as faces pelo contorno: uma face está toda dentro ou
/// toda fora, e um ponto de dentro dela (o meio do maior triângulo) decide.
fn face_dentro(m: &Model, face: &Face, contorno: &[DVec3]) -> bool {
    let n = geom::newell(contorno);
    let ext = m.pts(&face.outer);
    if ext
        .iter()
        .any(|q| (*q - contorno[0]).dot(n).abs() > MENOR_MEDIDA_M)
    {
        return false;
    }
    let Some(meio) = meio_da_face(m, face) else {
        return false;
    };
    let (u, v) = geom::basis(n);
    geom::inside(geom::to2d(&[meio], u, v)[0], &geom::to2d(contorno, u, v))
}

/// O meio do maior triângulo da face (no espaço, fora dos furos): um ponto de dentro dela. `None` se a face não tem
/// triângulo.
fn meio_da_face(m: &Model, face: &Face) -> Option<DVec3> {
    let ext = m.pts(&face.outer);
    let furos: Vec<Vec<DVec3>> = face.holes.iter().map(|h| m.pts(h)).collect();
    let area = |t: &[DVec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).length();
    let maior = geom::triangulate(&ext, &furos, geom::newell(&ext))
        .into_iter()
        .max_by(|a, b| area(a).total_cmp(&area(b)))?;
    Some((maior[0] + maior[1] + maior[2]) / 3.0)
}

/// A primeira origem que cobre a face (ver `Recorte::cobre`). Cópia de face plana: o material e o lado da face nova vêm dela.
fn origem_da_face<'a>(
    m: &Model,
    medida: &Medida<'_>,
    origens: &[(&'a FaceDeOrigem, Recorte)],
) -> Option<&'a FaceDeOrigem> {
    origens
        .iter()
        .find(|(_, r)| r.cobre(m, medida))
        .map(|(o, _)| *o)
}

/// Uma face de origem de uma cópia, já na posição nova: o contorno de fora, os furos, a normal que a cópia deve ter e o
/// material. A normal já sai com o sinal trocado se a matriz espelha: o espelho inverte o sentido em que os pontos
/// giram, e sem trocar a frente virava fundo.
struct FaceDeOrigem {
    contorno: Vec<DVec3>,
    furos: Vec<Vec<DVec3>>,
    normal: DVec3,
    material: Option<String>,
}

/// Uma mudança numa face copiada, decidida só com a leitura do modelo: o material novo (se muda) e se a face vira.
struct Mudanca {
    face: Id,
    material: Option<String>,
    virar: bool,
}

/// Uma face do grupo da cópia, medida uma vez: o contorno de fora (com as posições atuais) e o meio, que só é calculado
/// quando uma conta precisa dele.
struct Medida<'a> {
    id: Id,
    face: &'a Face,
    pontos: Vec<DVec3>,
    meio: OnceCell<Option<DVec3>>,
}

impl Medida<'_> {
    fn meio(&self, m: &Model) -> Option<DVec3> {
        *self.meio.get_or_init(|| meio_da_face(m, self.face))
    }
}

/// Um contorno com furos, medido uma vez para a cópia: o plano (um ponto e a normal), a caixa do contorno de fora e os
/// contornos em 2D no plano. Os testes de dentro descartam por plano e por caixa antes de olhar o 2D.
struct Recorte {
    ponto: DVec3,
    normal: DVec3,
    caixa: (DVec3, DVec3),
    u: DVec3,
    v: DVec3,
    contorno: Vec<DVec2>,
    furos: Vec<Vec<DVec2>>,
}

impl Recorte {
    /// `None` se o contorno não tem área (menos de 3 pontos, ou todos alinhados).
    fn de(contorno: &[DVec3], furos: &[Vec<DVec3>]) -> Option<Recorte> {
        let normal = geom::newell(contorno);
        if contorno.len() < 3 || normal == DVec3::ZERO {
            return None;
        }
        let (u, v) = geom::basis(normal);
        Some(Recorte {
            ponto: contorno[0],
            normal,
            caixa: caixa_inflada(contorno),
            u,
            v,
            contorno: geom::to2d(contorno, u, v),
            furos: furos.iter().map(|f| geom::to2d(f, u, v)).collect(),
        })
    }

    /// Se `q` está no plano, na caixa, dentro do contorno e fora dos furos. A distância é de `q` ao plano deste contorno.
    fn contem(&self, q: DVec3) -> bool {
        if (q - self.ponto).dot(self.normal).abs() > MENOR_MEDIDA_M {
            return false;
        }
        if !caixas_cruzam(caixa_inflada(&[q]), self.caixa) {
            return false;
        }
        let p = geom::to2d(&[q], self.u, self.v)[0];
        geom::inside(p, &self.contorno) && !self.furos.iter().any(|f| geom::inside(p, f))
    }

    /// Se a face está no plano deste contorno e o meio dela cai dentro, fora dos furos (a conta de `face_dentro`, com o
    /// desconto dos furos). A caixa da face corta antes do meio, que é o caro.
    fn cobre(&self, m: &Model, medida: &Medida<'_>) -> bool {
        if medida
            .pontos
            .iter()
            .any(|p| (*p - self.ponto).dot(self.normal).abs() > MENOR_MEDIDA_M)
        {
            return false;
        }
        if !caixas_cruzam(caixa_inflada(&medida.pontos), self.caixa) {
            return false;
        }
        medida.meio(m).is_some_and(|q| self.contem(q))
    }
}

/// Os lados das faces do grupo que não nasceram do vazio: para cada aresta (a→b), as faces que a percorrem a→b ou b→a.
/// São as vizinhas que votam no lado das faces nascidas do vazio.
fn mapa_de_arestas(m: &Model, ctx: Contexto, vazias: &BTreeSet<Id>) -> HashMap<(Id, Id), Vec<Id>> {
    let mut mapa: HashMap<(Id, Id), Vec<Id>> = HashMap::new();
    for (id, face) in m.faces.iter() {
        if face.group != ctx || vazias.contains(id) {
            continue;
        }
        deadline::poll();
        for laco in face.loops() {
            for i in 0..laco.len() {
                mapa.entry((laco[i], laco[(i + 1) % laco.len()]))
                    .or_default()
                    .push(*id);
            }
        }
    }
    mapa
}

/// As faces nascidas do vazio que viram. Elas se juntam em conjuntos: as que dividem uma aresta usada só por elas duas no
/// grupo e estão no mesmo plano. Os votos são somados no conjunto inteiro; votam as vizinhas que não são nascidas do
/// vazio (aresta com exatamente uma vizinha; vizinha que percorre b→a concorda, a→b discorda). Mais discordância: o
/// conjunto todo vira. Mais concordância: o conjunto todo fica. Empate ou zero: cada face com
/// origem segue a origem dela, e a sem origem segue a da face com origem de menor id do conjunto. Conjunto sem nenhuma
/// origem não muda.
fn viram_os_vazios(
    m: &Model,
    ctx: Contexto,
    vazias: &BTreeSet<Id>,
    com_origem: &HashMap<Id, &FaceDeOrigem>,
) -> BTreeSet<Id> {
    if vazias.is_empty() {
        return BTreeSet::new();
    }
    // as faces do grupo por aresta: as que dividem uma aresta só entre elas duas formam um conjunto (se coplanares)
    let mut usos: HashMap<(Id, Id), Vec<Id>> = HashMap::new();
    for (id, face) in m.faces.iter().filter(|(_, f)| f.group == ctx) {
        deadline::poll();
        for laco in face.loops() {
            for i in 0..laco.len() {
                let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                usos.entry((a.min(b), a.max(b))).or_default().push(*id);
            }
        }
    }
    let vz: Vec<Id> = vazias.iter().copied().collect();
    let pos: HashMap<Id, usize> = vz.iter().enumerate().map(|(i, f)| (*f, i)).collect();
    let mut pai: Vec<usize> = (0..vz.len()).collect();
    for fs in usos.values() {
        let [a, b] = fs.as_slice() else {
            continue;
        };
        if vazias.contains(a)
            && vazias.contains(b)
            && m.normal(*a).dot(m.normal(*b)).abs() > 1.0 - 1e-9
        {
            let (ra, rb) = (raiz(&mut pai, pos[a]), raiz(&mut pai, pos[b]));
            pai[ra] = rb;
        }
    }
    let mut conjuntos: BTreeMap<usize, Vec<Id>> = BTreeMap::new();
    for (i, f) in vz.iter().enumerate() {
        let r = raiz(&mut pai, i);
        conjuntos.entry(r).or_default().push(*f);
    }
    let mapa = mapa_de_arestas(m, ctx, vazias);
    let mut viram = BTreeSet::new();
    for membros in conjuntos.values() {
        let (mut concorda, mut discorda) = (0usize, 0usize);
        for f in membros {
            deadline::poll();
            for laco in m.faces[f].loops() {
                for i in 0..laco.len() {
                    let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                    let de_ab = mapa.get(&(a, b)).map_or(0, Vec::len);
                    let de_ba = mapa.get(&(b, a)).map_or(0, Vec::len);
                    if de_ab + de_ba != 1 {
                        continue;
                    }
                    if de_ba == 1 {
                        concorda += 1;
                    } else {
                        discorda += 1;
                    }
                }
            }
        }
        // conjunto sem origem não muda; a face sem origem segue a de menor id que tem origem
        let Some(menor) = membros
            .iter()
            .copied()
            .filter(|f| com_origem.contains_key(f))
            .min()
        else {
            continue;
        };
        let pela_origem = |f: Id| m.normal(f).dot(com_origem[&f].normal) < 0.0;
        let maioria = (discorda != concorda).then_some(discorda > concorda);
        for f in membros {
            let segue = if com_origem.contains_key(f) {
                *f
            } else {
                menor
            };
            if maioria.unwrap_or_else(|| pela_origem(segue)) {
                viram.insert(*f);
            }
        }
    }
    viram
}

/// O que mudar nas faces do grupo `ctx` numa cópia: o material da origem (quando ela tem material e a face tem outro) e o
/// lado das faces nascidas do vazio. Só lê o modelo; cada face é medida uma vez, e as contas de dentro descartam por plano
/// e por caixa antes do teste 2D.
fn mudancas_da_copia(
    m: &Model,
    ctx: Contexto,
    antes: &HashMap<Id, Face>,
    origens: &[FaceDeOrigem],
) -> Vec<Mudanca> {
    let medidas: Vec<Medida> = m
        .faces
        .iter()
        .filter(|(_, f)| f.group == ctx)
        .map(|(id, f)| {
            deadline::poll();
            Medida {
                id: *id,
                face: f,
                pontos: m.pts(&f.outer),
                meio: OnceCell::new(),
            }
        })
        .collect();
    // as faces que já estavam antes da cópia, com as posições atuais; a que perdeu vértice fica de fora
    let antigas: Vec<Recorte> = antes
        .values()
        .filter(|a| {
            a.outer
                .iter()
                .chain(a.holes.iter().flatten())
                .all(|v| m.vertices.contains_key(v))
        })
        .filter_map(|a| {
            deadline::poll();
            let furos: Vec<Vec<DVec3>> = a.holes.iter().map(|h| m.pts(h)).collect();
            Recorte::de(&m.pts(&a.outer), &furos)
        })
        .collect();
    let origens_medidas: Vec<(&FaceDeOrigem, Recorte)> = origens
        .iter()
        .filter_map(|o| Recorte::de(&o.contorno, &o.furos).map(|r| (o, r)))
        .collect();
    // nascidas do vazio: não estavam antes e o meio não cai dentro de nenhuma face antiga (no plano dela)
    let mut vazias: BTreeSet<Id> = BTreeSet::new();
    for x in medidas.iter().filter(|x| !antes.contains_key(&x.id)) {
        deadline::poll();
        // só conta a face antiga de plano paralelo (o mesmo critério de `refazer_plano`): uma divisória que só cruza o
        // plano da cópia não é a face dele
        if x.meio(m).is_some_and(|q| {
            !antigas
                .iter()
                .any(|a| m.normal(x.id).dot(a.normal).abs() > 0.5 && a.contem(q))
        }) {
            vazias.insert(x.id);
        }
    }
    let com_origem: HashMap<Id, &FaceDeOrigem> = medidas
        .iter()
        .filter_map(|x| {
            deadline::poll();
            origem_da_face(m, x, &origens_medidas).map(|o| (x.id, o))
        })
        .collect();
    let virar = viram_os_vazios(m, ctx, &vazias, &com_origem);
    let mut mudancas = Vec::new();
    for x in &medidas {
        let atual = &m.faces[&x.id].material;
        let material = com_origem
            .get(&x.id)
            .copied()
            .and_then(|o| o.material.as_ref())
            .filter(|nome| Some(*nome) != atual.as_ref())
            .cloned();
        let vira = virar.contains(&x.id);
        if material.is_some() || vira {
            mudancas.push(Mudanca {
                face: x.id,
                material,
                virar: vira,
            });
        }
    }
    mudancas
}

/// O que vai para um contexto: os contornos e as linhas a refazer, e as faces de origem delas.
#[derive(Default)]
struct PorContexto {
    contornos: Vec<ContornoDaCopia>,
    linhas: Vec<[DVec3; 2]>,
    faces: Vec<FaceDeOrigem>,
}

/// Um conjunto de desenho a refazer na cópia: os contornos e as linhas (já na posição nova), o grupo de origem e o
/// volume copiado a que ele está preso por um vértice, se há.
#[derive(Default)]
struct Desenho {
    origem: Option<Id>,
    volume: Option<usize>,
    contornos: Vec<ContornoDaCopia>,
    linhas: Vec<[DVec3; 2]>,
    faces: Vec<FaceDeOrigem>,
}

/// Uma volta fechada de arestas de um mesmo círculo escolhido: as arestas e os vértices na ordem da volta.
struct Volta {
    grupo: Option<Id>,
    arestas: Vec<Id>,
    pontos: Vec<Id>,
}

/// Os vértices, na ordem, da volta que estas arestas fecham: cada vértice em duas arestas, e uma volta só.
fn volta_fechada(m: &Model, arestas: &[Id]) -> Option<Vec<Id>> {
    let mut viz: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    for e in arestas {
        let ed = m.edges.get(e)?;
        viz.entry(ed.a).or_default().push(ed.b);
        viz.entry(ed.b).or_default().push(ed.a);
    }
    if arestas.len() < 3 || viz.values().any(|v| v.len() != 2) {
        return None;
    }
    let inicio = *viz.keys().next()?;
    let (mut antes, mut aqui, mut volta) = (inicio, viz[&inicio][0], vec![inicio]);
    while aqui != inicio {
        volta.push(aqui);
        let v = &viz[&aqui];
        let prox = if v[0] == antes { v[1] } else { v[0] };
        antes = aqui;
        aqui = prox;
    }
    (volta.len() == arestas.len()).then_some(volta)
}

/// O grupo novo de uma peça copiada ou separada (`copiar_volume` e `aplicar`). Sem origem que exista, é uma "Peça" solta.
/// Origem sem grupo filho: clone dela sem os eixos, irmão dela. Origem com grupo filho (geometria direta num grupo do
/// usuário, em arquivo de fora): filho dela, senão a peça sairia do grupo.
fn grupo_novo_a_partir_de(m: &Model, origem: Option<Id>) -> Group {
    let Some((id, orig)) = origem.and_then(|g| m.groups.get(&g).map(|o| (g, o))) else {
        return Group {
            name: "Peça".to_string(),
            ..Default::default()
        };
    };
    if m.groups.values().any(|g| g.parent == Some(id)) {
        Group {
            axes: None,
            name: "Peça".to_string(),
            parent: Some(id),
            ..orig.clone()
        }
    } else {
        Group {
            axes: None,
            ..orig.clone()
        }
    }
}

/// Um conjunto com volume a copiar: as faces escolhidas dele, as arestas soltas que vão junto e o grupo de origem.
struct Volume {
    faces: Vec<Id>,
    soltas: Vec<Id>,
    origem: Option<Id>,
    /// Volume de um grupo inteiro (ver `copiar_com`): a aresta que não é lado de face copiada também conta como feita.
    inteiro: bool,
}

/// Os grupos a espelhar: os pedidos e os de baixo deles que têm conteúdo (face, aresta ou instância direta) em algum nível.
/// Numa passada só: junta os grupos com conteúdo e sobe cada um até o topo, em vez de varrer o modelo por grupo.
fn grupos_a_espelhar(m: &Model, pedidos: &[u32]) -> Vec<Id> {
    let mut com_conteudo: BTreeSet<Id> = BTreeSet::new();
    com_conteudo.extend(m.faces.values().filter_map(|f| f.group));
    com_conteudo.extend(m.edges.values().filter_map(|e| e.group));
    com_conteudo.extend(m.instances.values().filter_map(|i| i.parent));
    // o grupo com conteúdo e todos os de cima (`ancestors` já se protege de ciclo)
    let mut em_algum_nivel: BTreeSet<Id> = BTreeSet::new();
    for g in com_conteudo {
        em_algum_nivel.extend(m.ancestors(Some(g)));
    }
    let mut vistos: BTreeSet<Id> = BTreeSet::new();
    let mut a_espelhar: Vec<Id> = Vec::new();
    for &g in pedidos {
        for h in m.subtree(g) {
            if em_algum_nivel.contains(&h) && vistos.insert(h) {
                a_espelhar.push(h);
            }
        }
    }
    a_espelhar
}

/// O espelho de cada grupo de `a_espelhar` (ver `grupos_a_espelhar` e `copiar_com`): um grupo novo para cada um, clone sem
/// os eixos. O pai de um grupo de dentro vai para o par do pai. Um pedido sem nada não tem par (e não sai em
/// `Copiado.grupos`). Devolve o par de cada um.
/// `Model::classes` e `Model::cages` (tabelas por id de grupo, fora de `Group`) não vão para a cópia, como na cópia de hoje.
fn espelhar_grupos(r: &mut Model, a_espelhar: &[Id]) -> anyhow::Result<BTreeMap<Id, Id>> {
    let mut par: BTreeMap<Id, Id> = BTreeMap::new();
    for h in a_espelhar {
        deadline::poll();
        let original = r
            .groups
            .get(h)
            .cloned()
            .ok_or_else(|| anyhow!("grupo sumiu da cópia"))?;
        // o id sai do modelo que já tem o grupo: a próxima chamada não pode repeti-lo
        let id = celulas::proximo_id(r)?;
        r.groups.insert(
            id,
            Group {
                axes: None,
                ..original
            },
        );
        par.insert(*h, id);
    }
    for h in a_espelhar {
        let pai_novo = r
            .groups
            .get(h)
            .and_then(|g| g.parent)
            .and_then(|p| par.get(&p).copied());
        if let (Some(pai), Some(g)) = (pai_novo, r.groups.get_mut(&par[h])) {
            g.parent = Some(pai);
        }
    }
    Ok(par)
}

/// Copia um conjunto com volume para um grupo novo (B9): as faces, as arestas que são lado delas e as soltas que vão
/// junto, com vértices, arestas e faces novos. Nada é conferido contra o resto do modelo: a cópia pode encostar.
/// Devolve o grupo novo.
fn copiar_volume(
    r: &mut Model,
    v: &Volume,
    t: DMat4,
    espelho: bool,
    rigida: bool,
    feitos: &mut Vec<AlvoRef>,
    destino: Option<Id>,
) -> anyhow::Result<Id> {
    // com `destino` (o par do grupo pedido de origem), a peça entra nele; senão, um grupo novo ao lado dela
    let grupo_id = match destino {
        Some(id) => id,
        None => {
            let id = celulas::proximo_id(r)?;
            let grupo = grupo_novo_a_partir_de(r, v.origem);
            r.groups.insert(id, grupo);
            id
        }
    };
    let mut pares: BTreeSet<(Id, Id)> = BTreeSet::new();
    let mut verts: BTreeSet<Id> = BTreeSet::new();
    for f in &v.faces {
        let Some(face) = r.faces.get(f) else {
            continue;
        };
        for laco in face.loops() {
            for i in 0..laco.len() {
                let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                pares.insert((a.min(b), a.max(b)));
                verts.insert(a);
                verts.insert(b);
            }
        }
    }
    let soltas: BTreeSet<Id> = v.soltas.iter().copied().collect();
    let arestas: Vec<Edge> = r
        .edges
        .iter()
        .filter(|(id, e)| {
            soltas.contains(id)
                || (e.group == v.origem && pares.contains(&(e.a.min(e.b), e.a.max(e.b))))
        })
        .map(|(_, e)| e.clone())
        .collect();
    for e in &arestas {
        verts.insert(e.a);
        verts.insert(e.b);
    }
    let mut mapa: HashMap<Id, Id> = HashMap::new();
    for antigo in &verts {
        let p = t.transform_point3(
            r.vertices
                .get(antigo)
                .ok_or_else(|| anyhow!("vértice sumiu da cópia"))?
                .p,
        );
        let id = celulas::proximo_id(r)?;
        r.vertices.insert(
            id,
            Vertex {
                p,
                group: Some(grupo_id),
            },
        );
        mapa.insert(*antigo, id);
    }
    // uma curva nova por curva de origem; sem curva se a matriz não é translação, giro ou escala uniforme (B10)
    let mut curvas: HashMap<Id, Id> = HashMap::new();
    for e in arestas {
        let curve = match e.curve {
            Some(antiga) if rigida => match curvas.get(&antiga) {
                Some(nova) => Some(*nova),
                None => {
                    let nova = celulas::proximo_id(r)?;
                    curvas.insert(antiga, nova);
                    Some(nova)
                }
            },
            _ => None,
        };
        let lado_de_face = pares.contains(&(e.a.min(e.b), e.a.max(e.b)));
        let id = celulas::proximo_id(r)?;
        r.edges.insert(
            id,
            Edge {
                a: mapa[&e.a],
                b: mapa[&e.b],
                group: Some(grupo_id),
                curve,
                ..e
            },
        );
        // no volume de grupo inteiro, a aresta que não é lado de face copiada também conta como feita
        if v.inteiro && !lado_de_face {
            feitos.push(AlvoRef::Aresta(id));
        }
    }
    for f in &v.faces {
        deadline::poll();
        let Some(original) = r.faces.get(f) else {
            continue;
        };
        let mut face = original.clone();
        for x in face.outer.iter_mut().chain(face.holes.iter_mut().flatten()) {
            *x = mapa[&*x];
        }
        face.group = Some(grupo_id);
        if espelho {
            face.reverse();
        }
        let id = celulas::proximo_id(r)?;
        r.faces.insert(id, face);
        feitos.push(AlvoRef::Face(id));
    }
    Ok(grupo_id)
}

/// Os segmentos que a tela desenha antes do clique: as arestas inteiras e esticadas, com a posição antiga de cada ponta
/// e a marca de quais andam. Para instância, as 12 arestas da caixa dela (ver B12).
pub fn previa(m: &ModeloLivre, alvos: &[AlvoRef]) -> Previa {
    let modelo = m.modelo();
    let esc = Escolha::de(modelo, alvos);
    // com as linhas desenhadas sobre as faces que andam inteiras (B1), para a tela mostrar o que vai acontecer
    let vm = vm_com_linhas_apoiadas(modelo, esc.vm(modelo), &arestas_soltas(modelo));
    let pl = Plano {
        m: modelo,
        t: DMat4::IDENTITY,
        vm: vm.clone(),
        dobras: BTreeMap::new(),
    };
    let mut segmentos: Vec<([DVec3; 2], [bool; 2])> = Vec::new();
    for e in modelo.edges.values() {
        if e.soft {
            continue;
        }
        if pl.anda(e.a) || pl.anda(e.b) {
            segmentos.push(([pl.po(e.a), pl.po(e.b)], [pl.anda(e.a), pl.anda(e.b)]));
        }
    }
    fechar_previa(
        modelo,
        &esc,
        segmentos,
        vm.iter().map(|v| pl.po(*v)).collect(),
    )
}

/// A prévia de uma cópia (`copiar`): só o que nasce. São as arestas das faces escolhidas, as arestas escolhidas e as
/// linhas desenhadas sobre essas faces, todas com as duas pontas marcadas. Uma aresta que só liga dois pontos escolhidos
/// (as verticais, com o topo e a base de uma caixa escolhidos) não entra, porque não é copiada.
pub fn previa_da_copia(m: &ModeloLivre, alvos: &[AlvoRef]) -> Previa {
    let modelo = m.modelo();
    let mut esc = Escolha::de(modelo, alvos);
    esc.vertices.clear();
    let faces: Vec<Id> = esc.faces.iter().copied().collect();
    let sobre: BTreeSet<Id> = apoiadas(modelo, &arestas_soltas(modelo), &faces)
        .into_iter()
        .map(|(e, _)| e)
        .collect();
    let mut lados: BTreeSet<(Option<Id>, Id, Id)> = BTreeSet::new();
    for face in faces.iter().filter_map(|f| modelo.faces.get(f)) {
        for laco in face.loops() {
            for i in 0..laco.len() {
                let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                lados.insert((face.group, a.min(b), a.max(b)));
            }
        }
    }
    let ponto = |v: Id| modelo.vertices.get(&v).map_or(DVec3::ZERO, |x| x.p);
    let segmentos: Vec<([DVec3; 2], [bool; 2])> = modelo
        .edges
        .iter()
        .filter(|(id, e)| {
            !e.soft
                && (esc.arestas.contains(id)
                    || sobre.contains(id)
                    || lados.contains(&(e.group, e.a.min(e.b), e.a.max(e.b))))
        })
        .map(|(_, e)| ([ponto(e.a), ponto(e.b)], [true, true]))
        .collect();
    let pontos = segmentos.iter().flat_map(|(s, _)| *s).collect();
    fechar_previa(modelo, &esc, segmentos, pontos)
}

/// Junta aos segmentos as caixas das instâncias escolhidas e, acima do limite, troca tudo pela caixa envolvente.
fn fechar_previa(
    modelo: &Model,
    esc: &Escolha,
    mut segmentos: Vec<([DVec3; 2], [bool; 2])>,
    mut do_resumo: Vec<DVec3>,
) -> Previa {
    for i in &esc.instancias {
        let Some(inst) = modelo.instances.get(i) else {
            continue;
        };
        let Some(def) = modelo.definitions.get(&inst.def) else {
            continue;
        };
        let pts: Vec<DVec3> = def
            .model
            .vertices
            .values()
            .map(|v| inst.transform.transform_point3(v.p))
            .collect();
        if pts.is_empty() {
            continue;
        }
        let (lo, hi) = pts.iter().fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        do_resumo.extend([lo, hi]);
        for aresta in arestas_da_caixa(lo, hi) {
            segmentos.push((aresta, [true, true]));
        }
    }
    if segmentos.len() > LIMITE_DA_PREVIA {
        let (lo, hi) = do_resumo.iter().fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let resumo = arestas_da_caixa(lo, hi)
            .into_iter()
            .map(|a| (a, [true, true]))
            .collect();
        return Previa {
            segmentos: resumo,
            resumida: true,
        };
    }
    Previa {
        segmentos,
        resumida: false,
    }
}

/// As 12 arestas de uma caixa alinhada, pelos cantos.
fn arestas_da_caixa(lo: DVec3, hi: DVec3) -> Vec<[DVec3; 2]> {
    let canto = |i: usize| {
        DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        )
    };
    let mut saida = Vec::with_capacity(12);
    for i in 0..8usize {
        for j in i + 1..8usize {
            if (i ^ j).count_ones() == 1 {
                saida.push([canto(i), canto(j)]);
            }
        }
    }
    saida
}
