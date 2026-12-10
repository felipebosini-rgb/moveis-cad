//! Leitura de arquivos FBX montados no próprio teste (ASCII e binário): eixo e unidade,
//! instâncias, hierarquia, materiais e UVs, triangulação, medição de chapa e avisos.

mod fbx_comum;
use fbx_comum::*;

use importador::cena::{Eixo, Formato};

fn assert_perto(a: f64, b: f64, tol: f64, quem: &str) {
    assert!((a - b).abs() <= tol, "{quem}: {a} não está perto de {b}");
}

fn assert_ponto_perto(a: [f64; 3], b: [f64; 3], tol: f64) {
    for k in 0..3 {
        assert!(
            (a[k] - b[k]).abs() <= tol,
            "ponto {a:?} não está perto de {b:?} (eixo {k})"
        );
    }
}

fn extensao(minimo: [f64; 3], maximo: [f64; 3]) -> [f64; 3] {
    [
        maximo[0] - minimo[0],
        maximo[1] - minimo[1],
        maximo[2] - minimo[2],
    ]
}

#[test]
fn cubo_em_cm_com_y_para_cima_mede_1000_mm_em_todos_os_eixos() {
    let cena = ler(&caixa_ascii(100.0, 100.0, 100.0, Some(1.0))).expect("leitura");
    assert_eq!(cena.formato, Formato::Fbx);
    assert_eq!(cena.eixo_para_cima, Eixo::Z);
    assert_eq!(cena.mm_por_unidade, 10.0);
    assert!(cena.unidade_informada);
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.malhas[0].triangulos.len(), 12);
    // Y para cima no arquivo vira Z para cima no mundo: a caixa vai de Y = -1000 a 0.
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    assert_ponto_perto(extensao(minimo, maximo), [1000.0; 3], 1e-6);
    assert_perto(minimo[2], 0.0, 1e-6, "base no piso");
}

#[test]
fn caixa_200_100_50_com_y_para_cima_fica_com_a_altura_no_eixo_z() {
    // Na caixa, X = 200 cm, Y (para cima no arquivo) = 100 cm e Z = 50 cm. No mundo, o
    // lado de 100 cm tem que estar no eixo Z (a altura), e o de 50 cm no eixo Y.
    let cena = ler(&caixa_ascii(200.0, 100.0, 50.0, Some(1.0))).expect("leitura");
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    let ext = extensao(minimo, maximo);
    assert_perto(ext[0], 2000.0, 1e-6, "largura (X)");
    assert_perto(ext[1], 500.0, 1e-6, "profundidade (Y)");
    assert_perto(ext[2], 1000.0, 1e-6, "altura (Z)");
    assert_perto(minimo[2], 0.0, 1e-6, "base no piso");
}

#[test]
fn unidade_de_metros_no_arquivo_vale_1000_mm_por_unidade() {
    let cena = ler(&caixa_ascii(1.0, 1.0, 1.0, Some(100.0))).expect("leitura");
    assert_eq!(cena.mm_por_unidade, 1000.0);
    assert!(cena.unidade_informada);
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    assert_ponto_perto(extensao(minimo, maximo), [1000.0; 3], 1e-6);
}

#[test]
fn dois_nos_com_a_mesma_geometria_compartilham_um_indice_de_malha() {
    let (vertices, faces) = caixa(100.0, 100.0, 100.0);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "Cubo", &vertices, &faces, None, None));
    arquivo.objetos.push(modelo_identidade(200, "A"));
    arquivo
        .objetos
        .push(modelo(201, "B", [1000.0, 0.0, 0.0], [0.0; 3], [1.0; 3]));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(100, 201));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo.conexoes.push(ligar(201, 0));
    let cena = ler(&arquivo.bytes()).expect("leitura");
    assert_eq!(cena.malhas.len(), 1, "uma malha só para as duas instâncias");
    assert_eq!(cena.nos.len(), 2);
    assert_eq!(cena.nos[0].malha, Some(0));
    assert_eq!(cena.nos[1].malha, Some(0));
    let (_, max_a) = caixa_no_mundo_mm(&cena, 0);
    let (min_b, _) = caixa_no_mundo_mm(&cena, 1);
    assert_perto(max_a[0], 1000.0, 1e-6, "instância A");
    assert_perto(min_b[0], 10000.0, 1e-6, "instância B deslocada");
}

