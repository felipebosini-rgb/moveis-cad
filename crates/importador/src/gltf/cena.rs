//! Hierarquia de nós: validação, percurso (sem recursão), matrizes e medição.

use super::erro::{ErroGltf, ProblemaHierarquia};
use super::json::{NoJson, Raiz};
use super::matriz::{IDENTIDADE, de_trs, finita, multiplicar};
use super::{Limites, Malha, No};
use crate::candidatas::{Tolerancias, medir, transformar};

/// O glTF é sempre em metros; a medição é em milímetros.
const MM_POR_METRO: f64 = 1000.0;

/// Estado de um nó no percurso.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Visita {
    /// Ainda não visitado.
    Nova,
    /// Está no caminho da raiz até o nó atual (se for alcançado de novo, é um ciclo).
    NoCaminho,
    /// Já visitado, com toda a subárvore.
    Concluida,
}

/// Um passo do percurso iterativo: o nó e o próximo filho a visitar.
struct Passo {
    gltf: usize,
    posicao: usize,
    proximo_filho: usize,
}

fn indice_fora(o_que: &'static str, indice: usize, total: usize) -> ErroGltf {
    ErroGltf::IndiceForaDoIntervalo {
        o_que,
        indice,
        total,
    }
}

/// Confere todos os índices de nós, malhas e cenas do arquivo (mesmo os de itens que
/// não estão na cena padrão).
pub(super) fn validar_indices(raiz: &Raiz) -> Result<(), ErroGltf> {
    let nos = raiz.nodes.len();
    for no in &raiz.nodes {
        if let Some(m) = no.mesh.filter(|m| *m >= raiz.meshes.len()) {
            return Err(indice_fora("malha", m, raiz.meshes.len()));
        }
        if let Some(f) = no.children.iter().copied().find(|f| *f >= nos) {
            return Err(indice_fora("nó", f, nos));
        }
    }
    for cena in &raiz.scenes {
        if let Some(n) = cena.nodes.iter().copied().find(|n| *n >= nos) {
            return Err(indice_fora("nó", n, nos));
        }
    }
    if let Some(c) = raiz.scene.filter(|c| *c >= raiz.scenes.len()) {
        return Err(indice_fora("cena", c, raiz.scenes.len()));
    }
    Ok(())
}

/// Matriz local de um nó: `matrix` ou `T·R·S`.
fn matriz_local(no: &NoJson, indice: usize) -> Result<[f64; 16], ErroGltf> {
    let matriz = match no.matrix {
        Some(m) => {
            // O glTF exige matriz afim: última linha (0, 0, 0, 1). Uma projeção não
            // cabe nas contas (o espaço global usa só a parte afim).
            const TOLERANCIA: f64 = 1e-6;
            let afim = m[3].abs() <= TOLERANCIA
                && m[7].abs() <= TOLERANCIA
                && m[11].abs() <= TOLERANCIA
                && (m[15] - 1.0).abs() <= TOLERANCIA;
            if !afim {
                return Err(ErroGltf::DadoInvalido {
                    onde: format!("a matriz do nó {indice}"),
                    motivo: "a última linha da matriz deve ser (0, 0, 0, 1)".to_string(),
                });
            }
            m
        }
        None if no.translation.is_none() && no.rotation.is_none() && no.scale.is_none() => {
            IDENTIDADE
        }
        None => de_trs(
            no.translation.unwrap_or([0.0; 3]),
            no.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]),
            no.scale.unwrap_or([1.0; 3]),
        )
        .ok_or_else(|| ErroGltf::DadoInvalido {
            onde: format!("nó {indice}"),
            motivo: "a rotação (quaternion) é nula ou não finita".to_string(),
        })?,
    };
    if !finita(&matriz) {
        return Err(ErroGltf::ValorNaoFinito {
            onde: format!("a matriz local do nó {indice}"),
        });
    }
    Ok(matriz)
}

