//! Juntar (etapa 2E, PR 4): une de 2 a 80 peças fechadas que se encostam por face, ou que se atravessam numa peça só,
//! fechada. Só a conta, sem tela (a tela é o PR 5). Quando não dá, o modelo fica como estava e o erro diz por quê.
//!
//! Metros e m³. A ordem é a do contrato 2E-4: as peças, a linha solta, a peça fechada (com o vazio que vai junto), a
//! união num clone, a conferência do resultado, as sumidas e, só no fim, a troca do modelo.
//!
//! Limites: uma face que se toca num canto (o contorno passa duas vezes pelo mesmo vértice) não é peça fechada, e a
//! união é recusada com `SemPecaFechada`. A conta de hoje costuma falhar em curva com mais de 120 lados, em curvas que
//! se cruzam e em chapas com muitos furos; aí tenta a conta nova (`uniao_exata`), fora do wasm. Se as duas recusam,
//! vale o erro da de hoje, salvo prazo estourado.
//!
//! Limite: a coordenada de textura por canto (`uv`, `tex`, `vcol`) não sobrevive à união. Nenhuma ferramenta nossa cria essas coordenadas.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::time::Duration;

use anyhow::anyhow;
use glam::DVec3;
use sketchcraft::clock::Instant;
use sketchcraft::csg;
use sketchcraft::geom;
use sketchcraft::model::{Edge, Group, Id, Material, Model, Vertex};

use crate::alvos::AlvoRef;
#[cfg(feature = "casos")]
use crate::caminho::conta_chamada_da_nova;
use crate::caminho::{
    Conta, caminho, chama_a_nova, conta_nova, conta_segunda_sem_cor, conta_sumida_conferida,
    falha_na_cor,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::caminho::{aplicar_ganchos, contagem_da_thread, ganchos_da_nova, somar_contagem};
use crate::celulas;
#[cfg(not(target_arch = "wasm32"))]
use crate::conta_separada::{self, Falha};
use crate::fresta::ha_fresta;
use crate::grupos::GruposDoUsuario;
use crate::peca_fechada::{self, DefeitoDaPeca, area_pelo_contorno};
use crate::puxar::retirar_retos;
use crate::seguro::{ErroLivre, ModeloLivre};
use crate::transformar::{ErroTransformar, Peca, apoiadas, arestas_soltas, pecas_de};
#[cfg(not(target_arch = "wasm32"))]
use crate::uniao_exata;

pub use crate::caminho::Caminho;
#[cfg(feature = "casos")]
pub use crate::caminho::com_caminho;
#[cfg(feature = "casos")]
pub use crate::caminho::com_falha_na_cor;
#[cfg(feature = "casos")]
pub use crate::caminho::{chamadas_da_nova, zerar_chamadas_da_nova};
#[cfg(all(feature = "casos", not(target_arch = "wasm32")))]
pub use crate::caminho::{com_demora_na_nova, com_panico_na_nova};
#[cfg(feature = "casos")]
pub use crate::caminho::{segundas_sem_cor, zerar_segundas_sem_cor};
#[cfg(feature = "casos")]
pub use crate::caminho::{sumidas_conferidas, zerar_sumidas_conferidas};
#[cfg(all(feature = "casos", not(target_arch = "wasm32")))]
pub use crate::conta_separada::{threads_criadas_da_nova, threads_vivas_da_nova};

/// Quantas peças o Juntar aceita de cada vez.
pub const MAXIMO_DE_PECAS: usize = 80;
/// Distância (m) entre as pontas de uma curva guardada e as de uma aresta do resultado para ela herdar a curva.
const DISTANCIA_CURVA_M: f64 = 2.5e-5;
/// Tamanho (m) da célula da grade que acha as arestas de curva.
const CELULA_M: f64 = 1e-4;
/// Folga (m) para uma peça caber na caixa de outra (as sumidas).
const FOLGA_CAIXA_M: f64 = 1e-6;
/// Folga (m) para a caixa de um vazio caber na caixa da peça: só o arredondamento da conta.
const FOLGA_VAZIO_M: f64 = 1e-9;
/// Área (m²) que a triangulação de uma face pode errar: 1e-9 mais 1e-6 da própria área.
const AREA_TOL_M2: f64 = 1e-9;
const AREA_TOL_REL: f64 = 1e-6;
/// Nome da peça solta (sem grupo), e o nome que a união dela leva.
const NOME_SOLTA: &str = "Peça";

/// O que o Juntar devolve quando dá certo: o grupo da união, as faces dele em ordem, o volume (m³) e quantas peças
/// sumiram dentro de outra.
#[derive(Debug, Clone, PartialEq)]
pub struct Juntado {
    pub grupo: Id,
    pub faces: Vec<Id>,
    pub volume_m3: f64,
    pub sumidas: usize,
}

/// Motivo pelo qual o Juntar recusou. As frases do `Display` são as da lista do contrato 2E-4 (a tela mostra por
/// `to_string()`).
#[derive(Debug, Clone, PartialEq)]
pub enum ErroJuntar {
    /// Menos de duas peças escolhidas.
    MenosDeDuas,
    /// Mais de `MAXIMO_DE_PECAS` peças; o número é o de peças achadas.
    PecasDemais(usize),
    /// Uma das peças está num grupo bloqueado.
    Bloqueada,
    /// Uma das peças não é fechada.
    PecaAberta,
    /// Uma linha solta do grupo está presa a uma das peças.
    LinhaSolta,
    /// As peças não se encostam todas.
    NaoEncosta,
    /// As peças se tocam só por uma aresta.
    SoAresta,
    /// As peças se tocam só por um canto.
    SoCanto,
    /// Há uma fresta muito fina entre as peças.
    Fresta,
    /// A união não daria uma peça fechada.
    SemPecaFechada,
    /// As peças têm pedaços demais para o núcleo unir de uma vez.
    DetalheDemais,
    /// Erro da porta (prazo, interno, etc.), com a frase do `ErroTransformar::Livre`.
    Livre(ErroLivre),
}

impl fmt::Display for ErroJuntar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroJuntar::MenosDeDuas => write!(
                f,
                "Escolha uma face de cada peça: são precisas duas peças ou mais."
            ),
            ErroJuntar::PecasDemais(n) => write!(
                f,
                "São {n} peças; o Juntar aceita até {MAXIMO_DE_PECAS} de cada vez."
            ),
            ErroJuntar::Bloqueada => write!(f, "Uma das peças está num grupo bloqueado."),
            ErroJuntar::PecaAberta => write!(
                f,
                "Uma das peças não é fechada: falta uma face, ou ela se toca só por uma linha."
            ),
            ErroJuntar::LinhaSolta => write!(
                f,
                "Há uma linha solta presa a uma das peças. Apague a linha ou complete o desenho antes."
            ),
            ErroJuntar::NaoEncosta => write!(
                f,
                "As peças não se encostam todas. Encoste uma na outra por uma face e tente de novo."
            ),
            ErroJuntar::SoAresta => write!(
                f,
                "Em algum ponto as peças se tocam só por uma aresta, e ali a união não fecharia."
            ),
            ErroJuntar::SoCanto => write!(
                f,
                "Em algum ponto as peças se tocam só por um canto, e ali a união não fecharia."
            ),
            ErroJuntar::Fresta => write!(
                f,
                "Há uma fresta muito fina entre as peças. Encoste ponta com ponta e tente de novo."
            ),
            ErroJuntar::SemPecaFechada => write!(
                f,
                "Não consegui juntar estas peças sem risco de estragar a forma. Mova uma das peças um pouco e tente de novo."
            ),
            ErroJuntar::DetalheDemais => write!(
                f,
                "As peças têm detalhes demais para unir de uma vez. Junte menos peças ou simplifique os furos."
            ),
            // As mesmas frases do Transformar: o erro da porta é o mesmo.
            ErroJuntar::Livre(e) => write!(f, "{}", ErroTransformar::Livre(e.clone())),
        }
    }
}

