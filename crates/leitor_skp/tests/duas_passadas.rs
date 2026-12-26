//! A leitura em duas passadas tem de dar a mesma `InstancedScene` que a OpenSKP.
//! A comparação é campo a campo, e a falha diz só o nome do campo e o índice que difere, nunca conteúdo.

mod comum;

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use leitor_skp::interno_para_testes::ler_em_duas_passadas;
use leitor_skp::{Erro, Opcoes};
use openskp::ParseOptions;
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions, PolylineOptions};
use openskp::create_vff::{
    VffCameraOptions, VffCreateOptions, VffSceneOptions, VffTextureOptions, create_vff,
};
use openskp::instanced_scene::{InstancedNode, InstancedScene};
use openskp::observability::{LogLevel, ParseProgress, ParseStage, ProgressFn};
use openskp::parser::build_instanced_scene;
use openskp::zip::{ZipArchive, write_zip};

fn opcoes_vff() -> VffCreateOptions {
    VffCreateOptions {
        guid_seed: Some(1),
        save_time: Some(1_700_000_000),
        definition_time: Some(1_700_000_000),
        ..Default::default()
    }
}

fn quadrado(x: f64) -> [[f64; 3]; 4] {
    [
        [x, 0.0, 0.0],
        [x + 10.0, 0.0, 0.0],
        [x + 10.0, 10.0, 0.0],
        [x, 10.0, 0.0],
    ]
}

/// PNG de 16 x 16 de uma cor só.
fn png(cor: [u8; 3]) -> Vec<u8> {
    let pixels: Vec<u8> = cor.iter().copied().cycle().take(16 * 16 * 3).collect();
    openskp::glb_textures::encode_png_u8(&pixels, 16, 16, 3).expect("PNG de teste")
}

/// Compara a leitura pelas duas passadas com a da OpenSKP. Devolve o motivo da reserva (`None` quando as duas
/// passadas deram a cena). Também confere os avisos (só os de nível `Warning`, ordenados e sem repetidos) e,
/// quando não há reserva, que a varredura em peças anunciou o fim exatamente uma vez.
fn comparar(bytes: &[u8]) -> Option<&'static str> {
    let avisos_esperados = Arc::new(Mutex::new(Vec::new()));
    let esperado = build_instanced_scene(bytes, &com_avisos(&avisos_esperados))
        .expect("a OpenSKP lê o arquivo");
    let avisos_obtidos = Arc::new(Mutex::new(Vec::new()));
    let fins_da_varredura = Arc::new(AtomicUsize::new(0));
    let mut o = com_avisos(&avisos_obtidos);
    o.progress = Some(contar_fins_da_varredura(&fins_da_varredura));
    let (obtido, motivo) =
        ler_em_duas_passadas(bytes, &o).expect("as duas passadas leem o arquivo");
    conferir_igual(&esperado, &obtido);
    assert!(
        avisos_iguais(&avisos_esperados, &avisos_obtidos),
        "difere nos avisos"
    );
    if motivo.is_none() {
        assert!(
            fins_da_varredura.load(Ordering::SeqCst) == 1,
            "a varredura em peças não anunciou o fim exatamente uma vez"
        );
    }
    motivo
}

fn conferir_igual(esperado: &InstancedScene, obtido: &InstancedScene) {
    if let Some(campo) = primeiro_que_difere(esperado, obtido) {
        panic!("difere em {campo}");
    }
    assert!(esperado == obtido, "difere em outro campo");
}

/// Opções com o registro de avisos: cada mensagem de nível `Warning` vai para `guardar`.
fn com_avisos(guardar: &Arc<Mutex<Vec<String>>>) -> ParseOptions {
    let guardar = Arc::clone(guardar);
    ParseOptions {
        log: Some(Arc::new(move |nivel: LogLevel, mensagem: &str| {
            if matches!(nivel, LogLevel::Warning) {
                guardar
                    .lock()
                    .expect("trava dos avisos")
                    .push(mensagem.to_owned());
            }
        })),
        ..Default::default()
    }
}

/// Os avisos de nível `Warning` que a OpenSKP dá ao ler `bytes`, na ordem em que saem.
fn avisos_da_openskp(bytes: &[u8]) -> Vec<String> {
    let guardados = Arc::new(Mutex::new(Vec::new()));
    build_instanced_scene(bytes, &com_avisos(&guardados)).expect("a OpenSKP lê o arquivo");
    Arc::try_unwrap(guardados)
        .expect("sem outra cópia dos avisos")
        .into_inner()
        .expect("trava dos avisos")
}

fn avisos_iguais(a: &Mutex<Vec<String>>, b: &Mutex<Vec<String>>) -> bool {
    fn ordenados(m: &Mutex<Vec<String>>) -> Vec<String> {
        let mut v = m.lock().expect("trava dos avisos").clone();
        v.sort();
        v.dedup();
        v
    }
    ordenados(a) == ordenados(b)
}

/// Um progresso que conta quantas vezes a varredura em peças (`TlvWalk`) anunciou o fim (`current == total`).
fn contar_fins_da_varredura(contador: &Arc<AtomicUsize>) -> Arc<ProgressFn> {
    let contador = Arc::clone(contador);
    Arc::new(move |p: &ParseProgress| {
        if p.stage == ParseStage::TlvWalk && p.total > 0 && p.current == p.total {
            contador.fetch_add(1, Ordering::SeqCst);
        }
    })
}

fn primeiro_que_difere(a: &InstancedScene, b: &InstancedScene) -> Option<String> {
    if a.mesh_resources.len() != b.mesh_resources.len() {
        return Some("número de malhas".into());
    }
    for (i, (x, y)) in a.mesh_resources.iter().zip(&b.mesh_resources).enumerate() {
        if x.id != y.id {
            return Some(format!("malha {i}: id"));
        }
        if x.definition_id != y.definition_id {
            return Some(format!("malha {i}: definition_id"));
        }
        if x.variant_key != y.variant_key {
            return Some(format!("malha {i}: variant_key"));
        }
        if x.primitives != y.primitives {
            return Some(format!("malha {i}: primitivas"));
        }
    }
    if let Some(i) = indice_que_difere(&a.gltf_materials, &b.gltf_materials) {
        return Some(format!("materiais, índice {i}"));
    }
    if let Some(i) = indice_que_difere(&a.textures, &b.textures) {
        return Some(format!("texturas, índice {i}"));
    }
    if let Some(i) = indice_que_difere(&a.curve_resources, &b.curve_resources) {
        return Some(format!("curvas, índice {i}"));
    }
    if a.bounds != b.bounds {
        return Some("bounds".into());
    }
    if let Some(i) = indice_que_difere(
        &nos_em_ordem(&a.scene_hierarchy),
        &nos_em_ordem(&b.scene_hierarchy),
    ) {
        return Some(format!("árvore de nós, índice {i}"));
    }
    if a.layer_hidden != b.layer_hidden {
        return Some("layer_hidden".into());
    }
    if a.pages != b.pages {
        return Some("pages".into());
    }
    None
}

