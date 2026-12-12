//! Conversão da cena lida pelo ufbx para a [`CenaBruta`] (nós, malhas, materiais e
//! texturas) e montagem final com [`montar_acompanhado`].

use super::ErroFbx;
use crate::Acompanhamento;
use crate::candidatas::Triangulo;
use crate::cena::{
    CenaBruta, CodigoDeOcorrencia, Eixo, ErroCena, Formato, Malha, Material, NoBruto, Ocorrencia,
    Opcoes, Textura,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Quantas faces, triângulos e atributos ficaram de fora, para os avisos.
#[derive(Default)]
struct Contagens {
    faces_sem_poligono: usize,
    triangulos_invalidos: usize,
    uvs_invalidos: usize,
    uvs_descartados_por_textura: usize,
    malhas_com_esqueleto: usize,
    malhas_com_morph: usize,
    superficies: usize,
    curvas: usize,
    cameras: usize,
    luzes: usize,
    animacao: bool,
}

/// Lê a cena com o ufbx e a converte, até a [`CenaBruta`] (sem a montagem, que fica com quem
/// chama: os arquivos externos das texturas são lidos na thread de quem chama, porque o
/// `Recursos` não sai dela). `memoria` é o teto de memória da biblioteca.
pub(super) fn ler(
    bytes: &[u8],
    opcoes: &Opcoes,
    memoria: usize,
    acomp: &Acompanhamento,
) -> Result<CenaBruta, ErroFbx> {
    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }
    acomp.etapa("Lendo o arquivo", 0);
    let cancelar = |_: &ufbx::Progress| {
        if acomp.cancelado() {
            ufbx::ProgressResult::Cancel
        } else {
            ufbx::ProgressResult::Continue
        }
    };
    let cena_ufbx = ufbx::load_memory(bytes, opcoes_de_carga(memoria, &cancelar))
        .map_err(|erro| erro_do_ufbx(erro, memoria))?;
    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }
    let cena: &ufbx::Scene = &cena_ufbx;
    let limites = &opcoes.limites;

    let triangulos_lidos = cena
        .meshes
        .iter()
        .fold(0usize, |total, m| total.saturating_add(m.num_triangles));
    if triangulos_lidos > limites.max_triangulos_lidos {
        return Err(ErroFbx::LimiteExcedido {
            limite: "o número de triângulos lidos",
            valor: Some(triangulos_lidos as u64),
            maximo: limites.max_triangulos_lidos as u64,
        });
    }

    let mut avisos: Vec<String> = Vec::new();
    let mut contagens = Contagens::default();
    let (mm_por_unidade, unidade_informada) = unidade(cena, opcoes, &mut avisos);

    let mut texturas = Vec::with_capacity(cena.textures.count);
    let mut mapa_texturas: HashMap<u32, usize> = HashMap::new();
    for textura in &cena.textures {
        let textura: &ufbx::Texture = textura;
        mapa_texturas.insert(textura.element.element_id, texturas.len());
        texturas.push(textura_de(textura));
    }

    let mut materiais = Vec::with_capacity(cena.materials.count);
    let mut mapa_materiais: HashMap<u32, usize> = HashMap::new();
    for material in &cena.materials {
        let material: &ufbx::Material = material;
        mapa_materiais.insert(material.element.element_id, materiais.len());
        materiais.push(material_de(material, &mapa_texturas));
    }

    let mut biblioteca = Malhas::novas(&mapa_materiais, limites.max_triangulos_lidos);
    acomp.etapa("Lendo malhas", cena.meshes.count as u64);
    for (i, malha) in cena.meshes.iter().enumerate() {
        if acomp.cancelado() {
            return Err(ErroCena::Cancelado.into());
        }
        acomp.avancar(i as u64);
        let malha: &ufbx::Mesh = malha;
        if malha.skin_deformers.count > 0 {
            contagens.malhas_com_esqueleto += 1;
        }
        if malha.blend_deformers.count > 0 {
            contagens.malhas_com_morph += 1;
        }
        // A malha canônica usa os materiais da própria malha; as instâncias com materiais
        // diferentes ganham cópias em `Malhas::da_instancia`.
        let materiais: Vec<&ufbx::Material> = malha.materials.iter().map(|m| &**m).collect();
        let nova = malha_de(malha, &materiais, &mapa_materiais, &mut contagens, acomp)?;
        let indice = biblioteca.adicionar(nova)?;
        biblioteca
            .canonicas
            .insert(malha.element.element_id, indice);
    }

    contagens.superficies = cena.nurbs_surfaces.count + cena.procedural_geometries.count;
    contagens.curvas = cena.nurbs_curves.count + cena.line_curves.count;
    contagens.cameras = cena.cameras.count;
    contagens.luzes = cena.lights.count;
    // Só há animação se há curvas: 3ds Max e Maya gravam uma pilha "Take 001" vazia em
    // quase todo arquivo, sem nenhuma animação.
    contagens.animacao = cena.anim_curves.count > 0;
    // Materiais com textura girada, espelhada ou com escala diferente em U e V: o UV deles
    // é descartado (não dá para deduzir o veio), e isso avisa.
    contagens.uvs_descartados_por_textura = cena
        .materials
        .iter()
        .filter(|m| {
            let m: &ufbx::Material = m;
            textura_de_cor(m).is_some_and(|t| !transformacao_preserva_u(t))
        })
        .count();

    let nos = nos_da_cena(cena, &mut biblioteca, limites.max_nos, acomp)?;
    let mut malhas = biblioteca.lista;
    // O FBX põe a origem da textura embaixo; a cena usa a do glTF (em cima).
    crate::cena::inverter_v_dos_uvs(&mut malhas);
    let tem_triangulos = malhas.iter().any(|m| !m.triangulos.is_empty());
    let superficies = contagens.superficies;
    if superficies > 0 && !tem_triangulos {
        return Err(ErroFbx::RecursoNaoSuportado {
            descricao: "superfícies NURBS ou procedurais e nenhuma malha de triângulos; \
                        converta as superfícies em malha no programa de modelagem"
                .to_string(),
        });
    }

    avisos_do_ufbx(cena, &mut avisos);
    avisos_das_contagens(&contagens, tem_triangulos, &mut avisos);

    let mut ocorrencias = Vec::new();
    for (i, m) in materiais.iter().enumerate() {
        if m.opacidade < 0.99 {
            ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::TransparenciaNoMaterial,
                no: None,
                quantidade: 1,
                dados: Some(serde_json::json!({
                    "material": i,
                    "opacidade": m.opacidade,
                })),
            });
        }
    }
    if contagens.triangulos_invalidos > 0 {
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::VerticeNaoFinito,
            no: None,
            quantidade: contagens.triangulos_invalidos as u64,
            dados: None,
        });
    }
    if contagens.uvs_invalidos > 0 {
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::UvNaoFinita,
            no: None,
            quantidade: contagens.uvs_invalidos as u64,
            dados: None,
        });
    }
    if contagens.luzes > 0 {
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::LuzEmbutida,
            no: None,
            quantidade: contagens.luzes as u64,
            dados: None,
        });
    }

    let bruta = CenaBruta {
        formato: Formato::Fbx,
        nos: nos.nos,
        raizes: nos.raizes,
        malhas,
        materiais,
        texturas,
        mm_por_unidade,
        unidade_informada,
        eixo_para_cima: Eixo::Z,
        avisos,
        ocorrencias,
        gerador: gerador_de(cena),
        extras: None,
    };
    Ok(bruta)
}

