//! Conversão direta da cena da OpenSKP para a [`importador::Cena`] (etapa 1), sem passar pelo GLB.
//!
//! O caminho antigo ([`crate::ler_como_cena_pelo_glb`]) montava um GLB e lia de volta: o GLB perde o
//! que o programa precisa para medir chapas e para mostrar o modelo. Aqui a [`InstancedScene`] vira
//! uma [`CenaBruta`], que [`importador::cena::montar`] confere, põe em pré-ordem, mede e entrega.
//!
//! # Unidades e eixos
//!
//! A OpenSKP entrega metros, com Y para cima, e matrizes coluna-maior relativas ao pai: é o que o
//! caminho GLB usa. Por isso `mm_por_unidade = 1000`, `unidade_informada = true` e
//! `eixo_para_cima = Y`.
//!
//! # Malhas, nós e materiais
//!
//! - Uma [`Malha`] por recurso de malha da OpenSKP. As cópias de componente apontam para a mesma
//!   malha: os triângulos não se repetem por instância.
//! - Um nó por instância, em pré-ordem, com a raiz da OpenSKP como raiz. `extras.skp` leva o que o
//!   GLB perdia: `definicao`, `nome_gerado`, `etiqueta` (layer), `etiqueta_oculta`, `oculto`, `guid`,
//!   `posicao_mm`, `atributos_dinamicos` (o dicionário `dynamic_attributes`, que a OpenSKP já guarda
//!   em `InstancedNode::properties`) e `dicionarios` (os demais, em `attribute_dictionaries`).
//!   Ocultos e etiquetas ocultas **entram** na cena, marcados; quem decide mostrar é a tela.
//! - Um material por material da OpenSKP, na mesma ordem. `cor_base` é a cor do material em **sRGB**,
//!   como se vê na tela (a OpenSKP guarda `byte / 255` de sRGB, e a cena também guarda sRGB em todos os
//!   formatos). Diferença com o GLB: para material com textura, o GLB põe fator branco e a textura
//!   carrega a cor; aqui `cor_base` fica com a cor do material e `textura_cor_base` diz qual imagem
//!   desenhar. Por isso, com textura, `cor_base` **não** é
//!   multiplicador da imagem: quem desenha não deve multiplicar uma pela outra (escureceria duas vezes).
//! - Uma [`Textura`] por imagem da OpenSKP, com o nome do arquivo e os bytes da imagem embutida, se houver.
//!
//! # Frente e verso
//!
//! A OpenSKP emite o verso de uma face à parte, em `LocalPrimitive::back_triangles` (índices de
//! triângulo da primitiva). Medir frente e verso juntos põe cada chapa duas vezes, com normal
//! oposta. Por isso [`Malha::triangulos`] leva **só a frente**, e o verso vai para
//! `extras.skp.verso` da malha, como uma lista de `{material, triangulos, unpainted_back}` por primitiva.
//! O material do verso é o da primitiva: a OpenSKP só põe triângulos de verso no grupo com o mesmo
//! material.
//!
//! **Face invertida pintada só no verso** (achado I4 da revisão): a frente sai sem pintura, e o verso,
//! com a pintura. Quando o triângulo de frente não tem pintura e o gêmeo do verso (as mesmas três
//! posições, em qualquer ordem) tem, a frente leva o material e o UV do verso. O veio é um eixo, então
//! o sentido do UV não importa. O aviso conta os triângulos assim (`verso_usado`).
//!
//! # Veio
//!
//! Um triângulo recebe `uvs` só quando o material dele tem textura de cor base. A OpenSKP não separa,
//! numa primitiva, a face com pintura própria da face que herda a pintura do grupo ou do componente: a
//! chave de agrupamento não leva a transformação de UV, e uma face com material próprio de mesmo nome
//! que o herdado cai na mesma primitiva. Por isso a regra é **por triângulo**, e só nas primitivas
//! herdadas (a chave do recurso, `variant_key`, tem o material herdado em uma terceira parte depois de
//! `cor|`, e o nome do material da primitiva bate com ela; ver [`herda`]). Nessas primitivas, para cada
//! triângulo, compara-se o UV com a projeção padrão da OpenSKP (`face_uv_basis`, reproduzida em
//! [`base_da_projecao_padrao`]) para a normal do triângulo:
//!
//! - **Igual à padrão** (U e V alinhados aos eixos da projeção, |cos| ≥ 0,9998): a posição de textura é
//!   a herdada, e a direção do veio não diz nada. O triângulo mantém `uvs` (para desenhar a textura na
//!   vista 3D), mas recebe `uv_para_veio = false` para não deduzir veio.
//! - **Diferente** (U ou V não alinhado): o UV foi posto pelo usuário (ex.: a face foi girada 90° para
//!   o veio ir na largura). Ele fica com `uv_para_veio = true`.
//! - **Sem como comparar** (triângulo sem área no espaço ou na UV): recebe `uv_para_veio = false`. Na
//!   dúvida, não se deduz veio.
//!
//! Caso residual aceito: uma face com material próprio de **mesmo nome** e UV igual ao padrão perde o
//! veio. A direção dela seria a da projeção padrão, igual à da herdada, então não há como separar; é a
//! perda conservadora. Uma face com material próprio de **nome diferente** nunca cai nessa regra.
//!
//! Quando algum triângulo herdado sai sem UV, a malha leva `extras.skp.veio_nao_confiavel = true`. O veio
//! da chapa, se houver, vem só dos triângulos que ficaram com UV.
//!
//! # Visibilidade
//!
//! `extras.skp.oculto` e `extras.skp.etiqueta_oculta` são do próprio nó. `extras.skp.visivel` é o efetivo:
//! falso se o nó ou um ancestral está oculto ou em etiqueta oculta, calculado na pré-ordem. Ocultos
//! entram na cena marcados, para a tela decidir. Faces ocultas (no nível da face) **saem** do arquivo
//! lido, porque a OpenSKP não as entrega por padrão; uma face numa etiqueta oculta dentro de um grupo
//! visível entra sem marca, porque a etiqueta é do nível da instância, não da face.
//!
//! # Limites e dados ruins
//!
//! Índice fora do intervalo, posição não finita, UV não finita e índices que não formam triângulo não
//! derrubam a conversão: o triângulo é descartado (ou fica sem UV) e entra um aviso agregado. Matriz de
//! nó com NaN ou infinito vira identidade (aviso agregado), e malha ou material referenciado e ausente
//! também vira aviso. Os limites de tamanho são os do [`importador::Opcoes`] padrão, conferidos por
//! `montar`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use importador::candidatas::Triangulo;
use importador::cena::{
    CenaBruta, CodigoDeOcorrencia, Eixo, ErroCena, Formato, Malha, Material, NoBruto, Ocorrencia,
    Textura, inverter_v_dos_uvs,
};
use importador::{Map, Value};
use openskp::InstancedScene;
use openskp::instanced_scene::{InstancedMeshResource, InstancedNode, LocalPrimitive};
use openskp::model::Page;
use openskp::scene::{GltfMaterial, SceneTexture};

use crate::{Erro, conferir_cancelamento};

/// De quantos em quantos itens (nós e malhas) a conversão confere o cancelamento.
const INTERVALO_DE_CANCELAMENTO: usize = 1000;

/// Contadores dos problemas e dos casos especiais, para os avisos agregados.
#[derive(Debug, Default)]
struct Contagens {
    ocultos: u64,
    etiquetas_ocultas: u64,
    curvas: u64,
    malhas_com_veio_herdado: u64,
    descartados_indice: u64,
    descartados_nao_finitos: u64,
    sem_uv_valida: u64,
    verso_usado: u64,
    indices_sobrando: u64,
    matrizes_invalidas: u64,
    malhas_ausentes: u64,
    materiais_ausentes: u64,
}

/// Matriz identidade, em ordem coluna-maior: a troca de uma matriz de nó que não é finita.
const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Cosseno mínimo, em módulo, para dizer que um eixo do UV está alinhado à projeção padrão (~1,1 grau).
const COSSENO_DE_ALINHAMENTO: f64 = 0.9998;

/// Mesma tolerância da OpenSKP para a face horizontal (`UV_VERTICAL_TOLERANCE`).
const TANGENTE_HORIZONTAL: f64 = 1e-3;

/// Conta os itens feitos e confere o cancelamento a cada [`INTERVALO_DE_CANCELAMENTO`].
struct Vigia<'a> {
    cancelar: &'a AtomicBool,
    feitos: usize,
}

impl Vigia<'_> {
    fn tocar(&mut self) -> Result<(), Erro> {
        self.feitos += 1;
        if self.feitos.is_multiple_of(INTERVALO_DE_CANCELAMENTO) {
            conferir_cancelamento(self.cancelar)
        } else {
            Ok(())
        }
    }
}