#[test]
fn hierarquia_com_translacao_rotacao_e_escala_compoe_as_matrizes() {
    // Cubo de 1 cm. Filho: escala (2, 1, 1), depois rotação de 90° em torno de Z (do X
    // para o Y no arquivo). Pai: translação (10, 5, 0) cm. Com Y para cima, o ponto
    // (1, 0, 0) vira, no arquivo, (10, 7, 0), e no mundo (10, 0, 7) cm = (100, 0, 70) mm.
    let (vertices, faces) = caixa(1.0, 1.0, 1.0);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "Cubo", &vertices, &faces, None, None));
    arquivo
        .objetos
        .push(modelo(300, "Pai", [10.0, 5.0, 0.0], [0.0; 3], [1.0; 3]));
    arquivo.objetos.push(modelo(
        301,
        "Filho",
        [0.0; 3],
        [0.0, 0.0, 90.0],
        [2.0, 1.0, 1.0],
    ));
    arquivo.conexoes.push(ligar(301, 300));
    arquivo.conexoes.push(ligar(300, 0));
    arquivo.conexoes.push(ligar(100, 301));
    let cena = ler(&arquivo.bytes()).expect("leitura");
    assert_eq!(cena.nos.len(), 2);
    let filho = cena
        .nos
        .iter()
        .position(|n| n.malha.is_some())
        .expect("nó com malha");
    assert_eq!(
        cena.nos[filho].pai.map(|p| cena.nos[p].nome.clone()),
        Some(Some("Pai".into()))
    );
    let no = &cena.nos[filho];
    let ponto = aplicar(&no.matriz_global, [1.0, 0.0, 0.0]);
    let mundo_mm = [
        ponto[0] * cena.mm_por_unidade,
        ponto[1] * cena.mm_por_unidade,
        ponto[2] * cena.mm_por_unidade,
    ];
    assert_ponto_perto(mundo_mm, [100.0, 0.0, 70.0], 1e-6);
}

#[test]
fn material_com_cor_textura_relativa_e_uv_nos_triangulos() {
    // Um quadrado de 1 cm (dois triângulos) com material de cor difusa e textura.
    let vertices = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ];
    let faces = vec![vec![0, 1, 2, 3]];
    let uvs = [[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]];
    let mut arquivo = Arquivo::novo();
    arquivo.objetos.push(geometria(
        100,
        "Quadrado",
        &vertices,
        &faces,
        Some(&[0]),
        Some(&uvs),
    ));
    arquivo.objetos.push(modelo_identidade(200, "Quadrado"));
    arquivo
        .objetos
        .push(material(300, "Madeira", [0.8, 0.2, 0.1]));
    arquivo.objetos.push(textura(400, "Madeira", "madeira.png"));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(300, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo
        .conexoes
        .push(ligar_textura(400, 300, "DiffuseColor"));
    let cena = ler(&arquivo.bytes()).expect("leitura");
    assert_eq!(cena.materiais.len(), 1);
    let m = &cena.materiais[0];
    assert_perto(m.cor_base[0], 0.8, 1e-9, "vermelho");
    assert_perto(m.cor_base[1], 0.2, 1e-9, "verde");
    assert_perto(m.cor_base[2], 0.1, 1e-9, "azul");
    assert_eq!(m.textura_cor_base, Some(0));
    assert_eq!(cena.texturas[0].arquivo.as_deref(), Some("madeira.png"));
    let triangulos = &cena.malhas[0].triangulos;
    assert_eq!(triangulos.len(), 2);
    for t in triangulos {
        assert_eq!(t.material, Some(0));
        let uv = t.uvs.expect("UV no triângulo com textura");
        for par in uv {
            assert!(uvs.contains(&par), "UV {par:?} não é um dos da entrada");
        }
    }
}

#[test]
fn material_sem_textura_nao_leva_uv() {
    let vertices = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ];
    let faces = vec![vec![0, 1, 2, 3]];
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mut arquivo = Arquivo::novo();
    arquivo.objetos.push(geometria(
        100,
        "Quadrado",
        &vertices,
        &faces,
        Some(&[0]),
        Some(&uvs),
    ));
    arquivo.objetos.push(modelo_identidade(200, "Quadrado"));
    arquivo.objetos.push(material(300, "Liso", [0.5, 0.5, 0.5]));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(300, 200));
    arquivo.conexoes.push(ligar(200, 0));
    let cena = ler(&arquivo.bytes()).expect("leitura");
    assert_eq!(cena.materiais[0].textura_cor_base, None);
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()));
}

#[test]
fn quad_e_poligono_de_cinco_lados_sao_triangulados_sem_perder_area() {
    // Quadrado de área 1 e pentágono convexo de área 2,5 (em cm): a soma das áreas dos
    // triângulos tem que ser 3,5, e são 2 + 3 = 5 triângulos.
    let vertices = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [2.0, 0.0, 0.0],
        [3.0, 0.0, 0.0],
        [3.5, 1.0, 0.0],
        [2.5, 2.0, 0.0],
        [1.5, 1.0, 0.0],
    ];
    let faces = vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7, 8]];
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "Mistura", &vertices, &faces, None, None));
    arquivo.objetos.push(modelo_identidade(200, "Mistura"));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(200, 0));
    let cena = ler(&arquivo.bytes()).expect("leitura");
    let triangulos = &cena.malhas[0].triangulos;
    assert_eq!(triangulos.len(), 5);
    let area: f64 = triangulos
        .iter()
        .map(|t| {
            let [a, b, c] = t.posicoes;
            0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs()
        })
        .sum();
    assert_perto(area, 3.5, 1e-9, "área total");
}

