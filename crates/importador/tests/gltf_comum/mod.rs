//! Auxiliares dos testes de `importador::gltf`: montador de arquivos `.glb` pequenos,
//! caixas de teste e leitura do JSON de um `.glb`.

#![allow(dead_code)]

#[allow(unused_imports)]
pub use importador::gltf::{Cena, ErroGltf, Limites, Opcoes, ler_glb};
use serde_json::{Value, json};

pub const COMPONENTE_I8: u32 = 5120;
pub const COMPONENTE_U8: u32 = 5121;
pub const COMPONENTE_I16: u32 = 5122;
pub const COMPONENTE_U16: u32 = 5123;
pub const COMPONENTE_U32: u32 = 5125;
pub const COMPONENTE_F32: u32 = 5126;

/// Monta os bytes de um `.glb` com o JSON dado e, se houver, o bloco BIN.
pub fn montar_glb(json: &Value, bin: Option<&[u8]>) -> Vec<u8> {
    montar_glb_texto(
        &serde_json::to_vec(json).expect("serializar JSON de teste"),
        bin,
    )
}

/// Como [`montar_glb`], mas com o texto do bloco JSON dado (pode ser inválido).
pub fn montar_glb_texto(texto: &[u8], bin: Option<&[u8]>) -> Vec<u8> {
    let mut texto = texto.to_vec();
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let mut blocos: Vec<u8> = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    if let Some(bin) = bin {
        let mut dados = bin.to_vec();
        while !dados.len().is_multiple_of(4) {
            dados.push(0);
        }
        blocos.extend((dados.len() as u32).to_le_bytes());
        blocos.extend(0x004E_4942u32.to_le_bytes());
        blocos.extend(dados);
    }
    let mut glb = Vec::new();
    glb.extend(b"glTF");
    glb.extend(2u32.to_le_bytes());
    glb.extend(((12 + blocos.len()) as u32).to_le_bytes());
    glb.extend(blocos);
    glb
}

/// Documento glTF em construção: JSON + bloco BIN.
pub struct Doc {
    pub raiz: Value,
    pub bin: Vec<u8>,
}

impl Doc {
    pub fn novo() -> Self {
        Self {
            raiz: json!({
                "asset": {"version": "2.0", "generator": "teste"},
                "scene": 0,
                "scenes": [{"nodes": []}],
                "nodes": [],
                "meshes": [],
                "materials": [],
                "accessors": [],
                "bufferViews": [],
                "buffers": []
            }),
            bin: Vec::new(),
        }
    }

    fn lista(&mut self, chave: &str) -> &mut Vec<Value> {
        self.raiz[chave]
            .as_array_mut()
            .expect("lista no JSON de teste")
    }