impl std::error::Error for ErroJuntar {}

/// Uma bancada: o modelo só com as peças (cada uma no seu grupo), os grupos delas e os nomes provisórios dos materiais.
struct Bancada {
    modelo: ModeloLivre,
    grupos: Vec<Id>,
    nomes: HashMap<String, Option<String>>,
}

/// Uma peça escolhida: as faces e os vértices dela, o grupo de origem e, depois da conferência, volume e viradas.
pub(crate) struct Escolhida {
    pub(crate) faces: BTreeSet<Id>,
    pub(crate) vertices: BTreeSet<Id>,
    pub(crate) grupo: Option<Id>,
    volume_m3: f64,
    pub(crate) viradas: BTreeSet<Id>,
}

/// Une as peças escolhidas por `alvos` (só faces contam). No programa, a conta de hoje; se ela recusa por não conseguir
/// unir (`chama_a_nova`), a conta nova (`uniao_exata`, fora do wasm). O prazo vale para as duas, e se a nova também
/// recusa vale o erro da de hoje, salvo prazo estourado. Modelo como estava se algo recusar.
pub fn juntar(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
) -> Result<Juntado, ErroJuntar> {
    let inicio = Instant::now();
    match caminho() {
        Caminho::SoHoje => juntar_com(m, alvos, prazo, inicio, Conta::Hoje),
        Caminho::SoNova => {
            #[cfg(feature = "casos")]
            conta_chamada_da_nova();
            juntar_na_nova(m, alvos, prazo, inicio)
        }
        Caminho::HojeDepoisNova => match juntar_com(m, alvos, prazo, inicio, Conta::Hoje) {
            Err(erro) if chama_a_nova(&erro) => {
                #[cfg(feature = "casos")]
                conta_chamada_da_nova();
                match juntar_na_nova(m, alvos, prazo, inicio) {
                    Ok(achado) => Ok(achado),
                    Err(ErroJuntar::Livre(ErroLivre::PrazoEstourado)) => {
                        Err(ErroJuntar::Livre(ErroLivre::PrazoEstourado))
                    }
                    Err(_) => Err(erro),
                }
            }
            resultado => resultado,
        },
    }
}

/// A conta nova numa thread própria, com o prazo que resta (contrato 4a). Quando o prazo acaba, a recusa volta na hora e
/// o modelo fica como estava. O modelo só muda se a conta nova der Ok; ela trabalha numa cópia.
#[cfg(not(target_arch = "wasm32"))]
fn juntar_na_nova(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
    inicio: Instant,
) -> Result<Juntado, ErroJuntar> {
    let mut copia = m.clone();
    let alvos_da_thread = alvos.to_vec();
    let ganchos = ganchos_da_nova();
    let restante = resta(prazo, inicio)?;
    let feito = conta_separada::em_separado(restante, move || {
        aplicar_ganchos(ganchos);
        let r = juntar_com(&mut copia, &alvos_da_thread, prazo, inicio, conta_nova());
        (r, copia, contagem_da_thread())
    });
    match feito {
        Ok((resultado, copia, contagem)) => {
            somar_contagem(contagem);
            if resultado.is_ok() {
                *m = copia;
            }
            resultado
        }
        Err(Falha::Prazo) => Err(ErroJuntar::Livre(ErroLivre::PrazoEstourado)),
        Err(Falha::Quebrou(causa)) => Err(ErroJuntar::Livre(ErroLivre::Interno(format!(
            "a conta nova quebrou por dentro: {causa}"
        )))),
    }
}

/// No wasm a conta nova não existe: `juntar_com` com a de hoje.
#[cfg(target_arch = "wasm32")]
fn juntar_na_nova(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
    inicio: Instant,
) -> Result<Juntado, ErroJuntar> {
    juntar_com(m, alvos, prazo, inicio, conta_nova())
}

