//! Uma cena pequena por peça. Cada definição com geometria
//! e com contexto vira uma cena própria, com uma instância na raiz por contexto dela. A OpenSKP monta só essa
//! geometria, e a memória da peça some antes da próxima.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use openskp::face_groups::{find_material, sniff_image_mime};
use openskp::instanced_scene::{InstancedMeshResource, InstancedNode, InstancedScene};
use openskp::instanced_scene_build::build_instanced_scene_raw;
use openskp::internal::{
    GeometryBuilder, RawInstance, RawParsed, collect_definitions, parse_tlv_recursive,
};
use openskp::observability::{LogFn, LogLevel, ParseStage, emit_progress};
use openskp::{EntityId, ParseOptions};

use super::arvore::Arvore;
use super::enxuto::Enxuto;
use super::{Leve, Reserva, opcoes_internas};

/// Uma definição com geometria, montada sozinha. `nos[k]` é o índice do contexto (em `Arvore::contextos`)
/// da instância `k` da raiz da cena pequena.
pub(super) struct Peca {
    pub cena: InstancedScene,
    pub nos: Vec<usize>,
}

/// As peças, a cena da geometria solta da raiz, os avisos da OpenSKP sem repetidos e as definições que
/// têm faces (a regra da textura herdada depende delas).
pub(super) struct Montagem {
    pub pecas: Vec<Peca>,
    pub raiz: InstancedScene,
    pub avisos: Vec<String>,
    pub com_faces: BTreeSet<EntityId>,
}

/// Monta uma cena pequena por definição com geometria e contexto, lendo o registro de cada uma de novo do
/// modelo original. A geometria de cada definição sai da memória antes da próxima. O progresso da segunda
/// passada conta cada registro: `n + k` de `2 * n`, com `k` de 1 a `n`, e os registros sem peça contam
/// sem serem relidos.
pub(super) fn montar_pecas(
    e: &Enxuto,
    leve: &mut Leve,
    arvore: &Arvore,
    o: &ParseOptions,
) -> Result<Montagem, Reserva> {
    let mut contextos_da_definicao: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();
    for (ci, c) in arvore.contextos.iter().enumerate() {
        contextos_da_definicao
            .entry(c.definicao)
            .or_default()
            .push(ci);
    }

    // Só os registros que têm alguma definição com contexto e com geometria, na ordem do arquivo.
    let mut por_registro: BTreeMap<usize, Vec<EntityId>> = BTreeMap::new();
    for (&id, &registro) in &leve.registro_da {
        if contextos_da_definicao.contains_key(&id) && leve.tem_geometria.contains(&id) {
            por_registro.entry(registro).or_default().push(id);
        }
    }
    let total = por_registro.values().map(Vec::len).sum::<usize>();
    let n = e.definicoes.len();

    let avisos = Arc::new(Mutex::new(Vec::<String>::new()));
    let opcoes = opcoes_internas(o, Some(guardar_avisos(&avisos, true)));

    // A base comum: a primeira passada sem definições, sem instâncias na raiz e sem as tabelas que só se repassam.
    let mut base = super::copia_para_montagem(&leve.cru, true);
    base.root.builder.instances.clear();

    let mut pecas = Vec::with_capacity(total);
    let mut com_faces = BTreeSet::new();
    for (registro, &h) in e.definicoes.iter().enumerate() {
        if let Some(ids) = por_registro.get(&registro) {
            let inicio = h.offset as usize;
            let fim = inicio + 6 + h.size as usize;
            let nos = parse_tlv_recursive(&e.modelo, inicio, fim)
                .map_err(|_| Reserva("registro ilegível"))?;
            let mut mapa = BTreeMap::new();
            collect_definitions(&nos, &mut mapa).map_err(|_| Reserva("registro ilegível"))?;
            drop(nos);

            for &id in ids {
                let mut definicao = mapa
                    .remove(&id)
                    .ok_or(Reserva("definição fora do registro"))?;
                if !definicao.builder.faces.is_empty() {
                    com_faces.insert(id);
                }
                // Os filhos não entram na peça: cada um é montado na peça própria.
                definicao.builder.instances.clear();

                // Antes de a OpenSKP receber a definição: as texturas dela que ela vai numerar, e se alguma face
                // herda o material da instância.
                let conta = marcas_das_faces(&base, &definicao.builder);

                let contextos = &contextos_da_definicao[&id];
                let materiais: Vec<Option<EntityId>> = contextos
                    .iter()
                    .map(|&ci| arvore.contextos[ci].material)
                    .collect();
                let instancias: Vec<RawInstance> = contextos
                    .iter()
                    .map(|&ci| {
                        let c = &arvore.contextos[ci];
                        RawInstance {
                            ref_idx: Some(id),
                            material_id: c.material,
                            layer: camada_da_instancia(&leve.cru, &c.camada),
                            ..Default::default()
                        }
                    })
                    .collect();

                let mut cru = base.clone();
                cru.definitions.insert(id, definicao);
                cru.root.builder.instances = instancias;
                let cena = build_instanced_scene_raw(cru, &opcoes)
                    .map_err(|_| Reserva("a OpenSKP recusou uma parte"))?;
                // Cada nó da peça é um contexto: a textura que ele herda do material da instância conta.
                conferir_contextos(&base, &conta, &materiais, &cena)?;
                pecas.push(Peca {
                    cena,
                    nos: contextos.clone(),
                });
            }
        }
        // O 100% da segunda passada sai só em `ler_em_pecas`, depois da junção: o último registro não conta aqui.
        if registro + 1 < n {
            emit_progress(
                o,
                ParseStage::TlvWalk,
                (n + registro + 1) as u64,
                (2 * n) as u64,
            );
        }
    }

    // A geometria solta da raiz: cena com a raiz da primeira passada e sem definições. A raiz sai de `leve`
    // com `take`, sem cópia. Na raiz não há herança: a conta é a das próprias faces.
    let marcas_raiz = marcas_das_faces(&base, &leve.raiz.builder).0;
    let mut raiz_cru = base;
    raiz_cru.root = std::mem::take(&mut leve.raiz);
    let raiz = build_instanced_scene_raw(raiz_cru, &opcoes)
        .map_err(|_| Reserva("a OpenSKP recusou uma parte"))?;
    conferir_raiz(&marcas_raiz, &raiz)?;

    let avisos = avisos.lock().map(|v| v.to_vec()).unwrap_or_default();
    Ok(Montagem {
        pecas,
        raiz,
        avisos,
        com_faces,
    })
}