/// Converte a cena da OpenSKP numa [`CenaBruta`], pronta para [`importador::cena::montar`].
///
/// A cena entra por valor: cada pedaço (malhas, nós, texturas) sai da memória logo depois de convertido,
/// e a cena da OpenSKP não sobrevive à conversão. `versao` é o número da versão do arquivo (ex.: `21.0.1`),
/// se o cabeçalho traz um; vai para o gerador. Confere `cancelar` a cada mil nós e malhas: se a leitura
/// foi abandonada, devolve [`Erro::Cancelado`].
pub(crate) fn cena_bruta(
    cena: InstancedScene,
    versao: Option<&str>,
    cancelar: &AtomicBool,
) -> Result<CenaBruta, Erro> {
    // As páginas e os limites são poucos: são lidos antes de a cena ser desfeita.
    let extras = extras_da_cena(&cena);
    let InstancedScene {
        bounds: _,
        scene_hierarchy,
        mesh_resources,
        gltf_materials,
        textures,
        layer_hidden,
        curve_resources,
        unread_root_entities,
        pages: _,
    } = cena;
    let mut vigia = Vigia {
        cancelar,
        feitos: 0,
    };
    let mut contagens = Contagens {
        curvas: curve_resources
            .iter()
            .map(|recurso| recurso.curves.len() as u64)
            .sum(),
        ..Contagens::default()
    };
    drop(curve_resources);
    let texturas_total = textures.len();

    let mut malhas = Vec::with_capacity(mesh_resources.len());
    let mut indice_da_malha: HashMap<String, usize> = HashMap::new();
    for (indice, recurso) in mesh_resources.into_iter().enumerate() {
        vigia.tocar()?;
        indice_da_malha.insert(recurso.id.clone(), indice);
        malhas.push(malha_de(
            recurso,
            &gltf_materials,
            texturas_total,
            &mut contagens,
        ));
    }

    let mut ocorrencias = Vec::new();
    let nos = nos_de(
        scene_hierarchy,
        &layer_hidden,
        &indice_da_malha,
        &mut vigia,
        &mut contagens,
        &mut ocorrencias,
    )?;
    drop(indice_da_malha);
    drop(layer_hidden);

    let materiais: Vec<Material> = gltf_materials
        .iter()
        .map(|material| material_de(material, texturas_total))
        .collect();
    drop(gltf_materials);
    let texturas = textures.into_iter().map(textura_de).collect();
    // O SketchUp põe a origem da textura embaixo (`v` cresce para cima); a cena usa a do glTF.
    inverter_v_dos_uvs(&mut malhas);

    if contagens.descartados_nao_finitos > 0 {
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::VerticeNaoFinito,
            no: None,
            quantidade: contagens.descartados_nao_finitos,
            dados: None,
        });
    }
    if contagens.descartados_indice > 0 {
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::IndiceForaDoIntervalo,
            no: None,
            quantidade: contagens.descartados_indice,
            dados: None,
        });
    }
    if contagens.sem_uv_valida > 0 {
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::UvNaoFinita,
            no: None,
            quantidade: contagens.sem_uv_valida,
            dados: None,
        });
    }
    for (i, m) in materiais.iter().enumerate() {
        if m.opacidade < 0.99 {
            ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::TransparenciaNoMaterial,
                no: None,
                quantidade: 1,
                dados: Some(importador::Value::Object(
                    [
                        ("material".to_string(), importador::Value::from(i as u64)),
                        (
                            "opacidade".to_string(),
                            importador::Value::from(m.opacidade),
                        ),
                    ]
                    .into_iter()
                    .collect(),
                )),
            });
        }
    }
    let avisos = avisos_de(&contagens, unread_root_entities);
    Ok(CenaBruta {
        formato: Formato::Skp,
        nos,
        raizes: vec![0],
        malhas,
        materiais,
        texturas,
        // A OpenSKP entrega metros, com Y para cima (ver o módulo).
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos,
        ocorrencias,
        gerador: versao.map(|v| format!("SketchUp (versão {v})")),
        extras: Some(extras),
    })
}

/// Traduz o erro de [`importador::cena::montar`] para o erro do leitor.
pub(crate) fn erro_da_montagem(erro: ErroCena) -> Erro {
    match erro {
        ErroCena::Cancelado => Erro::Cancelado,
        outro => Erro::Conversao {
            detalhe: outro.to_string(),
        },
    }
}

/// Uma malha por recurso da OpenSKP: frente nos triângulos, verso e veio nos extras. O recurso entra por
/// valor: cada primitiva sai ao fim da sua volta, e o id e a chave da variante vão para os extras sem cópia.
fn malha_de(
    recurso: InstancedMeshResource,
    materiais: &[GltfMaterial],
    texturas: usize,
    contagens: &mut Contagens,
) -> Malha {
    let herdado = material_herdado(&recurso.variant_key);
    let com_material_herdado = herdado.is_some();
    let mut triangulos = Vec::new();
    // Os triângulos de verso com pintura, para o verso pintado (ver `aplicar_verso_pintado`).
    let mut costas = Vec::new();
    let mut verso = Vec::new();
    let mut veio_nao_confiavel = false;

    for primitiva in recurso.primitives {
        let material = materiais.get(primitiva.material_index);
        if material.is_none() {
            contagens.materiais_ausentes += 1;
        }
        let com_textura = material.is_some_and(|m| {
            m.pbr_metallic_roughness
                .base_color_texture
                .is_some_and(|i| i < texturas)
        });
        // Primitiva herdada: a chave do recurso tem material herdado e o da primitiva tem o mesmo nome.
        let herdada =
            com_textura && herdado.is_some_and(|resto| material.is_some_and(|m| herda(m, resto)));
        let indice_material =
            (primitiva.material_index < materiais.len()).then_some(primitiva.material_index);

        let pintado_no_verso = !sem_pintura(indice_material, materiais);
        let partes = triangulos_da_primitiva(
            &primitiva,
            indice_material,
            com_textura,
            herdada,
            pintado_no_verso,
            contagens,
        );
        veio_nao_confiavel |= partes.sem_veio_herdado;
        triangulos.extend(partes.frente);
        costas.extend(partes.costas);
        if partes.verso > 0 {
            verso.push(objeto(vec![
                ("material", opcional_indice(indice_material)),
                ("triangulos", Value::from(partes.verso)),
                ("unpainted_back", Value::Bool(primitiva.unpainted_back)),
            ]));
        }
    }
    aplicar_verso_pintado(&mut triangulos, &costas, materiais, contagens);
    triangulos.shrink_to_fit();

    if veio_nao_confiavel {
        contagens.malhas_com_veio_herdado += 1;
    }
    Malha {
        nome: opcional_texto_de(recurso.definition_name),
        triangulos,
        extras: Some(objeto(vec![(
            "skp",
            objeto(vec![
                ("id", texto_de(recurso.id)),
                ("variant_key", texto_de(recurso.variant_key)),
                (
                    "definition_id",
                    recurso
                        .definition_id
                        .map_or(Value::Null, |d| Value::String(d.to_string())),
                ),
                ("material_herdado", Value::Bool(com_material_herdado)),
                ("veio_nao_confiavel", Value::Bool(veio_nao_confiavel)),
                ("verso", Value::Array(verso)),
            ]),
        )])),
    }
}

/// O que sai de uma primitiva: os triângulos de frente, a contagem dos de verso (os válidos), os
/// triângulos de verso com pintura (só se `pintado_no_verso`, para o verso pintado) e se algum triângulo
/// herdado saiu sem UV.
struct PartesDaPrimitiva {
    frente: Vec<Triangulo>,
    verso: u64,
    costas: Vec<Triangulo>,
    sem_veio_herdado: bool,
}

/// Os triângulos de frente de uma primitiva, a contagem dos de verso e os de verso com pintura. Triângulos
/// com índice fora do intervalo ou coordenada não finita são descartados e contados.
///
/// Com `com_textura`, o UV vem da OpenSKP. Numa primitiva `herdada`, o UV que é a projeção padrão
/// permanece no triângulo (para a vista 3D desenhar a textura), mas com `uv_para_veio = false` (sem
/// deduzir veio); o UV posto pelo usuário fica com `uv_para_veio = true` (ver [`uv_e_padrao`]).
fn triangulos_da_primitiva(
    primitiva: &LocalPrimitive,
    material: Option<usize>,
    com_textura: bool,
    herdada: bool,
    pintado_no_verso: bool,
    contagens: &mut Contagens,
) -> PartesDaPrimitiva {
    let indices = &primitiva.indices;
    let total = indices.len() / 3;
    contagens.indices_sobrando += (indices.len() % 3) as u64;

    // Marca os triângulos que são cópia do verso (índice de triângulo, não de índice).
    let mut em_verso = vec![false; total];
    for &triangulo in &primitiva.back_triangles {
        if let Some(marca) = em_verso.get_mut(triangulo as usize) {
            *marca = true;
        }
    }

    let vertices = primitiva.positions.len() / 3;
    let mut frente = Vec::with_capacity(total);
    let mut costas = Vec::new();
    let mut verso = 0u64;
    let mut sem_veio_herdado = false;
    for t in 0..total {
        let ids = [
            indices[3 * t] as usize,
            indices[3 * t + 1] as usize,
            indices[3 * t + 2] as usize,
        ];
        if ids.iter().any(|&v| v >= vertices) {
            contagens.descartados_indice += 1;
            continue;
        }
        let posicoes = ids.map(|v| {
            [
                f64::from(primitiva.positions[3 * v]),
                f64::from(primitiva.positions[3 * v + 1]),
                f64::from(primitiva.positions[3 * v + 2]),
            ]
        });
        if posicoes.iter().flatten().any(|x| !x.is_finite()) {
            contagens.descartados_nao_finitos += 1;
            continue;
        }
        if em_verso[t] {
            verso += 1;
            if pintado_no_verso {
                let (uvs, uv_para_veio) = if com_textura {
                    match uvs_do_triangulo(primitiva, ids) {
                        Some(uvs) => (Some(uvs), !herdada || !uv_e_padrao(&posicoes, &uvs)),
                        None => (None, false),
                    }
                } else {
                    (None, false)
                };
                costas.push(Triangulo {
                    posicoes,
                    uvs,
                    uv_para_veio,
                    material,
                });
            }
            continue;
        }
        let (uvs, uv_para_veio) = if !com_textura {
            (None, false)
        } else if herdada {
            match uvs_do_triangulo(primitiva, ids) {
                Some(uvs) => {
                    let veio = !uv_e_padrao(&posicoes, &uvs);
                    if !veio {
                        sem_veio_herdado = true;
                    }
                    (Some(uvs), veio)
                }
                None => {
                    sem_veio_herdado = true;
                    (None, false)
                }
            }
        } else {
            let uvs = uvs_do_triangulo(primitiva, ids);
            if uvs.is_none() {
                contagens.sem_uv_valida += 1;
            }
            (uvs, uvs.is_some())
        };
        frente.push(Triangulo {
            posicoes,
            uvs,
            uv_para_veio,
            material,
        });
    }
    PartesDaPrimitiva {
        frente,
        verso,
        costas,
        sem_veio_herdado,
    }
}