/// Recusa todo arquivo externo que o ufbx peça. O FBX é lido só dos bytes em memória.
fn recusar_arquivo_externo(_: &str, _: &ufbx::OpenFileInfo) -> Option<ufbx::Stream> {
    None
}

/// As opções de carga do ufbx. O formato é forçado para FBX (um OBJ, por exemplo, não é
/// lido pelo leitor OBJ dele), nenhum arquivo externo é carregado e nenhum é aberto
/// (`open_file_cb` recusa tudo). A memória vale para cada alocador (veja `memoria_da_leitura`).
fn opcoes_de_carga<'a>(
    memoria: usize,
    cancelar: &'a dyn Fn(&ufbx::Progress) -> ufbx::ProgressResult,
) -> ufbx::LoadOpts<'a> {
    ufbx::LoadOpts {
        temp_allocator: ufbx::AllocatorOpts {
            memory_limit: memoria,
            ..Default::default()
        },
        result_allocator: ufbx::AllocatorOpts {
            memory_limit: memoria,
            ..Default::default()
        },
        file_format: ufbx::FileFormat::Fbx,
        load_external_files: false,
        open_file_cb: ufbx::OpenFileCb::Ref(&recusar_arquivo_externo),
        progress_cb: ufbx::ProgressCb::Ref(cancelar),
        progress_interval_hint: 65536,
        geometry_transform_handling: ufbx::GeometryTransformHandling::ModifyGeometry,
        inherit_mode_handling: ufbx::InheritModeHandling::HelperNodes,
        space_conversion: ufbx::SpaceConversion::AdjustTransforms,
        // Arquivo canhoto (eixos com determinante -1): sem um eixo de espelho, o ufbx
        // decompõe a matriz de eixos com escala -1 e o modelo sai de cabeça para baixo
        // (o "para cima" vai para -Z). Com o espelho em X, ele espelha os vértices e a
        // matriz fica própria. Num arquivo destro não muda nada.
        handedness_conversion_axis: ufbx::MirrorAxis::X,
        target_axes: ufbx::axes_right_handed_z_up(),
        ..Default::default()
    }
}