    /// Acrescenta bytes ao BIN (alinhado a 4) e cria o bufferView; devolve o índice.
    pub fn visao(&mut self, bytes: &[u8], stride: Option<usize>) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let deslocamento = self.bin.len();
        self.bin.extend(bytes);
        let mut v = json!({"buffer": 0, "byteOffset": deslocamento, "byteLength": bytes.len()});
        if let Some(s) = stride {
            v["byteStride"] = json!(s);
        }
        self.lista("bufferViews").push(v);
        self.lista("bufferViews").len() - 1
    }

    /// Cria um acessor sobre um bufferView; devolve o índice.
    pub fn acessor_em(
        &mut self,
        visao: usize,
        componente: u32,
        contagem: usize,
        tipo: &str,
    ) -> usize {
        self.lista("accessors").push(json!({
            "bufferView": visao,
            "componentType": componente,
            "count": contagem,
            "type": tipo
        }));
        self.lista("accessors").len() - 1
    }

    pub fn acessor_posicoes(&mut self, pontos: &[[f32; 3]]) -> usize {
        let bytes: Vec<u8> = pontos
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let visao = self.visao(&bytes, None);
        self.acessor_em(visao, COMPONENTE_F32, pontos.len(), "VEC3")
    }

    pub fn acessor_uvs(&mut self, uvs: &[[f32; 2]]) -> usize {
        let bytes: Vec<u8> = uvs.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let visao = self.visao(&bytes, None);
        self.acessor_em(visao, COMPONENTE_F32, uvs.len(), "VEC2")
    }

    pub fn acessor_indices_u32(&mut self, indices: &[u32]) -> usize {
        let bytes: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
        let visao = self.visao(&bytes, None);
        self.acessor_em(visao, COMPONENTE_U32, indices.len(), "SCALAR")
    }

    pub fn acessor_indices_u16(&mut self, indices: &[u16]) -> usize {
        let bytes: Vec<u8> = indices.iter().flat_map(|v| v.to_le_bytes()).collect();
        let visao = self.visao(&bytes, None);
        self.acessor_em(visao, COMPONENTE_U16, indices.len(), "SCALAR")
    }

    pub fn acessor_indices_u8(&mut self, indices: &[u8]) -> usize {
        let visao = self.visao(indices, None);
        self.acessor_em(visao, COMPONENTE_U8, indices.len(), "SCALAR")
    }

    /// Primitiva com os atributos dados (`POSITION` obrigatório).
    pub fn primitiva(
        posicao: usize,
        uv: Option<usize>,
        indices: Option<usize>,
        modo: u32,
        material: Option<usize>,
    ) -> Value {
        let mut atributos = json!({"POSITION": posicao});
        if let Some(uv) = uv {
            atributos["TEXCOORD_0"] = json!(uv);
        }
        let mut p = json!({"attributes": atributos, "mode": modo});
        if let Some(i) = indices {
            p["indices"] = json!(i);
        }
        if let Some(m) = material {
            p["material"] = json!(m);
        }
        p
    }

    pub fn malha(&mut self, primitivas: Vec<Value>) -> usize {
        self.lista("meshes")
            .push(json!({"name": "malha", "primitives": primitivas}));
        self.lista("meshes").len() - 1
    }

    /// Malha de uma primitiva de triângulos (modo 4) com índices u32.
    pub fn malha_caixa(&mut self, c_mm: f32, l_mm: f32, e_mm: f32) -> usize {
        let (pontos, indices) = caixa_metros(c_mm, l_mm, e_mm);
        let pos = self.acessor_posicoes(&pontos);
        let ind = self.acessor_indices_u32(&indices);
        let prim = Self::primitiva(pos, None, Some(ind), 4, None);
        self.malha(vec![prim])
    }

    pub fn material(&mut self, material: Value) -> usize {
        self.lista("materials").push(material);
        self.lista("materials").len() - 1
    }

    /// Material com textura de cor base (a referência da textura é o JSON dado, por
    /// exemplo `{"index": 0, "texCoord": 1}`); cria a lista `textures` se preciso.
    pub fn material_texturado(&mut self, referencia: Value) -> usize {
        self.raiz["textures"] = json!([{"source": 0}]);
        self.material(json!({"pbrMetallicRoughness": {"baseColorTexture": referencia}}))
    }

    /// Acrescenta um nó (JSON livre) e devolve o índice.
    pub fn no(&mut self, no: Value) -> usize {
        self.lista("nodes").push(no);
        self.lista("nodes").len() - 1
    }

    /// Define os nós da cena 0.
    pub fn raizes(&mut self, nos: &[usize]) {
        self.raiz["scenes"][0]["nodes"] = json!(nos);
    }

    /// Bytes do `.glb` (com BIN se houver dados).
    pub fn glb(&mut self) -> Vec<u8> {
        if !self.bin.is_empty() {
            self.raiz["buffers"] = json!([{"byteLength": self.bin.len()}]);
            montar_glb(&self.raiz, Some(&self.bin))
        } else {
            montar_glb(&self.raiz, None)
        }
    }

    /// Bytes do `.gltf` (JSON) com o buffer 0 apontando para `uri`, e os bytes do `.bin`
    /// que a `uri` deve entregar.
    pub fn gltf(&mut self, uri: &str) -> (Vec<u8>, Vec<u8>) {
        self.raiz["buffers"] = json!([{"byteLength": self.bin.len(), "uri": uri}]);
        (
            serde_json::to_vec(&self.raiz).expect("serializar JSON de teste"),
            self.bin.clone(),
        )
    }

    pub fn ler(&mut self) -> Result<Cena, ErroGltf> {
        let bytes = self.glb();
        ler_glb(&bytes, &Opcoes::default())
    }

    pub fn ler_ok(&mut self) -> Cena {
        self.ler().expect("leitura deveria funcionar")
    }
}

/// Vértices (em metros) e índices de uma caixa [0,c] x [0,l] x [0,e], dados em mm.
pub fn caixa_metros(c_mm: f32, l_mm: f32, e_mm: f32) -> ([[f32; 3]; 8], [u32; 36]) {
    let (c, l, e) = (c_mm / 1000.0, l_mm / 1000.0, e_mm / 1000.0);
    let pontos = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    #[rustfmt::skip]
    let indices = [
        0, 2, 1, 0, 3, 2, // z = 0
        4, 5, 6, 4, 6, 7, // z = e
        0, 1, 5, 0, 5, 4, // y = 0
        3, 6, 2, 3, 7, 6, // y = l
        0, 4, 7, 0, 7, 3, // x = 0
        1, 2, 6, 1, 6, 5, // x = c
    ];
    (pontos, indices)
}

/// JSON do primeiro bloco de um `.glb` (só para arquivos válidos de teste).
pub fn json_do_glb(bytes: &[u8]) -> Value {
    let comprimento = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + comprimento]).expect("JSON do arquivo de teste")
}

/// `Limites` padrão com ajustes (a struct é `#[non_exhaustive]`: não dá para usar literal).
pub fn limites(ajuste: impl FnOnce(&mut Limites)) -> Limites {
    let mut l = Limites::default();
    ajuste(&mut l);
    l
}

/// Compara dois números com tolerância.
pub fn perto(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

pub fn assert_perto(a: f64, b: f64, tol: f64, o_que: &str) {
    assert!(perto(a, b, tol), "{o_que}: {a} difere de {b} (tol {tol})");
}

/// Ordena as medidas da candidata como (comprimento, largura, espessura).
pub fn medidas(c: &importador::candidatas::Candidata) -> [f64; 3] {
    [c.comprimento_mm, c.largura_mm, c.espessura_mm]
}

pub fn assert_medidas(c: &importador::candidatas::Candidata, esperado: [f64; 3], tol: f64) {
    let m = medidas(c);
    for i in 0..3 {
        assert_perto(m[i], esperado[i], tol, &format!("medida {i} de {m:?}"));
    }
}
