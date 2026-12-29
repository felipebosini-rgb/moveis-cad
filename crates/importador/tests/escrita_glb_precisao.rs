//! Precisão da versão limpa GLB longe da origem (N6): a posição de cada vértice relida tem de
//! ficar a menos de 0,01 mm do original, mesmo a vários km da origem. As posições em f32 em metros
//! perdiam 0,22 mm a 5 km; a malha agora é gravada relativa ao centro dela e o deslocamento vai na
//! matriz do nó (f64).
//!
//! Os testes da segunda metade provam a correção do defeito em que as peças de dentro de um nó
//! com malha longe saíam do lugar ao serem importadas: o filho de um nó deslocado leva o
//! compensador `T(-c)` na própria matriz gravada.

use importador::candidatas::Triangulo;
use importador::cena::{Cena, CenaBruta, Eixo, Formato, Malha, NoBruto, Opcoes, montar};
use importador::escrita_glb::escrever_glb;
use importador::gltf::ler_glb;
use std::collections::BTreeMap;

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Caixa de `largura × altura × profundidade` (mm) com os vértices já deslocados por `origem`
/// (mm), como um OBJ grava quando o bloco está longe da origem.
fn caixa_em(origem: [f64; 3], largura: f64, altura: f64, profundidade: f64) -> Vec<Triangulo> {
    let p = [
        [0.0, 0.0, 0.0],
        [largura, 0.0, 0.0],
        [largura, altura, 0.0],
        [0.0, altura, 0.0],
        [0.0, 0.0, profundidade],
        [largura, 0.0, profundidade],
        [largura, altura, profundidade],
        [0.0, altura, profundidade],
    ]
    .map(|v| [v[0] + origem[0], v[1] + origem[1], v[2] + origem[2]]);
    let faces = [
        (0, 2, 1),
        (0, 3, 2),
        (4, 5, 6),
        (4, 6, 7),
        (0, 1, 5),
        (0, 5, 4),
        (3, 7, 6),
        (3, 6, 2),
        (0, 4, 7),
        (0, 7, 3),
        (1, 2, 6),
        (1, 6, 5),
    ];
    faces
        .into_iter()
        .map(|(a, b, c)| Triangulo {
            posicoes: [p[a], p[b], p[c]],
            material: None,
            uvs: None,
            uv_para_veio: true,
        })
        .collect()
}