/// Unidade do arquivo: `UnitScaleFactor` (em cm) vira milímetros pela `unit_meters` do
/// ufbx. Sem a propriedade, vale a unidade padrão das opções, com aviso.
fn unidade(cena: &ufbx::Scene, opcoes: &Opcoes, avisos: &mut Vec<String>) -> (f64, bool) {
    let informada = cena
        .settings
        .props
        .props
        .iter()
        .any(|p| &*p.name == "UnitScaleFactor");
    let metros = cena.settings.unit_meters;
    if informada && metros.is_finite() && metros > 0.0 {
        return (metros * 1000.0, true);
    }
    if informada {
        avisos.push(
            "A unidade do FBX (UnitScaleFactor) é inválida; usada a unidade padrão das opções."
                .to_string(),
        );
    } else {
        avisos.push(format!(
            "O arquivo não informa a unidade (UnitScaleFactor); cada unidade foi tomada como \
             {} mm, a unidade padrão das opções. Confira as medidas.",
            opcoes.mm_por_unidade_padrao
        ));
    }
    (opcoes.mm_por_unidade_padrao, false)
}

/// Os nós em pré-ordem a partir da raiz da cena (filhos na ordem do arquivo). A raiz
/// sintética do ufbx não entra: as suas filhas são as raízes.
struct Nos {
    nos: Vec<NoBruto>,
    raizes: Vec<usize>,
}

/// Identidade 4x4 em ordem coluna-maior.
const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// As malhas da cena enquanto são montadas: a canônica de cada malha do arquivo (com os
/// materiais dela) e as cópias para as instâncias com materiais próprios. O material fica
/// na malha (`Triangulo::material`), então uma instância com materiais diferentes precisa
/// de uma cópia; instâncias iguais compartilham a malha.
struct Malhas<'a> {
    lista: Vec<Malha>,
    /// Índice da malha canônica, pelo id do elemento da malha no ufbx.
    canonicas: HashMap<u32, usize>,
    /// Cópias por (malha, ids dos materiais do nó).
    copias: HashMap<(u32, Vec<u32>), usize>,
    mapa_materiais: &'a HashMap<u32, usize>,
    /// Triângulos somados em todas as malhas (as cópias contam de novo).
    triangulos: usize,
    max_triangulos: usize,
}

impl<'a> Malhas<'a> {
    fn novas(mapa_materiais: &'a HashMap<u32, usize>, max_triangulos: usize) -> Self {
        Self {
            lista: Vec::new(),
            canonicas: HashMap::new(),
            copias: HashMap::new(),
            mapa_materiais,
            triangulos: 0,
            max_triangulos,
        }
    }

    /// Guarda uma malha; recusa se os triângulos de todas passarem do limite.
    fn adicionar(&mut self, malha: Malha) -> Result<usize, ErroFbx> {
        self.triangulos = self.triangulos.saturating_add(malha.triangulos.len());
        if self.triangulos > self.max_triangulos {
            return Err(ErroFbx::LimiteExcedido {
                limite: "o número de triângulos lidos",
                valor: Some(self.triangulos as u64),
                maximo: self.max_triangulos as u64,
            });
        }
        self.lista.push(malha);
        Ok(self.lista.len() - 1)
    }

    /// A malha de um nó que usa a malha `malha` com os materiais `materiais_do_no`: a
    /// canônica quando os materiais são os da malha (ou o nó não tem materiais próprios),
    /// senão uma cópia com os materiais do nó (criada uma vez por combinação).
    fn da_instancia(
        &mut self,
        malha: &ufbx::Mesh,
        materiais_do_no: &[&ufbx::Material],
        acomp: &Acompanhamento,
    ) -> Result<usize, ErroFbx> {
        let id = malha.element.element_id;
        let canonica = self.canonicas.get(&id).copied();
        let ids_do_no: Vec<u32> = materiais_do_no
            .iter()
            .map(|m| m.element.element_id)
            .collect();
        let ids_da_malha: Vec<u32> = malha
            .materials
            .iter()
            .map(|m| m.element.element_id)
            .collect();
        let mesmos_materiais = ids_do_no.is_empty() || ids_do_no == ids_da_malha;
        if let (Some(indice), true) = (canonica, mesmos_materiais) {
            return Ok(indice);
        }
        if let Some(indice) = self.copias.get(&(id, ids_do_no.clone())) {
            return Ok(*indice);
        }
        // Os erros de triângulo e UV já foram contados na malha canônica: a cópia não
        // conta de novo.
        let mut ignorados = Contagens::default();
        let copia = malha_de(
            malha,
            materiais_do_no,
            self.mapa_materiais,
            &mut ignorados,
            acomp,
        )?;
        let indice = self.adicionar(copia)?;
        self.copias.insert((id, ids_do_no), indice);
        Ok(indice)
    }
}

