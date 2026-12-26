//! Árvore da cena sem geometria. Para cada nó, o contexto
//! (definição, material efetivo, camada), em pós-ordem, sem recursão.

use std::collections::HashMap;

use openskp::face_groups::find_material;
use openskp::instanced_scene::{InstancedNode, InstancedScene};
use openskp::instanced_scene_build::build_instanced_scene_raw;
use openskp::internal::{RawInstance, RawParsed};
use openskp::{EntityId, ParseOptions};

use super::{Reserva, opcoes_internas};

/// Um tipo de nó: a definição, o material efetivo e a camada. Nós iguais nos três compartilham o contexto.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Contexto {
    pub definicao: EntityId,
    pub material: Option<EntityId>,
    pub camada: String,
}

/// A cena (só os nós), os contextos distintos na ordem da primeira aparição e uma entrada por nó (menos a
/// raiz) em pós-ordem: o índice do contexto, ou `None` quando o nó não tem definição.
#[derive(Debug)]
pub(super) struct Arvore {
    pub cena: InstancedScene,
    pub contextos: Vec<Contexto>,
    pub ordem: Vec<Option<usize>>,
}

pub(super) fn montar_arvore(leve: &RawParsed, o: &ParseOptions) -> Result<Arvore, Reserva> {
    // Só os estilos saem: a cena da árvore é a cena final, e leva páginas, camadas e dicionários.
    let mut cru = super::copia_para_montagem(leve, false);
    cru.definitions = leve.definitions.clone();
    let cena = build_instanced_scene_raw(cru, &opcoes_internas(o, o.log.clone()))
        .map_err(|_| Reserva("a OpenSKP recusou uma parte"))?;
    let (contextos, ordem) = percorrer(leve, &cena)?;
    Ok(Arvore {
        cena,
        contextos,
        ordem,
    })
}

/// Um nível da árvore: as instâncias de uma definição (ou da raiz) e os nós que elas geraram.
struct Nivel<'a> {
    instancias: &'a [RawInstance],
    nos: &'a [InstancedNode],
    proxima: usize,
    material_pai: Option<EntityId>,
    /// Só para o nível de um nó com definição: ao terminar, esse nó entra na ordem.
    ao_fechar: Option<Fechamento>,
}

struct Fechamento {
    definicao: EntityId,
    material: Option<EntityId>,
    camada: String,
}

fn nivel<'a>(
    instancias: &'a [RawInstance],
    nos: &'a [InstancedNode],
    material_pai: Option<EntityId>,
    ao_fechar: Option<Fechamento>,
) -> Result<Nivel<'a>, Reserva> {
    if instancias.len() != nos.len() {
        return Err(Reserva("filhos da cena não batem com as instâncias"));
    }
    Ok(Nivel {
        instancias,
        nos,
        proxima: 0,
        material_pai,
        ao_fechar,
    })
}

fn percorrer(
    leve: &RawParsed,
    cena: &InstancedScene,
) -> Result<(Vec<Contexto>, Vec<Option<usize>>), Reserva> {
    let mut contextos: Vec<Contexto> = Vec::new();
    let mut indices: HashMap<Contexto, usize> = HashMap::new();
    let mut ordem: Vec<Option<usize>> = Vec::new();
    let mut pilha = vec![nivel(
        &leve.root.builder.instances,
        &cena.scene_hierarchy.children,
        None,
        None,
    )?];

    while let Some(topo) = pilha.last_mut() {
        let (instancias, nos, k, material_pai) =
            (topo.instancias, topo.nos, topo.proxima, topo.material_pai);
        if k == instancias.len() {
            // Fim do nível: o nó dono dele entra na ordem, depois dos filhos (pós-ordem).
            let fechado = pilha.pop().and_then(|n| n.ao_fechar);
            if let Some(f) = fechado {
                let contexto = Contexto {
                    definicao: f.definicao,
                    material: f.material,
                    camada: f.camada,
                };
                let indice = match indices.get(&contexto) {
                    Some(&i) => i,
                    None => {
                        let i = contextos.len();
                        indices.insert(contexto.clone(), i);
                        contextos.push(contexto);
                        i
                    }
                };
                ordem.push(Some(indice));
            }
            continue;
        }
        topo.proxima += 1;

        let i = &instancias[k];
        let n = &nos[k];
        let material = if find_material(leve, i.material_id).is_some() {
            i.material_id
        } else {
            material_pai
        };
        let definicao = i
            .ref_idx
            .and_then(|r| leve.definitions.get(&r).map(|d| (r, d)));
        match definicao {
            None => ordem.push(None),
            Some((r, d)) => {
                let filhos = nivel(
                    &d.builder.instances,
                    &n.children,
                    material,
                    Some(Fechamento {
                        definicao: r,
                        material,
                        camada: n.layer.clone(),
                    }),
                )?;
                pilha.push(filhos);
            }
        }
    }
    Ok((contextos, ordem))
}