/// Recusa o que o leitor ignoraria e que faria a medição sair errada.
fn conferir_recursos(raiz: &Raiz, no: &NoJson, indice: usize) -> Result<(), ErroGltf> {
    let recusar = |o_que: &str| ErroGltf::RecursoNaoSuportado {
        onde: format!("nó {indice}"),
        o_que: o_que.to_string(),
    };
    if no.skin.is_some() {
        return Err(recusar("pele (skin) ligada a ossos"));
    }
    let instanciamento = no
        .extensions
        .as_ref()
        .and_then(|e| e.get("EXT_mesh_gpu_instancing"));
    if instanciamento.is_some() {
        return Err(recusar("instanciamento por GPU (EXT_mesh_gpu_instancing)"));
    }
    if let Some(malha) = no.mesh.and_then(|m| raiz.meshes.get(m)) {
        let tem_alvos = malha.primitives.iter().any(|p| !p.targets.is_empty());
        let peso_nao_nulo = malha.weights.iter().chain(&no.weights).any(|w| *w != 0.0);
        if tem_alvos && peso_nao_nulo {
            return Err(recusar(
                "alvos de morfologia (morph targets) com pesos diferentes de zero",
            ));
        }
    }
    Ok(())
}

/// Raízes da cena padrão, como índices do arquivo. No modo "sem cenas", os nós sem pai.
fn raizes_gltf(raiz: &Raiz) -> Result<(Vec<usize>, Vec<bool>), ErroGltf> {
    // Um nó só pode ser filho de um pai (e uma vez só).
    let mut tem_pai = vec![false; raiz.nodes.len()];
    for no in &raiz.nodes {
        for &filho in &no.children {
            let marca = tem_pai
                .get_mut(filho)
                .ok_or_else(|| indice_fora("nó", filho, raiz.nodes.len()))?;
            if *marca {
                return Err(ErroGltf::HierarquiaInvalida {
                    no: filho,
                    problema: ProblemaHierarquia::DoisPais,
                });
            }
            *marca = true;
        }
    }
    let raizes = if raiz.scenes.is_empty() {
        (0..raiz.nodes.len())
            .filter(|n| !tem_pai.get(*n).copied().unwrap_or(true))
            .collect()
    } else {
        let escolhida = raiz.scene.unwrap_or(0);
        let cena = raiz
            .scenes
            .get(escolhida)
            .ok_or_else(|| indice_fora("cena", escolhida, raiz.scenes.len()))?;
        cena.nodes.clone()
    };
    Ok((raizes, tem_pai))
}

/// Percorre a árvore a partir das raízes da cena padrão (sem recursão) e devolve
/// os nós em pré-ordem, com as matrizes, e os índices das raízes.
pub(super) fn percorrer(raiz: &Raiz) -> Result<(Vec<No>, Vec<usize>), ErroGltf> {
    let (raizes_do_arquivo, tem_pai) = raizes_gltf(raiz)?;
    let sem_cenas = raiz.scenes.is_empty();
    let mut visita = vec![Visita::Nova; raiz.nodes.len()];
    let mut nos: Vec<No> = Vec::new();
    let mut raizes: Vec<usize> = Vec::new();
    let mut pilha: Vec<Passo> = Vec::new();

    for &inicial in &raizes_do_arquivo {
        entrar(
            raiz,
            inicial,
            None,
            &mut visita,
            &mut nos,
            &mut raizes,
            &mut pilha,
        )?;
        while let Some(topo) = pilha.last_mut() {
            let filho = raiz
                .nodes
                .get(topo.gltf)
                .and_then(|n| n.children.get(topo.proximo_filho))
                .copied();
            match filho {
                Some(filho) => {
                    topo.proximo_filho += 1;
                    let pai = topo.posicao;
                    entrar(
                        raiz,
                        filho,
                        Some(pai),
                        &mut visita,
                        &mut nos,
                        &mut raizes,
                        &mut pilha,
                    )?;
                }
                None => {
                    if let Some(v) = visita.get_mut(topo.gltf) {
                        *v = Visita::Concluida;
                    }
                    pilha.pop();
                }
            }
        }
    }
    // Raiz da cena que é filha de outro nó: o pai (e a transformação dele) seria
    // ignorado em silêncio e a medida sairia errada. (Ciclos já deram erro acima.)
    for &r in &raizes_do_arquivo {
        if tem_pai.get(r).copied().unwrap_or(false) {
            return Err(ErroGltf::HierarquiaInvalida {
                no: r,
                problema: ProblemaHierarquia::DoisPais,
            });
        }
    }
    if sem_cenas {
        // Sem cenas, todo nó deveria ser alcançável a partir de um nó sem pai; o que
        // sobrar só pode estar num ciclo.
        if let Some(no) = visita.iter().position(|v| *v == Visita::Nova) {
            return Err(ErroGltf::HierarquiaInvalida {
                no,
                problema: ProblemaHierarquia::Ciclo,
            });
        }
    }
    Ok((nos, raizes))
}