/// Os nós em pré-ordem: cada nó do FBX vira um nó com a malha dele. Um modelo com mais de
/// uma geometria (`all_attribs`) ganha um nó filho, com a matriz identidade, para cada
/// geometria a mais; assim nenhuma malha fica sem nó.
fn nos_da_cena(
    cena: &ufbx::Scene,
    malhas: &mut Malhas,
    max_nos: usize,
    acomp: &Acompanhamento,
) -> Result<Nos, ErroFbx> {
    let mut nos: Vec<NoBruto> = Vec::new();
    let mut raizes: Vec<usize> = Vec::new();
    let raiz: &ufbx::Node = &cena.root_node;
    let mut pilha: Vec<(&ufbx::Node, Option<usize>)> =
        raiz.children.iter().rev().map(|f| (&**f, None)).collect();
    while let Some((no, pai)) = pilha.pop() {
        if acomp.cancelado() {
            return Err(ErroCena::Cancelado.into());
        }
        if nos.len() >= max_nos {
            return Err(ErroFbx::LimiteExcedido {
                limite: "o número de nós",
                valor: None,
                maximo: max_nos as u64,
            });
        }
        let mut nome = (!no.element.name.is_empty()).then(|| no.element.name.to_string());
        // Os auxiliares que o ufbx cria (pivô deslocado, escala herdada) vêm sem nome: levam o
        // nome do pai, que é a peça, e não um texto fixo na árvore. Sem pai com nome, ficam
        // sem nome, e a tela usa o da malha.
        if nome.is_none() && (no.is_geometry_transform_helper || no.is_scale_helper) {
            nome = pai.and_then(|p| nos[p].nome.clone());
        }
        // Malhas do nó: a geometria principal (com os materiais do nó), depois as outras.
        let materiais_do_no: Vec<&ufbx::Material> = no.materials.iter().map(|m| &**m).collect();
        let mut indices_de_malhas: Vec<usize> = Vec::new();
        let principal = no.mesh.as_ref().map(|m| m.element.element_id);
        if let Some(m) = no.mesh.as_ref() {
            let m: &ufbx::Mesh = m;
            indices_de_malhas.push(malhas.da_instancia(m, &materiais_do_no, acomp)?);
        }
        for attrib in &no.all_attribs {
            if Some(attrib.element_id) == principal {
                continue;
            }
            // Cada geometria extra usa os materiais do modelo, como a principal (D3).
            if let Some(m) = ufbx::as_mesh(attrib) {
                indices_de_malhas.push(malhas.da_instancia(m, &materiais_do_no, acomp)?);
            }
        }
        let indice = nos.len();
        nos.push(NoBruto {
            nome: nome.clone(),
            filhos: Vec::new(),
            matriz_local: matriz_de(&no.node_to_parent),
            malha: indices_de_malhas.first().copied(),
            extras: None,
        });
        match pai {
            Some(p) => nos[p].filhos.push(indice),
            None => raizes.push(indice),
        }
        for (k, malha) in indices_de_malhas.iter().enumerate().skip(1) {
            if nos.len() >= max_nos {
                return Err(ErroFbx::LimiteExcedido {
                    limite: "o número de nós",
                    valor: None,
                    maximo: max_nos as u64,
                });
            }
            let filho = nos.len();
            nos.push(NoBruto {
                nome: nome.as_ref().map(|n| format!("{n} (geometria {})", k + 1)),
                filhos: Vec::new(),
                matriz_local: IDENTIDADE,
                malha: Some(*malha),
                extras: None,
            });
            nos[indice].filhos.push(filho);
        }
        pilha.extend(no.children.iter().rev().map(|f| (&**f, Some(indice))));
    }
    Ok(Nos { nos, raizes })
}

/// Matriz 4x3 do ufbx (colunas: X, Y, Z e a origem) para 4x4 em ordem coluna-maior.
fn matriz_de(m: &ufbx::Matrix) -> [f64; 16] {
    [
        m.m00, m.m10, m.m20, 0.0, //
        m.m01, m.m11, m.m21, 0.0, //
        m.m02, m.m12, m.m22, 0.0, //
        m.m03, m.m13, m.m23, 1.0,
    ]
}