fn indice_que_difere<T: PartialEq>(a: &[T], b: &[T]) -> Option<usize> {
    if a.len() != b.len() {
        return Some(a.len().min(b.len()));
    }
    a.iter().zip(b).position(|(x, y)| x != y)
}

/// Os nós em pré-ordem, sem recursão.
fn nos_em_ordem(raiz: &InstancedNode) -> Vec<&InstancedNode> {
    let mut saida = Vec::new();
    let mut pilha = vec![raiz];
    while let Some(no) = pilha.pop() {
        saida.push(no);
        for filho in no.children.iter().rev() {
            pilha.push(filho);
        }
    }
    saida
}

/// Componente A com uma face; B com duas instâncias de A dentro; a raiz tem três B (uma pintada) e um A.
fn aninhadas() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let pintada = b
        .add_material("Pintada", &[200, 30, 30, 255], None, &[])
        .expect("material pintado");
    let handle_a = {
        let mut a = b
            .add_component_definition("A", &DefinitionOptions::default())
            .expect("definição A");
        a.add_face(&quadrado(0.0), &FaceOptions::default())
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
    b.to_bytes().expect("gerar os bytes")
}

/// Pai com duas instâncias de X dentro. X herda, de três jeitos, uma textura, uma cor e nenhum material.
fn herdados() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let textura = b
        .add_texture_material_bytes(
            "Madeira",
            &png([10, 20, 200]),
            &VffTextureOptions {
                image_name: Some("madeira.png".into()),
                filename: Some("madeira.png".into()),
                ..Default::default()
            },
        )
        .expect("textura");
    let lisa = b
        .add_material("Lisa", &[30, 200, 30, 255], None, &[])
        .expect("cor lisa");
    let handle_x = {
        let mut x = b
            .add_component_definition("X", &DefinitionOptions::default())
            .expect("definição X");
        x.add_face(&quadrado(0.0), &FaceOptions::default())
            .expect("face de X");
        x.close().expect("fechar X")
    };
    let handle_pai = {
        let mut p = b
            .add_component_definition("Pai", &DefinitionOptions::default())
            .expect("definição Pai");
        for x in [0.0, 2000.0] {
            p.add_instance(
                &handle_x,
                &InstanceOptions {
                    translation: [x, 0.0, 0.0],
                    ..Default::default()
                },
            )
            .expect("X dentro de Pai");
        }
        p.close().expect("fechar Pai")
    };
    for (x, material) in [(0.0, Some(textura)), (4000.0, Some(lisa)), (8000.0, None)] {
        b.add_instance(
            &handle_pai,
            &InstanceOptions {
                translation: [x, 0.0, 0.0],
                material,
                ..Default::default()
            },
        )
        .expect("Pai na raiz");
    }
    b.to_bytes().expect("gerar os bytes")
}

/// Uma definição que não é usada por nenhuma instância, junto de uma usada.
fn peca_sem_uso() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    {
        let mut u = b
            .add_component_definition("Sem uso", &DefinitionOptions::default())
            .expect("definição sem uso");
        u.add_face(&quadrado(0.0), &FaceOptions::default())
            .expect("face sem uso");
        u.close().expect("fechar a definição sem uso");
    }
    let handle = {
        let mut d = b
            .add_component_definition("Usada", &DefinitionOptions::default())
            .expect("definição usada");
        d.add_face(&quadrado(0.0), &FaceOptions::default())
            .expect("face usada");
        d.close().expect("fechar a definição usada")
    };
    b.add_instance(&handle, &InstanceOptions::default())
        .expect("usada na raiz");
    b.to_bytes().expect("gerar os bytes")
}

/// Face solta na raiz, sem componente.
fn faces_so_na_raiz() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    b.add_face(&quadrado(0.0), &FaceOptions::default())
        .expect("face na raiz");
    let handle = {
        let mut d = b
            .add_component_definition("D", &DefinitionOptions::default())
            .expect("definição D");
        d.add_face(&quadrado(20.0), &FaceOptions::default())
            .expect("face de D");
        d.close().expect("fechar D")
    };
    b.add_instance(&handle, &InstanceOptions::default())
        .expect("D na raiz");
    b.to_bytes().expect("gerar os bytes")
}

/// Duas imagens distintas; o material da primeira textura é usado por duas peças (A e C).
fn duas_imagens() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let opcoes_textura = |nome: &str| VffTextureOptions {
        image_name: Some(nome.into()),
        filename: Some(nome.into()),
        ..Default::default()
    };
    let t1 = b
        .add_texture_material_bytes("T1", &png([10, 20, 200]), &opcoes_textura("t1.png"))
        .expect("textura 1");
    let t2 = b
        .add_texture_material_bytes("T2", &png([20, 200, 10]), &opcoes_textura("t2.png"))
        .expect("textura 2");
    let mut handles = Vec::new();
    for (nome, material) in [("A", t1), ("B", t2), ("C", t1)] {
        let handle = {
            let mut d = b
                .add_component_definition(nome, &DefinitionOptions::default())
                .expect("definição");
            d.add_face(
                &quadrado(0.0),
                &FaceOptions {
                    material: Some(material),
                    ..Default::default()
                },
            )
            .expect("face com textura");
            d.close().expect("fechar a definição")
        };
        handles.push(handle);
    }
    for (k, handle) in handles.iter().enumerate() {
        b.add_instance(
            handle,
            &InstanceOptions {
                translation: [k as f64 * 1000.0, 0.0, 0.0],
                ..Default::default()
            },
        )
        .expect("instância na raiz");
    }
    b.to_bytes().expect("gerar os bytes")
}

