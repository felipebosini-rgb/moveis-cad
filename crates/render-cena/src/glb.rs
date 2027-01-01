//! Escritor de `.glb` (glTF 2.0 binário) para o motor de render externo.
//!
//! Triângulos soltos (posições, índices e, quando a peça tem textura, coordenadas de textura) e
//! um material PBR de metal/rugosidade por peça. Cada [`PecaRender`] vira um nó com uma malha de
//! uma primitiva. As imagens (PNG) não entram no `.glb`: ele só cita o nome delas, e os arquivos
//! ficam na mesma pasta.
//!
//! O JSON e os tamanhos são calculados primeiro; depois o BIN é escrito direto das peças, em
//! blocos pequenos, sem montar o BIN inteiro na memória ([`gravar_glb`]).

use std::io::{self, Write};

use serde_json::{Value, json};

/// Os arquivos PNG de um material. Cada campo é só o nome do arquivo (sem pasta), que fica na
/// mesma pasta do `.glb`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TexturasDoMaterial {
    /// Cor base (sRGB). Multiplica o `cor_linear` do material (que é branco quando há cor).
    pub cor: Option<String>,
    /// Rugosidade no canal G (o metal vem do fator, no canal B vai 255).
    pub rugosidade: Option<String>,
    /// Normal em convenção OpenGL (vermelho para a direita, verde para o topo da imagem).
    pub relevo: Option<String>,
}

/// Material PBR simples. A cor é a **cor base linear** (como no glTF), não sRGB.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialRender {
    pub nome: String,
    /// Cor base RGBA linear, 0..1.
    pub cor_linear: [f32; 4],
    pub rugosidade: f32,
    pub metalico: f32,
    pub texturas: TexturasDoMaterial,
    /// Emissão: cor linear (0 a 1 por canal). Só vale com `intensidade_emissao` > 0.
    pub emissao: [f32; 3],
    /// Luminância da emissão em cd/m² (0 = não emite).
    pub intensidade_emissao: f32,
    /// Transmissão do vidro (0 = opaco). Vai para `KHR_materials_transmission`.
    pub transmissao: f32,
}