/// O corpo do Juntar, com a conta escolhida. `inicio` é o do `juntar`: o prazo vale para as duas contas.
fn juntar_com(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
    inicio: Instant,
    conta: Conta,
) -> Result<Juntado, ErroJuntar> {
    let modelo = m.modelo();

    // 1. Peças: a peça de cada face escolhida, na ordem em que apareceram.
    let mut pecas = pecas_escolhidas(modelo, alvos);
    absorver_vazios(modelo, &mut pecas);
    resta(prazo, inicio)?;
    if pecas.len() < 2 {
        return Err(ErroJuntar::MenosDeDuas);
    }
    if pecas.len() > MAXIMO_DE_PECAS {
        return Err(ErroJuntar::PecasDemais(pecas.len()));
    }
    if pecas.iter().any(|p| modelo.locked_by(p.grupo).is_some()) {
        return Err(ErroJuntar::Bloqueada);
    }

    // 2. Linha solta presa a uma peça: pela ponta, em qualquer grupo; apoiada numa face dela, só no grupo da peça.
    // Não une.
    let soltas = arestas_soltas(modelo);
    for p in &pecas {
        let do_grupo: Vec<Id> = soltas
            .iter()
            .copied()
            .filter(|e| modelo.edges.get(e).is_some_and(|ed| ed.group == p.grupo))
            .collect();
        let presa = soltas.iter().any(|e| {
            modelo
                .edges
                .get(e)
                .is_some_and(|ed| p.vertices.contains(&ed.a) || p.vertices.contains(&ed.b))
        });
        let faces_p: Vec<Id> = p.faces.iter().copied().collect();
        if presa || !apoiadas(modelo, &do_grupo, &faces_p).is_empty() {
            return Err(ErroJuntar::LinhaSolta);
        }
    }

    // 3. Peça fechada: a conta de cada peça (o vazio que vai junto já foi para o seu dono, lá em cima).
    for p in pecas.iter_mut() {
        resta(prazo, inicio)?;
        let fechada =
            peca_fechada::conferir(modelo, &p.faces).map_err(|_| ErroJuntar::PecaAberta)?;
        p.volume_m3 = fechada.volume_m3;
        p.viradas = fechada.viradas;
    }

    // Fresta entre duas faces quase encostadas: vai antes da união, que sai com defeito nelas e perderia a causa.
    if ha_fresta(modelo, &pecas, prazo, inicio)? {
        return Err(ErroJuntar::Fresta);
    }

    // 4. A união numa bancada (um modelo só com as peças, cada uma no seu grupo). Só depois a troca no modelo da pessoa,
    // numa operação só: as peças saem e o resultado entra com ids novos.
    let mut curvas: Vec<(DVec3, DVec3, Id)> = Vec::new();
    for ed in modelo.edges.values() {
        let Some(k) = ed.curve else { continue };
        if pecas
            .iter()
            .any(|p| p.vertices.contains(&ed.a) && p.vertices.contains(&ed.b))
        {
            curvas.push((modelo.p(ed.a), modelo.p(ed.b), k));
        }
    }
    let antigo_ativo = modelo.active_group;
    let refs: Vec<&Escolhida> = pecas.iter().collect();
    let (
        Bancada {
            modelo: b, nomes, ..
        },
        res_b,
    ) = match unir(modelo, &refs, prazo, inicio, conta) {
        Err(ErroJuntar::SemPecaFechada) if conta == Conta::Hoje => {
            // a costura do núcleo depende da ordem: tenta uma vez com as peças invertidas; o erro é o da 1ª tentativa
            let invertida: Vec<&Escolhida> = refs.iter().rev().copied().collect();
            unir(modelo, &invertida, prazo, inicio, conta).map_err(erro_da_segunda_ordem)?
        }
        resultado => resultado?,
    };

    // 4b. A troca: no clone, as peças saem e o resultado da bancada entra como grupo novo.
    let mut c = m.clone();
    let res = c
        .operar(resta(prazo, inicio)?, |r| {
            r.active_group = None;
            let mut antigos: Vec<Id> = Vec::new();
            for p in &pecas {
                let faces: Vec<Id> = p.faces.iter().copied().collect();
                antigos.push(r.group(&faces, nome_da_origem(modelo, p.grupo))?);
            }
            r.delete(&antigos)?;

            // o grupo de resultado leva a etiqueta, o nome e o lugar da primeira peça
            let (tag, hidden, nome) = match pecas[0].grupo.and_then(|g| modelo.groups.get(&g)) {
                Some(gr) => (gr.tag.clone(), gr.hidden, gr.name.clone()),
                None => (None, false, NOME_SOLTA.to_string()),
            };
            let pais: BTreeSet<Option<Id>> = pecas
                .iter()
                .map(|p| {
                    p.grupo
                        .and_then(|g| modelo.groups.get(&g))
                        .and_then(|gr| gr.parent)
                })
                .collect();
            // o pai direto vale se é o mesmo para todas as peças e existe. Peça que é geometria direta de P não tem
            // pai direto: aí o pai é o grupo do usuário de cima, se for o mesmo para todas as peças; senão, sem pai
            let direto = if pais.len() == 1 {
                pais.into_iter().next().flatten()
            } else {
                None
            };
            let pai = direto.or_else(|| {
                let de_usuario = GruposDoUsuario::de_modelo(modelo);
                let cimas: BTreeSet<Option<Id>> =
                    pecas.iter().map(|p| de_usuario.de_cima(p.grupo)).collect();
                if cimas.len() == 1 {
                    cimas.into_iter().next().flatten()
                } else {
                    None
                }
            });
            let res = celulas::proximo_id(r)?;
            r.groups.insert(
                res,
                Group {
                    name: nome,
                    tag,
                    hidden,
                    parent: pai,
                    locked: false,
                    axes: None,
                },
            );
            copiar_resultado(b.modelo(), res_b, r, res, &nomes)?;
            let vs_res = vertices_do_grupo(r, res);
            restaurar_curvas(r, &vs_res, &curvas)?;

            // os grupos de origem, e os pais deles, que ficaram vazios saem
            let mut candidatos: BTreeSet<Id> = BTreeSet::new();
            for p in &pecas {
                let mut atual = p.grupo;
                while let Some(g) = atual {
                    if !candidatos.insert(g) {
                        break;
                    }
                    atual = modelo.groups.get(&g).and_then(|gr| gr.parent);
                }
            }
            loop {
                let vazios: Vec<Id> = candidatos
                    .iter()
                    .copied()
                    .filter(|g| grupo_vazio(r, *g))
                    .collect();
                if vazios.is_empty() {
                    break;
                }
                for g in vazios {
                    r.groups.remove(&g);
                    // classe e subdivisão são por id de grupo: sem o grupo, a chave ficaria órfã
                    r.classes.remove(&g);
                    r.cages.remove(&g);
                    candidatos.remove(&g);
                }
            }

            r.active_group = antigo_ativo.filter(|g| r.groups.contains_key(g));
            Ok(res)
        })
        .map_err(erro_da_porta)?;

    // 5. O resultado tem de ser uma peça fechada, sem face virada, com o volume entre a maior peça e a soma.
    let faces_res: BTreeSet<Id> = faces_do_grupo(c.modelo(), Some(res)).into_iter().collect();
    let volume_m3 = conferir_resultado(c.modelo(), &faces_res, &refs)?;

    // 6. Sumidas: a peça que cabe na caixa de outra, e que a união deixa com o volume dela, sumiu.
    let mut sumida = vec![false; pecas.len()];
    for (i, a) in pecas.iter().enumerate() {
        resta(prazo, inicio)?;
        let caixa_a = caixa_de(modelo, &a.vertices);
        for (j, b) in pecas.iter().enumerate() {
            if i == j || sumida[j] || !cabe(caixa_a, caixa_de(modelo, &b.vertices), FOLGA_CAIXA_M) {
                continue;
            }
            if uniao_iguala_a_maior(modelo, a, b, inicio, prazo, conta)? {
                sumida[i] = true;
                break;
            }
        }
    }
    let sumidas = sumida.iter().filter(|s| **s).count();

    // 7. Só no fim o modelo é trocado.
    *m = c;
    Ok(Juntado {
        grupo: res,
        faces: faces_res.into_iter().collect(),
        volume_m3,
        sumidas,
    })
}

/// As peças das faces escolhidas: uma por componente (faces do mesmo grupo ligadas por vértice), sem repetir.
pub(crate) fn pecas_escolhidas(m: &Model, alvos: &[AlvoRef]) -> Vec<Escolhida> {
    let mut por_grupo: HashMap<Option<Id>, Vec<Peca>> = HashMap::new();
    let mut saida: Vec<Escolhida> = Vec::new();
    for alvo in alvos {
        let AlvoRef::Face(f) = alvo else {
            continue;
        };
        let Some(face) = m.faces.get(f) else {
            continue;
        };
        let grupo = face.group;
        let comps = por_grupo
            .entry(grupo)
            .or_insert_with(|| pecas_de(m, faces_do_grupo(m, grupo)));
        let Some(p) = comps.iter().find(|p| p.faces.contains(f)) else {
            continue;
        };
        let faces: BTreeSet<Id> = p.faces.iter().copied().collect();
        if saida.iter().any(|e| e.faces == faces) {
            continue;
        }
        saida.push(Escolhida {
            faces,
            vertices: p.vertices.clone(),
            grupo,
            volume_m3: 0.0,
            viradas: BTreeSet::new(),
        });
    }
    saida
}