/// Etiquetas em uso: Portas (com cor) e Ferragens (escondida, sem cor). Peças e instâncias em cada uma.
fn etiquetas() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let portas = b
        .add_layer("Portas", Some(&[200, 30, 30]), false, &[])
        .expect("etiqueta Portas");
    let ferragens = b
        .add_layer("Ferragens", None, true, &[])
        .expect("etiqueta Ferragens");
    let handle_a = {
        let mut a = b
            .add_component_definition("A", &DefinitionOptions::default())
            .expect("definição A");
        a.add_face(
            &quadrado(0.0),
            &FaceOptions {
                layer: Some(portas),
                ..Default::default()
            },
        )
        .expect("face de A em Portas");
        a.add_face(
            &quadrado(20.0),
            &FaceOptions {
                layer: Some(ferragens),
                ..Default::default()
            },
        )
        .expect("face de A em Ferragens");
        a.close().expect("fechar A")
    };
    let handle_b = {
        let mut c = b
            .add_component_definition("B", &DefinitionOptions::default())
            .expect("definição B");
        for (x, camada) in [(1000.0, portas), (2000.0, ferragens)] {
            c.add_instance(
                &handle_a,
                &InstanceOptions {
                    translation: [x, 0.0, 0.0],
                    layer: Some(camada),
                    ..Default::default()
                },
            )
            .expect("A dentro de B");
        }
        c.close().expect("fechar B")
    };
    b.add_instance(
        &handle_b,
        &InstanceOptions {
            translation: [0.0, 0.0, 0.0],
            ..Default::default()
        },
    )
    .expect("B sem etiqueta na raiz");
    b.add_instance(
        &handle_b,
        &InstanceOptions {
            translation: [5000.0, 0.0, 0.0],
            layer: Some(portas),
            ..Default::default()
        },
    )
    .expect("B em Portas na raiz");
    b.add_instance(
        &handle_a,
        &InstanceOptions {
            translation: [10000.0, 0.0, 0.0],
            layer: Some(ferragens),
            ..Default::default()
        },
    )
    .expect("A em Ferragens na raiz");
    b.add_face(
        &quadrado(20000.0),
        &FaceOptions {
            layer: Some(portas),
            ..Default::default()
        },
    )
    .expect("face solta em Portas");
    b.to_bytes().expect("gerar os bytes")
}

/// Linhas abertas: uma dentro de um componente que tem face, um componente só com linha e uma linha na raiz.
/// Cada componente é usado duas vezes.
fn linhas_soltas() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let aberta = PolylineOptions::default();
    let handle_x = {
        let mut x = b
            .add_component_definition("X", &DefinitionOptions::default())
            .expect("definição X");
        x.add_face(&quadrado(0.0), &FaceOptions::default())
            .expect("face de X");
        x.add_polyline(
            &[[0.0, 20.0, 0.0], [10.0, 20.0, 0.0], [10.0, 30.0, 0.0]],
            &aberta,
        )
        .expect("linha de X");
        x.close().expect("fechar X")
    };
    let handle_s = {
        let mut s = b
            .add_component_definition("S", &DefinitionOptions::default())
            .expect("definição S");
        s.add_polyline(
            &[[0.0, 0.0, 0.0], [0.0, 10.0, 0.0], [10.0, 10.0, 0.0]],
            &aberta,
        )
        .expect("linha de S");
        s.close().expect("fechar S")
    };
    b.add_polyline(&[[0.0, 0.0, 50.0], [10.0, 0.0, 50.0]], &aberta)
        .expect("linha na raiz");
    for x in [0.0, 1000.0] {
        b.add_instance(
            &handle_x,
            &InstanceOptions {
                translation: [x, 0.0, 0.0],
                ..Default::default()
            },
        )
        .expect("X na raiz");
    }
    for x in [2000.0, 3000.0] {
        b.add_instance(
            &handle_s,
            &InstanceOptions {
                translation: [x, 0.0, 0.0],
                ..Default::default()
            },
        )
        .expect("S na raiz");
    }
    b.to_bytes().expect("gerar os bytes")
}

/// Peças sem etiqueta própria, usadas em etiquetas diferentes: a linha solta e a cor por etiqueta dependem da
/// etiqueta da instância. `D` tem face e linha, sem etiqueta.
fn pecas_em_etiquetas_diferentes() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let portas = b
        .add_layer("Portas", Some(&[200, 30, 30]), false, &[])
        .expect("etiqueta Portas");
    let ferragens = b
        .add_layer("Ferragens", Some(&[30, 30, 200]), false, &[])
        .expect("etiqueta Ferragens");
    let handle = {
        let mut d = b
            .add_component_definition("D", &DefinitionOptions::default())
            .expect("definição D");
        d.add_face(&quadrado(0.0), &FaceOptions::default())
            .expect("face de D");
        d.add_polyline(
            &[[0.0, 20.0, 0.0], [10.0, 20.0, 0.0], [10.0, 30.0, 0.0]],
            &PolylineOptions::default(),
        )
        .expect("linha de D");
        d.close().expect("fechar D")
    };
    for (x, layer) in [
        (0.0, None),
        (1000.0, Some(portas)),
        (2000.0, Some(ferragens)),
    ] {
        b.add_instance(
            &handle,
            &InstanceOptions {
                translation: [x, 0.0, 0.0],
                layer,
                ..Default::default()
            },
        )
        .expect("D na raiz");
    }
    b.to_bytes().expect("gerar os bytes")
}

/// Só faces e uma linha na raiz, sem nenhum componente.
fn so_raiz() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    b.add_face(&quadrado(0.0), &FaceOptions::default())
        .expect("face na raiz");
    b.add_face(&quadrado(20.0), &FaceOptions::default())
        .expect("segunda face na raiz");
    b.add_polyline(
        &[[0.0, 0.0, 50.0], [10.0, 0.0, 50.0]],
        &PolylineOptions::default(),
    )
    .expect("linha na raiz");
    b.to_bytes().expect("gerar os bytes")
}

/// 60 componentes com 1 a 5 faces; o material das faces reveza entre nenhum, cor, T1 e T2. Três instâncias de
/// cada, com o material revezando também (inclusive nenhum, para herdar).
fn muitas_pecas() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let opcoes_textura = |nome: &str| VffTextureOptions {
        image_name: Some(nome.into()),
        filename: Some(nome.into()),
        ..Default::default()
    };
    let t1 = b
        .add_texture_material_bytes("T1", &png([10, 20, 200]), &opcoes_textura("t1.png"))
        .expect("textura 1");
    let t2 = b
        .add_texture_material_bytes("T2", &png([20, 200, 10]), &opcoes_textura("t2.png"))
        .expect("textura 2");
    let cor = b
        .add_material("Cor", &[30, 200, 30, 255], None, &[])
        .expect("cor lisa");
    let materiais = [None, Some(cor), Some(t1), Some(t2)];
    let mut handles = Vec::new();
    for k in 0..60 {
        let handle = {
            let mut d = b
                .add_component_definition(&format!("P{k}"), &DefinitionOptions::default())
                .expect("definição");
            for f in 0..=k % 5 {
                d.add_face(
                    &quadrado(f as f64 * 20.0),
                    &FaceOptions {
                        material: materiais[k % 4],
                        ..Default::default()
                    },
                )
                .expect("face da peça");
            }
            d.close().expect("fechar a definição")
        };
        handles.push(handle);
    }
    for (k, handle) in handles.iter().enumerate() {
        for j in 0..3 {
            b.add_instance(
                handle,
                &InstanceOptions {
                    translation: [(k * 3 + j) as f64 * 1000.0, 0.0, 0.0],
                    material: materiais[(k + j) % 4],
                    ..Default::default()
                },
            )
            .expect("instância na raiz");
        }
    }
    b.to_bytes().expect("gerar os bytes")
}