/// As marcas (bytes do PNG ou do JPEG) das texturas que a OpenSKP numera ao montar as faces de `b`: as faces
/// não escondidas e com contorno, frente e verso, dos materiais de `base`. A OpenSKP numera a textura antes de
/// saber se a face vira triângulo, por isso a conta segue as mesmas condições de `build_local_face_groups`.
/// Também devolve `herda`: verdadeiro quando alguma face visitada tem frente ou verso sem material que `find_material`
/// ache. Nesse caso a face usa o material da instância, e a textura dele também pode ser numerada.
fn marcas_das_faces(base: &RawParsed, b: &GeometryBuilder) -> (BTreeSet<Vec<u8>>, bool) {
    let mut marcas = BTreeSet::new();
    let mut herda = false;
    for f in b.faces.values() {
        if f.hidden {
            continue;
        }
        // Um contorno com vértice, como `loop_vertices` da OpenSKP: a face sem ele nem chega à textura.
        let com_contorno = f.loops.iter().any(|lp| {
            lp.iter().any(|c| {
                b.edges.get(&c.edge_id).is_some_and(|&(a, z)| {
                    if c.orientation == 1 {
                        a.is_some()
                    } else {
                        z.is_some()
                    }
                })
            })
        });
        if !com_contorno {
            continue;
        }
        for id in [f.material_id, f.back_material_id] {
            if find_material(base, id).is_none() {
                herda = true;
            }
            if let Some(marca) = marca_do_material(base, id) {
                marcas.insert(marca);
            }
        }
    }
    (marcas, herda)
}

/// A marca (os bytes da imagem) da textura do material `id` de `base`, quando ela é PNG ou JPEG.
fn marca_do_material(base: &RawParsed, id: Option<EntityId>) -> Option<Vec<u8>> {
    let dados = find_material(base, id)?.texture.as_ref()?.data.as_deref()?;
    sniff_image_mime(dados).map(|_| dados.to_vec())
}

/// O nó de malha de `no` dentro de `cena` (pelo id), se ele tem uma.
fn malha_do_no<'a>(
    cena: &'a InstancedScene,
    no: &InstancedNode,
) -> Option<&'a InstancedMeshResource> {
    let id = no.mesh_resource_id.as_ref()?;
    cena.mesh_resources.iter().find(|m| &m.id == id)
}

