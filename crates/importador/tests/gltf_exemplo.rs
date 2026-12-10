//! Leitura do arquivo real `tests/dados/exemplo.glb`, exportado pelo plugin do
//! SketchUp (armário de exemplo, um espelhado e um conjunto cisalhado).

mod gltf_comum;
use gltf_comum::*;

use importador::gltf::Cena;

const EXEMPLO: &[u8] = include_bytes!("dados/exemplo.glb");

fn ler_exemplo() -> Cena {
    ler_glb(EXEMPLO, &Opcoes::default()).expect("exemplo.glb deveria ser lido")
}

/// `extras.axiordos_arq.bbox_mm` do nó, ordenado do maior para o menor.
fn bbox_ordenado(cena: &Cena, no: usize) -> [f64; 3] {
    let bbox = cena.nos[no]
        .extras
        .as_ref()
        .and_then(|e| e["axiordos_arq"]["bbox_mm"].as_array())
        .unwrap_or_else(|| panic!("nó {no} sem bbox_mm"));
    let mut v: Vec<f64> = bbox.iter().map(|x| x.as_f64().unwrap()).collect();
    assert_eq!(v.len(), 3);
    v.sort_by(|a, b| b.total_cmp(a));
    [v[0], v[1], v[2]]
}

#[test]
fn estrutura_da_cena() {
    let cena = ler_exemplo();
    assert_eq!(cena.nos.len(), 14);
    assert_eq!(cena.malhas.len(), 6);
    assert_eq!(cena.raizes, vec![0, 6, 12]);
    let nomes: Vec<_> = cena
        .materiais
        .iter()
        .map(|m| m.nome.as_deref().unwrap())
        .collect();
    assert_eq!(nomes, ["Branco", "Madeira"]);
    assert_eq!(
        cena.gerador.as_deref(),
        Some("FurnitureCad SketchUp Exporter 0.1.0")
    );
    let extras = cena.extras.as_ref().expect("asset.extras");
    assert_eq!(extras["axiordos_arq"]["model_units"], "mm");

    // Nós em pré-ordem: o índice em `nos` coincide com o do arquivo neste exemplo.
    for (i, no) in cena.nos.iter().enumerate() {
        assert_eq!(no.indice_origem, i);
    }
    assert_eq!(cena.nos[0].filhos, vec![1, 2, 3, 4, 5]);
    assert_eq!(cena.nos[6].filhos, vec![7, 8, 9, 10, 11]);
    assert_eq!(cena.nos[12].filhos, vec![13]);
    assert_eq!(cena.nos[13].pai, Some(12));
    assert_eq!(cena.nos[3].pai, Some(0));
    assert_eq!(cena.nos[0].pai, None);
    assert_eq!(cena.nos[1].nome.as_deref(), Some("Lateral esquerda"));
    assert_eq!(cena.nos[12].nome.as_deref(), Some("Conjunto cisalhado"));
    assert_eq!(cena.nos[13].nome.as_deref(), Some("Peça filha"));
}

#[test]
fn nos_sem_malha_nao_tem_candidata() {
    let cena = ler_exemplo();
    for i in [0, 6] {
        assert_eq!(cena.nos[i].malha, None);
        assert!(cena.nos[i].candidata.is_none(), "nó {i}");
    }
}

#[test]
fn pecas_dao_candidata_retangular_com_as_medidas_do_bbox() {
    let cena = ler_exemplo();
    let esperadas: [(usize, [f64; 3]); 10] = [
        (1, [800.0, 500.0, 18.0]),
        (2, [800.0, 500.0, 18.0]),
        (3, [564.0, 480.0, 18.0]),
        (4, [600.0, 500.0, 18.0]),
        (5, [700.0, 564.0, 18.0]),
        (7, [800.0, 500.0, 18.0]),
        (8, [800.0, 500.0, 18.0]),
        (9, [564.0, 480.0, 18.0]),
        (10, [600.0, 500.0, 18.0]),
        (11, [700.0, 564.0, 18.0]),
    ];
    for (no, fixo) in esperadas {
        let c = cena.nos[no]
            .candidata
            .unwrap_or_else(|| panic!("nó {no} deveria ser candidata"));
        // Números do contrato (conferidos à mão) e os do próprio arquivo.
        assert_medidas(&c, fixo, 0.01);
        assert_medidas(&c, bbox_ordenado(&cena, no), 0.01);
        assert!(c.retangular, "nó {no} deveria ser retangular");
        assert!(c.espessura_constante, "nó {no}");
    }
}