/// Troca o valor do atributo `atributo` da tag `<mat:material ...>` de um `material.xml`. Reprova se o atributo
/// não estiver na tag, para o teste não passar em vazio.
fn trocar_atributo(xml: &str, atributo: &str, novo: &str) -> String {
    let inicio_tag = xml.find("<mat:material ").expect("tag de material");
    let fim_tag = inicio_tag + xml[inicio_tag..].find('>').expect("fim da tag de material");
    let tag = &xml[inicio_tag..fim_tag];
    let marca = format!(" {atributo}=\"");
    let inicio_valor = tag
        .find(&marca)
        .unwrap_or_else(|| panic!("atributo {atributo} ausente"))
        + marca.len();
    let fim_valor = inicio_valor + tag[inicio_valor..].find('"').expect("fim do valor");
    format!(
        "{}{}{}",
        &xml[..inicio_tag + inicio_valor],
        novo,
        &xml[inicio_tag + fim_valor..]
    )
}

/// Refaz o arquivo com o `material.xml` do material `nome` trocado por `alterar`. Os bytes antes do ZIP ficam
/// iguais, e as entradas são regravadas na mesma ordem.
fn reescrever_material(bytes: &[u8], nome: &str, alterar: impl Fn(&str) -> String) -> Vec<u8> {
    let marca = format!("<mat:material name=\"{nome}\"");
    let achou = std::cell::Cell::new(false);
    let saida = reescrever_entradas(bytes, |nome_entrada, dados| {
        if !nome_entrada.ends_with("material.xml") {
            return dados;
        }
        let xml = String::from_utf8(dados).expect("material.xml em UTF-8");
        if xml.contains(&marca) {
            achou.set(true);
            alterar(&xml).into_bytes()
        } else {
            xml.into_bytes()
        }
    });
    assert!(achou.get(), "nenhum material.xml do material pedido");
    saida
}

/// Refaz o ZIP com cada entrada passada por `alterar(nome, conteúdo)`, na mesma ordem e com os mesmos bytes
/// antes do ZIP.
fn reescrever_entradas(bytes: &[u8], alterar: impl Fn(&str, Vec<u8>) -> Vec<u8>) -> Vec<u8> {
    let (inicio, entradas) = entradas_do_zip(bytes);
    let entradas: Vec<(String, Vec<u8>)> = entradas
        .into_iter()
        .map(|(nome, dados)| {
            let novos = alterar(&nome, dados);
            (nome, novos)
        })
        .collect();
    gravar_zip(bytes, inicio, &entradas)
}

/// As entradas do ZIP que está em `bytes` (sem pastas), com nome e conteúdo, e o byte onde o ZIP começa.
fn entradas_do_zip(bytes: &[u8]) -> (usize, Vec<(String, Vec<u8>)>) {
    let inicio = bytes
        .windows(4)
        .position(|w| w == b"PK\x03\x04")
        .expect("o arquivo tem um ZIP");
    let zip = ZipArchive::new(&bytes[inicio..]).expect("abrir o ZIP");
    let mut entradas: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..zip.len() as u32 {
        let entrada = zip.stat(i).expect("cabeçalho da entrada");
        if entrada.is_directory {
            continue;
        }
        let nome = entrada.filename_str();
        let dados = zip.extract(i).expect("extrair a entrada");
        entradas.push((nome, dados));
    }
    (inicio, entradas)
}

/// Grava o ZIP com `entradas`, depois dos `inicio` primeiros bytes de `bytes`.
fn gravar_zip(bytes: &[u8], inicio: usize, entradas: &[(String, Vec<u8>)]) -> Vec<u8> {
    let refs: Vec<(&str, &[u8])> = entradas
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    let mut saida = bytes[..inicio].to_vec();
    saida.extend(write_zip(&refs));
    saida
}

/// Tinge o material: `type="2"` faz a OpenSKP marcar colorized, e a cor fica longe da média das duas imagens.
fn tingir_material(xml: &str) -> String {
    let xml = trocar_atributo(xml, "type", "2");
    let xml = trocar_atributo(&xml, "colorRed", "230");
    let xml = trocar_atributo(&xml, "colorGreen", "90");
    trocar_atributo(&xml, "colorBlue", "40")
}

/// `duas_imagens()` com T1 e T2 tingidas.
fn duas_imagens_tingidas() -> Vec<u8> {
    let so_t1 = reescrever_material(&duas_imagens(), "T1", tingir_material);
    reescrever_material(&so_t1, "T2", tingir_material)
}

/// `duas_imagens()` com só T1 tingida; T2 fica normal.
fn duas_imagens_so_t1_tingida() -> Vec<u8> {
    reescrever_material(&duas_imagens(), "T1", tingir_material)
}

/// Confere que `esperados` materiais vêm colorized na OpenSKP e que alguma textura mudou em relação a
/// `duas_imagens()`. A flag sai do modelo lido: a cena final já vem com o tingimento assado e a flag zerada.
fn conferir_tintura(bytes: &[u8], esperados: usize) {
    let o = ParseOptions::default();
    let modelo = openskp::parser::parse_skp(bytes, &o).expect("a OpenSKP lê o modelo tingido");
    let colorized = modelo.materials.iter().filter(|m| m.colorized).count();
    assert_eq!(
        colorized, esperados,
        "materiais colorized no modelo da OpenSKP"
    );
    let cena = build_instanced_scene(bytes, &o).expect("a OpenSKP lê o arquivo tingido");
    let base = build_instanced_scene(&duas_imagens(), &o).expect("a OpenSKP lê duas_imagens");
    let mudou = cena.textures.len() != base.textures.len()
        || cena
            .textures
            .iter()
            .zip(&base.textures)
            .any(|(x, y)| x.data != y.data);
    assert!(mudou, "nenhuma textura mudou com o tingimento");
}

#[test]
fn gerado_com_pecas_aninhadas() {
    assert_eq!(comparar(&aninhadas()), None);
}