#[test]
fn chapa_de_600_400_18_mm_em_cm_e_candidata() {
    let cena = ler(&caixa_ascii(60.0, 40.0, 1.8, Some(1.0))).expect("leitura");
    let candidata = cena.nos[0].candidata.as_ref().expect("chapa reconhecida");
    assert_perto(candidata.comprimento_mm, 600.0, 1.0, "comprimento");
    assert_perto(candidata.largura_mm, 400.0, 1.0, "largura");
    assert_perto(candidata.espessura_mm, 18.0, 1.0, "espessura");
}

#[test]
fn chapa_sem_unidade_no_arquivo_usa_o_padrao_e_avisa() {
    let cena = ler(&caixa_ascii(600.0, 400.0, 18.0, None)).expect("leitura");
    assert!(!cena.unidade_informada);
    assert_eq!(cena.mm_por_unidade, 1.0);
    assert!(cena.avisos.iter().any(|a| a.contains("UnitScaleFactor")));
    let candidata = cena.nos[0].candidata.as_ref().expect("chapa reconhecida");
    assert_perto(candidata.comprimento_mm, 600.0, 1.0, "comprimento");
}

#[test]
fn sem_unitscalefactor_vale_a_unidade_padrao_das_opcoes() {
    let opcoes = Opcoes {
        mm_por_unidade_padrao: 10.0,
        ..Opcoes::default()
    };
    let cena = ler_com(&caixa_ascii(1.0, 1.0, 1.0, None), &opcoes).expect("leitura");
    assert_eq!(cena.mm_por_unidade, 10.0);
    assert!(!cena.unidade_informada);
}

#[test]
fn camera_e_ignorada_com_aviso() {
    let mut arquivo = Arquivo::novo();
    arquivo.objetos.push(
        "\tNodeAttribute: 500, \"NodeAttribute::Cam\", \"Camera\" {\n\t\tTypeFlags: \"Camera\"\n\t}\n"
            .to_string(),
    );
    arquivo
        .objetos
        .push("\tModel: 300, \"Model::Cam\", \"Camera\" {\n\t\tVersion: 232\n\t}\n".to_string());
    arquivo.conexoes.push(ligar(500, 300));
    arquivo.conexoes.push(ligar(300, 0));
    let cena = ler(&arquivo.bytes()).expect("leitura");
    assert!(cena.malhas.is_empty());
    assert!(
        cena.avisos.iter().any(|a| a.contains("câmera")),
        "avisos: {:?}",
        cena.avisos
    );
}

#[test]
fn translacao_geometrica_do_modelo_entra_na_malha() {
    // O cubo de 1 cm na origem, com translação geométrica de 1 cm em X: a malha fica
    // em X de 1 a 2 cm, ou seja, de 10 a 20 mm no mundo.
    let (vertices, faces) = caixa(1.0, 1.0, 1.0);
    let modelo_com_geo = "\tModel: 200, \"Model::Cubo\", \"Mesh\" {\n\t\tVersion: 232\n\
        \t\tProperties70:  {\n\
        \t\t\tP: \"GeometricTranslation\", \"Vector3D\", \"Vector\", \"\",1,0,0\n\t\t}\n\
        \t\tShading: T\n\t\tCulling: \"CullingOff\"\n\t}\n";
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "Cubo", &vertices, &faces, None, None));
    arquivo.objetos.push(modelo_com_geo.to_string());
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(200, 0));
    let cena = ler(&arquivo.bytes()).expect("leitura");
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    assert_perto(minimo[0], 10.0, 1e-6, "X mínimo");
    assert_perto(maximo[0], 20.0, 1e-6, "X máximo");
}

#[test]
fn fbx_binario_com_cubo_le_a_mesma_medida() {
    let cena = ler(&caixa_binaria(100.0, 100.0, 100.0, 1.0)).expect("leitura binária");
    assert_eq!(cena.formato, Formato::Fbx);
    assert_eq!(cena.mm_por_unidade, 10.0);
    assert!(cena.unidade_informada);
    assert_eq!(cena.malhas[0].triangulos.len(), 12);
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    assert_ponto_perto(extensao(minimo, maximo), [1000.0; 3], 1e-6);
    assert_perto(minimo[2], 0.0, 1e-6, "base no piso");
}

#[test]
fn gerador_vem_do_cabecalho_do_arquivo() {
    let cena = ler(&caixa_ascii(1.0, 1.0, 1.0, Some(1.0))).expect("leitura");
    assert_eq!(cena.gerador.as_deref(), Some("Teste do Axiordos"));
}
