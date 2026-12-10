//! Auxiliares dos testes de `importador::tres_ds`: montador de blocos e de arquivos
//! `.3ds` pequenos (tudo em bytes, montado no próprio teste).

#![allow(dead_code)]

pub use importador::cena::{Cena, Limites, Opcoes};
pub use importador::recursos::SemRecursos;
pub use importador::tres_ds::{Erro3ds, ler_3ds};

pub const PRINCIPAL: u16 = 0x4D4D;
pub const EDITOR: u16 = 0x3D3D;
pub const ESCALA_MESTRE: u16 = 0x0100;
pub const MATERIAL: u16 = 0xAFFF;
pub const OBJETO: u16 = 0x4000;
pub const MALHA: u16 = 0x4100;
pub const VERTICES: u16 = 0x4110;
pub const FACES: u16 = 0x4120;
pub const MATERIAL_DAS_FACES: u16 = 0x4130;
pub const UVS: u16 = 0x4140;
pub const MATRIZ: u16 = 0x4160;
pub const KEYFRAMER: u16 = 0xB000;
pub const NO_DE_OBJETO: u16 = 0xB002;
pub const CABECALHO_DO_NO: u16 = 0xB010;
pub const NOME_DA_INSTANCIA: u16 = 0xB011;
pub const ID_DO_NO: u16 = 0xB030;

/// Um bloco: id, tamanho (com o cabeçalho de 6 bytes) e conteúdo.
pub fn bloco(id: u16, conteudo: &[u8]) -> Vec<u8> {
    let mut b = id.to_le_bytes().to_vec();
    b.extend(((conteudo.len() + 6) as u32).to_le_bytes());
    b.extend(conteudo);
    b
}

/// Bloco cujo conteúdo são outros blocos.
pub fn bloco_de(id: u16, filhos: &[Vec<u8>]) -> Vec<u8> {
    bloco(id, &filhos.concat())
}

/// Texto terminado em NUL.
pub fn nome(texto: &str) -> Vec<u8> {
    let mut b = texto.as_bytes().to_vec();
    b.push(0);
    b
}

pub fn f32s(valores: &[f32]) -> Vec<u8> {
    valores.iter().flat_map(|v| v.to_le_bytes()).collect()
}

pub fn u16s(valores: &[u16]) -> Vec<u8> {
    valores.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Bloco `0x4110`.
pub fn vertices(pontos: &[[f32; 3]]) -> Vec<u8> {
    let mut c = (pontos.len() as u16).to_le_bytes().to_vec();
    for p in pontos {
        c.extend(f32s(p));
    }
    bloco(VERTICES, &c)
}

/// Bloco `0x4120` com os sub-blocos dados.
pub fn faces(triangulos: &[[u16; 3]], sub_blocos: &[Vec<u8>]) -> Vec<u8> {
    let mut c = (triangulos.len() as u16).to_le_bytes().to_vec();
    for t in triangulos {
        c.extend(u16s(t));
        c.extend(0u16.to_le_bytes());
    }
    c.extend(sub_blocos.concat());
    bloco(FACES, &c)
}

/// Bloco `0x4130`: material de algumas faces.
pub fn material_das_faces(material: &str, indices: &[u16]) -> Vec<u8> {
    let mut c = nome(material);
    c.extend((indices.len() as u16).to_le_bytes());
    c.extend(u16s(indices));
    bloco(MATERIAL_DAS_FACES, &c)
}

/// Bloco `0x4140`.
pub fn uvs(pares: &[[f32; 2]]) -> Vec<u8> {
    let mut c = (pares.len() as u16).to_le_bytes().to_vec();
    for p in pares {
        c.extend(f32s(p));
    }
    bloco(UVS, &c)
}

/// Bloco `0x4160` (matriz 4x3).
pub fn matriz(valores: [f32; 12]) -> Vec<u8> {
    bloco(MATRIZ, &f32s(&valores))
}

/// Malha de um objeto (`0x4100`).
pub fn malha(filhos: &[Vec<u8>]) -> Vec<u8> {
    bloco_de(MALHA, filhos)
}

/// Objeto (`0x4000`): nome e blocos filhos.
pub fn objeto(nome_do_objeto: &str, filhos: &[Vec<u8>]) -> Vec<u8> {
    let mut c = nome(nome_do_objeto);
    c.extend(filhos.concat());
    bloco(OBJETO, &c)
}

/// Arquivo completo: bloco principal com o editor 3D (`editor`) e outros blocos
/// (`extras`, por exemplo o keyframer).
pub fn arquivo(editor: &[Vec<u8>], extras: &[Vec<u8>]) -> Vec<u8> {
    let mut filhos = vec![bloco(0x0002, &3u32.to_le_bytes()), bloco_de(EDITOR, editor)];
    filhos.extend(extras.iter().cloned());
    bloco_de(PRINCIPAL, &filhos)
}

/// Os 8 vértices de uma caixa `c x l x e` com o canto mínimo em `origem`, e as 12 faces.
pub fn caixa(origem: [f32; 3], c: f32, l: f32, e: f32) -> (Vec<[f32; 3]>, Vec<[u16; 3]>) {
    let [x, y, z] = origem;
    let v = vec![
        [x, y, z],
        [x + c, y, z],
        [x + c, y + l, z],
        [x, y + l, z],
        [x, y, z + e],
        [x + c, y, z + e],
        [x + c, y + l, z + e],
        [x, y + l, z + e],
    ];
    let quadras: [[u16; 4]; 6] = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [3, 7, 6, 2],
        [0, 4, 7, 3],
        [1, 2, 6, 5],
    ];
    let f = quadras
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    (v, f)
}