#[test]
fn gerado_com_material_herdado_de_textura_e_cor() {
    assert_eq!(comparar(&herdados()), None);
}

#[test]
fn gerado_com_peca_sem_uso() {
    assert_eq!(comparar(&peca_sem_uso()), None);
}

#[test]
fn gerado_com_faces_so_na_raiz() {
    assert_eq!(comparar(&faces_so_na_raiz()), None);
}

#[test]
fn gerado_com_duas_imagens_e_material_em_duas_pecas() {
    assert_eq!(comparar(&duas_imagens()), None);
}

#[test]
fn gerados_de_comum_iguais_a_openskp() {
    // Os três são do gerador clássico (create()): caem na reserva, e a igualdade ainda é conferida.
    // Não exercitam a leitura em peças (ver o relatório da C1c).
    assert_eq!(comparar(&comum::gerar_skp()), Some("formato clássico"));
    assert_eq!(
        comparar(&comum::gerar_cadeia(3, 2)),
        Some("formato clássico")
    );
    assert_eq!(
        comparar(&comum::gerar_chapa_texturizada()),
        Some("formato clássico")
    );
}

#[test]
fn gerado_com_etiquetas() {
    assert_eq!(comparar(&etiquetas()), None);
}

#[test]
fn gerado_com_pecas_em_etiquetas_diferentes() {
    let bytes = pecas_em_etiquetas_diferentes();
    let cena = build_instanced_scene(&bytes, &ParseOptions::default()).expect("a OpenSKP lê");
    assert_eq!(cena.curve_resources.len(), 3, "uma linha por etiqueta");
    assert_eq!(comparar(&bytes), None);
}

#[test]
fn gerado_com_linhas_soltas() {
    assert_eq!(comparar(&linhas_soltas()), None);
}

#[test]
fn gerado_com_textura_colorida() {
    let bytes = duas_imagens_tingidas();
    assert_eq!(comparar(&bytes), None);
    conferir_tintura(&bytes, 2);
}

#[test]
fn gerado_com_textura_colorida_e_uma_lisa() {
    let bytes = duas_imagens_so_t1_tingida();
    assert_eq!(comparar(&bytes), None);
    conferir_tintura(&bytes, 1);
}

#[test]
fn gerado_so_com_raiz() {
    assert_eq!(comparar(&so_raiz()), None);
}

#[test]
fn gerado_com_muitas_pecas() {
    assert_eq!(comparar(&muitas_pecas()), None);
}

#[test]
fn gerado_com_material_de_nome_repetido() {
    let bytes = reescrever_material(&duas_imagens_tingidas(), "T2", |xml| {
        trocar_atributo(xml, "name", "T1")
    });
    assert_eq!(comparar(&bytes), Some("material com nome repetido"));
}

/// Os 8 .skp de `tests/corpus/testup-2`: cada um tem de dar a cena da OpenSKP, e exatamente 2 vão em peças.
#[test]
fn corpus_do_repositorio() {
    let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/corpus/testup-2");
    let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta)
        .expect("ler o corpus do repositório")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .collect();
    arquivos.sort();
    assert_eq!(arquivos.len(), 8, "o corpus tem 8 arquivos .skp");
    let mut em_pecas = 0usize;
    for caminho in &arquivos {
        let bytes = std::fs::read(caminho).expect("ler o arquivo do corpus");
        if comparar(&bytes).is_none() {
            em_pecas += 1;
        }
    }
    assert_eq!(em_pecas, 2, "arquivos do corpus que vão em peças");
}

/// Os arquivos reais de `LEITOR_SKP_REAIS`, um por processo filho (a memória de um não some antes do outro).
/// Sem a variável, não roda. Reprova se algum difere ou cai na reserva. Só sai `real-N: igual, em peças`
/// ou a categoria, nunca nome de arquivo nem conteúdo.
#[test]
#[ignore]
fn iguais_nos_reais() {
    let Some(pasta) = std::env::var_os("LEITOR_SKP_REAIS") else {
        eprintln!("NÃO RODOU: LEITOR_SKP_REAIS não definida");
        return;
    };
    let mut arquivos: Vec<PathBuf> = std::fs::read_dir(&pasta)
        .expect("ler a pasta dos arquivos reais")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .collect();
    arquivos.sort();
    assert!(!arquivos.is_empty(), "nenhum .skp na pasta dos reais");
    let executavel = std::env::current_exe().expect("caminho deste binário de teste");
    let mut falhas = 0;
    for (n, caminho) in arquivos.iter().enumerate() {
        let rotulo = format!("real-{}", n + 1);
        let saida = Command::new(&executavel)
            .args([
                "iguais_um_arquivo",
                "--ignored",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("LEITOR_SKP_UM_ARQUIVO", caminho)
            .env("LEITOR_SKP_ROTULO", &rotulo)
            .output()
            .expect("rodar o processo filho");
        let texto = format!(
            "{}{}",
            String::from_utf8_lossy(&saida.stdout),
            String::from_utf8_lossy(&saida.stderr)
        );
        let prefixo = format!("{rotulo}: ");
        let linha = texto
            .lines()
            .find_map(|l| l.find(&prefixo).map(|i| l[i..].trim_end().to_owned()))
            .unwrap_or_else(|| "sem resultado".to_owned());
        eprintln!("{linha}");
        if !saida.status.success() || !linha.ends_with(": igual, em peças") {
            falhas += 1;
        }
    }
    assert_eq!(falhas, 0, "arquivos que diferem ou caíram na reserva");
}

/// Um arquivo real, só dentro do processo filho de `iguais_nos_reais`.
#[test]
#[ignore]
fn iguais_um_arquivo() {
    let Some(caminho) = std::env::var_os("LEITOR_SKP_UM_ARQUIVO") else {
        return;
    };
    let rotulo = std::env::var("LEITOR_SKP_ROTULO").unwrap_or_else(|_| "real".to_string());
    let bytes = std::fs::read(&caminho).expect("ler o arquivo");
    let o = ParseOptions::default();
    let esperado = build_instanced_scene(&bytes, &o).expect("a OpenSKP lê o arquivo");
    let (obtido, motivo) =
        ler_em_duas_passadas(&bytes, &o).expect("as duas passadas leem o arquivo");
    let campo = primeiro_que_difere(&esperado, &obtido)
        .or_else(|| (esperado != obtido).then(|| "outro campo".to_string()));
    if let Some(campo) = campo {
        println!("{rotulo}: difere em {campo}");
        panic!("difere");
    }
    match motivo {
        None => println!("{rotulo}: igual, em peças"),
        Some(motivo) => println!("{rotulo}: igual, reserva: {motivo}"),
    }
}

/// Os .skp de `OPENSKP_FIXTURES`, pelas duas passadas: cada um tem de dar a mesma cena que a OpenSKP. Sem a
/// variável, não roda. Só sai quantos foram em peças e quantos caíram em cada motivo de reserva.
#[test]
fn iguais_no_corpus() {
    let Some(pasta) = std::env::var_os("OPENSKP_FIXTURES") else {
        eprintln!("NÃO RODOU: OPENSKP_FIXTURES não definida");
        return;
    };
    let mut arquivos: Vec<PathBuf> = std::fs::read_dir(&pasta)
        .expect("ler OPENSKP_FIXTURES")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "skp"))
        .collect();
    arquivos.sort();
    assert!(!arquivos.is_empty(), "nenhum .skp em OPENSKP_FIXTURES");
    let mut em_pecas = 0usize;
    let mut reservas: std::collections::BTreeMap<&'static str, usize> = Default::default();
    for caminho in &arquivos {
        let bytes = std::fs::read(caminho).expect("ler o arquivo");
        match comparar(&bytes) {
            None => em_pecas += 1,
            Some(motivo) => *reservas.entry(motivo).or_insert(0) += 1,
        }
    }
    eprintln!("corpus: {} arquivos, {em_pecas} em peças", arquivos.len());
    for (motivo, n) in &reservas {
        eprintln!("corpus: {n} na reserva ({motivo})");
    }
}