/// O vazio de dentro vai para a peça que o contém. Vazio: componente com todas as faces viradas que fecha sozinha, com
/// a caixa dentro da caixa de outra componente D do mesmo grupo, que não é toda virada, e a soma das duas fecha: D é a
/// de menor volume entre essas. Vale
/// com o vazio escolhido ou não, desde que um dos dois seja escolhido. Se o vazio estava escolhido e D não, D entra no
/// lugar dele; se os dois estavam, conta uma peça só; dois vazios do mesmo D vão os dois.
pub(crate) fn absorver_vazios(m: &Model, pecas: &mut Vec<Escolhida>) {
    let mut grupos: Vec<Option<Id>> = Vec::new();
    for p in pecas.iter() {
        if !grupos.contains(&p.grupo) {
            grupos.push(p.grupo);
        }
    }
    let mut novas: Vec<Option<Escolhida>> = pecas.drain(..).map(Some).collect();
    for grupo in grupos {
        let comps = pecas_de(m, faces_do_grupo(m, grupo));
        let fs: Vec<BTreeSet<Id>> = comps
            .iter()
            .map(|q| q.faces.iter().copied().collect())
            .collect();
        let vs: Vec<BTreeSet<Id>> = comps
            .iter()
            .map(|q| q.vertices.iter().copied().collect())
            .collect();
        let caixas: Vec<(DVec3, DVec3)> = vs.iter().map(|v| caixa_de(m, v)).collect();
        // a entrada escolhida de cada componente (o índice em `novas`), se houver
        let escolhida: Vec<Option<usize>> = fs
            .iter()
            .map(|f| {
                novas.iter().position(|e| {
                    e.as_ref()
                        .is_some_and(|e| e.grupo == grupo && e.faces == *f)
                })
            })
            .collect();
        // toda virada e fechada sozinha: conferida uma vez por componente
        let toda_virada: Vec<bool> = fs
            .iter()
            .map(|f| peca_fechada::conferir(m, f).is_ok_and(|pf| pf.viradas == *f))
            .collect();
        let mut dono: Vec<Option<usize>> = vec![None; comps.len()];
        for (i, &virada) in toda_virada.iter().enumerate() {
            if !virada {
                continue;
            }
            // o dono é o candidato de menor volume, escolhido ou não: só ele conta, e só entra se o vazio ou ele
            // foi escolhido (senão o vazio não é tocado)
            let mut melhor: Option<(usize, f64)> = None;
            for (j, &virada_j) in toda_virada.iter().enumerate() {
                if i == j || virada_j || !cabe(caixas[i], caixas[j], FOLGA_VAZIO_M) {
                    continue;
                }
                let uniao: BTreeSet<Id> = fs[i].union(&fs[j]).copied().collect();
                if peca_fechada::conferir(m, &uniao).is_err() {
                    continue;
                }
                let Ok(pf) = peca_fechada::conferir(m, &fs[j]) else {
                    continue;
                };
                if melhor.is_none_or(|(_, v)| pf.volume_m3 < v) {
                    melhor = Some((j, pf.volume_m3));
                }
            }
            if let Some((j, _)) = melhor
                && (escolhida[i].is_some() || escolhida[j].is_some())
            {
                dono[i] = Some(j);
            }
        }
        // cada entrada escolhida vira a peça do seu destino (ela, ou o dono do seu vazio); a primeira fica, as outras saem
        let mut feitos: BTreeSet<usize> = BTreeSet::new();
        for (k, nova) in novas.iter_mut().enumerate() {
            let Some(i) = escolhida.iter().position(|e| *e == Some(k)) else {
                continue;
            };
            let d = dono[i].unwrap_or(i);
            if !feitos.insert(d) {
                *nova = None;
                continue;
            }
            let mut faces = fs[d].clone();
            let mut vertices = vs[d].clone();
            for (i2, dn) in dono.iter().enumerate() {
                if *dn == Some(d) {
                    faces.extend(fs[i2].iter().copied());
                    vertices.extend(vs[i2].iter().copied());
                }
            }
            *nova = Some(Escolhida {
                faces,
                vertices,
                grupo,
                volume_m3: 0.0,
                viradas: BTreeSet::new(),
            });
        }
    }
    *pecas = novas.into_iter().flatten().collect();
}

fn faces_do_grupo(m: &Model, grupo: Option<Id>) -> Vec<Id> {
    m.faces
        .iter()
        .filter(|(_, f)| f.group == grupo)
        .map(|(id, _)| *id)
        .collect()
}

fn vertices_do_grupo(m: &Model, grupo: Id) -> BTreeSet<Id> {
    m.faces
        .values()
        .filter(|f| f.group == Some(grupo))
        .flat_map(|f| f.loops().flatten().copied())
        .collect()
}

/// Faces do grupo cuja área pela triangulação não bate com a do contorno (além da tolerância).
fn faces_fora_da_area(m: &Model, grupo: Id) -> Vec<Id> {
    m.faces
        .iter()
        .filter(|(_, f)| f.group == Some(grupo))
        .filter(|(_, face)| {
            let ext = m.pts(&face.outer);
            let furos: Vec<Vec<DVec3>> = face.holes.iter().map(|h| m.pts(h)).collect();
            let soma: f64 = geom::triangulate(&ext, &furos, geom::newell(&ext))
                .iter()
                .map(|t| geom::area(t))
                .sum();
            let area = area_pelo_contorno(m, face);
            (soma - area).abs() > AREA_TOL_M2 + AREA_TOL_REL * area
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Aresta da bancada (antes da união): as duas pontas e os três campos que o resultado herda.
struct Origem {
    a: DVec3,
    b: DVec3,
    soft: bool,
    hidden: bool,
    seam: bool,
}

/// As arestas da bancada, por menor x: é a ordem em que `herdar_arestas` para de procurar.
fn arestas_de_origem(m: &Model) -> Vec<Origem> {
    let mut origens: Vec<Origem> = m
        .edges
        .values()
        .map(|e| Origem {
            a: m.p(e.a),
            b: m.p(e.b),
            soft: e.soft,
            hidden: e.hidden,
            seam: e.seam,
        })
        .collect();
    origens.sort_by(|x, y| x.a.x.min(x.b.x).total_cmp(&y.a.x.min(y.b.x)));
    origens
}

/// Cada aresta do resultado herda a de origem sobre a qual está: as duas pontas a até `DISTANCIA_CURVA_M` do segmento
/// (um pedaço de aresta conta). Com várias origens, cada campo vale só se valer em todas, para o resultado não sair
/// macio nem escondido por engano. Sem origem, os três são falsos.
fn herdar_arestas(r: &mut Model, grupo: Id, origens: &[Origem]) {
    let ids: Vec<Id> = r
        .edges
        .iter()
        .filter(|(_, e)| e.group == Some(grupo))
        .map(|(id, _)| *id)
        .collect();
    let s = DVec3::splat(DISTANCIA_CURVA_M);
    let mut novos: Vec<(Id, [bool; 3])> = Vec::new();
    for eid in ids {
        let ed = &r.edges[&eid];
        let (pa, pb) = (r.p(ed.a), r.p(ed.b));
        let (lo, hi) = (pa.min(pb), pa.max(pb));
        let mut achadas: Vec<&Origem> = Vec::new();
        for o in origens {
            if o.a.x.min(o.b.x) > hi.x + DISTANCIA_CURVA_M {
                break;
            }
            let (olo, ohi) = (o.a.min(o.b), o.a.max(o.b));
            if !(olo.cmple(hi + s).all() && ohi.cmpge(lo - s).all()) {
                continue;
            }
            if distancia_ao_segmento(pa, o.a, o.b) <= DISTANCIA_CURVA_M
                && distancia_ao_segmento(pb, o.a, o.b) <= DISTANCIA_CURVA_M
            {
                achadas.push(o);
            }
        }
        let campos = if achadas.is_empty() {
            [false, false, false]
        } else {
            [
                achadas.iter().all(|o| o.soft),
                achadas.iter().all(|o| o.hidden),
                achadas.iter().all(|o| o.seam),
            ]
        };
        novos.push((eid, campos));
    }
    for (eid, [soft, hidden, seam]) in novos {
        if let Some(ed) = r.edges.get_mut(&eid) {
            // o núcleo marca macio abaixo de 35°; a origem só confirma
            ed.soft = ed.soft && soft;
            ed.hidden = hidden;
            ed.seam = seam;
        }
    }
}

/// Distância (m) do ponto `p` ao segmento de `a` a `b`.
fn distancia_ao_segmento(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Dá a cada aresta do resultado que está sobre uma curva guardada um id de curva novo (um por curva antiga).
fn restaurar_curvas(
    r: &mut Model,
    vertices: &BTreeSet<Id>,
    guardadas: &[(DVec3, DVec3, Id)],
) -> anyhow::Result<()> {
    let mut grade: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, (a, b, _)) in guardadas.iter().enumerate() {
        grade.entry(celula((*a + *b) * 0.5)).or_default().push(i);
    }
    let arestas: Vec<Id> = r
        .edges
        .iter()
        .filter(|(_, e)| vertices.contains(&e.a) && vertices.contains(&e.b))
        .map(|(id, _)| *id)
        .collect();
    let mut novos: BTreeMap<Id, Id> = BTreeMap::new();
    for eid in arestas {
        let Some(ed) = r.edges.get(&eid) else {
            continue;
        };
        let (pa, pb) = (r.p(ed.a), r.p(ed.b));
        let (cx, cy, cz) = celula((pa + pb) * 0.5);
        let mut achado: Option<Id> = None;
        'busca: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(lista) = grade.get(&(cx + dx, cy + dy, cz + dz)) else {
                        continue;
                    };
                    for &i in lista {
                        let (a, b, k) = guardadas[i];
                        if casa(pa, pb, a, b) {
                            achado = Some(k);
                            break 'busca;
                        }
                    }
                }
            }
        }
        let Some(antiga) = achado else {
            continue;
        };
        let nova = match novos.get(&antiga) {
            Some(n) => *n,
            None => {
                let n = celulas::proximo_id(r)?;
                novos.insert(antiga, n);
                n
            }
        };
        if let Some(ed) = r.edges.get_mut(&eid) {
            ed.curve = Some(nova);
        }
    }
    Ok(())
}