#[test]
fn laterais_usam_a_mesma_malha_e_a_direita_fica_582_mm_adiante() {
    let cena = ler_exemplo();
    assert_eq!(cena.nos[1].malha, cena.nos[2].malha);
    let a = cena.nos[1].candidata.unwrap().centro;
    let b = cena.nos[2].candidata.unwrap().centro;
    let esperado = [582.0, 0.0, 0.0];
    for i in 0..3 {
        assert_perto(b[i] - a[i], esperado[i], 0.01, "deslocamento do centro");
    }
}

#[test]
fn armario_espelhado_fica_espelhado_em_x() {
    let cena = ler_exemplo();
    // A matriz do nó 6 tem escala -1 em X; a global dos filhos a herda.
    assert_eq!(cena.nos[6].matriz_local[0], -1.0);
    assert_eq!(cena.nos[7].matriz_global[0], -1.0);
    let a = cena.nos[7].candidata.unwrap().centro;
    let b = cena.nos[8].candidata.unwrap().centro;
    // A lateral direita fica 582 mm para o lado negativo de X.
    assert_perto(b[0] - a[0], -582.0, 0.01, "deslocamento X espelhado");
    assert_perto(b[1] - a[1], 0.0, 0.01, "deslocamento Y");
    assert_perto(b[2] - a[2], 0.0, 0.01, "deslocamento Z");
    // O armário original e o espelhado ficam em lados opostos do plano x = -50 mm
    // (translação -0,1 m no nó espelhado): lateral esquerda original em x = 0..18.
    let original = cena.nos[1].candidata.unwrap().centro;
    assert_perto(original[0], 9.0, 0.01, "centro X da lateral original");
    assert_perto(a[0], -100.0 - 9.0, 0.01, "centro X da lateral espelhada");
}

#[test]
fn porta_tem_material_madeira_e_veio() {
    let cena = ler_exemplo();
    let malha = &cena.malhas[cena.nos[5].malha.unwrap()];
    assert!(malha.triangulos.iter().all(|t| t.material == Some(1)));
    assert!(malha.triangulos.iter().all(|t| t.uvs.is_some()));
    let c = cena.nos[5].candidata.unwrap();
    assert_eq!(c.material, Some(1));
    let veio = c.veio.expect("a porta tem textura: o veio deveria vir");
    // O veio está no plano da face: perpendicular ao eixo da espessura.
    let d = veio.direcao;
    let e = c.eixo_espessura;
    assert_perto(
        d[0] * e[0] + d[1] * e[1] + d[2] * e[2],
        0.0,
        1e-6,
        "veio no plano",
    );
    // O veio acompanha o eixo X do modelo (U da textura cresce ao longo de X; a Porta
    // só tem translação, então o espaço global tem os mesmos eixos). Vale a menos de sinal.
    assert_perto(d[0].abs(), 1.0, 1e-6, "veio ao longo de X");
    assert_perto(d[1], 0.0, 1e-6, "veio sem componente Y");
    assert_perto(d[2], 0.0, 1e-6, "veio sem componente Z");
    // Madeira: material 1 tem textura de cor base (textura 0).
    assert_eq!(cena.materiais[1].textura_cor_base, Some(0));
    assert_eq!(cena.materiais[0].textura_cor_base, None);
    let c0 = cena.materiais[0].cor_base;
    // O arquivo guarda o fator linear de 240/255 (sRGB): a cena volta para 240/255.
    assert_perto(c0[0], 240.0 / 255.0, 1e-12, "cor base R");
    assert_perto(c0[3], 1.0, 1e-12, "cor base A");
    // As demais peças (material 0, sem UV) não têm veio.
    assert!(cena.nos[1].candidata.unwrap().veio.is_none());
    assert_eq!(cena.nos[1].candidata.unwrap().material, Some(0));
}