/// Opções de textura com o nome de arquivo `nome` (o mesmo na entrada do ZIP e no material).
fn opcoes_textura(nome: &str) -> VffTextureOptions {
    VffTextureOptions {
        image_name: Some(nome.into()),
        filename: Some(nome.into()),
        ..Default::default()
    }
}

/// Troca por `novo` o conteúdo das entradas do ZIP cujo nome termina em um dos `finais`.
fn trocar_imagens(bytes: &[u8], finais: &[&str], novo: &[u8]) -> Vec<u8> {
    reescrever_entradas(bytes, |nome, dados| {
        if finais.iter().any(|f| nome.ends_with(*f)) {
            novo.to_vec()
        } else {
            dados
        }
    })
}

/// `duas_imagens()` com a imagem `t1.png` (usada por A e C) trocada por um JPEG falso: `FF D8 FF E0` e 40 bytes
/// quaisquer. Não há codificador de JPEG no repositório, e a leitura não decodifica JPEG liso.
fn jpeg() -> Vec<u8> {
    let mut falso = vec![0xFF, 0xD8, 0xFF, 0xE0];
    falso.extend((0..40u8).map(|i| i.wrapping_mul(37).wrapping_add(11)));
    trocar_imagens(&duas_imagens(), &["t1.png"], &falso)
}

/// Um BMP falso: `BM` e 60 bytes quaisquer.
fn bmp() -> Vec<u8> {
    let mut falso = b"BM".to_vec();
    falso.extend([0u8; 60]);
    falso
}

/// `duas_imagens()` com as imagens `t1.png` e `t2.png` (dois materiais, três peças) trocadas por um BMP falso.
fn formato_que_nao_leva() -> Vec<u8> {
    trocar_imagens(&duas_imagens(), &["t1.png", "t2.png"], &bmp())
}

/// `duas_imagens()` com só T1 tingida, e com o PNG de `t1.png` cortado depois de 40 bytes.
fn png_tingido_estragado() -> Vec<u8> {
    reescrever_entradas(&duas_imagens_so_t1_tingida(), |nome, mut dados| {
        if nome.ends_with("t1.png") {
            dados.truncate(40);
        }
        dados
    })
}

/// Um componente com uma face escondida (T1) e uma visível (T2).
fn face_escondida() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let t1 = b
        .add_texture_material_bytes("T1", &png([10, 20, 200]), &opcoes_textura("t1.png"))
        .expect("textura 1");
    let t2 = b
        .add_texture_material_bytes("T2", &png([20, 200, 10]), &opcoes_textura("t2.png"))
        .expect("textura 2");
    let handle = {
        let mut e = b
            .add_component_definition("E", &DefinitionOptions::default())
            .expect("definição E");
        e.add_face(
            &quadrado(0.0),
            &FaceOptions {
                material: Some(t1),
                hidden: true,
                ..Default::default()
            },
        )
        .expect("face escondida de E");
        e.add_face(
            &quadrado(20.0),
            &FaceOptions {
                material: Some(t2),
                ..Default::default()
            },
        )
        .expect("face visível de E");
        e.close().expect("fechar E")
    };
    b.add_instance(&handle, &InstanceOptions::default())
        .expect("E na raiz");
    b.to_bytes().expect("gerar os bytes")
}

/// Duas cenas; a primeira esconde a etiqueta em que está uma face.
fn com_cenas() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let etiqueta = b
        .add_layer("Etiqueta", Some(&[200, 30, 30]), false, &[])
        .expect("etiqueta");
    b.add_face(
        &quadrado(0.0),
        &FaceOptions {
            layer: Some(etiqueta),
            ..Default::default()
        },
    )
    .expect("face na etiqueta");
    b.add_scene(
        "Vista 1",
        [100.0, -100.0, 80.0],
        [0.0, 0.0, 0.0],
        &VffSceneOptions {
            camera: VffCameraOptions::default(),
            hidden_layers: vec![etiqueta],
        },
    )
    .expect("cena 1");
    b.add_scene(
        "Vista 2",
        [-100.0, 100.0, 80.0],
        [0.0, 0.0, 0.0],
        &VffSceneOptions {
            camera: VffCameraOptions::default(),
            hidden_layers: Vec::new(),
        },
    )
    .expect("cena 2");
    b.to_bytes().expect("gerar os bytes")
}

/// Duas peças com o mesmo PNG, cada uma com um nome de arquivo diferente (`t1.png` e `t2.png`).
fn mesma_imagem_em_dois_materiais() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let imagem = png([10, 20, 200]);
    let t1 = b
        .add_texture_material_bytes("T1", &imagem, &opcoes_textura("t1.png"))
        .expect("textura 1");
    let t2 = b
        .add_texture_material_bytes("T2", &imagem, &opcoes_textura("t2.png"))
        .expect("textura 2");
    let mut handles = Vec::new();
    for (nome, material) in [("A", t1), ("B", t2)] {
        let handle = {
            let mut d = b
                .add_component_definition(nome, &DefinitionOptions::default())
                .expect("definição");
            d.add_face(
                &quadrado(0.0),
                &FaceOptions {
                    material: Some(material),
                    ..Default::default()
                },
            )
            .expect("face com textura");
            d.close().expect("fechar a definição")
        };
        handles.push(handle);
    }
    for (k, handle) in handles.iter().enumerate() {
        b.add_instance(
            handle,
            &InstanceOptions {
                translation: [k as f64 * 1000.0, 0.0, 0.0],
                ..Default::default()
            },
        )
        .expect("instância na raiz");
    }
    b.to_bytes().expect("gerar os bytes")
}