fn celula(p: DVec3) -> (i64, i64, i64) {
    (
        (p.x / CELULA_M).floor() as i64,
        (p.y / CELULA_M).floor() as i64,
        (p.z / CELULA_M).floor() as i64,
    )
}

/// As duas pontas de uma das arestas batem com as de uma guardada, na ordem que for.
fn casa(pa: DVec3, pb: DVec3, a: DVec3, b: DVec3) -> bool {
    (pa.distance(a) <= DISTANCIA_CURVA_M && pb.distance(b) <= DISTANCIA_CURVA_M)
        || (pa.distance(b) <= DISTANCIA_CURVA_M && pb.distance(a) <= DISTANCIA_CURVA_M)
}

/// O grupo não tem face, aresta, instância nem grupo filho: sai.
fn grupo_vazio(m: &Model, g: Id) -> bool {
    !m.faces.values().any(|f| f.group == Some(g))
        && !m.edges.values().any(|e| e.group == Some(g))
        && !m.instances.values().any(|i| i.parent == Some(g))
        && !m.groups.values().any(|x| x.parent == Some(g))
}

fn nome_da_origem(m: &Model, grupo: Option<Id>) -> String {
    grupo
        .and_then(|g| m.groups.get(&g))
        .map(|g| g.name.clone())
        .unwrap_or_else(|| NOME_SOLTA.to_string())
}

pub(crate) fn caixa_de(m: &Model, vertices: &BTreeSet<Id>) -> (DVec3, DVec3) {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for v in vertices {
        if let Some(x) = m.vertices.get(v) {
            min = min.min(x.p);
            max = max.max(x.p);
        }
    }
    (min, max)
}

/// A caixa `a` cabe na caixa `b`, com `folga` (m) de sobra de cada lado.
fn cabe(a: (DVec3, DVec3), b: (DVec3, DVec3), folga: f64) -> bool {
    let s = DVec3::splat(folga);
    a.0.cmpge(b.0 - s).all() && a.1.cmple(b.1 + s).all()
}

fn area_das_faces(m: &Model, faces: &BTreeSet<Id>) -> f64 {
    faces
        .iter()
        .filter_map(|f| m.faces.get(f))
        .map(|face| area_pelo_contorno(m, face))
        .sum()
}

/// Une as peças de `refs`, na ordem dada. Na conta nova, a cor é acabamento: se a união com a cor é recusada com um dos
/// quatro erros de `erro_da_cor` (`SemPecaFechada`, `DetalheDemais`, `FaceEstreita` ou `FaceDegenerada`) e as peças têm
/// mais de um material, tenta uma vez sem a etapa da cor, no mesmo prazo. Assim a cor não recusa uma união boa; no pior
/// caso, sobra a cor em cunha.
fn unir(
    modelo: &Model,
    refs: &[&Escolhida],
    prazo: Option<Duration>,
    inicio: Instant,
    conta: Conta,
) -> Result<(Bancada, Id), ErroJuntar> {
    // O gancho de teste (`com_falha_na_cor`) recusa a primeira tentativa só onde a segunda existe.
    let segunda_existe = conta != Conta::Hoje && mais_de_um_material(modelo, refs);
    let primeira = if falha_na_cor() && segunda_existe {
        Err(ErroJuntar::SemPecaFechada)
    } else {
        unir_uma_vez(modelo, refs, prazo, inicio, conta, true)
    };
    match primeira {
        Err(erro) if segunda_existe && erro_da_cor(&erro) => {
            conta_segunda_sem_cor();
            unir_uma_vez(modelo, refs, prazo, inicio, conta, false)
        }
        resultado => resultado,
    }
}

/// Erros que a segunda tentativa, sem a cor, pode resolver. As recusas que não dependem da cor (`SoAresta`, `SoCanto`,
/// `NaoEncosta`, `Fresta`, `PrazoEstourado`) não entram. Sem `_` no topo: variante nova precisa de decisão.
fn erro_da_cor(erro: &ErroJuntar) -> bool {
    match erro {
        ErroJuntar::SemPecaFechada | ErroJuntar::DetalheDemais => true,
        ErroJuntar::Livre(ErroLivre::FaceEstreita { .. } | ErroLivre::FaceDegenerada { .. }) => {
            true
        }
        ErroJuntar::MenosDeDuas
        | ErroJuntar::PecasDemais(_)
        | ErroJuntar::Bloqueada
        | ErroJuntar::PecaAberta
        | ErroJuntar::LinhaSolta
        | ErroJuntar::NaoEncosta
        | ErroJuntar::SoAresta
        | ErroJuntar::SoCanto
        | ErroJuntar::Fresta
        | ErroJuntar::Livre(_) => false,
    }
}

/// Se as faces das peças de `refs` têm mais de um material.
fn mais_de_um_material(modelo: &Model, refs: &[&Escolhida]) -> bool {
    let materiais: BTreeSet<Option<&String>> = refs
        .iter()
        .flat_map(|p| p.faces.iter())
        .filter_map(|f| modelo.faces.get(f))
        .map(|face| face.material.as_ref())
        .collect();
    materiais.len() > 1
}

/// Uma tentativa de `unir`: a união (com a cor, se `com_cor`), a limpeza e a conferência do resultado. Devolve a bancada,
/// os nomes provisórios dos materiais e o grupo do resultado.
#[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
fn unir_uma_vez(
    modelo: &Model,
    refs: &[&Escolhida],
    prazo: Option<Duration>,
    inicio: Instant,
    conta: Conta,
    com_cor: bool,
) -> Result<(Bancada, Id), ErroJuntar> {
    let Bancada {
        modelo: mut b,
        grupos,
        nomes,
    } = bancada(modelo, refs)?;
    let origens = arestas_de_origem(b.modelo());
    #[cfg(not(target_arch = "wasm32"))]
    let mut prova_nova = None;
    let res_b = b
        .operar(resta(prazo, inicio)?, |r| {
            r.active_group = None;
            let res = match conta {
                Conta::Hoje => {
                    let saida = csg::solid(r, "union", &grupos)?;
                    *saida
                        .first()
                        .ok_or_else(|| anyhow!("a união não devolveu grupo"))?
                }
                #[cfg(not(target_arch = "wasm32"))]
                Conta::Nova => {
                    let (res, prova) = uniao_exata::unir(r, &grupos, com_cor)?;
                    prova_nova = Some(prova);
                    res
                }
            };

            // antes da limpeza: a emenda das verticais tira a aresta de origem, e a marca tem de vir antes dela
            herdar_arestas(r, res, &origens);

            // a limpeza: tira os vértices retos; se uma face ficar com área errada, volta e tira menos
            let vs = vertices_do_grupo(r, res);
            let antes = r.clone();
            retirar_retos(r, Some(res), &vs);
            let ruins = faces_fora_da_area(r, res);
            if !ruins.is_empty() {
                let mut sem = vs;
                for f in &ruins {
                    if let Some(face) = antes.faces.get(f) {
                        for v in face.loops().flatten() {
                            sem.remove(v);
                        }
                    }
                }
                *r = antes;
                retirar_retos(r, Some(res), &sem);
            }
            Ok(res)
        })
        .map_err(erro_da_porta)?;
    let faces_b: BTreeSet<Id> = faces_do_grupo(b.modelo(), Some(res_b))
        .into_iter()
        .collect();
    // o volume da peça fechada depois da limpeza; a trava 5 o compara com o da prova (antes da solda)
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    let volume_da_peca = conferir_resultado(b.modelo(), &faces_b, refs)?;
    // a solda só se confere depois do resultado (travas 4 a 6 da união exata)
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(prova) = &prova_nova {
        b.operar(resta(prazo, inicio)?, |r| {
            uniao_exata::conferir_solda(r, res_b, volume_da_peca, prova)?;
            Ok(())
        })
        .map_err(erro_da_porta)?;
    }
    Ok((
        Bancada {
            modelo: b,
            grupos,
            nomes,
        },
        res_b,
    ))
}