/// Nó 12, "Conjunto cisalhado": a medição devolve uma candidata **não retangular**.
///
/// As matrizes dos nós 12 e 13 são identidades: o exportador "assou" o cisalhamento
/// nos vértices. A malha do nó 12 é um prisma de espessura constante: duas faces
/// paralelas em y = 0 e y = 0,2 m e quatro laterais verticais. O contorno é um losango
/// no plano XZ, com vértices (0,8; 0), (0,517; -0,141), (0,8; -0,283) e (1,083; -0,141),
/// isto é, diagonais de 565,7 mm e 282,8 mm e lados de 316,2 mm, o que dá ângulos de
/// 53 e 127 graus (cosseno 0,6 entre lados).
///
/// Todo triângulo é paralelo às faces ou perpendicular a elas, e a espessura (200 mm)
/// é menor que a largura: `medir` aceita, com `espessura_constante` e sem
/// `retangular`, que é o aviso certo para um contorno que não é retângulo. O
/// retângulo envolvente de menor área acompanha um lado do losango: comprimento
/// 1,6 x 316,2 = 505,96 mm e largura 0,8 x 316,2 = 252,98 mm (área 128.000 mm2, menor
/// que a dos 160.000 mm2 do retângulo alinhado às diagonais). Os números abaixo
/// foram conferidos à mão a partir dos vértices.
#[test]
fn no_12_conjunto_cisalhado_e_um_prisma_de_contorno_losango() {
    let cena = ler_exemplo();
    let no = &cena.nos[12];
    assert_eq!(no.matriz_global[0], 1.0);
    assert_eq!(no.matriz_global[12..15], [0.0, 0.0, 0.0]);
    let c = no.candidata.expect("prisma de espessura constante");
    let lado = 100_000f64.sqrt(); // 316,23 mm
    assert_medidas(&c, [1.6 * lado, 0.8 * lado, 200.0], 0.01);
    assert!(!c.retangular, "o contorno é um losango");
    assert!(c.espessura_constante);
    // Espessura ao longo de Y (as faces paralelas estão em y = 0 e y = 0,2 m).
    assert_perto(c.eixo_espessura[1].abs(), 1.0, 1e-9, "eixo da espessura");
    // Centro do losango no plano XZ e a meia espessura em Y.
    assert_perto(c.centro[0], 800.0, 0.01, "centro x");
    assert_perto(c.centro[1], 100.0, 0.01, "centro y");
    assert_perto(c.centro[2], -100.0 * 2f64.sqrt(), 0.01, "centro z");
}

/// Nó 13, "Peça filha": `candidata` é `None`, e é o resultado certo.
///
/// É a "Lateral" (800 x 500 x 18) depois do cisalhamento, também assada nos vértices
/// (matriz identidade). Ficou um prisma de 800 mm de altura (Y de 0,4 a 1,2 m) cuja
/// seção no plano XZ é um paralelogramo de lados 790,6 mm e 28,5 mm, com cosseno -0,6
/// entre eles (ângulo de 127 graus). As faces grandes são paralelas, mas as duas
/// faces das pontas ficam inclinadas 37 graus em relação à perpendicular: a peça só
/// existiria como chapa com cortes em ângulo (esquadro de 53 graus nas pontas), que
/// não é uma chapa retangular com laterais retas. A regra de `medir` ("laterais
/// inclinadas além da tolerância não são chapa") devolve `None`, em vez de uma
/// medida errada de aparência confiável.
#[test]
fn no_13_peca_filha_cisalhada_nao_e_chapa() {
    let cena = ler_exemplo();
    let no = &cena.nos[13];
    assert_eq!(no.matriz_global[0], 1.0);
    assert_eq!(no.matriz_global[12..15], [0.0, 0.0, 0.0]);
    assert!(no.candidata.is_none());

    // Confere pelos vértices que a seção mesmo é um paralelogramo oblíquo: os lados que
    // saem do vértice (0,8; 0,4; 0) formam cosseno -0,6.
    let malha = &cena.malhas[no.malha.unwrap()];
    let t = &malha.triangulos[0].posicoes; // face y = 0,4 m: (0,8; 0,4; 0) é t[0]
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let ponto_p3 = malha.triangulos[1].posicoes[2]; // vértice (0,8255; 0,4; -0,0127)
    let lado_comprido = sub(t[1], t[0]);
    let lado_curto = sub(ponto_p3, t[0]);
    let dot: f64 = (0..3).map(|i| lado_comprido[i] * lado_curto[i]).sum();
    let norma = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    assert_perto(
        norma(lado_comprido) * 1000.0,
        790.57,
        0.01,
        "lado comprido (mm)",
    );
    assert_perto(norma(lado_curto) * 1000.0, 28.46, 0.01, "lado curto (mm)");
    assert_perto(
        dot / (norma(lado_comprido) * norma(lado_curto)),
        -0.6,
        1e-5,
        "cosseno",
    );
}