/// X não tem pintura e tem três instâncias: herda T1, herda T2 e não tem material. Y tem face pintada de T2 e
/// é usado antes e depois de X.
fn peca_que_herda_duas_texturas() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let t1 = b
        .add_texture_material_bytes("T1", &png([10, 20, 200]), &opcoes_textura("t1.png"))
        .expect("textura 1");
    let t2 = b
        .add_texture_material_bytes("T2", &png([20, 200, 10]), &opcoes_textura("t2.png"))
        .expect("textura 2");
    let handle_x = {
        let mut x = b
            .add_component_definition("X", &DefinitionOptions::default())
            .expect("definição X");
        x.add_face(&quadrado(0.0), &FaceOptions::default())
            .expect("face sem pintura de X");
        x.close().expect("fechar X")
    };
    let handle_y = {
        let mut y = b
            .add_component_definition("Y", &DefinitionOptions::default())
            .expect("definição Y");
        y.add_face(
            &quadrado(20.0),
            &FaceOptions {
                material: Some(t2),
                ..Default::default()
            },
        )
        .expect("face de Y pintada de T2");
        y.close().expect("fechar Y")
    };
    let colocacoes = [
        (&handle_y, 0.0, None),
        (&handle_x, 1000.0, Some(t1)),
        (&handle_x, 2000.0, Some(t2)),
        (&handle_x, 3000.0, None),
        (&handle_y, 4000.0, None),
    ];
    for (handle, x, material) in colocacoes {
        b.add_instance(
            handle,
            &InstanceOptions {
                translation: [x, 0.0, 0.0],
                material,
                ..Default::default()
            },
        )
        .expect("instância na raiz");
    }
    b.to_bytes().expect("gerar os bytes")
}

/// Componente com uma face normal sem pintura e outra pintada de T2, com triângulos cujos vértices ficam no mesmo ponto
/// (ver `degenerar_face`). Instâncias: a primeira herda T1, a segunda herda T2.
fn face_de_pontos_iguais() -> Vec<u8> {
    degenerar_face(&face_de_pontos_iguais_intacta())
}

/// `face_de_pontos_iguais()` antes de degenerar a face: a face pintada é válida.
fn face_de_pontos_iguais_intacta() -> Vec<u8> {
    let mut b = create_vff(opcoes_vff()).expect("criar o gerador de .skp");
    let t1 = b
        .add_texture_material_bytes("T1", &png([10, 20, 200]), &opcoes_textura("t1.png"))
        .expect("textura 1");
    let t2 = b
        .add_texture_material_bytes("T2", &png([20, 200, 10]), &opcoes_textura("t2.png"))
        .expect("textura 2");
    // Coordenadas únicas (777 a 781) para achar no model.dat. Plano z = 779: a face é válida antes de `degenerar_face`.
    let pintada = [
        [777.0, 778.0, 779.0],
        [780.0, 778.0, 779.0],
        [780.0, 781.0, 779.0],
        [777.0, 781.0, 779.0],
    ];
    let handle = {
        let mut c = b
            .add_component_definition("C", &DefinitionOptions::default())
            .expect("definição C");
        c.add_face(&quadrado(0.0), &FaceOptions::default())
            .expect("face normal de C");
        c.add_face(
            &pintada,
            &FaceOptions {
                material: Some(t2),
                ..Default::default()
            },
        )
        .expect("face pintada de C");
        c.close().expect("fechar C")
    };
    for (x, material) in [(0.0, t1), (1000.0, t2)] {
        b.add_instance(
            &handle,
            &InstanceOptions {
                translation: [x, 0.0, 0.0],
                material: Some(material),
                ..Default::default()
            },
        )
        .expect("instância na raiz");
    }
    b.to_bytes().expect("gerar os bytes")
}

/// Troca, no `model.dat`, as coordenadas 777 a 781 por 5.0 (um valor só), para a face pintada de
/// `face_de_pontos_iguais` ter todos os vértices no mesmo ponto. Procura cada valor como f64 little-endian e, se não
/// achar, como valor dividido por 25.4. Reprova se um valor não estiver no arquivo.
fn degenerar_face(bytes: &[u8]) -> Vec<u8> {
    reescrever_entradas(bytes, |nome, mut dados| {
        if nome != "model.dat" {
            return dados;
        }
        for valor in [777.0_f64, 778.0, 779.0, 780.0, 781.0] {
            let antigo = padrao_da_unidade(&dados, valor);
            trocar_todos(&mut dados, &antigo, &5.0_f64.to_le_bytes());
        }
        dados
    })
}

/// Os 8 bytes f64 little-endian de `valor`, ou os de `valor / 25.4`, o que estiver em `dados`.
fn padrao_da_unidade(dados: &[u8], valor: f64) -> [u8; 8] {
    for v in [valor, valor / 25.4] {
        let padrao = v.to_le_bytes();
        if dados.windows(8).any(|w| w == padrao) {
            return padrao;
        }
    }
    panic!("coordenada da face não achada no model.dat");
}

/// Troca cada ocorrência de `de` por `para`, sem mudar o tamanho de `dados`.
fn trocar_todos(dados: &mut [u8], de: &[u8; 8], para: &[u8; 8]) {
    let mut i = 0;
    while i + 8 <= dados.len() {
        if dados[i..i + 8] == de[..] {
            dados[i..i + 8].copy_from_slice(para);
            i += 8;
        } else {
            i += 1;
        }
    }
}

/// Bytes pseudoaleatórios (xorshift de semente fixa), que o deflate não comprime.
fn enchimento_pseudoaleatorio(tamanho: usize) -> Vec<u8> {
    let mut estado: u64 = 0x2545_F491_4F6C_DD1D;
    let mut saida = Vec::with_capacity(tamanho + 8);
    while saida.len() < tamanho {
        estado ^= estado << 13;
        estado ^= estado >> 7;
        estado ^= estado << 17;
        saida.extend_from_slice(&estado.to_le_bytes());
    }
    saida.truncate(tamanho);
    saida
}