/// Confere o resultado: fechado, sem face virada, e volume entre a maior peça e a soma delas. O erro diz a causa
/// (sem a checagem de fresta, que é de quem chama).
fn conferir_resultado(
    m: &Model,
    faces: &BTreeSet<Id>,
    pecas: &[&Escolhida],
) -> Result<f64, ErroJuntar> {
    let maior = pecas.iter().map(|p| p.volume_m3).fold(0.0, f64::max);
    let soma: f64 = pecas.iter().map(|p| p.volume_m3).sum();
    let tol = (25e-6 * area_das_faces(m, faces) / 3.0).max(1e-9);
    match peca_fechada::conferir(m, faces) {
        Ok(pf)
            if pf.viradas.is_empty()
                && pf.volume_m3 >= maior - tol
                && pf.volume_m3 <= soma + tol =>
        {
            Ok(pf.volume_m3)
        }
        Ok(_) => Err(ErroJuntar::SemPecaFechada),
        Err(DefeitoDaPeca::MaisDeUmaPeca) => Err(ErroJuntar::NaoEncosta),
        Err(DefeitoDaPeca::ArestaComMais) => Err(ErroJuntar::SoAresta),
        Err(DefeitoDaPeca::CantoPartido) => Err(ErroJuntar::SoCanto),
        Err(_) => Err(ErroJuntar::SemPecaFechada),
    }
}

/// Uma união descartável das duas peças, numa bancada, tem o volume da maior: `a` sumiu dentro de `b`. Erro na união
/// não conta; o prazo que acabou é erro.
fn uniao_iguala_a_maior(
    m: &Model,
    a: &Escolhida,
    b: &Escolhida,
    inicio: Instant,
    prazo: Option<Duration>,
    conta: Conta,
) -> Result<bool, ErroJuntar> {
    conta_sumida_conferida(conta);
    let Ok(Bancada {
        modelo: mut d,
        grupos,
        ..
    }) = bancada(m, &[a, b])
    else {
        return Ok(false);
    };
    let r = resta(prazo, inicio)?;
    let mut grupo: Option<Id> = None;
    let feito = d.operar(r, |x| {
        x.active_group = None;
        grupo = match conta {
            Conta::Hoje => csg::solid(x, "union", &grupos)?.first().copied(),
            #[cfg(not(target_arch = "wasm32"))]
            Conta::Nova => Some(uniao_exata::unir(x, &grupos, true)?.0),
        };
        Ok(())
    });
    match feito {
        Ok(()) => {}
        Err(ErroLivre::PrazoEstourado) => return Err(ErroJuntar::Livre(ErroLivre::PrazoEstourado)),
        Err(_) => return Ok(false),
    }
    let Some(g) = grupo else {
        return Ok(false);
    };
    let faces: BTreeSet<Id> = faces_do_grupo(d.modelo(), Some(g)).into_iter().collect();
    match peca_fechada::conferir(d.modelo(), &faces) {
        Ok(pf) => {
            // a folga é a da conferência (25e-6 m por face, sobre a área da peça menor `a`): a união deixa fresta de
            // 0,025 mm e desce o topo 0,01 mm em volta de `b`, e isso não é peça a mais nem a menos
            let folga = (25e-6 * area_das_faces(m, &a.faces) / 3.0).max(1e-9);
            Ok((pf.volume_m3 - b.volume_m3).abs() <= folga)
        }
        Err(_) => Ok(false),
    }
}

/// O prazo conta do começo do Juntar, um só para tudo: cada operação recebe o que resta. Acabou: `PrazoEstourado`.
pub(crate) fn resta(
    prazo: Option<Duration>,
    inicio: Instant,
) -> Result<Option<Duration>, ErroJuntar> {
    let Some(total) = prazo else {
        return Ok(None);
    };
    let gasto = inicio.elapsed();
    if gasto >= total {
        return Err(ErroJuntar::Livre(ErroLivre::PrazoEstourado));
    }
    Ok(Some(total - gasto))
}

/// A segunda ordem falhou: vira `SemPecaFechada`, mas o prazo que acabou nela continua prazo, e os detalhes demais continuam
/// detalhes demais.
fn erro_da_segunda_ordem(e: ErroJuntar) -> ErroJuntar {
    match e {
        ErroJuntar::Livre(ErroLivre::PrazoEstourado) | ErroJuntar::DetalheDemais => e,
        _ => ErroJuntar::SemPecaFechada,
    }
}

/// A porta recusa a união com erro interno: é `SemPecaFechada`; o prazo passa como está. A porta diz "too complex" quando
/// o núcleo não consegue unir de uma vez: é `DetalheDemais`, para a tela pedir menos peças ou furos mais simples.
fn erro_da_porta(e: ErroLivre) -> ErroJuntar {
    match e {
        ErroLivre::Operacao(t) if t.contains("too complex") => ErroJuntar::DetalheDemais,
        ErroLivre::Inconsistente(_) | ErroLivre::Operacao(_) => ErroJuntar::SemPecaFechada,
        outro => ErroJuntar::Livre(outro),
    }
}