/// Verdadeiro quando há marca esperada e a malha do nó não usa todas: a textura foi numerada e nenhum triângulo
/// a usou. Sem malha (`None`) e com marca esperada, é verdadeiro. Sem marca esperada, é falso.
fn marca_sem_triangulo(
    esperadas: &BTreeSet<Vec<u8>>,
    malha: Option<&InstancedMeshResource>,
    cena: &InstancedScene,
) -> bool {
    if esperadas.is_empty() {
        return false;
    }
    let Some(malha) = malha else {
        return true;
    };
    // Primitiva sem triângulo não conta: a OpenSKP a monta com a textura mesmo sem nenhum triângulo.
    let usadas: BTreeSet<&[u8]> = malha
        .primitives
        .iter()
        .filter(|p| !p.indices.is_empty())
        .filter_map(|p| {
            let mat = cena.gltf_materials.get(p.material_index)?;
            let t = mat.pbr_metallic_roughness.base_color_texture?;
            cena.textures.get(t).map(|t| t.data.as_slice())
        })
        .collect();
    !esperadas.iter().all(|m| usadas.contains(&m.as_slice()))
}

/// Confere cada nó da peça: o filho `k` da raiz da cena é o contexto `k`, com o material `materiais[k]`. Se a
/// face herda o material da instância (`herda`), a textura dele também conta. `builder_das_marcas` é o que
/// `marcas_das_faces` devolveu para a definição.
fn conferir_contextos(
    base: &RawParsed,
    builder_das_marcas: &(BTreeSet<Vec<u8>>, bool),
    materiais: &[Option<EntityId>],
    cena: &InstancedScene,
) -> Result<(), Reserva> {
    let (marcas, herda) = builder_das_marcas;
    for (k, &material) in materiais.iter().enumerate() {
        let mut esperadas = marcas.clone();
        if *herda {
            esperadas.extend(marca_do_material(base, material));
        }
        let no = cena
            .scene_hierarchy
            .children
            .get(k)
            .ok_or(Reserva("filhos da cena não batem com as instâncias"))?;
        if marca_sem_triangulo(&esperadas, malha_do_no(cena, no), cena) {
            return Err(Reserva("textura sem triângulo"));
        }
    }
    Ok(())
}

/// Confere a geometria solta da raiz. Na raiz não há herança: a conta é a das próprias faces.
fn conferir_raiz(marcas: &BTreeSet<Vec<u8>>, cena: &InstancedScene) -> Result<(), Reserva> {
    if marca_sem_triangulo(marcas, malha_do_no(cena, &cena.scene_hierarchy), cena) {
        return Err(Reserva("textura sem triângulo"));
    }
    Ok(())
}

/// Camada da instância dentro da peça. `Layer0` vira texto vazio (a raiz da peça herda `Layer0`). Outra
/// camada vira o número dela em `layer_id_to_name`; sem número, o próprio nome.
fn camada_da_instancia(p: &RawParsed, camada: &str) -> String {
    if camada == "Layer0" {
        return String::new();
    }
    p.layer_id_to_name
        .iter()
        .find(|(_, nome)| nome.as_str() == camada)
        .map(|(id, _)| id.to_string())
        .unwrap_or_else(|| camada.to_owned())
}