fn cena_mm(triangulos: Vec<Triangulo>) -> Cena {
    let bruta = CenaBruta {
        formato: Formato::Obj,
        nos: vec![NoBruto {
            nome: Some("Bloco".into()),
            filhos: Vec::new(),
            matriz_local: IDENTIDADE,
            malha: Some(0),
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("Bloco".into()),
            triangulos,
            extras: None,
        }],
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    montar(bruta, &Opcoes::default()).expect("montar cena")
}

/// Vértices no mundo (mm), depois de aplicar a matriz global do nó.
fn vertices_mm(cena: &Cena) -> Vec<[f64; 3]> {
    let mut pts = Vec::new();
    for no in &cena.nos {
        let Some(m) = no.malha else { continue };
        for tri in &cena.malhas[m].triangulos {
            for v in tri.posicoes {
                let w = &no.matriz_global;
                let x = w[0] * v[0] + w[4] * v[1] + w[8] * v[2] + w[12];
                let y = w[1] * v[0] + w[5] * v[1] + w[9] * v[2] + w[13];
                let z = w[2] * v[0] + w[6] * v[1] + w[10] * v[2] + w[14];
                pts.push([
                    x * cena.mm_por_unidade,
                    y * cena.mm_por_unidade,
                    z * cena.mm_por_unidade,
                ]);
            }
        }
    }
    pts
}

/// Maior distância (mm) de um vértice relido ao vértice original mais próximo.
fn erro_maximo_mm(original: &[[f64; 3]], relido: &[[f64; 3]]) -> f64 {
    relido
        .iter()
        .map(|r| {
            original
                .iter()
                .map(|o| {
                    ((o[0] - r[0]).powi(2) + (o[1] - r[1]).powi(2) + (o[2] - r[2]).powi(2)).sqrt()
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

fn erro_ida_e_volta_mm(distancia_mm: f64) -> f64 {
    let origem = [distancia_mm, distancia_mm, 0.0];
    let original = cena_mm(caixa_em(origem, 600.0, 400.0, 18.0));
    let esperados = vertices_mm(&original);
    let bytes = escrever_glb(&original).expect("escrever GLB");
    let relida = ler_glb(&bytes, &Opcoes::default()).expect("ler GLB");
    erro_maximo_mm(&esperados, &vertices_mm(&relida))
}

#[test]
fn vertices_ficam_a_menos_de_centesimo_de_mm_de_1_a_9_km() {
    for km in [1.0, 5.0, 9.0] {
        let erro = erro_ida_e_volta_mm(km * 1_000_000.0);
        assert!(
            erro < 0.01,
            "a {km} km da origem o erro de ida e volta é {erro:.6} mm (limite 0,01 mm)"
        );
    }
}

#[test]
fn bloco_perto_da_origem_continua_exato() {
    let erro = erro_ida_e_volta_mm(0.0);
    assert!(erro < 0.001, "perto da origem o erro é {erro:.6} mm");
}

// ---------------------------------------------------------------------------------------------
// Peças de dentro de um nó com malha longe: cada nó compara os próprios vértices no mundo.
// ---------------------------------------------------------------------------------------------

/// Matriz de translação (mm), em ordem coluna-maior.
fn translacao(x: f64, y: f64, z: f64) -> [f64; 16] {
    let mut m = IDENTIDADE;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

/// Gira `graus` em torno de Z e aplica a escala uniforme `escala` (coluna-maior).
fn girada_e_escalada_z(graus: f64, escala: f64) -> [f64; 16] {
    let (seno, cosseno) = graus.to_radians().sin_cos();
    [
        cosseno * escala,
        seno * escala,
        0.0,
        0.0,
        -seno * escala,
        cosseno * escala,
        0.0,
        0.0,
        0.0,
        0.0,
        escala,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

fn no_bruto(nome: &str, filhos: &[usize], matriz: [f64; 16], malha: Option<usize>) -> NoBruto {
    NoBruto {
        nome: Some(nome.into()),
        filhos: filhos.to_vec(),
        matriz_local: matriz,
        malha,
        extras: None,
    }
}

fn malha_bruta(nome: &str, triangulos: Vec<Triangulo>) -> Malha {
    Malha {
        nome: Some(nome.into()),
        triangulos,
        extras: None,
    }
}

/// Cena em mm; as raízes são os nós que não são filhos de ninguém. Os nomes dos nós são únicos.
fn cena_de_teste(nos: Vec<NoBruto>, malhas: Vec<Malha>) -> Cena {
    let filhos: Vec<usize> = nos.iter().flat_map(|n| n.filhos.iter().copied()).collect();
    let raizes = (0..nos.len()).filter(|i| !filhos.contains(i)).collect();
    let bruta = CenaBruta {
        formato: Formato::Obj,
        nos,
        raizes,
        malhas,
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    montar(bruta, &Opcoes::default()).expect("montar cena")
}

/// Vértices de cada nó no mundo (mm), pelo nome do nó; vazio nos nós sem malha.
fn vertices_por_no_mm(cena: &Cena) -> BTreeMap<String, Vec<[f64; 3]>> {
    let mut mapa = BTreeMap::new();
    for (i, no) in cena.nos.iter().enumerate() {
        let nome = no.nome.clone().unwrap_or_else(|| format!("sem nome {i}"));
        let mut pts = Vec::new();
        if let Some(m) = no.malha {
            for tri in &cena.malhas[m].triangulos {
                for v in tri.posicoes {
                    let w = &no.matriz_global;
                    let x = w[0] * v[0] + w[4] * v[1] + w[8] * v[2] + w[12];
                    let y = w[1] * v[0] + w[5] * v[1] + w[9] * v[2] + w[13];
                    let z = w[2] * v[0] + w[6] * v[1] + w[10] * v[2] + w[14];
                    pts.push([
                        x * cena.mm_por_unidade,
                        y * cena.mm_por_unidade,
                        z * cena.mm_por_unidade,
                    ]);
                }
            }
        }
        mapa.insert(nome, pts);
    }
    mapa
}

/// Maior erro (mm) entre os nós de mesmo nome das duas cenas, nos dois sentidos; devolve o
/// nome do pior nó e o erro.
fn pior_erro_por_no_mm(original: &Cena, relida: &Cena) -> (String, f64) {
    let antes = vertices_por_no_mm(original);
    let depois = vertices_por_no_mm(relida);
    assert_eq!(
        antes.keys().collect::<Vec<_>>(),
        depois.keys().collect::<Vec<_>>(),
        "a cena relida tem de ter os mesmos nós"
    );
    let mut pior = (String::new(), 0.0);
    for (nome, va) in &antes {
        let vb = &depois[nome];
        let erro = if va.is_empty() == vb.is_empty() {
            erro_maximo_mm(va, vb).max(erro_maximo_mm(vb, va))
        } else {
            f64::INFINITY
        };
        if erro > pior.1 {
            pior = (nome.clone(), erro);
        }
    }
    pior
}

fn afirmar_no_lugar(original: &Cena, relida: &Cena) {
    let (nome, erro) = pior_erro_por_no_mm(original, relida);
    assert!(
        erro < 0.01,
        "o nó '{nome}' saiu do lugar: erro de {erro:.6} mm (limite 0,01 mm)"
    );
}

fn ida_e_volta(cena: &Cena) -> Cena {
    let bytes = escrever_glb(cena).expect("escrever GLB");
    ler_glb(&bytes, &Opcoes::default()).expect("ler GLB")
}

/// Pai com malha a 300 m em X e filho com malha perto da origem, deslocado 1 m em X.
fn cena_pai_longe_filho_perto() -> Cena {
    cena_de_teste(
        vec![
            no_bruto("Pai", &[1], IDENTIDADE, Some(0)),
            no_bruto("Filho", &[], translacao(1000.0, 0.0, 0.0), Some(1)),
        ],
        vec![
            malha_bruta("Pai", caixa_em([300_000.0, 0.0, 0.0], 600.0, 400.0, 18.0)),
            malha_bruta("Filho", caixa_em([0.0; 3], 200.0, 150.0, 100.0)),
        ],
    )
}

/// Pai girado 37° em Z e escalado 2, com malha a 300 m; filho e neto com malha perto da origem.
fn cena_girada_com_neto() -> Cena {
    let mut pai = girada_e_escalada_z(37.0, 2.0);
    pai[12] = 1000.0;
    pai[13] = -2000.0;
    pai[14] = 300.0;
    cena_de_teste(
        vec![
            no_bruto("Pai", &[1], pai, Some(0)),
            no_bruto("Filho", &[2], translacao(4000.0, 0.0, 0.0), Some(1)),
            no_bruto("Neto", &[], translacao(0.0, 3000.0, 0.0), Some(2)),
        ],
        vec![
            malha_bruta("Pai", caixa_em([300_000.0, 0.0, 0.0], 600.0, 400.0, 18.0)),
            malha_bruta("Filho", caixa_em([0.0; 3], 200.0, 150.0, 100.0)),
            malha_bruta("Neto", caixa_em([0.0; 3], 80.0, 80.0, 80.0)),
        ],
    )
}

/// Pai com malha a 300 m em +X e filho com malha a 250 m em -Y, com matriz própria.
fn cena_pai_e_filho_longe() -> Cena {
    cena_de_teste(
        vec![
            no_bruto("Pai", &[1], IDENTIDADE, Some(0)),
            no_bruto("Filho", &[], translacao(0.0, 0.0, 500.0), Some(1)),
        ],
        vec![
            malha_bruta("Pai", caixa_em([300_000.0, 0.0, 0.0], 600.0, 400.0, 18.0)),
            malha_bruta(
                "Filho",
                caixa_em([0.0, -250_000.0, 0.0], 300.0, 300.0, 300.0),
            ),
        ],
    )
}

/// Uma malha longe (a 300 m em X) usada pelos nós A e B; cada um tem um filho com malha perto.
fn cena_malha_compartilhada() -> Cena {
    cena_de_teste(
        vec![
            no_bruto("Raiz", &[1, 3], IDENTIDADE, None),
            no_bruto("A", &[2], translacao(1000.0, 0.0, 0.0), Some(0)),
            no_bruto("CA", &[], translacao(0.0, 500.0, 0.0), Some(1)),
            no_bruto("B", &[4], translacao(-2000.0, 0.0, 0.0), Some(0)),
            no_bruto("CB", &[], translacao(0.0, 0.0, 700.0), Some(2)),
        ],
        vec![
            malha_bruta("Longe", caixa_em([300_000.0, 0.0, 0.0], 600.0, 400.0, 18.0)),
            malha_bruta("PertoA", caixa_em([0.0; 3], 100.0, 100.0, 100.0)),
            malha_bruta("PertoB", caixa_em([0.0; 3], 120.0, 120.0, 120.0)),
        ],
    )
}

/// Pai com malha longe e filho com matriz identidade (sem matriz gravada).
fn cena_filho_identidade() -> Cena {
    cena_de_teste(
        vec![
            no_bruto("Pai", &[1], IDENTIDADE, Some(0)),
            no_bruto("Filho", &[], IDENTIDADE, Some(1)),
        ],
        vec![
            malha_bruta("Pai", caixa_em([300_000.0, 0.0, 0.0], 600.0, 400.0, 18.0)),
            malha_bruta("Filho", caixa_em([0.0; 3], 100.0, 100.0, 100.0)),
        ],
    )
}

/// Pai espelhado em X (escala -1) e deslocado 0,5 m, com malha longe.
fn cena_pai_espelhado() -> Cena {
    let mut espelho = IDENTIDADE;
    espelho[0] = -1.0;
    espelho[12] = 500.0;
    cena_de_teste(
        vec![
            no_bruto("Pai", &[1], espelho, Some(0)),
            no_bruto("Filho", &[], translacao(1000.0, 0.0, 0.0), Some(1)),
        ],
        vec![
            malha_bruta("Pai", caixa_em([300_000.0, 0.0, 0.0], 600.0, 400.0, 18.0)),
            malha_bruta("Filho", caixa_em([0.0; 3], 200.0, 150.0, 100.0)),
        ],
    )
}

/// Matriz (coluna-maior) de `T(t) · R_z(graus) · S(escala)`: gira em Z e escala cada eixo por conta
/// própria (escala não uniforme; negativa espelha), com a translação `t` em mm.
fn girada_escalada_e_transladada(graus: f64, escala: [f64; 3], t: [f64; 3]) -> [f64; 16] {
    let (seno, cosseno) = graus.to_radians().sin_cos();
    [
        cosseno * escala[0],
        seno * escala[0],
        0.0,
        0.0,
        -seno * escala[1],
        cosseno * escala[1],
        0.0,
        0.0,
        0.0,
        0.0,
        escala[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// Pai com malha a 300 m em +X; filho girado 37° em Z, escalado (2, 1, 0.5) e transladado, com
/// malha perto da origem; neto com malha. O giro do filho é o que importa: com ele, `M · T(-c)` e
/// `T(-c) · M` dão posições diferentes (a diferença é `(L - I) · c`, da ordem de centenas de metros),
/// então só a ordem certa, `T(-c) · M`, passa.
fn cena_pai_longe_filho_girado_com_neto() -> Cena {
    cena_de_teste(
        vec![
            no_bruto("Pai", &[1], IDENTIDADE, Some(0)),
            no_bruto(
                "Filho",
                &[2],
                girada_escalada_e_transladada(37.0, [2.0, 1.0, 0.5], [4000.0, -1500.0, 200.0]),
                Some(1),
            ),
            no_bruto("Neto", &[], translacao(0.0, 2500.0, 0.0), Some(2)),
        ],
        vec![
            malha_bruta("Pai", caixa_em([300_000.0, 0.0, 0.0], 600.0, 400.0, 18.0)),
            malha_bruta("Filho", caixa_em([0.0; 3], 200.0, 150.0, 100.0)),
            malha_bruta("Neto", caixa_em([0.0; 3], 80.0, 80.0, 80.0)),
        ],
    )
}

/// Pai com malha a 300 m em +X; filho espelhado em X (escala -2, 1, 0,5), girado 37° em Z, com a
/// malha DELE também a 300 m, em -Y. A matriz do filho tem o giro pela mesma razão da cena anterior,
/// e a malha do filho entra com o próprio `T(c2)`.
fn cena_pai_longe_filho_espelhado_com_malha_longe() -> Cena {
    cena_de_teste(
        vec![
            no_bruto("Pai", &[1], IDENTIDADE, Some(0)),
            no_bruto(
                "Filho",
                &[],
                girada_escalada_e_transladada(37.0, [-2.0, 1.0, 0.5], [4000.0, -1500.0, 200.0]),
                Some(1),
            ),
        ],
        vec![
            malha_bruta("Pai", caixa_em([300_000.0, 0.0, 0.0], 600.0, 400.0, 18.0)),
            malha_bruta(
                "Filho",
                caixa_em([0.0, -300_000.0, 0.0], 200.0, 150.0, 100.0),
            ),
        ],
    )
}

/// Pai e filho perto da origem: nenhuma malha passa de 100 m, então nada é deslocado.
fn cena_perto_da_origem() -> Cena {
    cena_de_teste(
        vec![
            no_bruto("Pai", &[1], translacao(1000.0, 2000.0, 0.0), Some(0)),
            no_bruto("Filho", &[], translacao(0.0, 0.0, 300.0), Some(1)),
        ],
        vec![
            malha_bruta("Pai", caixa_em([0.0; 3], 600.0, 400.0, 18.0)),
            malha_bruta("Filho", caixa_em([0.0; 3], 200.0, 150.0, 100.0)),
        ],
    )
}

#[test]
fn filho_de_no_com_malha_longe_nao_anda_com_o_pai() {
    let original = cena_pai_longe_filho_perto();
    afirmar_no_lugar(&original, &ida_e_volta(&original));
}

#[test]
fn no_girado_e_escalado_com_malha_longe_leva_filho_e_neto_no_lugar() {
    let original = cena_girada_com_neto();
    afirmar_no_lugar(&original, &ida_e_volta(&original));
}

#[test]
fn pai_e_filho_com_malha_longe_em_direcoes_diferentes() {
    let original = cena_pai_e_filho_longe();
    afirmar_no_lugar(&original, &ida_e_volta(&original));
}

#[test]
fn mesma_malha_longe_em_dois_nos_cada_um_com_seu_filho() {
    let original = cena_malha_compartilhada();
    afirmar_no_lugar(&original, &ida_e_volta(&original));
}

#[test]
fn filho_com_matriz_identidade_sob_pai_com_malha_longe() {
    let original = cena_filho_identidade();
    afirmar_no_lugar(&original, &ida_e_volta(&original));
}

#[test]
fn pai_espelhado_com_malha_longe_leva_o_filho_no_lugar() {
    let original = cena_pai_espelhado();
    afirmar_no_lugar(&original, &ida_e_volta(&original));
}

#[test]
fn gravar_reler_e_gravar_de_novo_mantem_os_vertices_no_mundo() {
    let original = cena_girada_com_neto();
    let primeira = ida_e_volta(&original);
    let segunda = ida_e_volta(&primeira);
    afirmar_no_lugar(&original, &segunda);
}

#[test]
fn filho_girado_e_escalado_sob_pai_longe_com_neto_fica_no_lugar() {
    let original = cena_pai_longe_filho_girado_com_neto();
    afirmar_no_lugar(&original, &ida_e_volta(&original));
}

#[test]
fn filho_espelhado_com_malha_longe_em_outra_direcao_fica_no_lugar() {
    let original = cena_pai_longe_filho_espelhado_com_malha_longe();
    afirmar_no_lugar(&original, &ida_e_volta(&original));
}

/// SHA-256 da saída de `cena_perto_da_origem` com o código ANTERIOR à correção. Foi lido rodando
/// este teste com o código antigo (ainda sem a correção): a falha mostrou o SHA-256 atual.
const SHA256_PERTO_DA_ORIGEM_ANTIGO: &str =
    "292a9b51a6e44a21c7792506e927bc547eee628f76000cebe4e13ab5ab2fb954";

#[test]
fn cena_perto_da_origem_grava_os_mesmos_bytes_de_antes() {
    let bytes = escrever_glb(&cena_perto_da_origem()).expect("escrever GLB");
    let sha = sha256_hex(&bytes);
    assert_eq!(
        sha, SHA256_PERTO_DA_ORIGEM_ANTIGO,
        "a saída mudou para uma cena sem malha longe (SHA-256 atual: {sha})"
    );
}

/// SHA-256 (FIPS 180-4) em Rust puro. O importador não tem o crate `sha2`, e o contrato não
/// aceita dependência nova só para um teste; os vetores do NIST estão no último teste do arquivo.
fn sha256_hex(dados: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = dados.to_vec();
    let bits = (dados.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for bloco in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, palavra) in bloco.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([palavra[0], palavra[1], palavra[2], palavra[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for (kt, wt) in K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(*kt)
                .wrapping_add(*wt);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

#[test]
fn sha256_bate_com_os_vetores_do_nist() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}