/// Bancada: um modelo só com as peças, cada uma num grupo próprio (`Peça 1`, …), com ids novos e as faces viradas já
/// desviradas. A tabela é a da origem mais um nome provisório (`m0`, `m1`, …) para cada material usado. Numa peça, faces
/// do mesmo plano, com o mesmo material e ligadas por aresta não macia: a de maior área fica com o nome normal e cada
/// outra ganha um nome só dela, para o núcleo não fundir o que o desenho dividiu. Devolve o modelo, os grupos e o
/// nome provisório → material de origem (`None`: sem material).
fn bancada(m: &Model, pecas: &[&Escolhida]) -> Result<Bancada, ErroJuntar> {
    let pares: HashMap<(Id, Id), Id> = m
        .edges
        .iter()
        .map(|(id, e)| ((e.a.min(e.b), e.a.max(e.b)), *id))
        .collect();
    let mut b = ModeloLivre::novo();
    let mut grupos: Vec<Id> = Vec::new();
    let mut nomes: HashMap<String, Option<String>> = HashMap::new();
    b.operar(None, |r| {
        r.active_group = None;
        r.materials = m.materials.clone();
        let mut seq = 0usize;
        let mut prov: HashMap<String, String> = HashMap::new();
        for (i, p) in pecas.iter().enumerate() {
            let gid = celulas::proximo_id(r)?;
            r.groups.insert(
                gid,
                Group {
                    name: format!("Peça {}", i + 1),
                    ..Default::default()
                },
            );
            grupos.push(gid);
            let faces: Vec<Id> = p.faces.iter().copied().collect();

            // o nome de cada face da peça
            let mut nome_da_face: HashMap<Id, Option<String>> = HashMap::new();
            for comp in componentes_de_divisa(m, &faces, &pares, &p.viradas) {
                let maior = comp.iter().copied().max_by(|f, g| {
                    area_pelo_contorno(m, &m.faces[f])
                        .total_cmp(&area_pelo_contorno(m, &m.faces[g]))
                });
                for f in &comp {
                    let origem = m.faces[f].material.clone();
                    let nome = if comp.len() > 1 && Some(*f) != maior {
                        let n = nome_provisorio(m, &mut seq);
                        registrar_provisorio(r, &n);
                        nomes.insert(n.clone(), origem.clone());
                        Some(n)
                    } else {
                        match origem.as_deref() {
                            None => None,
                            Some(o) => match prov.get(o) {
                                Some(n) => Some(n.clone()),
                                None => {
                                    let n = nome_provisorio(m, &mut seq);
                                    registrar_provisorio(r, &n);
                                    nomes.insert(n.clone(), Some(o.to_string()));
                                    prov.insert(o.to_string(), n.clone());
                                    Some(n)
                                }
                            },
                        }
                    };
                    nome_da_face.insert(*f, nome);
                }
            }

            // vértices e arestas do contorno, com ids novos; faces copiadas e viradas já desviradas
            let mut vmap: BTreeMap<Id, Id> = BTreeMap::new();
            let mut arestas: BTreeSet<Id> = BTreeSet::new();
            for f in &faces {
                for lp in m.faces[f].loops() {
                    for k in 0..lp.len() {
                        let (x, y) = (lp[k], lp[(k + 1) % lp.len()]);
                        if let Some(e) = pares.get(&(x.min(y), x.max(y))) {
                            arestas.insert(*e);
                        }
                        if let std::collections::btree_map::Entry::Vacant(vaga) = vmap.entry(lp[k])
                        {
                            let nv = celulas::proximo_id(r)?;
                            r.vertices.insert(
                                nv,
                                Vertex {
                                    p: m.p(lp[k]),
                                    group: Some(gid),
                                },
                            );
                            vaga.insert(nv);
                        }
                    }
                }
            }
            for eid in &arestas {
                let e = &m.edges[eid];
                let (Some(&va), Some(&vb)) = (vmap.get(&e.a), vmap.get(&e.b)) else {
                    continue;
                };
                let ne = celulas::proximo_id(r)?;
                r.edges.insert(
                    ne,
                    Edge {
                        a: va,
                        b: vb,
                        group: Some(gid),
                        soft: e.soft,
                        curve: None,
                        hidden: e.hidden,
                        seam: e.seam,
                    },
                );
            }
            for f in &faces {
                let face = &m.faces[f];
                let nf_id = celulas::proximo_id(r)?;
                let mut nf = face.clone();
                nf.outer = face.outer.iter().map(|v| vmap[v]).collect();
                nf.holes = face
                    .holes
                    .iter()
                    .map(|h| h.iter().map(|v| vmap[v]).collect())
                    .collect();
                nf.group = Some(gid);
                // a face escondida entra visível na bancada: a união do núcleo não a trata como face
                nf.hidden = false;
                nf.material = nome_da_face[f].clone();
                if p.viradas.contains(f) {
                    nf.reverse();
                }
                r.faces.insert(nf_id, nf);
            }
        }
        Ok(())
    })
    .map_err(erro_da_porta)?;
    Ok(Bancada {
        modelo: b,
        grupos,
        nomes,
    })
}

/// Faces de uma peça que pedem nome próprio: ligadas por uma aresta não macia em comum, com o mesmo material e normais
/// iguais (uma componente cada). Os pares saem de um mapa aresta → faces, não de todas com todas.
fn componentes_de_divisa(
    m: &Model,
    faces: &[Id],
    pares: &HashMap<(Id, Id), Id>,
    viradas: &BTreeSet<Id>,
) -> Vec<Vec<Id>> {
    fn raiz(pai: &mut [usize], mut i: usize) -> usize {
        while pai[i] != i {
            pai[i] = pai[pai[i]];
            i = pai[i];
        }
        i
    }
    let n = faces.len();
    let mut pai: Vec<usize> = (0..n).collect();
    // BTreeMap: a ordem das uniões, e por isso a das componentes, não depende do hash
    let mut por_aresta: BTreeMap<Id, Vec<usize>> = BTreeMap::new();
    for (i, f) in faces.iter().enumerate() {
        for lp in m.faces[f].loops() {
            for k in 0..lp.len() {
                let (x, y) = (lp[k], lp[(k + 1) % lp.len()]);
                if let Some(e) = pares.get(&(x.min(y), x.max(y)))
                    && !m.edges[e].soft
                {
                    por_aresta.entry(*e).or_default().push(i);
                }
            }
        }
    }
    for ligadas in por_aresta.values() {
        for (a, &i) in ligadas.iter().enumerate() {
            for &j in &ligadas[a + 1..] {
                if i == j || !mesmo_plano_e_material(m, faces[i], faces[j], viradas) {
                    continue;
                }
                let (ri, rj) = (raiz(&mut pai, i), raiz(&mut pai, j));
                pai[ri] = rj;
            }
        }
    }
    let mut grupos: BTreeMap<usize, Vec<Id>> = BTreeMap::new();
    for (i, face) in faces.iter().enumerate().take(n) {
        let r = raiz(&mut pai, i);
        grupos.entry(r).or_default().push(*face);
    }
    grupos.into_values().collect()
}

/// Duas faces com o mesmo material e normais quase iguais (produto > 1 − 1e-7): a distância entre os planos não entra.
fn mesmo_plano_e_material(m: &Model, f: Id, g: Id, viradas: &BTreeSet<Id>) -> bool {
    let (Some(a), Some(b)) = (m.faces.get(&f), m.faces.get(&g)) else {
        return false;
    };
    if a.outer.is_empty() || b.outer.is_empty() {
        return false;
    }
    if a.material != b.material {
        return false;
    }
    // a normal é a da bancada: a face virada entra desviada. A distância entre os planos não entra: as faces já dividem
    // uma aresta, e um vértice subido alguns micrômetros não pode separar faces que são do mesmo plano.
    let lado = |x: Id, n: DVec3| if viradas.contains(&x) { -n } else { n };
    let (na, nb) = (lado(f, m.normal(f)), lado(g, m.normal(g)));
    na.dot(nb) > 1.0 - 1e-7
}

/// Um nome `m<n>` que não é material da tabela de origem.
fn nome_provisorio(m: &Model, seq: &mut usize) -> String {
    loop {
        let nome = format!("m{}", *seq);
        *seq += 1;
        if !m.materials.contains_key(&nome) {
            return nome;
        }
    }
}

/// Põe o nome provisório na tabela da bancada com uma entrada cinza, como a que o núcleo cria para uma cor sem
/// material. Não copia o material de origem: a face volta ao nome de origem em `copiar_resultado`, então a foto e o
/// brilho da origem não teriam uso aqui (6e).
fn registrar_provisorio(r: &mut Model, nome: &str) {
    r.materials.insert(
        nome.to_string(),
        Material {
            color: [0.8, 0.8, 0.8],
            texture: None,
            opacity: 1.0,
            ..Default::default()
        },
    );
}

