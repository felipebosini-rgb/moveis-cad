//! Auxiliares dos testes de `importador::fbx`: montador de arquivos FBX ASCII e binários
//! pequenos (tudo montado no próprio teste), medidas no espaço do mundo e um gerador
//! pseudoaleatório determinístico para as variações de robustez.

#![allow(dead_code)]

pub use importador::cena::{Cena, Opcoes};
pub use importador::fbx::{ErroFbx, ler_fbx};
pub use importador::recursos::SemRecursos;

/// Os valores de uma propriedade no FBX binário.
pub enum Valor {
    I32(i32),
    I64(i64),
    F64(f64),
    Texto(&'static str),
    ArrF64(Vec<f64>),
    ArrI32(Vec<i32>),
    /// Array de doubles comprimido em zlib (encoding 1 do FBX binário): `quantidade`
    /// elementos e `zlib` são os bytes já comprimidos.
    ArrF64Zlib {
        quantidade: u32,
        zlib: Vec<u8>,
    },
}

/// Um nó do FBX binário: nome, propriedades e filhos.
pub struct NoBin {
    pub nome: &'static str,
    pub valores: Vec<Valor>,
    pub filhos: Vec<NoBin>,
}

impl NoBin {
    pub fn novo(nome: &'static str, valores: Vec<Valor>, filhos: Vec<NoBin>) -> Self {
        Self {
            nome,
            valores,
            filhos,
        }
    }
}

/// Escreve um nó (formato de versão 7400: cabeçalho de 13 bytes, offsets de 32 bits).
fn escrever_no(saida: &mut Vec<u8>, no: &NoBin) {
    let inicio = saida.len();
    // Cabeçalho: fim (u32), nº de propriedades (u32), tamanho da lista (u32), tamanho do nome (u8).
    saida.extend_from_slice(&[0u8; 12]);
    saida.push(no.nome.len() as u8);
    saida.extend_from_slice(no.nome.as_bytes());
    let props_inicio = saida.len();
    for v in &no.valores {
        escrever_valor(saida, v);
    }
    let props_len = (saida.len() - props_inicio) as u32;
    if !no.filhos.is_empty() {
        for filho in &no.filhos {
            escrever_no(saida, filho);
        }
        saida.extend_from_slice(&[0u8; 13]);
    }
    let fim = saida.len() as u32;
    saida[inicio..inicio + 4].copy_from_slice(&fim.to_le_bytes());
    saida[inicio + 4..inicio + 8].copy_from_slice(&(no.valores.len() as u32).to_le_bytes());
    saida[inicio + 8..inicio + 12].copy_from_slice(&props_len.to_le_bytes());
}

fn escrever_valor(saida: &mut Vec<u8>, v: &Valor) {
    match v {
        Valor::I32(x) => {
            saida.push(b'I');
            saida.extend_from_slice(&x.to_le_bytes());
        }
        Valor::I64(x) => {
            saida.push(b'L');
            saida.extend_from_slice(&x.to_le_bytes());
        }
        Valor::F64(x) => {
            saida.push(b'D');
            saida.extend_from_slice(&x.to_le_bytes());
        }
        Valor::Texto(t) => {
            saida.push(b'S');
            saida.extend_from_slice(&(t.len() as u32).to_le_bytes());
            saida.extend_from_slice(t.as_bytes());
        }
        Valor::ArrF64(vs) => {
            saida.push(b'd');
            saida.extend_from_slice(&(vs.len() as u32).to_le_bytes());
            saida.extend_from_slice(&0u32.to_le_bytes());
            saida.extend_from_slice(&((vs.len() * 8) as u32).to_le_bytes());
            for x in vs {
                saida.extend_from_slice(&x.to_le_bytes());
            }
        }
        Valor::ArrF64Zlib { quantidade, zlib } => {
            saida.push(b'd');
            saida.extend_from_slice(&quantidade.to_le_bytes());
            saida.extend_from_slice(&1u32.to_le_bytes());
            saida.extend_from_slice(&(zlib.len() as u32).to_le_bytes());
            saida.extend_from_slice(zlib);
        }
        Valor::ArrI32(vs) => {
            saida.push(b'i');
            saida.extend_from_slice(&(vs.len() as u32).to_le_bytes());
            saida.extend_from_slice(&0u32.to_le_bytes());
            saida.extend_from_slice(&((vs.len() * 4) as u32).to_le_bytes());
            for x in vs {
                saida.extend_from_slice(&x.to_le_bytes());
            }
        }
    }
}

/// Escritor de bits do deflate: campos (LSB primeiro) e códigos de Huffman (MSB primeiro).
struct Bits {
    bytes: Vec<u8>,
    ocupados: u32,
}

impl Bits {
    fn bit(&mut self, b: u32) {
        if self.ocupados == 0 {
            self.bytes.push(0);
        }
        if let Some(u) = self.bytes.last_mut() {
            *u |= ((b & 1) as u8) << self.ocupados;
        }
        self.ocupados = (self.ocupados + 1) % 8;
    }