/// Se o material (pelo índice) não tem pintura: sem material, material ausente, ou sem nome e sem
/// textura (é o que a OpenSKP põe no lado sem pintura de uma face).
fn sem_pintura(material: Option<usize>, materiais: &[GltfMaterial]) -> bool {
    match material.and_then(|i| materiais.get(i)) {
        None => true,
        Some(m) => m.name.is_empty() && m.pbr_metallic_roughness.base_color_texture.is_none(),
    }
}

/// Coordenada quantizada (micrômetros, a OpenSKP guarda em metros): duas cópias do mesmo vértice dão a
/// mesma chave.
fn chave_do_ponto(p: [f64; 3]) -> [i64; 3] {
    p.map(|x| (x * 1e6).round() as i64)
}

/// Chave de um triângulo com as três posições em ordem: vale para qualquer ordem dos vértices.
fn chave_do_triangulo(posicoes: &[[f64; 3]; 3]) -> [[i64; 3]; 3] {
    let mut chaves = posicoes.map(chave_do_ponto);
    chaves.sort_unstable();
    chaves
}

/// Verso pintado com a frente sem pintura (achado I4): o triângulo de frente sem pintura que tem um gêmeo
/// de verso (mesmas três posições, em qualquer ordem) com pintura leva o material e o UV do gêmeo. Cada
/// vértice da frente pega o UV do vértice de verso na mesma posição. Conta em `verso_usado`.
fn aplicar_verso_pintado(
    frente: &mut [Triangulo],
    costas: &[Triangulo],
    materiais: &[GltfMaterial],
    contagens: &mut Contagens,
) {
    if costas.is_empty() {
        return;
    }
    let mut gemeos: HashMap<[[i64; 3]; 3], usize> = HashMap::new();
    for (i, costa) in costas.iter().enumerate() {
        gemeos
            .entry(chave_do_triangulo(&costa.posicoes))
            .or_insert(i);
    }
    for triangulo in frente.iter_mut() {
        if !sem_pintura(triangulo.material, materiais) {
            continue;
        }
        let Some(&i) = gemeos.get(&chave_do_triangulo(&triangulo.posicoes)) else {
            continue;
        };
        let gemeo = &costas[i];
        let chaves_do_verso = gemeo.posicoes.map(chave_do_ponto);
        triangulo.uvs = gemeo.uvs.and_then(|uvs_do_verso| {
            let mut saida = [[0.0; 2]; 3];
            for (k, p) in triangulo.posicoes.iter().enumerate() {
                let j = chaves_do_verso
                    .iter()
                    .position(|c| *c == chave_do_ponto(*p))?;
                saida[k] = uvs_do_verso[j];
            }
            Some(saida)
        });
        triangulo.uv_para_veio = gemeo.uv_para_veio && triangulo.uvs.is_some();
        triangulo.material = gemeo.material;
        contagens.verso_usado += 1;
    }
}

/// Se o UV do triângulo é o da projeção padrão da OpenSKP, para a normal do próprio triângulo.
///
/// Compara U e V com os eixos da projeção (|cos| ≥ [`COSSENO_DE_ALINHAMENTO`]). Sem como decidir (área
/// nula no espaço ou na UV, ou U ou V sem direção) diz que **é** a padrão: na dúvida, não se deduz veio.
fn uv_e_padrao(posicoes: &[[f64; 3]; 3], uvs: &[[f64; 2]; 3]) -> bool {
    // Espaço do SketchUp (Z para cima), onde a OpenSKP faz a projeção. A primitiva guarda (x, z, -y)
    // em metros, Y para cima; daí (x, y, z) -> (x, -z, y).
    let p = posicoes.map(|[x, y, z]| [x, -z, y]);
    let Some(normal) = normaliza(produto_vetorial(subtrai(p[1], p[0]), subtrai(p[2], p[0]))) else {
        return true;
    };
    let (xr, yr) = base_da_projecao_padrao(normal);
    let gradiente_u = gradiente(&p, [uvs[0][0], uvs[1][0], uvs[2][0]]).and_then(normaliza);
    let gradiente_v = gradiente(&p, [uvs[0][1], uvs[1][1], uvs[2][1]]).and_then(normaliza);
    match (gradiente_u, gradiente_v) {
        (Some(u), Some(v)) => {
            produto_escalar(u, xr).abs() >= COSSENO_DE_ALINHAMENTO
                && produto_escalar(v, yr).abs() >= COSSENO_DE_ALINHAMENTO
        }
        _ => true,
    }
}

/// Base (xr, yr) da projeção padrão da OpenSKP para a normal unitária `n` (`face_uv_basis` do
/// `face_groups.rs`): U cresce ao longo de `xr`, V ao longo de `yr`. Horizontal: `(±X, Y)`.
fn base_da_projecao_padrao(n: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let (cx, cy) = (-n[1], n[0]);
    let clen = (cx * cx + cy * cy).sqrt();
    if clen < TANGENTE_HORIZONTAL {
        let xr = if n[2] >= 0.0 {
            [1.0, 0.0, 0.0]
        } else {
            [-1.0, 0.0, 0.0]
        };
        return (xr, [0.0, 1.0, 0.0]);
    }
    let xr = [cx / clen, cy / clen, 0.0];
    let yr = [
        n[1] * xr[2] - n[2] * xr[1],
        n[2] * xr[0] - n[0] * xr[2],
        n[0] * xr[1] - n[1] * xr[0],
    ];
    (xr, yr)
}

/// Gradiente, no espaço 3D, da grandeza com valor `t` em cada vértice do triângulo: o vetor no plano do
/// triângulo em que ela cresce. `None` se o triângulo não tem área ou se `t` não muda.
fn gradiente(p: &[[f64; 3]; 3], t: [f64; 3]) -> Option<[f64; 3]> {
    let (e1, e2) = (subtrai(p[1], p[0]), subtrai(p[2], p[0]));
    let (a, b, c) = (
        produto_escalar(e1, e1),
        produto_escalar(e2, e2),
        produto_escalar(e1, e2),
    );
    let det = a * b - c * c;
    // Área nula (ou quase: as arestas são colineares). As posições já são finitas; NaN, se aparecesse,
    // cairia em `normaliza`.
    if det <= 1e-12 * a * b {
        return None;
    }
    // g = α·e1 + β·e2, com g·e1 = t1 - t0 e g·e2 = t2 - t0 (sistema de Gram 2x2).
    let (d1, d2) = (t[1] - t[0], t[2] - t[0]);
    let alfa = (d1 * b - d2 * c) / det;
    let beta = (d2 * a - d1 * c) / det;
    Some([
        alfa * e1[0] + beta * e2[0],
        alfa * e1[1] + beta * e2[1],
        alfa * e1[2] + beta * e2[2],
    ])
}