/// Copia o grupo `res_b` da bancada para `r` como o grupo `res`: vértices, arestas e faces com ids novos. O material
/// provisório volta ao de origem (ou a nenhum).
fn copiar_resultado(
    b: &Model,
    res_b: Id,
    r: &mut Model,
    res: Id,
    nomes: &HashMap<String, Option<String>>,
) -> anyhow::Result<()> {
    let mut vmap: BTreeMap<Id, Id> = BTreeMap::new();
    for v in vertices_do_grupo(b, res_b) {
        let nv = celulas::proximo_id(r)?;
        r.vertices.insert(
            nv,
            Vertex {
                p: b.p(v),
                group: Some(res),
            },
        );
        vmap.insert(v, nv);
    }
    for e in b.edges.values() {
        let (Some(&va), Some(&vb)) = (vmap.get(&e.a), vmap.get(&e.b)) else {
            continue;
        };
        let ne = celulas::proximo_id(r)?;
        r.edges.insert(
            ne,
            Edge {
                a: va,
                b: vb,
                group: Some(res),
                soft: e.soft,
                curve: None,
                hidden: e.hidden,
                seam: e.seam,
            },
        );
    }
    for f in b.faces.values() {
        if f.group != Some(res_b) {
            continue;
        }
        let nf_id = celulas::proximo_id(r)?;
        let mut nf = f.clone();
        nf.outer = f.outer.iter().map(|v| vmap[v]).collect();
        nf.holes = f
            .holes
            .iter()
            .map(|h| h.iter().map(|v| vmap[v]).collect())
            .collect();
        nf.group = Some(res);
        nf.material = match &f.material {
            Some(n) => nomes.get(n).cloned().unwrap_or_else(|| Some(n.clone())),
            None => None,
        };
        r.faces.insert(nf_id, nf);
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn erro_da_cor_pede_a_segunda_tentativa_so_nos_quatro_erros() {
        let face = 7;
        let pedem = [
            ErroJuntar::SemPecaFechada,
            ErroJuntar::DetalheDemais,
            ErroJuntar::Livre(ErroLivre::FaceEstreita { face, metros: 1e-9 }),
            ErroJuntar::Livre(ErroLivre::FaceDegenerada { face }),
        ];
        let nao_pedem = [
            ErroJuntar::Fresta,
            ErroJuntar::NaoEncosta,
            ErroJuntar::SoAresta,
            ErroJuntar::SoCanto,
            ErroJuntar::PecaAberta,
            ErroJuntar::Livre(ErroLivre::PrazoEstourado),
            ErroJuntar::Livre(ErroLivre::Interno("erro de teste".to_string())),
        ];
        for erro in &pedem {
            assert!(
                erro_da_cor(erro),
                "tinha de pedir a segunda tentativa: {erro:?}"
            );
        }
        for erro in &nao_pedem {
            assert!(
                !erro_da_cor(erro),
                "não tinha de pedir a segunda tentativa: {erro:?}"
            );
        }
    }

    #[test]
    fn resta_sem_prazo_e_none() {
        let inicio = Instant::now();
        assert_eq!(resta(None, inicio), Ok(None));
    }

    #[test]
    fn resta_com_prazo_de_um_milissegundo_depois_de_cinco_estoura() {
        let inicio = Instant::now();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(
            resta(Some(Duration::from_millis(1)), inicio),
            Err(ErroJuntar::Livre(ErroLivre::PrazoEstourado))
        );
    }

    #[test]
    fn resta_com_dez_segundos_devolve_menos_de_dez_segundos() {
        let inicio = Instant::now();
        // O relógio do Windows anda em degraus: sem a espera, as duas leituras podem dar o mesmo instante.
        std::thread::sleep(Duration::from_millis(5));
        match resta(Some(Duration::from_secs(10)), inicio) {
            Ok(Some(falta)) => assert!(falta <= Duration::from_millis(9_999), "falta {falta:?}"),
            outro => panic!("veio {outro:?}"),
        }
    }

    #[test]
    fn prazo_que_acaba_na_segunda_ordem_sai_como_prazo() {
        let prazo = ErroJuntar::Livre(ErroLivre::PrazoEstourado);
        assert_eq!(erro_da_segunda_ordem(prazo.clone()), prazo);
        assert_eq!(
            erro_da_segunda_ordem(ErroJuntar::SemPecaFechada),
            ErroJuntar::SemPecaFechada
        );
        assert_eq!(
            erro_da_segunda_ordem(ErroJuntar::NaoEncosta),
            ErroJuntar::SemPecaFechada
        );
    }

    #[test]
    fn detalhe_demais_sai_como_detalhe_demais_na_segunda_ordem() {
        assert_eq!(
            erro_da_segunda_ordem(ErroJuntar::DetalheDemais),
            ErroJuntar::DetalheDemais
        );
    }

    #[test]
    fn erro_da_porta_com_too_complex_vira_detalhe_demais() {
        assert_eq!(
            erro_da_porta(ErroLivre::Operacao(
                "these solids are too complex to combine; simplify them first".into()
            )),
            ErroJuntar::DetalheDemais
        );
        assert_eq!(
            erro_da_porta(ErroLivre::Operacao("outra".into())),
            ErroJuntar::SemPecaFechada
        );
    }

    /// Caixa de 1 m à mão (8 vértices, 12 arestas, 6 faces), como o `cx` das provas de integração. Devolve as faces e os
    /// vértices dela.
    fn caixa_de_um_metro(m: &mut Model) -> (BTreeSet<Id>, BTreeSet<Id>) {
        use sketchcraft::model::Face;
        let mut n: u64 = 0;
        let mut nid = || {
            n += 1;
            n as Id
        };
        let v: Vec<Id> = (0..8)
            .map(|i| {
                let id = nid();
                let canto =
                    DVec3::new((i & 1) as f64, ((i >> 1) & 1) as f64, ((i >> 2) & 1) as f64);
                m.vertices.insert(
                    id,
                    Vertex {
                        p: canto,
                        group: None,
                    },
                );
                id
            })
            .collect();
        for (a, b) in [
            (0, 1),
            (1, 3),
            (3, 2),
            (2, 0),
            (4, 5),
            (5, 7),
            (7, 6),
            (6, 4),
            (0, 4),
            (1, 5),
            (3, 7),
            (2, 6),
        ] {
            let id = nid();
            m.edges.insert(
                id,
                Edge {
                    a: v[a],
                    b: v[b],
                    group: None,
                    soft: false,
                    curve: None,
                    hidden: false,
                    seam: false,
                },
            );
        }
        let mut faces = BTreeSet::new();
        for f in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            let id = nid();
            m.faces.insert(
                id,
                Face {
                    outer: f.iter().map(|i| v[*i]).collect(),
                    group: None,
                    ..Default::default()
                },
            );
            faces.insert(id);
        }
        (faces, v.into_iter().collect())
    }

    #[test]
    fn conferir_resultado_so_aceita_volume_entre_a_maior_peca_e_a_soma() {
        let mut m = Model::default();
        let (faces, vertices) = caixa_de_um_metro(&mut m);
        let peca = |volume_m3: f64| Escolhida {
            faces: faces.clone(),
            vertices: vertices.clone(),
            grupo: None,
            volume_m3,
            viradas: BTreeSet::new(),
        };
        match conferir_resultado(&m, &faces, &[&peca(1.0)]) {
            Ok(v) => assert!((v - 1.0).abs() < 1e-9, "volume {v}"),
            outro => panic!("com peça de 1,0 m³ o esperado é Ok(1,0), veio {outro:?}"),
        }
        // o resultado (1 m³) é menor que a maior peça (2 m³): não fecha
        assert_eq!(
            conferir_resultado(&m, &faces, &[&peca(2.0)]),
            Err(ErroJuntar::SemPecaFechada)
        );
        // o resultado (1 m³) é maior que a soma (0,5 m³): não fecha
        assert_eq!(
            conferir_resultado(&m, &faces, &[&peca(0.5)]),
            Err(ErroJuntar::SemPecaFechada)
        );
    }

    #[test]
    fn provisorio_e_sempre_cinza_mesmo_com_origem_com_material() {
        // a tabela tem o material de origem (como a bancada); o provisório sai cinza mesmo assim (6e)
        let mut r = Model::default();
        r.materials.insert(
            "madeira".to_string(),
            Material {
                color: [0.5, 0.3, 0.1],
                opacity: 0.5,
                roughness: Some(0.2),
                glass: Some(true),
                ..Default::default()
            },
        );
        let cinza = Material {
            color: [0.8, 0.8, 0.8],
            texture: None,
            opacity: 1.0,
            ..Default::default()
        };
        registrar_provisorio(&mut r, "n1");
        assert_eq!(r.materials["n1"], cinza);
    }
}