impl MaterialRender {
    /// Material a partir de uma cor sRGB de 8 bits (a cor que a vista 3D usa), sem textura.
    pub fn de_srgb(nome: impl Into<String>, cor: [u8; 4], rugosidade: f32, metalico: f32) -> Self {
        let linear = |c: u8| {
            let s = f32::from(c) / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        Self {
            nome: nome.into(),
            cor_linear: [
                linear(cor[0]),
                linear(cor[1]),
                linear(cor[2]),
                f32::from(cor[3]) / 255.0,
            ],
            rugosidade,
            metalico,
            texturas: TexturasDoMaterial::default(),
            emissao: [0.0; 3],
            intensidade_emissao: 0.0,
            transmissao: 0.0,
        }
    }
}

/// Uma peça: triângulos no espaço glTF (metros, Y para cima) com um material.
#[derive(Clone, Debug, PartialEq)]
pub struct PecaRender {
    pub nome: String,
    pub material: MaterialRender,
    /// Triângulos (três cantos de três coordenadas cada), no sentido anti-horário visto de fora.
    pub triangulos: Vec<[[f32; 3]; 3]>,
    /// Coordenadas de textura de cada canto de cada triângulo: vazio (sem textura), ou um por
    /// triângulo. Convenção do glTF: `v = 0` é a linha de cima da imagem.
    pub uvs: Vec<[[f32; 2]; 3]>,
    /// Peça que não bloqueia luz (a lâmpada dentro do globo): `extras.sem_sombra` no nó.
    pub sem_sombra: bool,
    /// Peça que só aparece para a câmera e o reflexo (o teto da foto 360°): `extras.so_para_a_camera`.
    pub so_para_a_camera: bool,
}

/// Quantos triângulos por bloco ao escrever o BIN (o bloco é o pedaço que sai de uma vez).
const TRIANGULOS_POR_BLOCO: usize = 4096;

/// Índice da imagem `nome` na lista de imagens do arquivo; entra na lista na primeira vez.
fn indice_da_imagem(imagens: &mut Vec<String>, nome: &str) -> usize {
    match imagens.iter().position(|n| n == nome) {
        Some(i) => i,
        None => {
            imagens.push(nome.to_string());
            imagens.len() - 1
        }
    }
}

/// O JSON de um material. Cada textura usada entra na lista de imagens (uma vez só por nome).
fn material_json(m: &MaterialRender, imagens: &mut Vec<String>) -> Value {
    let mut pbr = json!({
        "baseColorFactor": m.cor_linear,
        "metallicFactor": m.metalico,
        "roughnessFactor": m.rugosidade,
    });
    if let Some(nome) = &m.texturas.cor {
        pbr["baseColorTexture"] = json!({ "index": indice_da_imagem(imagens, nome) });
    }
    if let Some(nome) = &m.texturas.rugosidade {
        pbr["metallicRoughnessTexture"] = json!({ "index": indice_da_imagem(imagens, nome) });
    }
    let mut material = json!({
        "name": m.nome,
        "pbrMetallicRoughness": pbr,
        "doubleSided": true,
    });
    // Emissão só quando emite (intensidade > 0): fator de cor e força em cd/m².
    if m.intensidade_emissao > 0.0 {
        material["emissiveFactor"] = json!(m.emissao);
        material["extensions"]["KHR_materials_emissive_strength"] =
            json!({ "emissiveStrength": m.intensidade_emissao });
    }
    // Vidro: transmissão (o Cycles faz o resto, ver o README).
    if m.transmissao > 0.0 {
        material["extensions"]["KHR_materials_transmission"] =
            json!({ "transmissionFactor": m.transmissao });
    }
    if let Some(nome) = &m.texturas.relevo {
        material["normalTexture"] = json!({ "index": indice_da_imagem(imagens, nome) });
    }
    material
}

/// O cabeçalho que o `.glb` precisa antes do BIN: o JSON (já com o alinhamento de 4 bytes) e o
/// tamanho do BIN. Feito numa passada pelas peças; o BIN sai depois, direto delas.
struct Plano {
    json: Vec<u8>,
    bin_len: usize,
}

fn u32_do(n: usize) -> io::Result<u32> {
    u32::try_from(n).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "o .glb passa de 4 GiB, limite do formato",
        )
    })
}