/// A malha de triângulos do ufbx como [`Malha`]. `materiais` são os materiais locais da
/// malha (os da malha, ou os do nó quando a instância tem materiais próprios): o índice
/// de material de cada face aponta para eles.
fn malha_de(
    malha: &ufbx::Mesh,
    materiais: &[&ufbx::Material],
    mapa_materiais: &HashMap<u32, usize>,
    contagens: &mut Contagens,
    acomp: &Acompanhamento,
) -> Result<Malha, ErroFbx> {
    let nome = (!malha.element.name.is_empty()).then(|| malha.element.name.to_string());
    let vazia = Malha {
        nome: nome.clone(),
        triangulos: Vec::new(),
        extras: None,
    };
    if !malha.vertex_position.exists {
        return Ok(vazia);
    }

    // Por material local da malha: o índice global e o fluxo de UV que o material usa.
    let locais: Vec<(Option<usize>, Option<&ufbx::VertexVec2>)> = materiais
        .iter()
        .map(|m| {
            let m: &ufbx::Material = m;
            let global = mapa_materiais.get(&m.element.element_id).copied();
            let uv = textura_de_cor(m).and_then(|t| fluxo_de_uv(t, malha));
            (global, uv)
        })
        .collect();

    let mut triangulos = Vec::with_capacity(malha.num_triangles);
    let mut buffer: Vec<u32> = Vec::new();
    for (indice_face, face) in malha.faces.iter().enumerate() {
        if indice_face & 4095 == 0 && acomp.cancelado() {
            return Err(ErroCena::Cancelado.into());
        }
        let n = face.num_indices as usize;
        if n < 3 {
            contagens.faces_sem_poligono += 1;
            continue;
        }
        buffer.clear();
        buffer.resize((n - 2) * 3, 0);
        let quantos = ufbx::triangulate_face(&mut buffer, malha, *face) as usize;
        let (material, uv) = if locais.is_empty() {
            (None, None)
        } else {
            let local = malha.face_material.get(indice_face).copied().unwrap_or(0) as usize;
            locais.get(local).copied().unwrap_or((None, None))
        };
        for t in 0..quantos.min(n - 2) {
            let cantos = [buffer[t * 3], buffer[t * 3 + 1], buffer[t * 3 + 2]];
            let posicoes = cantos.map(|c| {
                let v = ufbx::get_vertex_vec3(&malha.vertex_position, c as usize);
                [v.x, v.y, v.z]
            });
            if !posicoes.iter().flatten().all(|v| v.is_finite()) {
                contagens.triangulos_invalidos += 1;
                continue;
            }
            let uvs = uv.and_then(|fluxo| {
                let pares = cantos.map(|c| {
                    let v = ufbx::get_vertex_vec2(fluxo, c as usize);
                    [v.x, v.y]
                });
                if pares.iter().flatten().all(|v| v.is_finite()) {
                    Some(pares)
                } else {
                    contagens.uvs_invalidos += 1;
                    None
                }
            });
            triangulos.push(Triangulo {
                posicoes,
                uvs,
                uv_para_veio: true,
                material,
            });
        }
    }
    Ok(Malha {
        nome,
        triangulos,
        extras: None,
    })
}

/// O mapa da cor base do material (e o fator dele): o PBR, quando tem valor, senão a cor
/// difusa do Phong.
fn mapa_de_cor(material: &ufbx::Material) -> (&ufbx::MaterialMap, &ufbx::MaterialMap) {
    if material.pbr.base_color.has_value {
        (&material.pbr.base_color, &material.pbr.base_factor)
    } else {
        (&material.fbx.diffuse_color, &material.fbx.diffuse_factor)
    }
}

/// A textura de cor base do material (a do PBR, senão a difusa), se estiver habilitada.
fn textura_de_cor(material: &ufbx::Material) -> Option<&ufbx::Texture> {
    [&material.pbr.base_color, &material.fbx.diffuse_color]
        .into_iter()
        .find_map(|mapa| mapa.texture.as_deref().filter(|_| mapa.texture_enabled))
}

/// O fluxo de UV que a textura usa na malha, se a textura não muda a direção de U.
fn fluxo_de_uv<'a>(textura: &ufbx::Texture, malha: &'a ufbx::Mesh) -> Option<&'a ufbx::VertexVec2> {
    if !transformacao_preserva_u(textura) {
        return None;
    }
    let fluxo = if textura.uv_set.is_empty() {
        &malha.vertex_uv
    } else {
        &malha
            .uv_sets
            .iter()
            .find(|s| *s.name == *textura.uv_set)?
            .vertex_uv
    };
    fluxo.exists.then_some(fluxo)
}

/// Falso quando a transformação da textura gira ou espelha U, ou escala U e V de forma
/// diferente (então o veio não pode ser deduzido da direção de U).
fn transformacao_preserva_u(textura: &ufbx::Texture) -> bool {
    if !textura.has_uv_transform {
        return true;
    }
    let t = &textura.uv_transform;
    let sem_rotacao = [t.rotation.x, t.rotation.y, t.rotation.z]
        .iter()
        .all(|v| v.abs() < 1e-9);
    let (su, sv) = (t.scale.x, t.scale.y);
    sem_rotacao && su > 0.0 && sv > 0.0 && (su - sv).abs() < 1e-9
}