    fn campo(&mut self, valor: u32, n: u32) {
        for i in 0..n {
            self.bit((valor >> i) & 1);
        }
    }

    fn codigo(&mut self, codigo: u32, n: u32) {
        for i in (0..n).rev() {
            self.bit((codigo >> i) & 1);
        }
    }
}

/// Base e bits extras dos códigos de comprimento 257 a 284 do deflate.
const BASES_DE_COMPRIMENTO: [(u32, u32); 28] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
];

/// Uma cópia de `comprimento` bytes à distância 1, com os códigos de Huffman fixos.
fn copia_de_zeros(bits: &mut Bits, comprimento: u32) {
    let (codigo, extra_bits, extra) = if comprimento == 258 {
        (285, 0, 0)
    } else {
        let i = BASES_DE_COMPRIMENTO
            .iter()
            .rposition(|&(base, _)| base <= comprimento)
            .expect("comprimento entre 3 e 257");
        (
            257 + i as u32,
            BASES_DE_COMPRIMENTO[i].1,
            comprimento - BASES_DE_COMPRIMENTO[i].0,
        )
    };
    if codigo < 280 {
        bits.codigo(codigo - 256, 7);
    } else {
        bits.codigo(0xC0 + codigo - 280, 8);
    }
    bits.campo(extra, extra_bits);
    // Distância 1: código 0, sem bits extras.
    bits.codigo(0, 5);
}

/// Um fluxo zlib de `n` bytes zero (n >= 1), escrito à mão: um literal, cópias de 258
/// bytes à distância 1 e uma cópia com o resto. Tem `n / 258` vezes menos bytes que o
/// original, então um array de 128 MiB cabe em poucos MB: é a "bomba" de descompressão
/// dos testes de limite de memória.
pub fn zlib_de_zeros(n: u64) -> Vec<u8> {
    assert!(n >= 1, "pelo menos um byte");
    let mut bits = Bits {
        bytes: Vec::new(),
        ocupados: 0,
    };
    bits.campo(1, 1); // BFINAL
    bits.campo(1, 2); // BTYPE = 01 (Huffman fixo)
    bits.codigo(0x30, 8); // literal 0 (códigos de 0 a 143: 0x30 + valor, 8 bits)
    let restante = n - 1;
    for _ in 0..restante / 258 {
        copia_de_zeros(&mut bits, 258);
    }
    let resto = (restante % 258) as u32;
    if resto >= 3 {
        copia_de_zeros(&mut bits, resto);
    } else {
        for _ in 0..resto {
            bits.codigo(0x30, 8);
        }
    }
    bits.codigo(0, 7); // fim do bloco (código 256)
    // Cabeçalho zlib (CMF 0x78, FLG 0x01) e adler-32: com só zeros, a soma A fica 1 e B
    // soma 1 por byte.
    let adler = ((n % 65_521) << 16) | 1;
    let mut saida = vec![0x78, 0x01];
    saida.extend_from_slice(&bits.bytes);
    saida.extend_from_slice(&(adler as u32).to_be_bytes());
    saida
}

/// Um FBX binário (versão 7400) com os nós de topo dados.
pub fn fbx_binario(nos: &[NoBin]) -> Vec<u8> {
    let mut saida = b"Kaydara FBX Binary  \x00".to_vec();
    saida.extend_from_slice(&[0x1A, 0x00]);
    saida.extend_from_slice(&7400u32.to_le_bytes());
    for no in nos {
        escrever_no(&mut saida, no);
    }
    saida.extend_from_slice(&[0u8; 13]);
    saida
}