impl Plano {
    /// Confere a peça, monta o JSON e conta os bytes do BIN (posições, UVs e índices).
    ///
    /// # Panics
    ///
    /// Se uma peça tem `uvs` mas não um por triângulo.
    fn de(pecas: &[PecaRender]) -> io::Result<Self> {
        let mut bin_len = 0usize;
        let mut vistas: Vec<Value> = Vec::new();
        let mut acessores: Vec<Value> = Vec::new();
        let mut materiais: Vec<Value> = Vec::new();
        let mut malhas: Vec<Value> = Vec::new();
        let mut nos: Vec<Value> = Vec::new();
        let mut usados: Vec<(&MaterialRender, usize)> = Vec::new();
        let mut imagens: Vec<String> = Vec::new();

        for peca in pecas.iter().filter(|p| !p.triangulos.is_empty()) {
            let indice_material = match usados.iter().find(|(m, _)| **m == peca.material) {
                Some((_, i)) => *i,
                None => {
                    let i = materiais.len();
                    materiais.push(material_json(&peca.material, &mut imagens));
                    usados.push((&peca.material, i));
                    i
                }
            };

            // Vértices soltos (três por triângulo): o sombreado é por face.
            let n_vertices = peca.triangulos.len() * 3;
            let (mut minimo, mut maximo) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for p in peca.triangulos.iter().flatten() {
                for (k, v) in p.iter().enumerate() {
                    minimo[k] = minimo[k].min(*v);
                    maximo[k] = maximo[k].max(*v);
                }
            }
            let inicio_posicoes = bin_len;
            bin_len += n_vertices * 12;
            let vista_posicoes = vistas.len();
            vistas.push(json!({
                "buffer": 0, "byteOffset": inicio_posicoes,
                "byteLength": n_vertices * 12, "target": 34962,
            }));
            let acessor_posicoes = acessores.len();
            acessores.push(json!({
                "bufferView": vista_posicoes, "componentType": 5126, "count": n_vertices,
                "type": "VEC3", "min": minimo, "max": maximo,
            }));

            let acessor_uvs = if peca.uvs.is_empty() {
                None
            } else {
                assert_eq!(
                    peca.uvs.len(),
                    peca.triangulos.len(),
                    "uma coordenada de textura por triângulo"
                );
                let inicio_uvs = bin_len;
                bin_len += n_vertices * 8;
                let vista_uvs = vistas.len();
                vistas.push(json!({
                    "buffer": 0, "byteOffset": inicio_uvs,
                    "byteLength": n_vertices * 8, "target": 34962,
                }));
                acessores.push(json!({
                    "bufferView": vista_uvs, "componentType": 5126, "count": n_vertices,
                    "type": "VEC2",
                }));
                Some(acessores.len() - 1)
            };

            let inicio_indices = bin_len;
            bin_len += n_vertices * 4;
            let vista_indices = vistas.len();
            vistas.push(json!({
                "buffer": 0, "byteOffset": inicio_indices,
                "byteLength": n_vertices * 4, "target": 34963,
            }));
            let acessor_indices = acessores.len();
            acessores.push(json!({
                "bufferView": vista_indices, "componentType": 5125, "count": n_vertices,
                "type": "SCALAR",
            }));

            let mut atributos = json!({ "POSITION": acessor_posicoes });
            if let Some(uvs) = acessor_uvs {
                atributos["TEXCOORD_0"] = json!(uvs);
            }
            let malha = malhas.len();
            malhas.push(json!({
                "name": peca.nome,
                "primitives": [{
                    "attributes": atributos,
                    "indices": acessor_indices,
                    "material": indice_material,
                    "mode": 4,
                }],
            }));
            let mut no = json!({ "name": peca.nome, "mesh": malha });
            let mut extras = json!({});
            if peca.sem_sombra {
                extras["sem_sombra"] = json!(true);
            }
            if peca.so_para_a_camera {
                extras["so_para_a_camera"] = json!(true);
            }
            // Sem nenhum dos dois extras, o nó não tem `extras`.
            if extras.as_object().is_some_and(|o| !o.is_empty()) {
                no["extras"] = extras;
            }
            nos.push(no);
        }

        let n_nos = nos.len();
        let mut raiz = json!({
            "asset": { "version": "2.0", "generator": "axiordos-arq render-cena" },
            "scene": 0,
            "scenes": [{ "nodes": (0..n_nos).collect::<Vec<_>>() }],
            "nodes": nos,
            "meshes": malhas,
            "materials": materiais,
            "accessors": acessores,
            "bufferViews": vistas,
            "buffers": [{ "byteLength": bin_len }],
        });
        let mut usadas = Vec::new();
        if pecas.iter().any(|p| p.material.intensidade_emissao > 0.0) {
            usadas.push("KHR_materials_emissive_strength");
        }
        if pecas.iter().any(|p| p.material.transmissao > 0.0) {
            usadas.push("KHR_materials_transmission");
        }
        if !usadas.is_empty() {
            raiz["extensionsUsed"] = json!(usadas);
        }
        // O glTF proíbe lista vazia: sem nenhuma textura, estas três chaves não existem.
        if !imagens.is_empty() {
            raiz["images"] = imagens.iter().map(|n| json!({ "uri": n })).collect();
            raiz["textures"] = (0..imagens.len())
                .map(|i| json!({ "source": i, "sampler": 0 }))
                .collect();
            raiz["samplers"] = json!([{
                "wrapS": 10497, "wrapT": 10497, "magFilter": 9729, "minFilter": 9987,
            }]);
        }
        let mut json = serde_json::to_vec(&raiz).expect("o JSON do glTF sempre serializa");
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        Ok(Self { json, bin_len })
    }