/// Marca `gltf` como visitado, cria o `No` e o põe no topo da pilha.
fn entrar(
    raiz: &Raiz,
    gltf: usize,
    pai: Option<usize>,
    visita: &mut [Visita],
    nos: &mut Vec<No>,
    raizes: &mut Vec<usize>,
    pilha: &mut Vec<Passo>,
) -> Result<(), ErroGltf> {
    let estado = visita
        .get_mut(gltf)
        .ok_or_else(|| indice_fora("nó", gltf, raiz.nodes.len()))?;
    match *estado {
        Visita::Nova => {}
        Visita::NoCaminho => {
            return Err(ErroGltf::HierarquiaInvalida {
                no: gltf,
                problema: ProblemaHierarquia::Ciclo,
            });
        }
        Visita::Concluida => {
            return Err(ErroGltf::HierarquiaInvalida {
                no: gltf,
                problema: ProblemaHierarquia::DoisPais,
            });
        }
    }
    *estado = Visita::NoCaminho;
    let json = raiz
        .nodes
        .get(gltf)
        .ok_or_else(|| indice_fora("nó", gltf, raiz.nodes.len()))?;
    conferir_recursos(raiz, json, gltf)?;
    let local = matriz_local(json, gltf)?;
    let global = match pai.and_then(|p| nos.get(p)) {
        Some(pai) => multiplicar(&pai.matriz_global, &local),
        None => local,
    };
    if !finita(&global) {
        return Err(ErroGltf::ValorNaoFinito {
            onde: format!("a matriz global do nó {gltf} (as escalas acumuladas estouram)"),
        });
    }
    let posicao = nos.len();
    nos.push(No {
        indice_gltf: gltf,
        nome: json.name.clone(),
        pai,
        filhos: Vec::new(),
        matriz_local: local,
        matriz_global: global,
        malha: json.mesh,
        extras: json.extras.clone(),
        candidata: None,
    });
    match pai {
        Some(p) => {
            if let Some(pai) = nos.get_mut(p) {
                pai.filhos.push(posicao);
            }
        }
        None => raizes.push(posicao),
    }
    pilha.push(Passo {
        gltf,
        posicao,
        proximo_filho: 0,
    });
    Ok(())
}

/// Mede cada nó com malha (a malha levada ao espaço global, em mm), conferindo antes o
/// limite de triângulos somados.
pub(super) fn medir_nos(
    nos: &mut [No],
    malhas: &[Malha],
    tolerancias: &Tolerancias,
    limites: &Limites,
) -> Result<(), ErroGltf> {
    let mut total = 0usize;
    for no in nos.iter() {
        let quantos = no
            .malha
            .and_then(|m| malhas.get(m))
            .map_or(0, |m| m.triangulos.len());
        total = total.saturating_add(quantos);
        if total > limites.max_triangulos_medidos {
            return Err(ErroGltf::LimiteExcedido {
                limite: "o número de triângulos somados nas medições",
                valor: total as u64,
                maximo: limites.max_triangulos_medidos as u64,
            });
        }
    }
    for no in nos.iter_mut() {
        let Some(malha) = no.malha.and_then(|m| malhas.get(m)) else {
            continue;
        };
        let em_mm = transformar(&malha.triangulos, &no.matriz_global, MM_POR_METRO);
        no.candidata = medir(&em_mm, tolerancias);
    }
    Ok(())
}