/// Objeto com uma caixa (um painel), sem material.
pub fn painel(nome_do_objeto: &str, origem: [f32; 3], c: f32, l: f32, e: f32) -> Vec<u8> {
    let (v, f) = caixa(origem, c, l, e);
    objeto(nome_do_objeto, &[malha(&[vertices(&v), faces(&f, &[])])])
}

/// Material com cor difusa (RGB em bytes) e, se dado, arquivo de textura.
pub fn material(nome_do_material: &str, rgb: [u8; 3], textura: Option<&str>) -> Vec<u8> {
    let mut filhos = vec![
        bloco(0xA000, &nome(nome_do_material)),
        bloco_de(0xA020, &[bloco(0x0011, &rgb)]),
    ];
    if let Some(arquivo) = textura {
        filhos.push(bloco_de(0xA200, &[bloco(0xA300, &nome(arquivo))]));
    }
    bloco_de(MATERIAL, &filhos)
}

/// Entrada do keyframer (`0xB002`) com nome, id e pai (`65535` = sem pai).
pub fn no_animado(nome_do_no: &str, instancia: Option<&str>, id: u16, pai: u16) -> Vec<u8> {
    let mut cabecalho = nome(nome_do_no);
    cabecalho.extend(u16s(&[0, 0, pai]));
    let mut filhos = vec![bloco(CABECALHO_DO_NO, &cabecalho)];
    if let Some(i) = instancia {
        filhos.push(bloco(NOME_DA_INSTANCIA, &nome(i)));
    }
    filhos.push(bloco(ID_DO_NO, &u16s(&[id])));
    bloco_de(NO_DE_OBJETO, &filhos)
}

/// Limites padrão alterados por `f` (a struct é `#[non_exhaustive]`).
pub fn limites(f: impl FnOnce(&mut Limites)) -> Limites {
    let mut l = Limites::default();
    f(&mut l);
    l
}

pub fn ler(bytes: &[u8]) -> Result<Cena, Erro3ds> {
    ler_3ds(bytes, &SemRecursos, &Opcoes::default())
}

/// Lê com `madeira.jpg` (uma imagem de teste, com a assinatura de JPEG) na pasta do modelo.
pub fn ler_ok_com_madeira(bytes: &[u8]) -> Cena {
    let recursos = importador::recursos::RecursosEmMemoria::novo()
        .com("madeira.jpg", &b"\xFF\xD8\xFF\xE0imagem de teste"[..]);
    ler_3ds(bytes, &recursos, &Opcoes::default())
        .unwrap_or_else(|e| panic!("a leitura devia dar certo, mas deu erro: {e}"))
}

pub fn ler_ok(bytes: &[u8]) -> Cena {
    ler(bytes).unwrap_or_else(|e| panic!("deveria ler, mas deu erro: {e}"))
}

pub fn assert_perto(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} difere de {b} (tolerância {tol})");
}

/// Confere as três medidas (comprimento, largura, espessura) de uma candidata.
pub fn assert_medidas(c: &importador::candidatas::Candidata, esperado: [f64; 3], tol: f64) {
    assert_perto(c.comprimento_mm, esperado[0], tol);
    assert_perto(c.largura_mm, esperado[1], tol);
    assert_perto(c.espessura_mm, esperado[2], tol);
}