fn subtrai(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn produto_escalar(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn produto_vetorial(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// O vetor unitário na mesma direção; `None` se o comprimento é zero ou não é finito.
fn normaliza(v: [f64; 3]) -> Option<[f64; 3]> {
    let comprimento = produto_escalar(v, v).sqrt();
    (comprimento.is_finite() && comprimento > 0.0)
        .then(|| [v[0] / comprimento, v[1] / comprimento, v[2] / comprimento])
}

/// As coordenadas de textura dos três vértices, se todas existem e são finitas.
fn uvs_do_triangulo(primitiva: &LocalPrimitive, ids: [usize; 3]) -> Option<[[f64; 2]; 3]> {
    let mut saida = [[0.0; 2]; 3];
    for (k, &v) in ids.iter().enumerate() {
        let u = *primitiva.uvs.get(2 * v)?;
        let w = *primitiva.uvs.get(2 * v + 1)?;
        if !u.is_finite() || !w.is_finite() {
            return None;
        }
        saida[k] = [f64::from(u), f64::from(w)];
    }
    Some(saida)
}

/// Os nós em pré-ordem, com filhos na ordem do arquivo. A raiz é o índice 0. Os nós entram por valor: cada
/// um sai da pilha uma vez, e os textos e os mapas são movidos para os extras. Os filhos saem do nó com
/// `std::mem::take` antes da conversão, e entram na pilha em ordem reversa.
fn nos_de(
    raiz: InstancedNode,
    layer_hidden: &BTreeMap<String, bool>,
    indice_da_malha: &HashMap<String, usize>,
    vigia: &mut Vigia<'_>,
    contagens: &mut Contagens,
    ocorrencias: &mut Vec<Ocorrencia>,
) -> Result<Vec<NoBruto>, Erro> {
    let mut nos: Vec<NoBruto> = Vec::new();
    // Pilha LIFO: os filhos entram em ordem reversa, para sair na ordem do arquivo. Cada item leva a
    // visibilidade efetiva do pai, que o filho herda (pré-ordem).
    let mut pilha: Vec<(InstancedNode, Option<usize>, bool)> = vec![(raiz, None, true)];
    while let Some((mut no, pai, visivel_do_pai)) = pilha.pop() {
        vigia.tocar()?;
        let indice = nos.len();
        if let Some(pai) = pai {
            nos[pai].filhos.push(indice);
        }
        let filhos = std::mem::take(&mut no.children);
        let (no_bruto, visivel) = no_bruto(
            no,
            indice,
            indice_da_malha,
            layer_hidden,
            visivel_do_pai,
            contagens,
            ocorrencias,
        );
        nos.push(no_bruto);
        for filho in filhos.into_iter().rev() {
            pilha.push((filho, Some(indice), visivel));
        }
    }
    Ok(nos)
}

/// O nó bruto e a visibilidade efetiva dele (`visivel_do_pai` e nem ele nem a etiqueta ocultos).
fn no_bruto(
    no: InstancedNode,
    indice_no: usize,
    indice_da_malha: &HashMap<String, usize>,
    layer_hidden: &BTreeMap<String, bool>,
    visivel_do_pai: bool,
    contagens: &mut Contagens,
    ocorrencias: &mut Vec<Ocorrencia>,
) -> (NoBruto, bool) {
    let etiqueta_oculta = layer_hidden.get(&no.layer).copied();
    if no.hidden == Some(true) {
        contagens.ocultos += 1;
    }
    if etiqueta_oculta == Some(true) {
        contagens.etiquetas_ocultas += 1;
    }
    let visivel = visivel_do_pai && no.hidden != Some(true) && etiqueta_oculta != Some(true);
    let malha = match no.mesh_resource_id.as_deref() {
        None => None,
        Some(id) => {
            let achada = indice_da_malha.get(id).copied();
            if achada.is_none() {
                contagens.malhas_ausentes += 1;
            }
            achada
        }
    };
    if !visivel {
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::NoOculto,
            no: Some(indice_no),
            quantidade: 1,
            dados: None,
        });
    }
    // Matriz não finita (arquivo estragado): o nó entra como identidade, sem malha visível,
    // e gera ocorrência `MatrizNaoFinita`.
    let (matriz_local, malha) = if no.matrix.iter().all(|x| x.is_finite()) {
        (no.matrix, malha)
    } else {
        contagens.matrizes_invalidas += 1;
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::MatrizNaoFinita,
            no: Some(indice_no),
            quantidade: 1,
            dados: None,
        });
        (IDENTIDADE, None)
    };
    // O nome já vem resolvido pela OpenSKP: quando `name_is_generated`, não há nome real da
    // definição a usar (ela também não é real), então o nome gerado é o que fica.
    let bruto = NoBruto {
        nome: opcional_texto_de(no.name),
        filhos: Vec::new(),
        matriz_local,
        malha,
        extras: Some(objeto(vec![(
            "skp",
            objeto(vec![
                ("definicao", texto_de(no.definition_name)),
                ("nome_gerado", Value::Bool(no.name_is_generated)),
                ("etiqueta", texto_de(no.layer)),
                ("etiqueta_oculta", opcional_bool(etiqueta_oculta)),
                ("oculto", opcional_bool(no.hidden)),
                ("visivel", Value::Bool(visivel)),
                ("guid", texto_de(no.guid)),
                ("posicao_mm", vetor(no.position_mm)),
                ("atributos_dinamicos", mapa_movido(no.properties)),
                (
                    "dicionarios",
                    Value::Object(
                        no.attribute_dictionaries
                            .into_iter()
                            .map(|(nome, dicionario)| (nome, mapa_movido(dicionario)))
                            .collect(),
                    ),
                ),
            ]),
        )])),
    };
    (bruto, visivel)
}