/// A opacidade do material (alfa, de 0 a 1). Se o arquivo traz a propriedade `Opacity`, ela
/// vale. Senão, a transparência do FBX é `TransparencyFactor × média de TransparentColor`:
/// a cor transparente é preta por padrão (o lambert do Maya, por exemplo, tem preto com
/// fator 1 e é opaco), então sem a cor o material fica opaco.
fn alfa_do_material(material: &ufbx::Material) -> f64 {
    let opacidade = material
        .element
        .props
        .props
        .iter()
        .find(|p| &*p.name == "Opacity")
        .map(|p| p.value_vec4.x);
    if let Some(opacidade) = opacidade.filter(|o| o.is_finite()) {
        return opacidade.clamp(0.0, 1.0);
    }
    let fator = if material.fbx.transparency_factor.has_value {
        material.fbx.transparency_factor.value_vec4.x
    } else {
        0.0
    };
    let cor = if material.fbx.transparency_color.has_value {
        let c = material.fbx.transparency_color.value_vec4;
        (c.x + c.y + c.z) / 3.0
    } else {
        0.0
    };
    let transparencia = fator * cor;
    if transparencia.is_finite() {
        (1.0 - transparencia).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn material_de(material: &ufbx::Material, mapa_texturas: &HashMap<u32, usize>) -> Material {
    let (mapa, fator) = mapa_de_cor(material);
    let mut cor = [1.0, 1.0, 1.0, 1.0];
    if mapa.has_value {
        let v = mapa.value_vec4;
        let k = if fator.has_value {
            fator.value_vec4.x
        } else {
            1.0
        };
        cor = [v.x * k, v.y * k, v.z * k, 1.0];
    }
    cor[3] = alfa_do_material(material);
    if !cor.iter().all(|c| c.is_finite()) {
        cor = [1.0, 1.0, 1.0, 1.0];
    }
    let opacidade = if cor[3].is_finite() {
        cor[3].clamp(0.0, 1.0)
    } else {
        1.0
    };
    Material {
        nome: (!material.element.name.is_empty()).then(|| material.element.name.to_string()),
        cor_base: cor,
        textura_cor_base: textura_de_cor(material)
            .and_then(|t| mapa_texturas.get(&t.element.element_id).copied()),
        opacidade,
        vidro: false,
        extras: None,
    }
}

/// A textura como o arquivo a escreve: o caminho relativo (ou o nome do arquivo), ou, se o
/// conteúdo vem embutido no FBX, os bytes dele (sem arquivo). Um arquivo externo é lido depois,
/// por `recursos` (veja `fbx.rs`).
fn textura_de(textura: &ufbx::Texture) -> Textura {
    // `has_file` vale também para arquivos externos: só o conteúdo embutido conta aqui.
    let embutido: &[u8] = if !textura.content.is_empty() {
        &textura.content
    } else {
        textura.video.as_deref().map_or(&[][..], |v| &v.content)
    };
    let (arquivo, bytes) = if !embutido.is_empty() {
        (None, Some(Arc::from(embutido)))
    } else if !textura.relative_filename.is_empty() {
        (Some(textura.relative_filename.to_string()), None)
    } else if !textura.filename.is_empty() {
        (Some(textura.filename.to_string()), None)
    } else {
        (None, None)
    };
    Textura {
        nome: (!textura.element.name.is_empty()).then(|| textura.element.name.to_string()),
        arquivo,
        bytes,
    }
}

/// O gerador do arquivo: a aplicação que o gravou (fornecedor, nome e versão, como o
/// arquivo informa); sem ela, o campo `Creator` do cabeçalho.
fn gerador_de(cena: &ufbx::Scene) -> Option<String> {
    let app = &cena.metadata.original_application;
    let partes: Vec<&str> = [app.vendor.trim(), app.name.trim(), app.version.trim()]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    if !partes.is_empty() {
        return Some(partes.join(" "));
    }
    let criador = cena.metadata.creator.trim();
    (!criador.is_empty()).then(|| criador.to_string())
}

/// Avisos que a própria biblioteca deu ao ler (dados fora do padrão corrigidos ou
/// ignorados).
fn avisos_do_ufbx(cena: &ufbx::Scene, avisos: &mut Vec<String>) {
    for aviso in &cena.metadata.warnings {
        let aviso: &ufbx::Warning = aviso;
        let texto = match &aviso.type_ {
            ufbx::WarningType::MissingExternalFile => {
                "Um arquivo externo citado pelo FBX não foi encontrado e foi ignorado."
            }
            ufbx::WarningType::TruncatedArray => {
                "Uma lista de dados do FBX está truncada; a parte que falta foi ignorada."
            }
            ufbx::WarningType::IndexClamped => "Índices fora do intervalo no FBX foram corrigidos.",
            ufbx::WarningType::EmptyFaceRemoved => "Faces vazias do FBX foram removidas.",
            ufbx::WarningType::DuplicateConnection => "Conexões repetidas no FBX foram ignoradas.",
            ufbx::WarningType::MissingGeometryData | ufbx::WarningType::MissingPolygonMapping => {
                "Dados de geometria incompletos no FBX foram ignorados ou corrigidos."
            }
            ufbx::WarningType::BadElementConnectedToRoot => {
                "Um elemento ligado à raiz do arquivo não é um nó e foi ignorado."
            }
            ufbx::WarningType::UnsupportedVersion => {
                "A versão do FBX é incomum; a leitura pode estar incompleta."
            }
            ufbx::WarningType::BadUnicode => {
                "Um texto do FBX tinha caracteres inválidos, que foram corrigidos."
            }
            ufbx::WarningType::DuplicateObjectId => {
                "Um identificador de objeto repetido no FBX foi ignorado."
            }
            ufbx::WarningType::BadVertexWAttribute => {
                "Um atributo de vértice (W) inválido no FBX foi ignorado."
            }
            _ => {
                "O leitor de FBX encontrou um dado fora do padrão, que foi ignorado ou \
                  corrigido."
            }
        };
        if aviso.count > 1 {
            avisos.push(format!("{texto} ({} vezes)", aviso.count));
        } else {
            avisos.push(texto.to_string());
        }
    }
}

fn avisos_das_contagens(contagens: &Contagens, tem_triangulos: bool, avisos: &mut Vec<String>) {
    let mut frase = |n: usize, singular: &str, plural: &str| {
        if n > 0 {
            avisos.push(if n == 1 {
                singular.to_string()
            } else {
                plural.replacen("{}", &n.to_string(), 1)
            });
        }
    };
    frase(
        contagens.faces_sem_poligono,
        "Uma face que não é polígono (linha ou ponto) foi ignorada.",
        "{} faces que não são polígonos (linhas ou pontos) foram ignoradas.",
    );
    frase(
        contagens.triangulos_invalidos,
        "Um triângulo com coordenadas inválidas (infinito ou indefinido) foi ignorado.",
        "{} triângulos com coordenadas inválidas (infinito ou indefinido) foram ignorados.",
    );
    frase(
        contagens.uvs_invalidos,
        "Um triângulo ficou sem UV: as coordenadas de textura dele são inválidas (infinito ou indefinido).",
        "{} triângulos ficaram sem UV: as coordenadas de textura deles são inválidas (infinito ou indefinido).",
    );
    frase(
        contagens.uvs_descartados_por_textura,
        "Um material tem textura com rotação ou escala diferente entre U e V: os UVs dele foram ignorados (o veio não é deduzido).",
        "{} materiais têm textura com rotação ou escala diferente entre U e V: os UVs deles foram ignorados (o veio não é deduzido).",
    );
    frase(
        contagens.malhas_com_esqueleto,
        "Uma malha tem esqueleto (skin); foi lida na pose de repouso, sem animação.",
        "{} malhas têm esqueleto (skin); foram lidas na pose de repouso, sem animação.",
    );
    frase(
        contagens.malhas_com_morph,
        "Uma malha tem blend shapes (morph); foi lida sem eles, na forma de repouso.",
        "{} malhas têm blend shapes (morph); foram lidas sem eles, na forma de repouso.",
    );
    frase(
        contagens.superficies,
        "Uma superfície NURBS ou procedural foi ignorada: só malhas de triângulos são importadas.",
        "{} superfícies NURBS ou procedurais foram ignoradas: só malhas de triângulos são importadas.",
    );
    frase(
        contagens.curvas,
        "Uma curva (NURBS ou de linha) foi ignorada: só malhas de triângulos são importadas.",
        "{} curvas (NURBS ou de linha) foram ignoradas: só malhas de triângulos são importadas.",
    );
    frase(
        contagens.cameras,
        "Uma câmera do FBX foi ignorada.",
        "{} câmeras do FBX foram ignoradas.",
    );
    frase(
        contagens.luzes,
        "Uma luz do FBX foi ignorada.",
        "{} luzes do FBX foram ignoradas.",
    );
    if contagens.animacao {
        avisos.push(
            "O arquivo tem animação, que não é importada: só a pose de repouso foi lida."
                .to_string(),
        );
    }
    if !tem_triangulos && contagens.superficies == 0 {
        avisos.push("O arquivo não tem nenhuma malha de triângulos.".to_string());
    }
}

/// O erro da biblioteca, traduzido. Os detalhes técnicos entram resumidos.
fn erro_do_ufbx(erro: ufbx::Error, memoria: usize) -> ErroFbx {
    traduzir_erro(erro.type_, &erro.description, memoria)
}

/// A tradução do tipo e da descrição de um erro do ufbx (separada para ser testada).
fn traduzir_erro(tipo: ufbx::ErrorType, descricao: &str, memoria: usize) -> ErroFbx {
    let detalhe = {
        let texto = descricao.trim();
        if texto.is_empty() {
            "a biblioteca não deu detalhes".to_string()
        } else {
            texto.chars().take(160).collect::<String>()
        }
    };
    match tipo {
        ufbx::ErrorType::Cancelled => ErroFbx::Cena(ErroCena::Cancelado),
        ufbx::ErrorType::EmptyFile => ErroFbx::ArquivoInvalido {
            motivo: "o arquivo está vazio".to_string(),
        },
        ufbx::ErrorType::UnrecognizedFileFormat | ufbx::ErrorType::FileNotFound => {
            ErroFbx::ArquivoInvalido {
                motivo: format!(
                    "o conteúdo não é um FBX reconhecível (detalhe técnico: {detalhe})"
                ),
            }
        }
        ufbx::ErrorType::OutOfMemory
        | ufbx::ErrorType::MemoryLimit
        | ufbx::ErrorType::AllocationLimit => ErroFbx::LimiteExcedido {
            limite: "a memória da leitura",
            valor: None,
            maximo: memoria as u64,
        },
        // Com o formato forçado para FBX, o conteúdo que não é FBX cai aqui (o ufbx não
        // usa o tipo `UnrecognizedFileFormat` nesse caso).
        ufbx::ErrorType::Unknown if detalhe.contains("Not an FBX file") => {
            ErroFbx::ArquivoInvalido {
                motivo: "o conteúdo não é um FBX (binário ou ASCII)".to_string(),
            }
        }
        ufbx::ErrorType::UnsupportedVersion | ufbx::ErrorType::FeatureDisabled => {
            ErroFbx::RecursoNaoSuportado {
                descricao: format!(
                    "versão ou recurso do FBX não suportado (detalhe técnico: {detalhe})"
                ),
            }
        }
        ufbx::ErrorType::NodeDepthLimit => ErroFbx::Corrompido {
            motivo: "a hierarquia de nós é profunda demais".to_string(),
        },
        ufbx::ErrorType::TruncatedFile => ErroFbx::Corrompido {
            motivo: "o arquivo termina antes do fim esperado".to_string(),
        },
        _ => ErroFbx::Corrompido {
            motivo: format!("não foi possível ler o conteúdo (detalhe técnico: {detalhe})"),
        },
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn aviso_de_uv_conta_triangulos_e_nao_malhas() {
        let contagens = Contagens {
            uvs_invalidos: 3,
            ..Contagens::default()
        };
        let mut avisos = Vec::new();
        avisos_das_contagens(&contagens, true, &mut avisos);
        assert!(
            avisos
                .iter()
                .any(|a| a.starts_with("3 triângulos ficaram sem UV")),
            "{avisos:?}"
        );
    }

    #[test]
    fn erro_da_biblioteca_vira_frase_em_portugues_com_detalhe_tecnico() {
        let texto = traduzir_erro(ufbx::ErrorType::Unknown, "Failed to load", 1 << 20).to_string();
        assert!(texto.contains("detalhe técnico: Failed to load"), "{texto}");
        assert!(
            texto.starts_with("Arquivo .fbx incompleto ou corrompido"),
            "{texto}"
        );

        let erro = traduzir_erro(ufbx::ErrorType::Unknown, "Not an FBX file", 1 << 20);
        assert!(matches!(erro, ErroFbx::ArquivoInvalido { .. }), "{erro:?}");

        let erro = traduzir_erro(ufbx::ErrorType::Cancelled, "cancelled", 1 << 20);
        assert!(
            matches!(erro, ErroFbx::Cena(ErroCena::Cancelado)),
            "{erro:?}"
        );
    }

    #[test]
    fn opcoes_de_carga_nao_abrem_arquivos_externos_e_leem_so_fbx() {
        let continuar = |_: &ufbx::Progress| ufbx::ProgressResult::Continue;
        let carga = opcoes_de_carga(1 << 20, &continuar);
        assert!(!carga.load_external_files);
        assert_eq!(carga.file_format, ufbx::FileFormat::Fbx);
        assert!(matches!(carga.open_file_cb, ufbx::OpenFileCb::Ref(_)));
        assert_eq!(carga.handedness_conversion_axis, ufbx::MirrorAxis::X);
        assert_eq!(carga.temp_allocator.memory_limit, 1 << 20);
        assert_eq!(carga.result_allocator.memory_limit, 1 << 20);
    }
}