/// Vértices e faces (índices dos vértices, no sentido de cada face) de uma caixa de
/// `dx × dy × dz` com canto em `(0, 0, 0)`: seis faces quadradas.
pub fn caixa(dx: f64, dy: f64, dz: f64) -> (Vec<[f64; 3]>, Vec<Vec<usize>>) {
    let v = vec![
        [0.0, 0.0, 0.0],
        [dx, 0.0, 0.0],
        [dx, dy, 0.0],
        [0.0, dy, 0.0],
        [0.0, 0.0, dz],
        [dx, 0.0, dz],
        [dx, dy, dz],
        [0.0, dy, dz],
    ];
    let faces = vec![
        vec![0, 3, 2, 1],
        vec![4, 5, 6, 7],
        vec![0, 4, 5, 1],
        vec![3, 2, 6, 7],
        vec![0, 3, 7, 4],
        vec![1, 5, 6, 2],
    ];
    (v, faces)
}

/// O FBX binário de uma caixa `dx × dy × dz` (em unidades do arquivo, Y para cima), com
/// `UnitScaleFactor` (cm por unidade) e um nó de modelo na raiz.
pub fn caixa_binaria(dx: f64, dy: f64, dz: f64, unidade_cm: f64) -> Vec<u8> {
    let (vertices, faces) = caixa(dx, dy, dz);
    let coords: Vec<f64> = vertices.iter().flatten().copied().collect();
    let mut indices: Vec<i32> = Vec::new();
    for face in &faces {
        for (k, &c) in face.iter().enumerate() {
            let c = c as i32;
            indices.push(if k == face.len() - 1 { -c - 1 } else { c });
        }
    }
    let prop_p = |nome: &'static str, valor: Valor| {
        NoBin::novo(
            "P",
            vec![
                Valor::Texto(nome),
                Valor::Texto("double"),
                Valor::Texto("Number"),
                Valor::Texto(""),
                valor,
            ],
            vec![],
        )
    };
    let cabecalho = NoBin::novo(
        "FBXHeaderExtension",
        vec![],
        vec![NoBin::novo("FBXVersion", vec![Valor::I32(7400)], vec![])],
    );
    let globais = NoBin::novo(
        "GlobalSettings",
        vec![],
        vec![NoBin::novo(
            "Properties70",
            vec![],
            vec![prop_p("UnitScaleFactor", Valor::F64(unidade_cm))],
        )],
    );
    let geometria = NoBin::novo(
        "Geometry",
        vec![
            Valor::I64(100),
            Valor::Texto("Cubo\x00\x01Geometry"),
            Valor::Texto("Mesh"),
        ],
        vec![
            NoBin::novo("Vertices", vec![Valor::ArrF64(coords)], vec![]),
            NoBin::novo("PolygonVertexIndex", vec![Valor::ArrI32(indices)], vec![]),
            NoBin::novo("GeometryVersion", vec![Valor::I32(124)], vec![]),
        ],
    );
    let modelo = NoBin::novo(
        "Model",
        vec![
            Valor::I64(200),
            Valor::Texto("Cubo\x00\x01Model"),
            Valor::Texto("Mesh"),
        ],
        vec![
            NoBin::novo("Version", vec![Valor::I32(232)], vec![]),
            NoBin::novo(
                "Properties70",
                vec![],
                vec![NoBin::novo(
                    "P",
                    vec![
                        Valor::Texto("Lcl Translation"),
                        Valor::Texto("Lcl Translation"),
                        Valor::Texto(""),
                        Valor::Texto("A"),
                        Valor::F64(0.0),
                        Valor::F64(0.0),
                        Valor::F64(0.0),
                    ],
                    vec![],
                )],
            ),
        ],
    );
    let conexoes = NoBin::novo(
        "Connections",
        vec![],
        vec![
            NoBin::novo(
                "C",
                vec![Valor::Texto("OO"), Valor::I64(100), Valor::I64(200)],
                vec![],
            ),
            NoBin::novo(
                "C",
                vec![Valor::Texto("OO"), Valor::I64(200), Valor::I64(0)],
                vec![],
            ),
        ],
    );
    let objetos = NoBin::novo("Objects", vec![], vec![geometria, modelo]);
    fbx_binario(&[cabecalho, globais, objetos, conexoes])
}

