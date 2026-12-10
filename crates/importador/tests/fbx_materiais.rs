//! Materiais do FBX: alfa (`TransparentColor`, `TransparencyFactor` e `Opacity`), UV por
//! canto e o aviso de UV descartado quando a textura gira ou escala U e V de forma
//! diferente.

mod fbx_comum;
use fbx_comum::*;

use importador::cena::{Cena, Malha};

/// Um material Lambert como o Maya grava por padrão: cor difusa cinza, transparência preta
/// e fator de transparência 1 (ou seja, opaco).
fn lambert_do_maya(id: i64, nome: &str) -> String {
    format!(
        "\tMaterial: {id}, \"Material::{nome}\", \"\" {{\n\t\tVersion: 102\n\
         \t\tShadingModel: \"lambert\"\n\t\tMultiLayer: 0\n\t\tProperties70:  {{\n\
         \t\t\tP: \"DiffuseColor\", \"Color\", \"\", \"A\",0.5,0.5,0.5\n\
         \t\t\tP: \"TransparentColor\", \"Color\", \"\", \"A\",0,0,0\n\
         \t\t\tP: \"TransparencyFactor\", \"Number\", \"\", \"A\",1\n\
         \t\t}}\n\t}}\n"
    )
}

/// Um material Phong com transparência real: cor transparente branca e fator 0,25.
fn phong_translucido(id: i64, nome: &str) -> String {
    format!(
        "\tMaterial: {id}, \"Material::{nome}\", \"\" {{\n\t\tVersion: 102\n\
         \t\tShadingModel: \"phong\"\n\t\tMultiLayer: 0\n\t\tProperties70:  {{\n\
         \t\t\tP: \"DiffuseColor\", \"Color\", \"\", \"A\",0.5,0.5,0.5\n\
         \t\t\tP: \"TransparentColor\", \"Color\", \"\", \"A\",1,1,1\n\
         \t\t\tP: \"TransparencyFactor\", \"Number\", \"\", \"A\",0.25\n\
         \t\t}}\n\t}}\n"
    )
}

/// Uma caixa 60 × 40 × 1,8 cm com um material (o do bloco `material`, já montado).
fn arquivo_com_material(material: String) -> Vec<u8> {
    let (v, f) = caixa(60.0, 40.0, 1.8);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "C", &v, &f, None, None));
    arquivo.objetos.push(modelo_identidade(200, "C"));
    arquivo.objetos.push(material);
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(300, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo.bytes()
}

/// A cor (RGBA) do material do primeiro triângulo da cena.
fn cor_do_primeiro_material(cena: &Cena) -> [f64; 4] {
    let malha: &Malha = &cena.malhas[0];
    let indice = malha.triangulos[0].material.expect("material");
    cena.materiais[indice].cor_base.map(f64::from)
}

/// R3: o lambert do Maya (transparência preta, fator 1) é opaco: alfa 1, não 0.
#[test]
fn lambert_do_maya_e_opaco() {
    let cena = ler(&arquivo_com_material(lambert_do_maya(300, "Lambert"))).expect("lambert");
    let cor = cor_do_primeiro_material(&cena);
    assert!(
        (cor[3] - 1.0).abs() < 1e-6,
        "alfa do lambert do Maya: {}",
        cor[3]
    );
    assert!((cor[0] - 0.5).abs() < 1e-6, "cor difusa: {cor:?}");
}

/// R3: transparência real (cor branca e fator 0,25) deixa 0,75 de opacidade.
#[test]
fn transparencia_por_cor_e_fator_da_alfa() {
    let cena = ler(&arquivo_com_material(phong_translucido(300, "Vidro"))).expect("vidro");
    let cor = cor_do_primeiro_material(&cena);
    assert!((cor[3] - 0.75).abs() < 1e-6, "alfa: {}", cor[3]);
}

/// M4: a textura girada (rotação de 90 graus em Z) não deixa deduzir o veio: os UVs são
/// ignorados e isso aparece num aviso (antes saía em silêncio).
#[test]
fn textura_girada_avisa_que_o_uv_foi_ignorado() {
    let (v, f) = caixa(60.0, 40.0, 1.8);
    let uvs: Vec<[f64; 2]> = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
        .into_iter()
        .cycle()
        .take(f.iter().map(|face| face.len()).sum())
        .collect();
    let textura_girada = "\tTexture: 400, \"Texture::Girada\", \"\" {\n\t\tType: \"TextureVideoClip\"\n\
         \t\tVersion: 202\n\t\tTextureName: \"Texture::Girada\"\n\t\tProperties70:  {\n\
         \t\t\tP: \"Rotation\", \"Vector3D\", \"Vector\", \"\",0,0,90\n\t\t}\n\
         \t\tMedia: \"Video::Girada\"\n\t\tFileName: \"madeira.png\"\n\
         \t\tRelativeFilename: \"madeira.png\"\n\t}\n";
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "C", &v, &f, None, Some(&uvs)));
    arquivo.objetos.push(modelo_identidade(200, "C"));
    arquivo
        .objetos
        .push(material(300, "Madeira", [0.5, 0.5, 0.5]));
    arquivo.objetos.push(textura_girada.to_string());
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(300, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo
        .conexoes
        .push(ligar_textura(400, 300, "DiffuseColor"));
    let cena = ler(&arquivo.bytes()).expect("textura girada");
    let triangulos = &cena.malhas[0].triangulos;
    assert!(triangulos.iter().all(|t| t.uvs.is_none()), "UVs ignorados");
    assert!(
        cena.avisos.iter().any(|a| a.contains("rotação ou escala")),
        "avisos: {:?}",
        cena.avisos
    );
}