fn material_de(material: &GltfMaterial, texturas: usize) -> Material {
    let pbr = &material.pbr_metallic_roughness;
    let [r, g, b, a] = pbr.base_color_factor;
    let opacidade = if a.is_finite() {
        a.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Material {
        nome: opcional_texto(&material.name),
        cor_base: [cor_srgb(r), cor_srgb(g), cor_srgb(b), opacidade],
        textura_cor_base: pbr.base_color_texture.filter(|&i| i < texturas),
        opacidade,
        vidro: false,
        extras: Some(objeto(vec![(
            "skp",
            objeto(vec![
                ("colorizado", Value::Bool(material.colorized)),
                (
                    "cor_media_textura",
                    material.texture_avg_color.map_or(Value::Null, |c| {
                        Value::Array(c.iter().map(|&x| Value::from(u64::from(x))).collect())
                    }),
                ),
                ("dupla_face", Value::Bool(material.double_sided)),
            ]),
        )])),
    }
}

/// A textura da OpenSKP: o nome do arquivo e a imagem embutida (os bytes do .skp, PNG ou JPEG;
/// quem confere o formato e o tamanho é a montagem).
fn textura_de(textura: SceneTexture) -> Textura {
    // `Arc::from` copia os bytes; a textura original sai logo depois, uma por vez.
    let nome = opcional_texto_de(textura.filename);
    Textura {
        arquivo: nome.clone(),
        nome,
        bytes: (!textura.data.is_empty()).then(|| Arc::from(textura.data)),
    }
}

/// Extras da cena: páginas salvas, limites e entidades da raiz que não foram lidas.
///
/// Unidades e eixos: as páginas (câmeras) ficam como o arquivo as guarda, em polegadas e com Z para
/// cima (`altura_paralela_polegadas` também em polegadas; `campo_de_visao_graus` em graus). Os limites
/// (`limites`) são os da cena colocada: metros, com Y para cima, como as matrizes dos nós. A posição
/// `posicao_mm` de cada nó (em `extras.skp`) está nos eixos do SketchUp, Z para cima.
fn extras_da_cena(cena: &InstancedScene) -> Value {
    let paginas = cena.pages.iter().map(pagina_de).collect();
    let limites = cena.bounds.map_or(Value::Null, |b| {
        objeto(vec![
            ("minimo", vetor(b.min)),
            ("maximo", vetor(b.max)),
            ("tamanho", vetor(b.size)),
            ("centro", vetor(b.center)),
        ])
    });
    objeto(vec![(
        "skp",
        objeto(vec![
            ("paginas", Value::Array(paginas)),
            ("limites", limites),
            (
                "entidades_raiz_nao_lidas",
                Value::from(cena.unread_root_entities as u64),
            ),
        ]),
    )])
}

fn pagina_de(pagina: &Page) -> Value {
    objeto(vec![
        ("nome", texto(&pagina.name)),
        ("olho", pagina.eye.map_or(Value::Null, vetor)),
        ("alvo", pagina.target.map_or(Value::Null, vetor)),
        ("cima", pagina.up.map_or(Value::Null, vetor)),
        ("campo_de_visao_graus", Value::from(pagina.fov)),
        ("paralela", Value::Bool(pagina.parallel)),
        (
            "altura_paralela_polegadas",
            Value::from(pagina.ortho_height),
        ),
        (
            "camadas_ocultas",
            Value::Array(pagina.hidden_layers.iter().map(|s| texto(s)).collect()),
        ),
        ("selecionada", Value::Bool(pagina.selected)),
    ])
}

/// Os avisos agregados, em português. `montar` corta em 100.
fn avisos_de(contagens: &Contagens, entidades_nao_lidas: usize) -> Vec<String> {
    let mut avisos = Vec::new();
    if contagens.ocultos > 0 {
        avisos.push(format!(
            "{} instância(s) oculta(s) no arquivo entraram na cena, marcadas em extras.skp.oculto.",
            contagens.ocultos
        ));
    }
    if contagens.etiquetas_ocultas > 0 {
        avisos.push(format!(
            "{} instância(s) em etiqueta(s) oculta(s) entraram na cena, marcadas em \
             extras.skp.etiqueta_oculta.",
            contagens.etiquetas_ocultas
        ));
    }
    if contagens.curvas > 0 {
        avisos.push(format!(
            "{} trecho(s) de curva solta (arestas sem face) ficaram fora da cena.",
            contagens.curvas
        ));
    }
    if contagens.malhas_com_veio_herdado > 0 {
        avisos.push(format!(
            "{} malha(s) com faces de pintura herdada do grupo ou componente: o veio dessas faces \
             não foi deduzido.",
            contagens.malhas_com_veio_herdado
        ));
    }
    if contagens.matrizes_invalidas > 0 {
        avisos.push(format!(
            "{} nó(s) com matriz não finita: a matriz local foi trocada pela identidade.",
            contagens.matrizes_invalidas
        ));
    }
    if contagens.malhas_ausentes > 0 {
        avisos.push(format!(
            "{} referência(s) a malha ausente no arquivo: nó(s) sem geometria.",
            contagens.malhas_ausentes
        ));
    }
    if contagens.materiais_ausentes > 0 {
        avisos.push(format!(
            "{} primitiva(s) com material ausente no arquivo: ficaram sem material.",
            contagens.materiais_ausentes
        ));
    }
    if contagens.descartados_indice > 0 || contagens.descartados_nao_finitos > 0 {
        avisos.push(format!(
            "{} triângulo(s) descartado(s): índice fora do intervalo ou coordenada não finita.",
            contagens.descartados_indice + contagens.descartados_nao_finitos
        ));
    }
    if contagens.sem_uv_valida > 0 {
        avisos.push(format!(
            "{} triângulo(s) com UV ausente ou inválida ficaram sem veio.",
            contagens.sem_uv_valida
        ));
    }
    if contagens.verso_usado > 0 {
        avisos.push(format!(
            "{} triângulo(s) de face invertida pintados só no verso: usado o material do verso.",
            contagens.verso_usado
        ));
    }
    if contagens.indices_sobrando > 0 {
        avisos.push(format!(
            "{} índice(s) que não formam triângulo foram ignorados.",
            contagens.indices_sobrando
        ));
    }
    if entidades_nao_lidas > 0 {
        avisos.push(format!(
            "Arquivo clássico lido em parte: {entidades_nao_lidas} entidade(s) da raiz não foram lidas."
        ));
    }
    avisos
}

/// Parte do material herdado, a partir da chave do recurso (`{definição}|{cor}|{nome}...`).
/// `None` quando o recurso não tem material herdado (a chave só tem duas partes).
fn material_herdado(chave: &str) -> Option<&str> {
    let mut partes = chave.splitn(3, '|');
    partes.next()?;
    partes.next()?;
    partes.next()
}

/// Se a primitiva com `material` é herdada: `resto` (a parte herdada da chave) é o nome dela, seguido,
/// na ordem, dos sufixos que a OpenSKP grava para o material herdado (`extras` da chave em
/// `instanced_scene_build.rs`, `resource_key`):
///
/// - `|alfa`, quando a transparência não é 1 (`base_color_factor[3]`);
/// - `:colorized:N`, quando o material é colorizado;
/// - `:tex:...`, quando há textura (o resto do sufixo não é conferido).
///
/// Cada sufixo é conferido por inteiro, então um material `Mad` não casa com o herdado `Mad:eira`.
fn herda(material: &GltfMaterial, resto: &str) -> bool {
    let Some(mut sufixo) = resto.strip_prefix(material.name.as_str()) else {
        return false;
    };
    if material.pbr_metallic_roughness.base_color_factor[3] != 1.0 {
        let Some(depois) = sufixo.strip_prefix('|') else {
            return false;
        };
        sufixo = depois.find(':').map_or("", |i| &depois[i..]);
    } else if sufixo.starts_with('|') {
        return false;
    }
    if material.colorized {
        let Some(depois) = sufixo.strip_prefix(":colorized:") else {
            return false;
        };
        sufixo = depois.find(':').map_or("", |i| &depois[i..]);
    } else if sufixo.starts_with(":colorized:") {
        return false;
    }
    if material.pbr_metallic_roughness.base_color_texture.is_some() {
        sufixo.starts_with(":tex:")
    } else {
        sufixo.is_empty()
    }
}

/// Cor sRGB (0 a 1), como a OpenSKP entrega e como a cena guarda. Valor não finito vira branco.
fn cor_srgb(c: f64) -> f64 {
    if c.is_finite() {
        c.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn texto(s: &str) -> Value {
    Value::String(s.to_string())
}

fn texto_de(s: String) -> Value {
    Value::String(s)
}

fn opcional_texto(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

fn opcional_texto_de(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

fn opcional_bool(valor: Option<bool>) -> Value {
    valor.map_or(Value::Null, Value::Bool)
}

fn opcional_indice(indice: Option<usize>) -> Value {
    indice.map_or(Value::Null, |i| Value::from(i as u64))
}

fn vetor(v: [f64; 3]) -> Value {
    Value::Array(v.iter().map(|&x| Value::from(x)).collect())
}

fn mapa_movido(mapa: BTreeMap<String, String>) -> Value {
    Value::Object(mapa.into_iter().map(|(k, v)| (k, texto_de(v))).collect())
}

fn objeto(pares: Vec<(&str, Value)>) -> Value {
    Value::Object(
        pares
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect::<Map<String, Value>>(),
    )
}

#[cfg(test)]
mod testes {
    use std::sync::atomic::AtomicBool;

    use openskp::instanced_scene::{
        InstancedCurveResource, InstancedMeshResource, InstancedNode, LocalCurve, LocalPrimitive,
    };
    use openskp::scene::{GltfMaterial, SceneTexture};

    use super::*;
    use crate::Erro;

    fn material(nome: &str, textura: Option<usize>) -> GltfMaterial {
        let mut material = GltfMaterial {
            name: nome.into(),
            ..GltfMaterial::default()
        };
        material.pbr_metallic_roughness.base_color_factor = [0.5, 0.5, 0.5, 1.0];
        material.pbr_metallic_roughness.base_color_texture = textura;
        material
    }

    /// Dois triângulos (um quadrado de 1 m no plano XY) com material `material`.
    fn quadrado(material: usize, uvs: bool) -> LocalPrimitive {
        LocalPrimitive {
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0],
            uvs: if uvs {
                vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]
            } else {
                Vec::new()
            },
            indices: vec![0, 1, 2, 0, 2, 3],
            material_index: material,
            ..LocalPrimitive::default()
        }
    }

    fn recurso(id: &str, chave: &str, primitivas: Vec<LocalPrimitive>) -> InstancedMeshResource {
        InstancedMeshResource {
            id: id.into(),
            definition_name: "Caixa".into(),
            variant_key: chave.into(),
            primitives: primitivas,
            ..InstancedMeshResource::default()
        }
    }

    fn no(nome: &str, malha: Option<&str>, filhos: Vec<InstancedNode>) -> InstancedNode {
        InstancedNode {
            name: nome.into(),
            mesh_resource_id: malha.map(str::to_string),
            children: filhos,
            ..InstancedNode::default()
        }
    }

    fn cena_com(
        malhas: Vec<InstancedMeshResource>,
        materiais: Vec<GltfMaterial>,
        raiz: InstancedNode,
    ) -> InstancedScene {
        InstancedScene {
            scene_hierarchy: raiz,
            mesh_resources: malhas,
            gltf_materials: materiais,
            ..InstancedScene::default()
        }
    }

    fn converter(cena: &InstancedScene) -> importador::Cena {
        let cancelar = AtomicBool::new(false);
        let bruta =
            cena_bruta(cena.clone(), Some("21.0.1"), &cancelar).expect("a conversão termina");
        importador::cena::montar(bruta, &importador::Opcoes::default()).expect("a cena monta")
    }

    fn extras_skp(valor: &Option<Value>) -> &Value {
        &valor.as_ref().expect("há extras")["skp"]
    }

    #[test]
    fn copias_de_componente_partilham_a_malha() {
        let cena = cena_com(
            vec![recurso("mesh_0", "ROOT|1,2,3", vec![quadrado(0, false)])],
            vec![material("Liso", None)],
            no(
                "ROOT",
                None,
                vec![
                    no("a", Some("mesh_0"), vec![]),
                    no("b", Some("mesh_0"), vec![]),
                ],
            ),
        );
        let importada = converter(&cena);
        assert_eq!(
            importada.malhas.len(),
            1,
            "uma malha por recurso, não por instância"
        );
        assert_eq!(importada.malhas[0].triangulos.len(), 2);
        assert_eq!(importada.nos.len(), 3);
        let com_malha: Vec<_> = importada.nos.iter().filter_map(|n| n.malha).collect();
        assert_eq!(com_malha, vec![0, 0]);
        assert_eq!(importada.nos[0].nome.as_deref(), Some("ROOT"));
        assert!(importada.nos[0].pai.is_none());
    }

    #[test]
    fn unidades_eixo_e_gerador() {
        let cena = cena_com(Vec::new(), Vec::new(), no("ROOT", None, vec![]));
        let importada = converter(&cena);
        assert_eq!(importada.mm_por_unidade, 1000.0);
        assert!(importada.unidade_informada);
        assert_eq!(importada.eixo_para_cima, importador::cena::Eixo::Y);
        assert_eq!(importada.formato, importador::cena::Formato::Skp);
        assert_eq!(
            importada.gerador.as_deref(),
            Some("SketchUp (versão 21.0.1)")
        );
    }

    #[test]
    fn matriz_e_relativa_ao_pai() {
        let mut pai = no("pai", None, vec![]);
        pai.matrix[12] = 2.0;
        let mut filho = no("filho", None, vec![]);
        filho.matrix[12] = 1.0;
        pai.children.push(filho);
        let cena = cena_com(Vec::new(), Vec::new(), no("ROOT", None, vec![pai]));
        let importada = converter(&cena);
        let achado = |nome: &str| {
            importada
                .nos
                .iter()
                .find(|n| n.nome.as_deref() == Some(nome))
                .expect("nó")
        };
        assert_eq!(achado("pai").matriz_global[12], 2.0);
        // A matriz do filho é a dele relativa ao pai: 1 m dentro de um pai deslocado 2 m.
        assert_eq!(achado("filho").matriz_global[12], 3.0);
        assert_eq!(achado("filho").matriz_local[12], 1.0);
    }

    #[test]
    fn nomes_etiquetas_ocultos_e_atributos_vao_para_os_extras() {
        let mut painel = no("Painel 1", Some("mesh_0"), vec![]);
        painel.definition_name = "Caixa".into();
        painel.layer = "Acabamento".into();
        painel.guid = "{abc}".into();
        painel.hidden = Some(true);
        painel.position_mm = [1.0, 2.0, 3.0];
        painel.properties.insert("Comprimento".into(), "600".into());
        painel.attribute_dictionaries.insert(
            "SU".into(),
            [("x".to_string(), "y".to_string())].into_iter().collect(),
        );
        let mut cena = cena_com(
            vec![recurso("mesh_0", "ROOT|1,2,3", vec![quadrado(0, false)])],
            vec![material("Liso", None)],
            no("ROOT", None, vec![painel]),
        );
        cena.layer_hidden.insert("Acabamento".into(), true);

        let importada = converter(&cena);
        // Oculto entra na cena, marcado.
        let no_painel = importada
            .nos
            .iter()
            .find(|n| n.nome.as_deref() == Some("Painel 1"))
            .expect("o oculto entra na cena");
        assert_eq!(no_painel.malha, Some(0));
        let skp = extras_skp(&no_painel.extras);
        assert_eq!(skp["definicao"], "Caixa");
        assert_eq!(skp["etiqueta"], "Acabamento");
        assert_eq!(skp["etiqueta_oculta"], true);
        assert_eq!(skp["oculto"], true);
        assert_eq!(
            skp["visivel"], false,
            "oculto e na etiqueta oculta: não é visível"
        );
        assert_eq!(skp["guid"], "{abc}");
        assert_eq!(skp["posicao_mm"][1], 2.0);
        assert_eq!(skp["atributos_dinamicos"]["Comprimento"], "600");
        assert_eq!(skp["dicionarios"]["SU"]["x"], "y");
        assert_eq!(skp["nome_gerado"], false);
        // Aviso agregado com a contagem.
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.contains("1 instância(s) oculta(s)")),
            "{:?}",
            importada.avisos
        );
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.contains("1 instância(s) em etiqueta(s) oculta(s)")),
            "{:?}",
            importada.avisos
        );
    }

    #[test]
    fn verso_fica_fora_da_frente_e_vai_para_os_extras() {
        let mut primitiva = quadrado(0, false);
        // O segundo triângulo é a cópia do verso de uma face.
        primitiva.back_triangles = vec![1];
        let cena = cena_com(
            vec![recurso("mesh_0", "ROOT|1,2,3", vec![primitiva])],
            vec![material("Liso", None)],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        let importada = converter(&cena);
        assert_eq!(importada.malhas[0].triangulos.len(), 1, "só a frente");
        let verso = &extras_skp(&importada.malhas[0].extras)["verso"];
        assert_eq!(verso[0]["material"], 0);
        assert_eq!(verso[0]["triangulos"], 1);
    }

    #[test]
    fn material_herdado_tira_o_uv_e_marca_o_veio() {
        // Material com textura herdado do grupo: a chave tem a terceira parte, com o nome e o `:tex:` (como a OpenSKP grava).
        let madeira = material("Madeira", Some(0));
        let outro = material("Outro", Some(0));
        let mut cena = cena_com(
            vec![
                recurso(
                    "mesh_0",
                    "ROOT|1,2,3|Madeira:tex:carvalho:1x1:-",
                    vec![quadrado(0, true)],
                ),
                recurso("mesh_1", "ROOT|1,2,3", vec![quadrado(0, true)]),
                recurso(
                    "mesh_2",
                    "ROOT|1,2,3|Madeira:tex:carvalho:1x1:-",
                    vec![quadrado(1, true)],
                ),
            ],
            vec![madeira, outro],
            no(
                "ROOT",
                None,
                vec![
                    no("herdado", Some("mesh_0"), vec![]),
                    no("proprio", Some("mesh_1"), vec![]),
                    no("herdado_com_proprio", Some("mesh_2"), vec![]),
                ],
            ),
        );
        cena.textures.push(SceneTexture {
            filename: "carvalho.png".into(),
            ..SceneTexture::default()
        });
        let importada = converter(&cena);
        // mesh_0: herdado com textura: mantém UV para a vista 3D, sem UV para veio, marcado.
        assert!(
            importada.malhas[0]
                .triangulos
                .iter()
                .all(|t| t.uvs.is_some() && !t.uv_para_veio)
        );
        assert_eq!(
            extras_skp(&importada.malhas[0].extras)["veio_nao_confiavel"],
            true
        );
        // mesh_1: material próprio (sem herança): UV mantido com veio e sem marca.
        assert!(
            importada.malhas[1]
                .triangulos
                .iter()
                .all(|t| t.uvs.is_some() && t.uv_para_veio)
        );
        assert_eq!(
            extras_skp(&importada.malhas[1].extras)["veio_nao_confiavel"],
            false
        );
        // mesh_2: herdado "Madeira", mas a primitiva tem o material próprio "Outro": UV mantido.
        assert!(
            importada.malhas[2]
                .triangulos
                .iter()
                .all(|t| t.uvs.is_some())
        );
        assert_eq!(
            extras_skp(&importada.malhas[2].extras)["veio_nao_confiavel"],
            false
        );
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.contains("1 malha(s) com faces de pintura herdada")),
            "{:?}",
            importada.avisos
        );
        assert_eq!(importada.materiais[0].textura_cor_base, Some(0));
        assert_eq!(importada.texturas[0].nome.as_deref(), Some("carvalho.png"));
    }

    #[test]
    fn indice_fora_do_intervalo_e_nan_nao_derrubam() {
        let mut primitiva = quadrado(0, false);
        // Vértice 3 com NaN: os triângulos que o usam saem.
        primitiva.positions[9] = f32::NAN;
        // Índices: um triângulo bom, um com NaN, um fora do intervalo, e 2 índices sobrando.
        primitiva.indices = vec![0, 1, 2, 0, 2, 3, 0, 1, 99, 0, 1];
        let cena = cena_com(
            vec![recurso("mesh_0", "ROOT|1,2,3", vec![primitiva])],
            vec![material("Liso", None)],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        let importada = converter(&cena);
        assert_eq!(
            importada.malhas[0].triangulos.len(),
            1,
            "só o triângulo bom"
        );
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.contains("2 triângulo(s) descartado(s)")),
            "{:?}",
            importada.avisos
        );
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.contains("2 índice(s) que não formam triângulo")),
            "{:?}",
            importada.avisos
        );
    }

    #[test]
    fn material_leva_a_cor_srgb_sem_converter() {
        let cena = cena_com(
            Vec::new(),
            vec![material("Cinza", None)],
            no("ROOT", None, vec![]),
        );
        let importada = converter(&cena);
        // sRGB 0,5 fica 0,5 (a cena é sRGB em todos os formatos; quem mostra multiplica por 255).
        assert!((importada.materiais[0].cor_base[0] - 0.5).abs() < 1e-12);
        assert_eq!(importada.materiais[0].cor_base[3], 1.0);
        assert_eq!(importada.materiais[0].nome.as_deref(), Some("Cinza"));
    }

    #[test]
    fn curvas_soltas_e_entidades_nao_lidas_viram_aviso() {
        let mut cena = cena_com(Vec::new(), Vec::new(), no("ROOT", None, vec![]));
        cena.curve_resources.push(InstancedCurveResource {
            id: "curve_0".into(),
            curves: vec![LocalCurve::default(), LocalCurve::default()],
            ..InstancedCurveResource::default()
        });
        cena.unread_root_entities = 3;
        let importada = converter(&cena);
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.contains("2 trecho(s) de curva solta")),
            "{:?}",
            importada.avisos
        );
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.contains("Arquivo clássico lido em parte: 3 entidade(s)")),
            "{:?}",
            importada.avisos
        );
    }

    /// Material `nome` com ou sem textura, com a transparência (`alfa`) e a colorização dadas.
    fn material_completo(nome: &str, textura: bool, alfa: f64, colorido: bool) -> GltfMaterial {
        let mut m = material(nome, textura.then_some(0));
        m.pbr_metallic_roughness.base_color_factor[3] = alfa;
        m.colorized = colorido;
        m
    }

    #[test]
    fn herda_confere_o_sufixo_token_a_token() {
        let liso = material("Mad", None);
        assert!(herda(&liso, "Mad"));
        // Nome com `:` não é prefixo de outro: "Mad:eira" não é o material "Mad".
        assert!(!herda(&liso, "Mad:eira"));
        assert!(!herda(&liso, "Madeira"));
        // Alfa: o `|alfa` só aparece quando a transparência não é 1.
        let transparente = material_completo("Mad", false, 0.5, false);
        assert!(herda(&transparente, "Mad|0.5"));
        assert!(!herda(&transparente, "Mad"));
        assert!(!herda(&liso, "Mad|0.5"));
        // Textura: `:tex:` tem de estar, e o resto do sufixo não é conferido.
        let com_textura = material("Mad", Some(0));
        assert!(herda(&com_textura, "Mad:tex:abc:1x1:-"));
        assert!(!herda(&com_textura, "Mad"));
        assert!(!herda(&liso, "Mad:tex:abc:1x1:-"));
        // Colorização só conta com `:colorized:N` no lugar certo.
        let colorido = material_completo("Mad", true, 1.0, true);
        assert!(herda(&colorido, "Mad:colorized:1:tex:abc:1x1:-"));
        assert!(!herda(&colorido, "Mad:tex:abc:1x1:-"));
        assert!(!herda(&com_textura, "Mad:colorized:1:tex:abc:1x1:-"));
    }

    /// Dois triângulos horizontais na mesma primitiva, ambos com textura e material herdado de mesmo
    /// nome: o 0 com o UV da projeção padrão (U = X, V = Y no SketchUp) e o 1 girado 90°.
    fn primitiva_com_padrao_e_girado() -> LocalPrimitive {
        LocalPrimitive {
            // Posições como a OpenSKP guarda (metros, Y para cima). No SketchUp, (x, y, z) vira (x, -z, y),
            // e os triângulos ficam no plano z = 0 do SketchUp, com normal +Z.
            positions: vec![
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0,
                -1.0, // triângulo 0: (0,0), (1,0), (1,1)
                2.0, 0.0, 0.0, 3.0, 0.0, 0.0, 3.0, 0.0,
                -1.0, // triângulo 1: (2,0), (3,0), (3,1)
            ],
            uvs: vec![
                0.0, 0.0, 1.0, 0.0, 1.0, 1.0, // 0: padrão (U = x, V = y)
                0.0, 2.0, 0.0, 3.0, 1.0, 3.0, // 1: girado (U = y, V = x)
            ],
            indices: vec![0, 1, 2, 3, 4, 5],
            material_index: 0,
            ..LocalPrimitive::default()
        }
    }

    #[test]
    fn herdada_tira_o_uv_padrao_e_mantem_o_girado_na_mesma_primitiva() {
        let mut cena = cena_com(
            vec![recurso(
                "mesh_0",
                "ROOT|1,2,3|Madeira:tex:carvalho:1x1:-",
                vec![primitiva_com_padrao_e_girado()],
            )],
            vec![material("Madeira", Some(0))],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        cena.textures.push(SceneTexture {
            filename: "carvalho.png".into(),
            ..SceneTexture::default()
        });
        let importada = converter(&cena);
        let triangulos = &importada.malhas[0].triangulos;
        assert_eq!(triangulos.len(), 2);
        assert!(
            triangulos[0].uvs.is_some() && !triangulos[0].uv_para_veio,
            "o padrão herdado mantém UV para desenho, mas sem veio"
        );
        assert!(
            triangulos[1].uvs.is_some() && triangulos[1].uv_para_veio,
            "o UV girado pelo usuário fica com veio"
        );
        assert_eq!(
            extras_skp(&importada.malhas[0].extras)["veio_nao_confiavel"],
            true,
            "o triângulo 0 herdado saiu sem UV"
        );
    }

    #[test]
    fn herdada_so_com_uv_girado_mantem_tudo_e_nao_marca() {
        let mut primitiva = primitiva_com_padrao_e_girado();
        primitiva.indices = vec![3, 4, 5];
        let mut cena = cena_com(
            vec![recurso(
                "mesh_0",
                "ROOT|1,2,3|Madeira:tex:carvalho:1x1:-",
                vec![primitiva],
            )],
            vec![material("Madeira", Some(0))],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        cena.textures.push(SceneTexture::default());
        let importada = converter(&cena);
        let triangulos = &importada.malhas[0].triangulos;
        assert_eq!(triangulos.len(), 1);
        assert!(triangulos[0].uvs.is_some());
        assert_eq!(
            extras_skp(&importada.malhas[0].extras)["veio_nao_confiavel"],
            false
        );
    }

    #[test]
    fn a_imagem_embutida_da_textura_vira_os_bytes_da_textura() {
        let primitiva = quadrado(0, true);
        let mut cena = cena_com(
            vec![recurso(
                "mesh_0",
                "ROOT|1,2,3|Madeira:tex:carvalho:1x1:-",
                vec![primitiva],
            )],
            vec![material("Madeira", Some(0))],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        let png = b"\x89PNG\r\n\x1a\nimagem".to_vec();
        cena.textures.push(SceneTexture {
            data: png.clone(),
            mime_type: "image/png".to_string(),
            filename: "carvalho.png".to_string(),
        });
        let importada = converter(&cena);
        assert_eq!(
            importada.texturas[0].arquivo.as_deref(),
            Some("carvalho.png")
        );
        assert_eq!(importada.texturas[0].bytes.as_deref(), Some(&png[..]));
        // Sem imagem embutida, a textura fica sem bytes.
        cena.textures[0].data.clear();
        let sem = converter(&cena);
        assert!(sem.texturas[0].bytes.is_none());
    }

    #[test]
    fn uv_e_padrao_confere_horizontal_vertical_e_dupla_duvida() {
        // Vertical: os pontos (0,0,0), (1,0,0), (1,0,1) do SketchUp, dados em coordenadas da OpenSKP
        // (x, y, z), ficam no plano y = 0 do SketchUp, com normal -Y. A projeção padrão é U = X, V = Z.
        let vertical = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
        assert!(uv_e_padrao(
            &vertical,
            &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]
        ));
        // Girado: U = Z, V = X.
        assert!(!uv_e_padrao(
            &vertical,
            &[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]
        ));
        // Triângulo sem área no espaço: sem como decidir, diz que é o padrão (sai).
        let colinear = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        assert!(uv_e_padrao(
            &colinear,
            &[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]
        ));
        // UV sem variação em V: a direção de V não existe, também sai.
        assert!(uv_e_padrao(
            &vertical,
            &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.0]]
        ));
    }

    #[test]
    fn matriz_nao_finita_vira_identidade_com_aviso() {
        let mut pai = no("pai", None, vec![]);
        pai.matrix[12] = f64::NAN;
        let cena = cena_com(Vec::new(), Vec::new(), no("ROOT", None, vec![pai]));
        let importada = converter(&cena);
        let no_pai = importada
            .nos
            .iter()
            .find(|n| n.nome.as_deref() == Some("pai"))
            .expect("o nó entra na cena");
        assert_eq!(no_pai.matriz_local[12], 0.0, "trocada pela identidade");
        assert_eq!(no_pai.matriz_local[0], 1.0);
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.contains("1 nó(s) com matriz não finita")),
            "{:?}",
            importada.avisos
        );
    }

    #[test]
    fn malha_e_material_ausentes_viram_aviso() {
        // Material 5 não existe; o nó "b" aponta para uma malha que não está no arquivo.
        let cena = cena_com(
            vec![recurso("mesh_0", "ROOT|1,2,3", vec![quadrado(5, false)])],
            vec![material("Liso", None)],
            no(
                "ROOT",
                None,
                vec![
                    no("a", Some("mesh_0"), vec![]),
                    no("b", Some("mesh_inexistente"), vec![]),
                ],
            ),
        );
        let importada = converter(&cena);
        assert_eq!(importada.malhas[0].triangulos.len(), 2, "a geometria entra");
        assert!(
            importada.malhas[0]
                .triangulos
                .iter()
                .all(|t| t.material.is_none())
        );
        let avisos = &importada.avisos;
        assert!(
            avisos
                .iter()
                .any(|a| a.contains("1 referência(s) a malha ausente")),
            "{avisos:?}"
        );
        assert!(
            avisos
                .iter()
                .any(|a| a.contains("1 primitiva(s) com material ausente")),
            "{avisos:?}"
        );
    }

    #[test]
    fn visivel_efetivo_herda_do_ancestral_oculto() {
        let filho = no("filho", None, vec![]);
        let mut pai = no("pai", None, vec![filho]);
        pai.hidden = Some(true);
        let cena = cena_com(Vec::new(), Vec::new(), no("ROOT", None, vec![pai]));
        let importada = converter(&cena);
        let visivel = |nome: &str| {
            let no = importada
                .nos
                .iter()
                .find(|n| n.nome.as_deref() == Some(nome))
                .expect("nó");
            extras_skp(&no.extras)["visivel"].clone()
        };
        assert_eq!(visivel("ROOT"), true);
        assert_eq!(visivel("pai"), false);
        // O filho não está oculto por conta própria (`oculto` é null), mas o pai está.
        assert_eq!(visivel("filho"), false);
    }

    #[test]
    fn cancelamento_no_meio_da_conversao_para() {
        // Mais de mil nós: a conferência a cada mil itens tem de ver o sinal.
        let filhos = (0..1500)
            .map(|i| no(&format!("n{i}"), None, vec![]))
            .collect();
        let cena = cena_com(Vec::new(), Vec::new(), no("ROOT", None, filhos));
        let cancelar = AtomicBool::new(true);
        let erro = cena_bruta(cena.clone(), None, &cancelar).expect_err("deveria cancelar");
        assert_eq!(erro, Erro::Cancelado);
    }

    /// Um triângulo (0,0,0), (1,0,0), (1,1,0) numa primitiva, com `material` e, se `uvs`, UV por vértice.
    fn triangulo_com_uv(
        material: usize,
        posicoes: [[f32; 3]; 3],
        uvs: Option<[[f32; 2]; 3]>,
        verso: bool,
    ) -> LocalPrimitive {
        LocalPrimitive {
            positions: posicoes.iter().flatten().copied().collect(),
            uvs: uvs.map_or_else(Vec::new, |u| u.iter().flatten().copied().collect()),
            indices: vec![0, 1, 2],
            material_index: material,
            back_triangles: if verso { vec![0] } else { Vec::new() },
            ..LocalPrimitive::default()
        }
    }

    #[test]
    fn face_sem_pintura_na_frente_leva_o_material_e_o_uv_do_verso() {
        // Frente sem pintura (nome vazio). O verso é o mesmo triângulo, com os vértices em outra ordem,
        // pintado de "Madeira" com textura e UV próprio. A frente fica com a madeira, e o UV de cada
        // vértice é o do verso na mesma posição.
        let sem = material("", None);
        let madeira = material("Madeira", Some(0));
        let mut cena = cena_com(
            vec![recurso(
                "mesh_0",
                "ROOT|1,2,3",
                vec![
                    triangulo_com_uv(
                        0,
                        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
                        None,
                        false,
                    ),
                    triangulo_com_uv(
                        1,
                        [[1.0, 1.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
                        Some([[0.9, 0.1], [0.2, 0.3], [0.4, 0.5]]),
                        true,
                    ),
                ],
            )],
            vec![sem, madeira],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        cena.textures.push(SceneTexture::default());
        let importada = converter(&cena);
        let frente = &importada.malhas[0].triangulos;
        assert_eq!(frente.len(), 1, "só a frente vai para a malha");
        assert_eq!(frente[0].material, Some(1), "leva a madeira do verso");
        let uvs = frente[0].uvs.expect("leva o UV do verso");
        // (0,0,0) é o vértice 1 do verso; (1,0,0), o 2; (1,1,0), o 0. Com `v` invertido (a origem
        // da textura em cima, como na cena): (0,2; 0,7), (0,4; 0,5), (0,9; 0,9).
        for (k, esperado) in [[0.2, 0.7], [0.4, 0.5], [0.9, 0.9]].iter().enumerate() {
            assert!(
                (uvs[k][0] - esperado[0]).abs() < 1e-6 && (uvs[k][1] - esperado[1]).abs() < 1e-6,
                "vértice {k}: {uvs:?}"
            );
        }
        assert!(
            importada
                .avisos
                .iter()
                .any(|a| a.starts_with("1 triângulo(s) de face invertida pintados só no verso")),
            "avisos: {:?}",
            importada.avisos
        );
        // O verso continua contado nos extras, com o material da primitiva de verso.
        assert_eq!(
            extras_skp(&importada.malhas[0].extras)["verso"][0]["material"],
            1
        );
    }

    #[test]
    fn face_sem_pintura_sem_gemeo_pintado_fica_como_estava() {
        // Só a frente, sem pintura, e um verso também sem pintura: nada a copiar, nenhum aviso.
        let sem = material("", None);
        let cena = cena_com(
            vec![recurso(
                "mesh_0",
                "ROOT|1,2,3",
                vec![triangulo_com_uv(
                    0,
                    [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
                    None,
                    false,
                )],
            )],
            vec![sem],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        let importada = converter(&cena);
        assert_eq!(importada.malhas[0].triangulos[0].material, Some(0));
        assert!(
            !importada
                .avisos
                .iter()
                .any(|a| a.contains("pintados só no verso"))
        );
    }

    #[test]
    fn face_pintada_na_frente_nao_troca_pelo_material_do_verso() {
        // A frente tem pintura própria: o verso pintado de outra cor não a substitui.
        let frente_pintada = material("Pinho", None);
        let verso_pintado = material("Madeira", None);
        let cena = cena_com(
            vec![recurso(
                "mesh_0",
                "ROOT|1,2,3",
                vec![
                    triangulo_com_uv(
                        0,
                        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
                        None,
                        false,
                    ),
                    triangulo_com_uv(
                        1,
                        [[1.0, 1.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
                        None,
                        true,
                    ),
                ],
            )],
            vec![frente_pintada, verso_pintado],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        let importada = converter(&cena);
        assert_eq!(importada.malhas[0].triangulos[0].material, Some(0));
    }

    #[test]
    fn triangulos_saem_sem_folga() {
        // Três primitivas na mesma malha; a do meio tem o triângulo 1 marcado como verso, que não
        // entra na frente. Frente: 2 + 1 + 2 = 5 triângulos.
        let mut meio = quadrado(0, false);
        meio.back_triangles = vec![1];
        let cena = cena_com(
            vec![recurso(
                "mesh_0",
                "ROOT|1,2,3",
                vec![quadrado(0, false), meio, quadrado(0, false)],
            )],
            vec![material("Liso", None)],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        let cancelar = AtomicBool::new(false);
        let bruta = cena_bruta(cena, Some("21.0.1"), &cancelar).expect("a conversão termina");
        assert_eq!(
            bruta.malhas[0].triangulos.len(),
            5,
            "só a frente: 2 + 1 + 2"
        );
        for malha in &bruta.malhas {
            assert_eq!(
                malha.triangulos.capacity(),
                malha.triangulos.len(),
                "sem folga de capacidade"
            );
        }
    }

    #[test]
    fn irmaos_saem_na_ordem_do_arquivo() {
        // Raiz com filhos a, b, c; b tem b1 e b2. A pré-ordem segue a ordem do arquivo.
        let cena = cena_com(
            Vec::new(),
            Vec::new(),
            no(
                "ROOT",
                None,
                vec![
                    no("a", None, vec![]),
                    no(
                        "b",
                        None,
                        vec![no("b1", None, vec![]), no("b2", None, vec![])],
                    ),
                    no("c", None, vec![]),
                ],
            ),
        );
        let cancelar = AtomicBool::new(false);
        let bruta = cena_bruta(cena, Some("21.0.1"), &cancelar).expect("a conversão termina");
        let nomes: Vec<Option<&str>> = bruta.nos.iter().map(|n| n.nome.as_deref()).collect();
        assert_eq!(
            nomes,
            vec![
                Some("ROOT"),
                Some("a"),
                Some("b"),
                Some("b1"),
                Some("b2"),
                Some("c"),
            ]
        );
        let filhos: Vec<Vec<usize>> = bruta.nos.iter().map(|n| n.filhos.clone()).collect();
        assert_eq!(
            filhos,
            vec![vec![1, 2, 5], vec![], vec![3, 4], vec![], vec![], vec![]]
        );
    }

    #[test]
    fn id_de_malha_repetido_vale_o_ultimo() {
        // Dois recursos com o mesmo id: cada um vira malha, e o nó aponta para o último.
        let cena = cena_com(
            vec![
                recurso("mesh_0", "ROOT|1,2,3", vec![quadrado(0, false)]),
                recurso("mesh_0", "ROOT|4,5,6", vec![quadrado(0, false)]),
            ],
            vec![material("Liso", None)],
            no("ROOT", None, vec![no("a", Some("mesh_0"), vec![])]),
        );
        let cancelar = AtomicBool::new(false);
        let bruta = cena_bruta(cena, Some("21.0.1"), &cancelar).expect("a conversão termina");
        assert_eq!(bruta.malhas.len(), 2);
        assert_eq!(bruta.nos[1].nome.as_deref(), Some("a"));
        assert_eq!(bruta.nos[1].malha, Some(1));
    }

    #[test]
    fn nome_e_dicionarios_vazios() {
        // Nome vazio vira None; dicionários vazios saem como objetos vazios, não nulos.
        let cena = cena_com(
            Vec::new(),
            Vec::new(),
            no("ROOT", None, vec![no("", None, vec![])]),
        );
        let cancelar = AtomicBool::new(false);
        let bruta = cena_bruta(cena, Some("21.0.1"), &cancelar).expect("a conversão termina");
        let filho = &bruta.nos[1];
        assert_eq!(filho.nome, None);
        let skp = extras_skp(&filho.extras);
        assert!(
            skp["atributos_dinamicos"]
                .as_object()
                .is_some_and(|m| m.is_empty()),
            "{:?}",
            skp["atributos_dinamicos"]
        );
        assert!(
            skp["dicionarios"].as_object().is_some_and(|m| m.is_empty()),
            "{:?}",
            skp["dicionarios"]
        );
    }
}