/// Um objeto FBX ASCII: texto já montado, em ordem.
pub struct Arquivo {
    /// `UnitScaleFactor` (centímetros por unidade); `None` omite a propriedade.
    pub unidade_cm: Option<f64>,
    /// Texto extra dentro de `FBXHeaderExtension` (por exemplo, um `SceneInfo`).
    pub cabecalho_extra: String,
    /// Blocos de `Objects:` (geometrias, modelos, materiais, texturas...).
    pub objetos: Vec<String>,
    /// Linhas de `Connections:`.
    pub conexoes: Vec<String>,
}

impl Arquivo {
    pub fn novo() -> Self {
        Self {
            unidade_cm: Some(1.0),
            cabecalho_extra: String::new(),
            objetos: Vec::new(),
            conexoes: Vec::new(),
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut t = String::new();
        t.push_str("; FBX 7.4.0 project file\n");
        t.push_str(
            "FBXHeaderExtension:  {\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7400\n\
             \tCreator: \"Teste do Axiordos\"\n",
        );
        t.push_str(&self.cabecalho_extra);
        t.push_str("}\n");
        t.push_str("GlobalSettings:  {\n\tVersion: 1000\n\tProperties70:  {\n");
        t.push_str("\t\tP: \"UpAxis\", \"int\", \"Integer\", \"\",1\n");
        t.push_str("\t\tP: \"UpAxisSign\", \"int\", \"Integer\", \"\",1\n");
        t.push_str("\t\tP: \"FrontAxis\", \"int\", \"Integer\", \"\",2\n");
        t.push_str("\t\tP: \"FrontAxisSign\", \"int\", \"Integer\", \"\",1\n");
        t.push_str("\t\tP: \"CoordAxis\", \"int\", \"Integer\", \"\",0\n");
        t.push_str("\t\tP: \"CoordAxisSign\", \"int\", \"Integer\", \"\",1\n");
        if let Some(u) = self.unidade_cm {
            t.push_str(&format!(
                "\t\tP: \"UnitScaleFactor\", \"double\", \"Number\", \"\",{u}\n"
            ));
        }
        t.push_str("\t}\n}\n");
        t.push_str("Objects:  {\n");
        for o in &self.objetos {
            t.push_str(o);
        }
        t.push_str("}\nConnections:  {\n");
        for c in &self.conexoes {
            t.push_str(c);
            t.push('\n');
        }
        t.push_str("}\n");
        t.into_bytes()
    }
}

fn numeros<T: std::fmt::Display>(vs: impl IntoIterator<Item = T>) -> String {
    vs.into_iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// Bloco `Geometry` ASCII de uma malha de faces (cada face é a lista de vértices).
/// `materiais` (um por face, índices na lista de materiais da peça) e `uv` (um par por
/// canto de cada face, na ordem das faces) são opcionais.
pub fn geometria(
    id: i64,
    nome: &str,
    vertices: &[[f64; 3]],
    faces: &[Vec<usize>],
    materiais: Option<&[i32]>,
    uv: Option<&[[f64; 2]]>,
) -> String {
    let mut s = format!("\tGeometry: {id}, \"Geometry::{nome}\", \"Mesh\" {{\n");
    let coords = vertices.iter().flatten().map(|v| v.to_string());
    s.push_str(&format!(
        "\t\tVertices: *{} {{\n\t\t\ta: {}\n\t\t}}\n",
        vertices.len() * 3,
        coords.collect::<Vec<_>>().join(",")
    ));
    let mut indices: Vec<i64> = Vec::new();
    for face in faces {
        for (k, &c) in face.iter().enumerate() {
            let c = c as i64;
            indices.push(if k == face.len() - 1 { -c - 1 } else { c });
        }
    }
    s.push_str(&format!(
        "\t\tPolygonVertexIndex: *{} {{\n\t\t\ta: {}\n\t\t}}\n",
        indices.len(),
        numeros(indices.iter())
    ));
    s.push_str("\t\tGeometryVersion: 124\n");
    if let Some(mats) = materiais {
        let (mapeamento, valores) = if mats.len() == 1 {
            ("AllSame", vec![mats[0]])
        } else {
            ("ByPolygon", mats.to_vec())
        };
        s.push_str(&format!(
            "\t\tLayerElementMaterial: 0 {{\n\t\t\tVersion: 101\n\t\t\tName: \"\"\n\
             \t\t\tMappingInformationType: \"{mapeamento}\"\n\
             \t\t\tReferenceInformationType: \"IndexToDirect\"\n\
             \t\t\tMaterials: *{} {{\n\t\t\t\ta: {}\n\t\t\t}}\n\t\t}}\n",
            valores.len(),
            numeros(valores.iter())
        ));
    }
    if let Some(uvs) = uv {
        let pares: Vec<f64> = uvs.iter().flatten().copied().collect();
        let indices_uv: Vec<usize> = (0..uvs.len()).collect();
        s.push_str(&format!(
            "\t\tLayerElementUV: 0 {{\n\t\t\tVersion: 101\n\t\t\tName: \"UVMap\"\n\
             \t\t\tMappingInformationType: \"ByPolygonVertex\"\n\
             \t\t\tReferenceInformationType: \"IndexToDirect\"\n\
             \t\t\tUV: *{} {{\n\t\t\t\ta: {}\n\t\t\t}}\n\
             \t\t\tUVIndex: *{} {{\n\t\t\t\ta: {}\n\t\t\t}}\n\t\t}}\n",
            pares.len(),
            numeros(pares.iter()),
            indices_uv.len(),
            numeros(indices_uv.iter())
        ));
    }
    s.push_str("\t\tLayer: 0 {\n\t\t\tVersion: 100\n");
    if materiais.is_some() {
        s.push_str(
            "\t\t\tLayerElement:  {\n\t\t\t\tType: \"LayerElementMaterial\"\n\
             \t\t\t\tTypedIndex: 0\n\t\t\t}\n",
        );
    }
    if uv.is_some() {
        s.push_str(
            "\t\t\tLayerElement:  {\n\t\t\t\tType: \"LayerElementUV\"\n\
             \t\t\t\tTypedIndex: 0\n\t\t\t}\n",
        );
    }
    s.push_str("\t\t}\n\t}\n");
    s
}

/// Bloco `Model` ASCII com translação (cm ou unidade do arquivo), rotação em graus (ordem
/// XYZ do FBX) e escala.
pub fn modelo(id: i64, nome: &str, t: [f64; 3], r: [f64; 3], s: [f64; 3]) -> String {
    format!(
        "\tModel: {id}, \"Model::{nome}\", \"Mesh\" {{\n\t\tVersion: 232\n\t\tProperties70:  {{\n\
         \t\t\tP: \"Lcl Translation\", \"Lcl Translation\", \"\", \"A\",{},{},{}\n\
         \t\t\tP: \"Lcl Rotation\", \"Lcl Rotation\", \"\", \"A\",{},{},{}\n\
         \t\t\tP: \"Lcl Scaling\", \"Lcl Scaling\", \"\", \"A\",{},{},{}\n\
         \t\t}}\n\t\tShading: T\n\t\tCulling: \"CullingOff\"\n\t}}\n",
        t[0], t[1], t[2], r[0], r[1], r[2], s[0], s[1], s[2]
    )
}

/// Bloco `Model` ASCII sem transformação (identidade).
pub fn modelo_identidade(id: i64, nome: &str) -> String {
    modelo(id, nome, [0.0; 3], [0.0; 3], [1.0; 3])
}

/// Bloco `Material` ASCII com cor difusa (0 a 1).
pub fn material(id: i64, nome: &str, cor: [f64; 3]) -> String {
    format!(
        "\tMaterial: {id}, \"Material::{nome}\", \"\" {{\n\t\tVersion: 102\n\
         \t\tShadingModel: \"phong\"\n\t\tMultiLayer: 0\n\t\tProperties70:  {{\n\
         \t\t\tP: \"DiffuseColor\", \"Color\", \"\", \"A\",{},{},{}\n\t\t}}\n\t}}\n",
        cor[0], cor[1], cor[2]
    )
}

/// Bloco `Texture` ASCII apontando para um arquivo (caminho relativo como escrito).
pub fn textura(id: i64, nome: &str, arquivo: &str) -> String {
    format!(
        "\tTexture: {id}, \"Texture::{nome}\", \"\" {{\n\t\tType: \"TextureVideoClip\"\n\
         \t\tVersion: 202\n\t\tTextureName: \"Texture::{nome}\"\n\t\tProperties70:  {{\n\t\t}}\n\
         \t\tMedia: \"Video::{nome}\"\n\t\tFileName: \"{arquivo}\"\n\
         \t\tRelativeFilename: \"{arquivo}\"\n\t\tModelUVTranslation: 0,0\n\
         \t\tModelUVScaling: 1,1\n\t\tTexture_Alpha_Source: \"None\"\n\t\tCropping: 0,0,0,0\n\t}}\n"
    )
}

/// Ligação de filho a pai (`OO`).
pub fn ligar(filho: i64, pai: i64) -> String {
    format!("\tC: \"OO\",{filho},{pai}")
}

/// Ligação de textura a uma propriedade de material (`OP`).
pub fn ligar_textura(textura: i64, material: i64, propriedade: &str) -> String {
    format!("\tC: \"OP\",{textura},{material}, \"{propriedade}\"")
}

/// Uma caixa de `dx × dy × dz` (unidades do arquivo) como FBX ASCII: uma geometria, um
/// modelo na raiz e a ligação. Y para cima, unidade de `unidade_cm` centímetros.
pub fn caixa_ascii(dx: f64, dy: f64, dz: f64, unidade_cm: Option<f64>) -> Vec<u8> {
    let (vertices, faces) = caixa(dx, dy, dz);
    let mut arquivo = Arquivo::novo();
    arquivo.unidade_cm = unidade_cm;
    arquivo
        .objetos
        .push(geometria(100, "Cubo", &vertices, &faces, None, None));
    arquivo.objetos.push(modelo_identidade(200, "Cubo"));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo.bytes()
}

/// Lê os bytes com a configuração padrão (sem `ler_arquivo`).
pub fn ler(bytes: &[u8]) -> Result<Cena, ErroFbx> {
    ler_fbx(bytes, &SemRecursos, &Opcoes::default())
}

/// Lê os bytes com limites de teste.
pub fn ler_com(bytes: &[u8], opcoes: &Opcoes) -> Result<Cena, ErroFbx> {
    ler_fbx(bytes, &SemRecursos, opcoes)
}

/// Aplica uma matriz 4x4 (coluna-maior) a um ponto.
pub fn aplicar(m: &[f64; 16], p: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = p;
    [
        m[0] * x + m[4] * y + m[8] * z + m[12],
        m[1] * x + m[5] * y + m[9] * z + m[13],
        m[2] * x + m[6] * y + m[10] * z + m[14],
    ]
}

/// Extensões (mín e máx por eixo) dos vértices de um nó no mundo, em milímetros.
pub fn caixa_no_mundo_mm(cena: &Cena, no: usize) -> ([f64; 3], [f64; 3]) {
    let n = &cena.nos[no];
    let malha = &cena.malhas[n.malha.expect("nó com malha")];
    let mut minimo = [f64::INFINITY; 3];
    let mut maximo = [f64::NEG_INFINITY; 3];
    for t in &malha.triangulos {
        for p in t.posicoes {
            let w = aplicar(&n.matriz_global, p);
            for k in 0..3 {
                let v = w[k] * cena.mm_por_unidade;
                minimo[k] = minimo[k].min(v);
                maximo[k] = maximo[k].max(v);
            }
        }
    }
    (minimo, maximo)
}

/// Gerador pseudoaleatório (xorshift64*) com semente fixa: as variações são as mesmas em
/// toda execução.
pub struct Gerador(u64);

impl Gerador {
    pub fn com_semente(semente: u64) -> Self {
        Self(semente.max(1))
    }

    pub fn proximo(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Um valor em `0..n` (n > 0).
    pub fn ate(&mut self, n: usize) -> usize {
        (self.proximo() % n as u64) as usize
    }
}