/// Guarda só os avisos (`Warning`), sem repetidos, na lista compartilhada. Com `descartar_decodificacao`,
/// deixa de fora o aviso de textura que não decodifica: nas cenas pequenas ele é falso (elas têm a marca, não
/// a imagem). O da tingimento fica, por isso só as peças passam `true`.
pub(super) fn guardar_avisos(
    avisos: &Arc<Mutex<Vec<String>>>,
    descartar_decodificacao: bool,
) -> Arc<LogFn> {
    let avisos = Arc::clone(avisos);
    Arc::new(move |nivel: LogLevel, mensagem: &str| {
        if nivel != LogLevel::Warning {
            return;
        }
        if descartar_decodificacao && mensagem.starts_with("Failed to decode texture") {
            return;
        }
        let Ok(mut lista) = avisos.lock() else {
            return;
        };
        if !lista.iter().any(|a| a == mensagem) {
            lista.push(mensagem.to_owned());
        }
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::duas_passadas::ajudas::png_de_cor;
    use openskp::create_vff::{VffCreateOptions, create_vff};
    use openskp::instanced_scene::{InstancedMeshResource, LocalPrimitive};
    use openskp::internal::{RawDefinition, RawFace, RawMaterial, RawTexture, full_parse};
    use openskp::model::CoEdge;
    use openskp::scene::{GltfMaterial, PbrMetallicRoughness, SceneTexture};

    /// Cena à mão: a textura `i` é `texturas[i]`, o material `i` usa a textura `i`, e as malhas são dadas.
    fn cena_com(texturas: &[&[u8]], malhas: Vec<InstancedMeshResource>) -> InstancedScene {
        InstancedScene {
            textures: texturas
                .iter()
                .map(|d| SceneTexture {
                    data: d.to_vec(),
                    mime_type: "image/png".to_owned(),
                    filename: String::new(),
                })
                .collect(),
            gltf_materials: (0..texturas.len())
                .map(|t| GltfMaterial {
                    pbr_metallic_roughness: PbrMetallicRoughness {
                        base_color_texture: Some(t),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .collect(),
            mesh_resources: malhas,
            ..Default::default()
        }
    }

    /// Malha com uma primitiva por material dado, cada uma com um triângulo.
    fn malha_com(materiais: &[usize]) -> InstancedMeshResource {
        InstancedMeshResource {
            primitives: materiais
                .iter()
                .map(|&m| LocalPrimitive {
                    material_index: m,
                    indices: vec![0, 1, 2],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    const ID_T1: EntityId = 11;
    const ID_T2: EntityId = 22;

    /// Modelo à mão com faces numa definição (id 1) ou na raiz (`na_raiz`). A face `k` tem `faces[k].0` vértices no
    /// contorno (2 ou 3, sobre os vértices 1, 2 e 3) e o material `faces[k].1` na frente e no verso. Cada item de
    /// `instancias` é uma instância da definição 1 na raiz, com esse material (`None`: sem material). Com `na_raiz`,
    /// não há definição nem instância: as faces ficam na raiz. T1 e T2 são os materiais de cor de teste.
    fn modelo_de_faces(
        faces: &[(usize, Option<EntityId>)],
        instancias: &[Option<EntityId>],
        na_raiz: bool,
    ) -> RawParsed {
        let vazio = create_vff(VffCreateOptions {
            guid_seed: Some(1),
            save_time: Some(1_700_000_000),
            definition_time: Some(1_700_000_000),
            ..Default::default()
        })
        .expect("criar o gerador de .skp")
        .to_bytes()
        .expect("gerar os bytes");
        let mut cru = full_parse(&vazio, &ParseOptions::default()).expect("modelo vazio");
        for (id, nome, cor) in [(ID_T1, "T1", [10, 20, 200]), (ID_T2, "T2", [20, 200, 10])] {
            cru.material_id_to_name.insert(id, nome.to_owned());
            cru.materials.insert(
                nome.to_owned(),
                Arc::new(RawMaterial {
                    name: nome.to_owned(),
                    texture: Some(RawTexture {
                        filename: format!("{nome}.png"),
                        data: Some(png_de_cor(cor)),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
            );
        }

        let mut builder = GeometryBuilder {
            vertices: BTreeMap::from([
                (1, [0.0, 0.0, 0.0]),
                (2, [1.0, 0.0, 0.0]),
                (3, [0.0, 1.0, 0.0]),
            ]),
            ..Default::default()
        };
        let mut aresta: EntityId = 0;
        for (k, &(vertices, material)) in faces.iter().enumerate() {
            assert!(vertices == 2 || vertices == 3, "2 ou 3 vértices");
            let pontos: &[EntityId] = if vertices == 2 { &[1, 2] } else { &[1, 2, 3] };
            let mut contorno = Vec::new();
            for (i, &de) in pontos.iter().enumerate() {
                let ate = pontos[(i + 1) % pontos.len()];
                aresta += 1;
                builder.edges.insert(aresta, (Some(de), Some(ate)));
                contorno.push(CoEdge {
                    edge_id: aresta,
                    orientation: 1,
                });
            }
            builder.add_face(
                k as EntityId + 1,
                RawFace {
                    loops: vec![contorno],
                    normal: [0.0, 0.0, 1.0],
                    material_id: material,
                    back_material_id: material,
                    ..Default::default()
                },
            );
        }
        if na_raiz {
            cru.root.builder = builder;
        } else {
            cru.definitions.insert(
                1,
                RawDefinition {
                    name: "C".to_owned(),
                    builder,
                    ..Default::default()
                },
            );
            cru.root.builder.instances = instancias
                .iter()
                .map(|&material| RawInstance {
                    ref_idx: Some(1),
                    material_id: material,
                    ..Default::default()
                })
                .collect();
        }
        cru
    }

    /// Modelo da face pintada: a face 1 sem material com triângulo, a face 2 de T2 com `vertices` vértices, e a raiz
    /// com uma instância que herda T1.
    fn modelo_com_face_pintada(vertices: usize) -> RawParsed {
        modelo_de_faces(&[(3, None), (vertices, Some(ID_T2))], &[Some(ID_T1)], false)
    }

    #[test]
    fn textura_de_face_sem_triangulo_pede_reserva_com_a_openskp_de_verdade() {
        let o = ParseOptions::default();
        let t2_bytes = png_de_cor([20, 200, 10]);

        // Face de T2 com 2 vértices: a OpenSKP numera T2, mas nenhum triângulo a usa.
        let cru = modelo_com_face_pintada(2);
        let (marcas, _) = marcas_das_faces(&cru, &cru.definitions[&1].builder);
        let cena = build_instanced_scene_raw(cru, &o).expect("a OpenSKP monta a cena");
        assert_eq!(cena.textures.len(), 2);
        let t2 = cena
            .textures
            .iter()
            .position(|t| t.data == t2_bytes)
            .expect("T2 registrada");
        let usa_t2 = cena
            .mesh_resources
            .iter()
            .flat_map(|m| &m.primitives)
            .filter(|p| !p.indices.is_empty())
            .any(|p| {
                cena.gltf_materials[p.material_index]
                    .pbr_metallic_roughness
                    .base_color_texture
                    == Some(t2)
            });
        assert!(
            !usa_t2,
            "nenhuma primitiva com triângulo usa a textura de T2"
        );
        assert!(marca_sem_triangulo(
            &marcas,
            cena.mesh_resources.first(),
            &cena
        ));

        // Controle: face de T2 com 3 vértices fecha triângulo, e a conta passa.
        let cru = modelo_com_face_pintada(3);
        let (marcas, _) = marcas_das_faces(&cru, &cru.definitions[&1].builder);
        let cena = build_instanced_scene_raw(cru, &o).expect("a OpenSKP monta a cena");
        assert!(!marca_sem_triangulo(
            &marcas,
            cena.mesh_resources.first(),
            &cena
        ));
    }

    #[test]
    fn conferir_contextos_confere_a_heranca_com_a_openskp_de_verdade() {
        let o = ParseOptions::default();

        // (a) Face de T2 com 2 vértices e triângulo sem pintura. Uma instância herda T1 e outra tem T2: a de T1 pede
        // reserva, porque a face de T2 não fecha triângulo.
        let base = modelo_de_faces(
            &[(3, None), (2, Some(ID_T2))],
            &[Some(ID_T1), Some(ID_T2)],
            false,
        );
        let conta = marcas_das_faces(&base, &base.definitions[&1].builder);
        let cena = build_instanced_scene_raw(base.clone(), &o).expect("a OpenSKP monta a cena");
        assert!(matches!(
            conferir_contextos(&base, &conta, &[Some(ID_T1), Some(ID_T2)], &cena),
            Err(Reserva("textura sem triângulo"))
        ));

        // (b) Face sem pintura com 2 vértices e triângulo pintado de T2. A instância que herda T1 pede reserva; a
        // instância sem material passa.
        let base = modelo_de_faces(&[(2, None), (3, Some(ID_T2))], &[Some(ID_T1)], false);
        let conta = marcas_das_faces(&base, &base.definitions[&1].builder);
        let cena = build_instanced_scene_raw(base.clone(), &o).expect("a OpenSKP monta a cena");
        assert!(matches!(
            conferir_contextos(&base, &conta, &[Some(ID_T1)], &cena),
            Err(Reserva("textura sem triângulo"))
        ));
        let base = modelo_de_faces(&[(2, None), (3, Some(ID_T2))], &[None], false);
        let conta = marcas_das_faces(&base, &base.definitions[&1].builder);
        let cena = build_instanced_scene_raw(base.clone(), &o).expect("a OpenSKP monta a cena");
        assert!(conferir_contextos(&base, &conta, &[None], &cena).is_ok());

        // (d) Controle sem herança: a face tem material próprio (T2) e a instância tem T1. Nada herdado, então passa.
        let base = modelo_de_faces(&[(3, Some(ID_T2))], &[Some(ID_T1)], false);
        let conta = marcas_das_faces(&base, &base.definitions[&1].builder);
        assert!(!conta.1, "sem face que herda");
        let cena = build_instanced_scene_raw(base.clone(), &o).expect("a OpenSKP monta a cena");
        assert!(conferir_contextos(&base, &conta, &[Some(ID_T1)], &cena).is_ok());
    }

    #[test]
    fn conferir_raiz_pede_reserva_pelas_faces_da_raiz() {
        let o = ParseOptions::default();

        // (c) As faces de (a) na raiz, sem definição: a de T2 com 2 vértices pede reserva.
        let base = modelo_de_faces(&[(3, None), (2, Some(ID_T2))], &[], true);
        let marcas = marcas_das_faces(&base, &base.root.builder).0;
        let cena = build_instanced_scene_raw(base.clone(), &o).expect("a OpenSKP monta a cena");
        assert!(
            cena.scene_hierarchy.mesh_resource_id.is_some(),
            "a raiz tem geometria"
        );
        assert!(matches!(
            conferir_raiz(&marcas, &cena),
            Err(Reserva("textura sem triângulo"))
        ));

        // Controle: a face de T2 com triângulo fecha, e a raiz passa.
        let base = modelo_de_faces(&[(3, Some(ID_T2))], &[], true);
        let marcas = marcas_das_faces(&base, &base.root.builder).0;
        let cena = build_instanced_scene_raw(base.clone(), &o).expect("a OpenSKP monta a cena");
        assert!(conferir_raiz(&marcas, &cena).is_ok());
    }

    #[test]
    fn marca_sem_triangulo_confere_cada_malha() {
        let a: &[u8] = b"marca-a";
        let b: &[u8] = b"marca-b";
        let esperadas: BTreeSet<Vec<u8>> = [a.to_vec(), b.to_vec()].into_iter().collect();

        // Tudo usado: uma malha com a e b, em primitivas diferentes.
        let cheia = cena_com(&[a, b], vec![malha_com(&[0, 1])]);
        assert!(!marca_sem_triangulo(
            &esperadas,
            cheia.mesh_resources.first(),
            &cheia
        ));

        // b falta na segunda malha: a textura foi numerada e uma malha não a usa.
        let uma_falta = cena_com(&[a, b], vec![malha_com(&[0, 1]), malha_com(&[0])]);
        assert!(!marca_sem_triangulo(
            &esperadas,
            uma_falta.mesh_resources.first(),
            &uma_falta
        ));
        assert!(marca_sem_triangulo(
            &esperadas,
            uma_falta.mesh_resources.get(1),
            &uma_falta
        ));

        // Sem marca esperada, sem malha: nada falta.
        assert!(!marca_sem_triangulo(
            &BTreeSet::new(),
            None,
            &InstancedScene::default()
        ));

        // Com marca esperada e sem malha nenhuma: falta.
        assert!(marca_sem_triangulo(
            &esperadas,
            None,
            &InstancedScene::default()
        ));

        // Primitiva sem triângulo não usa a textura: a marca b falta mesmo com a primitiva na malha.
        let sem_triangulo = InstancedMeshResource {
            primitives: vec![
                LocalPrimitive {
                    material_index: 0,
                    indices: vec![0, 1, 2],
                    ..Default::default()
                },
                LocalPrimitive {
                    material_index: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let so_a = cena_com(&[a, b], vec![sem_triangulo]);
        assert!(marca_sem_triangulo(
            &esperadas,
            so_a.mesh_resources.first(),
            &so_a
        ));
    }

    #[test]
    fn aviso_de_textura_que_nao_decodifica_nao_vem_das_pecas() {
        let das_pecas = Arc::new(Mutex::new(Vec::<String>::new()));
        let de_peca = guardar_avisos(&das_pecas, true);
        de_peca(LogLevel::Warning, "Failed to decode texture: textura0.png");
        de_peca(LogLevel::Warning, "Outro aviso");
        de_peca(LogLevel::Warning, "Outro aviso");
        assert_eq!(
            *das_pecas.lock().expect("trava dos avisos"),
            vec!["Outro aviso".to_string()]
        );

        // Na tinta o aviso fica.
        let da_tinta = Arc::new(Mutex::new(Vec::<String>::new()));
        let de_tinta = guardar_avisos(&da_tinta, false);
        de_tinta(LogLevel::Warning, "Failed to decode texture: textura0.png");
        assert_eq!(da_tinta.lock().expect("trava dos avisos").len(), 1);
    }
}