/// M6: o UV de cada canto é o do próprio vértice (não só um dos UVs do arquivo). Um
/// triângulo com três UVs distintos, por canto, em textura sem transformação.
#[test]
fn uv_por_canto_bate_com_o_vertice() {
    let vertices = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]];
    let uvs_de_entrada = [[0.10, 0.20], [0.70, 0.30], [0.40, 0.90]];
    let mut arquivo = Arquivo::novo();
    arquivo.objetos.push(geometria(
        100,
        "T",
        &vertices,
        &[vec![0, 1, 2]],
        None,
        Some(&uvs_de_entrada),
    ));
    arquivo.objetos.push(modelo_identidade(200, "T"));
    arquivo
        .objetos
        .push(material(300, "Madeira", [0.5, 0.5, 0.5]));
    arquivo.objetos.push(textura(400, "Madeira", "madeira.png"));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(300, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo
        .conexoes
        .push(ligar_textura(400, 300, "DiffuseColor"));
    let cena = ler(&arquivo.bytes()).expect("uv por canto");
    let triangulos = &cena.malhas[0].triangulos;
    assert_eq!(triangulos.len(), 1);
    let t = &triangulos[0];
    let uvs = t.uvs.expect("o triângulo tem UV");
    for (k, posicao) in t.posicoes.iter().enumerate() {
        let vertice = vertices
            .iter()
            .position(|v| (v[0] - posicao[0]).abs() < 1e-9 && (v[1] - posicao[1]).abs() < 1e-9)
            .expect("canto de um dos vértices");
        // O FBX põe a origem da textura embaixo; a cena a quer em cima: `v` vira `1 - v`.
        let esperado = [uvs_de_entrada[vertice][0], 1.0 - uvs_de_entrada[vertice][1]];
        assert!(
            (uvs[k][0] - esperado[0]).abs() < 1e-9 && (uvs[k][1] - esperado[1]).abs() < 1e-9,
            "canto {k} (vértice {vertice}): UV {:?}, esperado {:?}",
            uvs[k],
            esperado
        );
    }
}

/// Um material Phong translúcido (cor branca e fator 0,25, que dariam alfa 0,75) com a
/// propriedade `Opacity` dada. Se o leitor ignorasse `Opacity`, o alfa seria 0,75.
fn phong_com_opacity(id: i64, nome: &str, opacidade: f64) -> String {
    format!(
        "\tMaterial: {id}, \"Material::{nome}\", \"\" {{\n\t\tVersion: 102\n\
         \t\tShadingModel: \"phong\"\n\t\tMultiLayer: 0\n\t\tProperties70:  {{\n\
         \t\t\tP: \"DiffuseColor\", \"Color\", \"\", \"A\",0.5,0.5,0.5\n\
         \t\t\tP: \"TransparentColor\", \"Color\", \"\", \"A\",1,1,1\n\
         \t\t\tP: \"TransparencyFactor\", \"Number\", \"\", \"A\",0.25\n\
         \t\t\tP: \"Opacity\", \"Number\", \"\", \"A\",{opacidade}\n\
         \t\t}}\n\t}}\n"
    )
}

/// M-d: a propriedade `Opacity` vale como alfa (0,3 sai 0,3, e não o 0,75 da cor transparente).
#[test]
fn opacity_do_material_vale_como_alfa() {
    let cena = ler(&arquivo_com_material(phong_com_opacity(300, "Vidro", 0.3))).expect("vidro");
    let cor = cor_do_primeiro_material(&cena);
    assert!(
        (cor[3] - 0.3).abs() < 1e-6,
        "alfa com Opacity 0,3: {}",
        cor[3]
    );
}

/// M-d: `Opacity` acima de 1 fica em 1 (opaco), e não passa do limite nem cai no fator.
#[test]
fn opacity_acima_de_um_fica_opaca() {
    let cena = ler(&arquivo_com_material(phong_com_opacity(300, "Vidro", 2.0))).expect("vidro");
    let cor = cor_do_primeiro_material(&cena);
    assert!(
        (cor[3] - 1.0).abs() < 1e-6,
        "alfa com Opacity 2: {}",
        cor[3]
    );
}