    /// Tamanho total do arquivo: cabeçalho de 12 bytes, chunk JSON, chunk BIN.
    fn total(&self) -> usize {
        12 + 8 + self.json.len() + 8 + self.bin_len
    }

    /// Escreve o `.glb`: cabeçalho, JSON e o BIN, peça a peça, em blocos.
    fn escrever(&self, pecas: &[PecaRender], destino: &mut impl Write) -> io::Result<()> {
        destino.write_all(b"glTF")?;
        destino.write_all(&2u32.to_le_bytes())?;
        destino.write_all(&u32_do(self.total())?.to_le_bytes())?;
        destino.write_all(&u32_do(self.json.len())?.to_le_bytes())?;
        destino.write_all(b"JSON")?;
        destino.write_all(&self.json)?;
        destino.write_all(&u32_do(self.bin_len)?.to_le_bytes())?;
        destino.write_all(b"BIN\0")?;

        let mut bloco: Vec<u8> = Vec::new();
        for peca in pecas.iter().filter(|p| !p.triangulos.is_empty()) {
            for tris in peca.triangulos.chunks(TRIANGULOS_POR_BLOCO) {
                bloco.clear();
                for p in tris.iter().flatten() {
                    for v in p {
                        bloco.extend_from_slice(&v.to_le_bytes());
                    }
                }
                destino.write_all(&bloco)?;
            }
            if !peca.uvs.is_empty() {
                for uvs in peca.uvs.chunks(TRIANGULOS_POR_BLOCO) {
                    bloco.clear();
                    for uv in uvs.iter().flatten() {
                        bloco.extend_from_slice(&uv[0].to_le_bytes());
                        bloco.extend_from_slice(&uv[1].to_le_bytes());
                    }
                    destino.write_all(&bloco)?;
                }
            }
            let n_vertices = (peca.triangulos.len() * 3) as u32;
            let passo = (TRIANGULOS_POR_BLOCO * 3) as u32;
            let mut inicio = 0u32;
            while inicio < n_vertices {
                let fim = inicio.saturating_add(passo).min(n_vertices);
                bloco.clear();
                for i in inicio..fim {
                    bloco.extend_from_slice(&i.to_le_bytes());
                }
                destino.write_all(&bloco)?;
                inicio = fim;
            }
        }
        Ok(())
    }
}

/// Escreve o `.glb` no `destino`, sem montar o BIN inteiro na memória. Peças sem triângulo são
/// ignoradas. Materiais iguais (mesmo nome e mesmos valores) são aproveitados uma vez só.
///
/// # Erros
///
/// Se o arquivo passar de 4 GiB (limite do formato glTF binário) ou se a gravação falhar.
///
/// # Panics
///
/// Se uma peça tem `uvs` mas não um por triângulo.
pub fn gravar_glb(pecas: &[PecaRender], destino: &mut impl Write) -> io::Result<()> {
    Plano::de(pecas)?.escrever(pecas, destino)
}

/// Monta o `.glb` na memória. Mesmos bytes de [`gravar_glb`].
///
/// # Panics
///
/// Se uma peça tem `uvs` mas não um por triângulo. Se o arquivo passar de 4 GiB (limite do
/// formato glTF binário, que guarda os tamanhos em 32 bits). Uma cena de obra fica ordens de
/// grandeza abaixo disso.
pub fn escrever_glb(pecas: &[PecaRender]) -> Vec<u8> {
    let plano = Plano::de(pecas).expect("o .glb passa de 4 GiB, limite do formato");
    let mut glb = Vec::with_capacity(plano.total());
    plano
        .escrever(pecas, &mut glb)
        .expect("gravar num Vec não falha");
    glb
}