#[cfg(test)]
mod testes {
    use super::*;
    use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
    use openskp::create_vff::{VffCreateOptions, create_vff};
    use openskp::internal::full_parse;

    #[test]
    fn arvore_em_pos_ordem() {
        let opcoes = VffCreateOptions {
            guid_seed: Some(1),
            save_time: Some(1_700_000_000),
            definition_time: Some(1_700_000_000),
            ..Default::default()
        };
        let mut b = create_vff(opcoes).expect("criar o gerador de .skp");
        let pintada = b
            .add_material("Pintada", &[200, 30, 30, 255], None, &[])
            .expect("material pintado");
        let quadrado = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];

        let handle_a = {
            let mut a = b
                .add_component_definition("A", &DefinitionOptions::default())
                .expect("definição A");
            a.add_face(&quadrado, &FaceOptions::default())
                .expect("face de A");
            a.close().expect("fechar A")
        };
        let handle_b = {
            let mut c = b
                .add_component_definition("B", &DefinitionOptions::default())
                .expect("definição B");
            for x in [1000.0, 2000.0] {
                c.add_instance(
                    &handle_a,
                    &InstanceOptions {
                        translation: [x, 0.0, 0.0],
                        ..Default::default()
                    },
                )
                .expect("A dentro de B");
            }
            c.close().expect("fechar B")
        };
        for (x, material) in [(0.0, None), (5000.0, None), (10000.0, Some(pintada))] {
            b.add_instance(
                &handle_b,
                &InstanceOptions {
                    translation: [x, 0.0, 0.0],
                    material,
                    ..Default::default()
                },
            )
            .expect("B na raiz");
        }
        b.add_instance(
            &handle_a,
            &InstanceOptions {
                translation: [20000.0, 0.0, 0.0],
                ..Default::default()
            },
        )
        .expect("A na raiz");
        let bytes = b.to_bytes().expect("gerar os bytes");

        let o = ParseOptions::default();
        let cru = full_parse(&bytes, &o).expect("ler o .skp de teste");
        let arvore = montar_arvore(&cru, &o).expect("montar a árvore");

        // Os ids vêm do próprio arquivo lido, não de suposições sobre o gerador.
        let raiz = &cru.root.builder.instances;
        let id_b = raiz[0].ref_idx.expect("B na raiz");
        let id_a = raiz[3].ref_idx.expect("A na raiz");
        let mat = raiz[2].material_id.expect("B pintada");
        let camada = arvore.cena.scene_hierarchy.children[0].layer.clone();

        assert_eq!(arvore.ordem.len(), 10);
        assert_eq!(
            arvore.contextos,
            vec![
                Contexto {
                    definicao: id_a,
                    material: None,
                    camada: camada.clone()
                },
                Contexto {
                    definicao: id_b,
                    material: None,
                    camada: camada.clone()
                },
                Contexto {
                    definicao: id_a,
                    material: Some(mat),
                    camada: camada.clone()
                },
                Contexto {
                    definicao: id_b,
                    material: Some(mat),
                    camada: camada.clone()
                },
            ]
        );
        assert_eq!(
            arvore.ordem,
            vec![
                Some(0),
                Some(0),
                Some(1),
                Some(0),
                Some(0),
                Some(1),
                Some(2),
                Some(2),
                Some(3),
                Some(0),
            ]
        );
    }
}