/// Regrava o ZIP com mais uma entrada, `enchimento.bin`, de 33 MiB: o arquivo passa de 32 MiB.
fn encher(bytes: &[u8]) -> Vec<u8> {
    let (inicio, mut entradas) = entradas_do_zip(bytes);
    entradas.push((
        "enchimento.bin".to_owned(),
        enchimento_pseudoaleatorio(33 * 1024 * 1024),
    ));
    gravar_zip(bytes, inicio, &entradas)
}

/// `duas_imagens_tingidas()` com o material T2 renomeado para T1 (nome repetido).
fn material_repetido() -> Vec<u8> {
    reescrever_material(&duas_imagens_tingidas(), "T2", |xml| {
        trocar_atributo(xml, "name", "T1")
    })
}

#[test]
fn gerado_com_jpeg() {
    assert_eq!(comparar(&jpeg()), None);
}

#[test]
fn gerado_com_jpeg_tingido() {
    let bytes = reescrever_material(&jpeg(), "T1", tingir_material);
    assert!(
        !avisos_da_openskp(&bytes).is_empty(),
        "a OpenSKP não avisou do material tingido"
    );
    assert_eq!(comparar(&bytes), None);
}

#[test]
fn gerado_com_formato_que_nao_leva() {
    let bytes = formato_que_nao_leva();
    assert!(
        avisos_da_openskp(&bytes).len() >= 2,
        "a OpenSKP não avisou por material"
    );
    assert_eq!(comparar(&bytes), None);
}

#[test]
fn gerado_com_png_tingido_estragado() {
    assert_eq!(comparar(&png_tingido_estragado()), None);
}

#[test]
fn gerado_com_face_escondida() {
    assert_eq!(comparar(&face_escondida()), None);
}

#[test]
fn gerado_com_cenas() {
    let bytes = com_cenas();
    assert_eq!(comparar(&bytes), None);
    let cena = build_instanced_scene(&bytes, &ParseOptions::default()).expect("a OpenSKP lê");
    assert!(cena.pages.len() == 2, "a cena da OpenSKP não tem 2 páginas");
}

#[test]
fn gerado_com_mesma_imagem_em_dois_materiais() {
    assert_eq!(comparar(&mesma_imagem_em_dois_materiais()), None);
}

#[test]
fn gerado_com_peca_que_herda_duas_texturas() {
    assert_eq!(comparar(&peca_que_herda_duas_texturas()), None);
}

#[test]
fn gerado_com_face_de_pontos_iguais() {
    let o = ParseOptions::default();
    let intacta = face_de_pontos_iguais_intacta();
    assert_eq!(
        comparar(&intacta),
        None,
        "controle: a face válida cai na reserva"
    );

    let bytes = face_de_pontos_iguais();
    let cena = build_instanced_scene(&bytes, &o).expect("a OpenSKP lê");
    assert!(
        cena.textures.len() == 2,
        "a textura da face sem triângulo não ficou registrada"
    );
    assert_eq!(comparar(&bytes), None);
}

/// Caminho do produto (`ler_bytes`) para arquivo acima de 32 MiB, com os casos de limite. Um teste só, para gerar
/// o enchimento uma vez. O tempo sai no stderr, para ver se passa de 20 s.
#[test]
fn caminho_do_produto_acima_de_32_mib() {
    let inicio = Instant::now();
    let sem_prazo = Opcoes {
        tempo_maximo: Duration::MAX,
        ..comum::opcoes_padrao()
    };

    // Muitas peças, acima de 32 MiB: caminho de peças, cena igual à da OpenSKP.
    let grande_pecas = encher(&muitas_pecas());
    let esperado =
        build_instanced_scene(&grande_pecas, &ParseOptions::default()).expect("a OpenSKP lê");
    let leitura = leitor_skp::ler_bytes(grande_pecas.clone(), &sem_prazo)
        .expect("ler o arquivo acima de 32 MiB");
    assert!(
        leitura.relatorio.leitura_inteira.is_none(),
        "arquivo acima de 32 MiB lido inteiro"
    );
    conferir_igual(&esperado, &leitura.cena);
    drop(esperado);
    eprintln!(
        "tempo: muitas peças acima de 32 MiB, {} ms",
        inicio.elapsed().as_millis()
    );

    // Material de nome repetido, acima de 32 MiB: leitura inteira pelo motivo, e cena igual.
    let grande_repetido = encher(&material_repetido());
    let esperado =
        build_instanced_scene(&grande_repetido, &ParseOptions::default()).expect("a OpenSKP lê");
    let leitura = leitor_skp::ler_bytes(grande_repetido, &sem_prazo)
        .expect("ler o arquivo com nome repetido");
    assert!(
        leitura.relatorio.leitura_inteira == Some("material com nome repetido"),
        "motivo da leitura inteira diferente do esperado"
    );
    conferir_igual(&esperado, &leitura.cena);
    drop(esperado);
    eprintln!(
        "tempo: nome repetido acima de 32 MiB, {} ms",
        inicio.elapsed().as_millis()
    );

    // O primeiro arquivo sem enchimento: arquivo pequeno.
    let leitura = leitor_skp::ler_bytes(muitas_pecas(), &sem_prazo).expect("ler o arquivo pequeno");
    assert!(
        leitura.relatorio.leitura_inteira == Some("arquivo pequeno"),
        "motivo da leitura inteira diferente do esperado"
    );

    // Limite de instâncias durante a leitura.
    let com_limite = Opcoes {
        instancias_maximas: 10,
        ..sem_prazo.clone()
    };
    let resultado = leitor_skp::ler_bytes(grande_pecas.clone(), &com_limite);
    assert!(
        matches!(
            resultado,
            Err(Erro::LimiteDuranteLeitura { .. }) | Err(Erro::LimiteExcedido { .. })
        ),
        "o limite de instâncias não barrou a leitura"
    );

    // Cancelamento já ligado.
    let cancelado = Opcoes {
        cancelamento: Some(Arc::new(AtomicBool::new(true))),
        ..sem_prazo
    };
    let resultado = leitor_skp::ler_bytes(grande_pecas, &cancelado);
    assert!(
        matches!(resultado, Err(Erro::Cancelado)),
        "o cancelamento não devolveu Cancelado"
    );
    eprintln!(
        "tempo: total do caminho acima de 32 MiB, {} ms",
        inicio.elapsed().as_millis()
    );
}

#[test]
fn material_que_aponta_para_miniatura_pede_reserva() {
    let bytes = reescrever_material(&duas_imagens(), "T1", |xml| {
        assert!(
            xml.contains("t1.png"),
            "o material.xml cita a imagem pelo nome esperado"
        );
        xml.replace("t1.png", "thumbnails/x.png")
    });
    assert_eq!(comparar(&bytes), Some("material aponta para miniatura"));
}
