//! Testes do índice de blocos do arquivo do arquiteto (contrato B2a1-a). Cenas montadas à mão, com
//! medidas inventadas.

use std::f64::consts::TAU;

use editor::indice_do_arquiteto::{deslocamento_da_importacao, indice_de_blocos_da_cena};
use importador::Cena;
use importador::candidatas::Triangulo;
use importador::cena::{Eixo, Formato, Malha, Material, No};
use inspecao::{Codigo, CorrecaoFeita};
use modelo::{ErroDoIndice, IndiceDeBlocos, PontoPlanta, Vetor3D};
use serde_json::{Value, json};

type Mat = [f64; 16];

const IDENTIDADE: Mat = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

fn multiplica(a: &Mat, b: &Mat) -> Mat {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for l in 0..4 {
            r[c * 4 + l] = (0..4).map(|k| a[k * 4 + l] * b[c * 4 + k]).sum();
        }
    }
    r
}

/// Escala, depois giro em Z (graus), depois translação (mm ou unidades do arquivo, como for dado).
fn transformacao(escala: [f64; 3], giro_z_graus: f64, t: [f64; 3]) -> Mat {
    let (s, c) = giro_z_graus.to_radians().sin_cos();
    let rotacao = [
        c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let esc = [
        escala[0], 0.0, 0.0, 0.0, 0.0, escala[1], 0.0, 0.0, 0.0, 0.0, escala[2], 0.0, 0.0, 0.0,
        0.0, 1.0,
    ];
    let translacao = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t[0], t[1], t[2], 1.0,
    ];
    multiplica(&translacao, &multiplica(&rotacao, &esc))
}

/// Leva um ponto em mm, Z para cima, ao arquivo: com Y para cima e metros (glTF), (x, z, -y) / 1000.
fn para_eixo(p: [f64; 3], y_up: bool) -> [f64; 3] {
    if y_up {
        [p[0] / 1000.0, p[2] / 1000.0, -p[1] / 1000.0]
    } else {
        p
    }
}

fn local_de(t: [f64; 3], y_up: bool) -> Mat {
    transformacao([1.0; 3], 0.0, para_eixo(t, y_up))
}

fn cena_vazia(eixo: Eixo, mm: f64) -> Cena {
    Cena {
        formato: Formato::Gltf,
        nos: Vec::new(),
        raizes: Vec::new(),
        malhas: Vec::new(),
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: mm,
        unidade_informada: true,
        eixo_para_cima: eixo,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
        medicao_incompleta: None,
    }
}

fn adicionar_malha(cena: &mut Cena, triangulos: Vec<Triangulo>) -> usize {
    cena.malhas.push(Malha {
        nome: None,
        triangulos,
        extras: None,
    });
    cena.malhas.len() - 1
}

fn adicionar_no(
    cena: &mut Cena,
    pai: Option<usize>,
    nome: &str,
    local: Mat,
    malha: Option<usize>,
    extras: Option<Value>,
) -> usize {
    let indice = cena.nos.len();
    let global = match pai {
        Some(p) => multiplica(&cena.nos[p].matriz_global, &local),
        None => local,
    };
    cena.nos.push(No {
        indice_origem: indice,
        nome: Some(nome.to_string()),
        pai,
        filhos: Vec::new(),
        matriz_local: local,
        matriz_global: global,
        malha,
        extras,
        candidata: None,
        corpos: Vec::new(),
    });
    match pai {
        Some(p) => cena.nos[p].filhos.push(indice),
        None => cena.raizes.push(indice),
    }
    indice
}

fn tri(a: [f64; 3], b: [f64; 3], c: [f64; 3], material: Option<usize>) -> Triangulo {
    Triangulo {
        posicoes: [a, b, c],
        uvs: None,
        uv_para_veio: true,
        material,
    }
}

/// Caixa de 12 triângulos, de (0,0,0) a (w,d,h), em mm.
fn caixa(w: f64, d: f64, h: f64, material: Option<usize>) -> Vec<Triangulo> {
    let p = |i: usize, j: usize, k: usize| [i as f64 * w, j as f64 * d, k as f64 * h];
    let faces = [
        [p(0, 0, 0), p(0, 1, 0), p(0, 1, 1), p(0, 0, 1)],
        [p(1, 0, 0), p(1, 0, 1), p(1, 1, 1), p(1, 1, 0)],
        [p(0, 0, 0), p(0, 0, 1), p(1, 0, 1), p(1, 0, 0)],
        [p(0, 1, 0), p(1, 1, 0), p(1, 1, 1), p(0, 1, 1)],
        [p(0, 0, 0), p(1, 0, 0), p(1, 1, 0), p(0, 1, 0)],
        [p(0, 0, 1), p(0, 1, 1), p(1, 1, 1), p(1, 0, 1)],
    ];
    faces
        .iter()
        .flat_map(|q| {
            [
                tri(q[0], q[1], q[2], material),
                tri(q[0], q[2], q[3], material),
            ]
        })
        .collect()
}

/// A caixa, já no arquivo (metros com Y para cima, se `y_up`).
fn caixa_em(w: f64, d: f64, h: f64, material: Option<usize>, y_up: bool) -> Vec<Triangulo> {
    caixa(w, d, h, material)
        .into_iter()
        .map(|mut t| {
            t.posicoes = t.posicoes.map(|p| para_eixo(p, y_up));
            t
        })
        .collect()
}

/// Um cilindro de `lados` lados (só a casca), com o centro na origem.
fn cilindro(lados: usize, raio: f64, altura: f64) -> Vec<Triangulo> {
    let ponto = |i: usize, z: f64| {
        let a = i as f64 * TAU / lados as f64;
        [raio * a.cos(), raio * a.sin(), z]
    };
    (0..lados)
        .flat_map(|i| {
            let j = (i + 1) % lados;
            [
                tri(ponto(i, 0.0), ponto(j, 0.0), ponto(j, altura), None),
                tri(ponto(i, 0.0), ponto(j, altura), ponto(i, altura), None),
            ]
        })
        .collect()
}

fn material(nome: &str, cor: [f64; 4]) -> Material {
    Material {
        nome: Some(nome.to_string()),
        cor_base: cor,
        textura_cor_base: None,
        opacidade: 1.0,
        vidro: false,
        extras: None,
    }
}

/// Raiz > Balcão (na posição dada) > Corpo 800×550×720 e Porta 796×18×716 na frente.
fn adicionar_balcao(
    cena: &mut Cena,
    pai: usize,
    nome: &str,
    posicao: [f64; 3],
    y_up: bool,
) -> usize {
    let m_corpo = adicionar_malha(cena, caixa_em(800.0, 550.0, 720.0, None, y_up));
    let m_porta = adicionar_malha(cena, caixa_em(796.0, 18.0, 716.0, None, y_up));
    let balcao = adicionar_no(cena, Some(pai), nome, local_de(posicao, y_up), None, None);
    adicionar_no(cena, Some(balcao), "Corpo", IDENTIDADE, Some(m_corpo), None);
    adicionar_no(
        cena,
        Some(balcao),
        "Porta",
        local_de([2.0, -18.0, 2.0], y_up),
        Some(m_porta),
        None,
    );
    balcao
}

fn cena_do_balcao(y_up: bool) -> Cena {
    let eixo = if y_up { Eixo::Y } else { Eixo::Z };
    let mm = if y_up { 1000.0 } else { 1.0 };
    let mut cena = cena_vazia(eixo, mm);
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    adicionar_balcao(&mut cena, raiz, "Balcão", [1000.0, 0.0, 0.0], y_up);
    cena
}

fn indice(cena: &Cena) -> IndiceDeBlocos {
    indice_de_blocos_da_cena(cena, Vetor3D::novo(0.0, 0.0, 0.0)).expect("índice")
}

fn pais(indice: &IndiceDeBlocos) -> Vec<Option<u32>> {
    indice.blocos.iter().map(|b| b.pai).collect()
}

fn correcao(codigo: Codigo, extras: Value) -> CorrecaoFeita {
    CorrecaoFeita {
        codigo,
        parte: None,
        quantidade: 1,
        muda_o_visual: false,
        dados_extras: Some(extras),
    }
}

/// O contorno tem exatamente estes cantos (a 0,000001 mm).
fn assert_cantos(contorno: &[PontoPlanta], esperados: &[(f64, f64)]) {
    assert_eq!(contorno.len(), esperados.len(), "contorno: {contorno:?}");
    for (x, y) in esperados {
        assert!(
            contorno
                .iter()
                .any(|p| (p.x - x).abs() < 1e-6 && (p.y - y).abs() < 1e-6),
            "falta ({x}, {y}) em {contorno:?}"
        );
    }
}

/// Porta de 796 mm: o casco tem 6 pontos (a porta não chega aos cantos do corpo).
fn pontos_com_porta_de_796() -> [(f64, f64); 6] {
    [
        (1000.0, 0.0),
        (1002.0, -18.0),
        (1798.0, -18.0),
        (1800.0, 0.0),
        (1800.0, 550.0),
        (1000.0, 550.0),
    ]
}

/// Porta de 800 mm, encostada no corpo: os pontos do meio ficam em cima das bordas e saem.
fn cantos_com_porta_de_800() -> [(f64, f64); 4] {
    [
        (1000.0, -18.0),
        (1800.0, -18.0),
        (1800.0, 550.0),
        (1000.0, 550.0),
    ]
}

#[test]
fn balcao_com_corpo_e_porta_da_quatro_blocos() {
    let blocos = indice(&cena_do_balcao(false));
    assert_eq!(blocos.blocos.len(), 4);
    assert_eq!(pais(&blocos), vec![None, Some(0), Some(1), Some(1)]);
    let balcao = &blocos.blocos[1];
    assert_eq!(balcao.nome, "Balcão");
    assert_eq!(balcao.z_min, 0.0);
    assert_eq!(balcao.z_max, 720.0);
    assert_eq!(balcao.triangulos, 24);
    assert_eq!(blocos.blocos[3].triangulos, 12);
    assert_eq!(blocos.mais_alto(3), Some(0));
    assert_cantos(&balcao.contorno, &pontos_com_porta_de_796());
}

#[test]
fn porta_de_800_mm_da_os_4_cantos_do_balcao() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m_corpo = adicionar_malha(&mut cena, caixa(800.0, 550.0, 720.0, None));
    let m_porta = adicionar_malha(&mut cena, caixa(800.0, 18.0, 716.0, None));
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    let balcao = adicionar_no(
        &mut cena,
        Some(raiz),
        "Balcão",
        transformacao([1.0; 3], 0.0, [1000.0, 0.0, 0.0]),
        None,
        None,
    );
    adicionar_no(
        &mut cena,
        Some(balcao),
        "Corpo",
        IDENTIDADE,
        Some(m_corpo),
        None,
    );
    adicionar_no(
        &mut cena,
        Some(balcao),
        "Porta",
        transformacao([1.0; 3], 0.0, [0.0, -18.0, 2.0]),
        Some(m_porta),
        None,
    );
    let blocos = indice(&cena);
    assert_cantos(&blocos.blocos[1].contorno, &cantos_com_porta_de_800());
}

#[test]
fn eixo_y_para_cima_em_metros_da_as_mesmas_medidas_em_mm() {
    let z = indice(&cena_do_balcao(false));
    let y = indice(&cena_do_balcao(true));
    assert_eq!(z.blocos.len(), y.blocos.len());
    for (a, b) in z.blocos.iter().zip(&y.blocos) {
        assert_eq!(a.pai, b.pai);
        assert_eq!(a.nome, b.nome);
        assert_eq!(a.triangulos, b.triangulos);
        assert!((a.z_min - b.z_min).abs() < 1e-3, "{} {}", a.z_min, b.z_min);
        assert!((a.z_max - b.z_max).abs() < 1e-3, "{} {}", a.z_max, b.z_max);
        assert_eq!(a.contorno.len(), b.contorno.len());
        for p in &a.contorno {
            assert!(
                b.contorno
                    .iter()
                    .any(|q| (p.x - q.x).abs() < 1e-3 && (p.y - q.y).abs() < 1e-3),
                "{p:?} não está em {:?}",
                b.contorno
            );
        }
    }
}

#[test]
fn deslocamento_soma_no_contorno() {
    let cena = cena_do_balcao(false);
    let blocos =
        indice_de_blocos_da_cena(&cena, Vetor3D::novo(50000.0, 20000.0, 0.0)).expect("índice");
    assert_cantos(
        &blocos.blocos[1].contorno,
        &[
            (51000.0, 20000.0),
            (51002.0, 19982.0),
            (51798.0, 19982.0),
            (51800.0, 20000.0),
            (51800.0, 20550.0),
            (51000.0, 20550.0),
        ],
    );
}

#[test]
fn deslocamento_desloca_todo_o_contorno_pelo_mesmo_valor() {
    let cena = cena_do_balcao(false);
    let sem = indice(&cena);
    let com =
        indice_de_blocos_da_cena(&cena, Vetor3D::novo(50000.0, 20000.0, 0.0)).expect("índice");
    assert_eq!(sem.blocos.len(), com.blocos.len());
    for (a, b) in sem.blocos.iter().zip(&com.blocos) {
        assert_eq!(a.contorno.len(), b.contorno.len());
        for (p, q) in a.contorno.iter().zip(&b.contorno) {
            assert!((q.x - p.x - 50000.0).abs() < 1e-6, "x {p:?} {q:?}");
            assert!((q.y - p.y - 20000.0).abs() < 1e-6, "y {p:?} {q:?}");
        }
        assert_eq!(a.z_min, b.z_min);
        assert_eq!(a.z_max, b.z_max);
    }
}

#[test]
fn deslocamento_da_importacao_gira_pelo_eixo_para_cima() {
    let cena = cena_vazia(Eixo::Y, 1000.0);
    let d = deslocamento_da_importacao(
        &cena,
        &[correcao(Codigo::B07, json!({"deslocamento_mm": [1, 2, 3]}))],
    );
    assert_eq!((d.x, d.y, d.z), (1.0, -3.0, 2.0));
}

#[test]
fn deslocamento_soma_as_duas_correcoes_b07_e_ignora_o_resto() {
    let cena = cena_vazia(Eixo::Z, 1.0);
    let correcoes = [
        correcao(Codigo::B07, json!({"deslocamento_mm": [1, 2, 3]})),
        correcao(Codigo::B01, json!({"deslocamento_mm": [100, 100, 100]})),
        correcao(Codigo::B07, json!({"deslocamento_mm": [10, 20, 30]})),
        correcao(Codigo::B07, json!({"deslocamento_mm": [1, 2]})),
        correcao(Codigo::B07, json!({"deslocamento_mm": ["x", 0, 0]})),
    ];
    let d = deslocamento_da_importacao(&cena, &correcoes);
    assert_eq!((d.x, d.y, d.z), (11.0, 22.0, 33.0));
}

#[test]
fn sem_b07_o_deslocamento_e_zero() {
    let cena = cena_vazia(Eixo::Y, 1000.0);
    let correcoes = [correcao(Codigo::B01, json!({"deslocamento_mm": [5, 5, 5]}))];
    let d = deslocamento_da_importacao(&cena, &correcoes);
    assert_eq!((d.x, d.y, d.z), (0.0, 0.0, 0.0));
}

#[test]
fn no_oculto_some_com_tudo_o_que_esta_abaixo() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m_caixa = adicionar_malha(&mut cena, caixa(800.0, 550.0, 720.0, None));
    let m_parede = adicionar_malha(&mut cena, caixa(3000.0, 100.0, 2600.0, None));
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    let oculto = json!({"skp": {"visivel": false}});
    let balcao = adicionar_no(
        &mut cena,
        Some(raiz),
        "Balcão",
        IDENTIDADE,
        None,
        Some(oculto),
    );
    adicionar_no(
        &mut cena,
        Some(balcao),
        "Corpo",
        IDENTIDADE,
        Some(m_caixa),
        None,
    );
    adicionar_no(
        &mut cena,
        Some(raiz),
        "Parede",
        IDENTIDADE,
        Some(m_parede),
        None,
    );
    let blocos = indice(&cena);
    let nomes: Vec<&str> = blocos.blocos.iter().map(|b| b.nome.as_str()).collect();
    assert_eq!(nomes, vec!["Raiz", "Parede"]);
    assert_eq!(blocos.blocos[0].triangulos, 12);
    assert_eq!(blocos.blocos[1].pai, Some(0));
}

#[test]
fn no_sem_geometria_abaixo_nao_e_bloco() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m_parede = adicionar_malha(&mut cena, caixa(3000.0, 100.0, 2600.0, None));
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    adicionar_no(&mut cena, Some(raiz), "Vazio", IDENTIDADE, None, None);
    adicionar_no(
        &mut cena,
        Some(raiz),
        "Parede",
        IDENTIDADE,
        Some(m_parede),
        None,
    );
    let blocos = indice(&cena);
    let nomes: Vec<&str> = blocos.blocos.iter().map(|b| b.nome.as_str()).collect();
    assert_eq!(nomes, vec!["Raiz", "Parede"]);
}

#[test]
fn triangulo_com_nan_e_ignorado() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let mut tris = caixa(800.0, 550.0, 720.0, None);
    tris[0].posicoes[0][0] = f64::NAN;
    let m = adicionar_malha(&mut cena, tris);
    adicionar_no(&mut cena, None, "Caixa", IDENTIDADE, Some(m), None);
    let blocos = indice(&cena);
    assert_eq!(blocos.blocos.len(), 1);
    assert_eq!(blocos.blocos[0].triangulos, 11);
}

#[test]
fn cena_malformada_nao_entra_em_panico() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m_caixa = adicionar_malha(&mut cena, caixa(800.0, 550.0, 720.0, None));
    // Malha que não existe: sem geometria, sem bloco.
    adicionar_no(&mut cena, None, "Sem malha", IDENTIDADE, Some(99), None);
    // Pai fora da lista: tratado como raiz.
    let solto = adicionar_no(&mut cena, None, "Solto", IDENTIDADE, Some(m_caixa), None);
    cena.nos[solto].pai = Some(50);
    let blocos = indice(&cena);
    assert_eq!(blocos.blocos.len(), 1);
    assert_eq!(blocos.blocos[0].nome, "Solto");
    assert_eq!(blocos.blocos[0].pai, None);
}

#[test]
fn cilindro_de_200_lados_fica_com_no_maximo_64_pontos() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m = adicionar_malha(&mut cena, cilindro(200, 500.0, 720.0));
    adicionar_no(&mut cena, None, "Coluna", IDENTIDADE, Some(m), None);
    let blocos = indice(&cena);
    let contorno = &blocos.blocos[0].contorno;
    assert!(contorno.len() <= 64, "{} pontos", contorno.len());
    for p in contorno {
        let raio = (p.x * p.x + p.y * p.y).sqrt();
        assert!((raio - 500.0).abs() <= 0.01, "raio {raio}");
    }
    let minimo = contorno.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let maximo = contorno
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(maximo - minimo >= 998.0, "largura {}", maximo - minimo);
}

#[test]
fn bloco_vertical_fino_tem_um_ou_dois_pontos_de_contorno() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m_ponto = adicionar_malha(
        &mut cena,
        vec![tri(
            [5.0, 5.0, 0.0],
            [5.0, 5.0, 10.0],
            [5.0, 5.0, 20.0],
            None,
        )],
    );
    let m_reta = adicionar_malha(
        &mut cena,
        vec![tri(
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [5.0, 0.0, 20.0],
            None,
        )],
    );
    adicionar_no(&mut cena, None, "Ponto", IDENTIDADE, Some(m_ponto), None);
    adicionar_no(&mut cena, None, "Reta", IDENTIDADE, Some(m_reta), None);
    let blocos = indice(&cena);
    assert_eq!(blocos.blocos[0].contorno.len(), 1);
    assert_eq!(blocos.blocos[0].z_min, 0.0);
    assert_eq!(blocos.blocos[0].z_max, 20.0);
    assert_eq!(blocos.blocos[1].contorno.len(), 2);
}

/// Raiz > Balcão > [Corpo (malha `corpo`, local `corpo_local`), Porta], com o Balcão no `balcao`.
fn cena_impressao(
    balcao: Mat,
    corpo_local: Mat,
    corpo: Vec<Triangulo>,
    trocar_filhos: bool,
) -> Cena {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m_corpo = adicionar_malha(&mut cena, corpo);
    let m_porta = adicionar_malha(&mut cena, caixa(796.0, 18.0, 716.0, None));
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    let b = adicionar_no(&mut cena, Some(raiz), "Balcão", balcao, None, None);
    adicionar_no(
        &mut cena,
        Some(b),
        "Corpo",
        corpo_local,
        Some(m_corpo),
        None,
    );
    adicionar_no(
        &mut cena,
        Some(b),
        "Porta",
        transformacao([1.0; 3], 0.0, [2.0, -18.0, 2.0]),
        Some(m_porta),
        None,
    );
    if trocar_filhos {
        cena.nos[b].filhos.swap(0, 1);
    }
    cena
}

fn impressao_do_balcao(cena: &Cena) -> String {
    indice(cena).blocos[1].impressao.clone()
}

fn base_impressao() -> Cena {
    cena_impressao(
        transformacao([1.0; 3], 0.0, [1000.0, 0.0, 0.0]),
        IDENTIDADE,
        caixa(800.0, 550.0, 720.0, None),
        false,
    )
}

#[test]
fn impressao_nao_muda_ao_mover_girar_nem_trocar_a_ordem_dos_filhos() {
    let base = impressao_do_balcao(&base_impressao());
    assert_eq!(base.len(), 64);
    let movido = cena_impressao(
        transformacao([1.0; 3], 0.0, [5000.0, 300.0, 0.0]),
        IDENTIDADE,
        caixa(800.0, 550.0, 720.0, None),
        false,
    );
    assert_eq!(impressao_do_balcao(&movido), base);
    let girado = cena_impressao(
        transformacao([1.0; 3], 37.0, [1000.0, 0.0, 0.0]),
        IDENTIDADE,
        caixa(800.0, 550.0, 720.0, None),
        false,
    );
    assert_eq!(impressao_do_balcao(&girado), base);
    let trocado = cena_impressao(
        transformacao([1.0; 3], 0.0, [1000.0, 0.0, 0.0]),
        IDENTIDADE,
        caixa(800.0, 550.0, 720.0, None),
        true,
    );
    assert_eq!(impressao_do_balcao(&trocado), base);
}

#[test]
fn impressao_muda_ao_esticar_escalar_espelhar_e_mover_um_filho() {
    let base = impressao_do_balcao(&base_impressao());
    let mut esticada = caixa(800.0, 550.0, 720.0, None);
    esticada[0].posicoes[0][0] += 1.0;
    let com_vertice = cena_impressao(
        transformacao([1.0; 3], 0.0, [1000.0, 0.0, 0.0]),
        IDENTIDADE,
        esticada,
        false,
    );
    assert_ne!(impressao_do_balcao(&com_vertice), base, "esticar 1 mm");
    let escalado = cena_impressao(
        transformacao([1.1; 3], 0.0, [1000.0, 0.0, 0.0]),
        IDENTIDADE,
        caixa(800.0, 550.0, 720.0, None),
        false,
    );
    assert_ne!(impressao_do_balcao(&escalado), base, "escalar 1,1");
    let espelhado = cena_impressao(
        transformacao([-1.0, 1.0, 1.0], 0.0, [1000.0, 0.0, 0.0]),
        IDENTIDADE,
        caixa(800.0, 550.0, 720.0, None),
        false,
    );
    assert_ne!(impressao_do_balcao(&espelhado), base, "espelhar");
    let filho_movido = cena_impressao(
        transformacao([1.0; 3], 0.0, [1000.0, 0.0, 0.0]),
        transformacao([1.0; 3], 0.0, [5.0, 0.0, 0.0]),
        caixa(800.0, 550.0, 720.0, None),
        false,
    );
    assert_ne!(
        impressao_do_balcao(&filho_movido),
        base,
        "mover um filho 5 mm"
    );
}

#[test]
fn mesma_definicao_em_dois_lugares_da_a_mesma_impressao() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    adicionar_balcao(&mut cena, raiz, "A", [0.0, 0.0, 0.0], false);
    adicionar_balcao(&mut cena, raiz, "B", [5000.0, 0.0, 0.0], false);
    let blocos = indice(&cena);
    let a = blocos.blocos.iter().position(|b| b.nome == "A").expect("A");
    let b = blocos.blocos.iter().position(|b| b.nome == "B").expect("B");
    assert_eq!(blocos.blocos[a].impressao, blocos.blocos[b].impressao);
}

#[test]
fn material_pela_area_nao_pela_contagem_de_triangulos() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    cena.materiais = vec![
        material("Puxador", [0.2, 0.2, 0.2, 1.0]),
        material("Carvalho", [0.5, 0.25, 1.0, 1.0]),
    ];
    // 500 triângulos pequenos, de 0,5 mm² cada, do material 0.
    let pequenos: Vec<Triangulo> = (0..500)
        .map(|i| {
            let x = i as f64 * 2.0;
            tri([x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0], Some(0))
        })
        .collect();
    let m_puxador = adicionar_malha(&mut cena, pequenos);
    let m_porta = adicionar_malha(&mut cena, caixa(796.0, 18.0, 716.0, Some(1)));
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    adicionar_no(
        &mut cena,
        Some(raiz),
        "Puxador",
        IDENTIDADE,
        Some(m_puxador),
        None,
    );
    adicionar_no(
        &mut cena,
        Some(raiz),
        "Porta",
        IDENTIDADE,
        Some(m_porta),
        None,
    );
    let blocos = indice(&cena);
    let do_raiz = blocos.blocos[0].material.as_ref().expect("material");
    assert_eq!(do_raiz.nome, "Carvalho");
    assert_eq!(do_raiz.cor, [128, 64, 255]);
    let do_puxador = blocos.blocos[1].material.as_ref().expect("material");
    assert_eq!(do_puxador.nome, "Puxador");
}

#[test]
fn material_empatado_fica_com_o_de_menor_indice() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    cena.materiais = vec![
        material("Primeiro", [0.1, 0.1, 0.1, 1.0]),
        material("Segundo", [0.9, 0.9, 0.9, 1.0]),
    ];
    let m1 = adicionar_malha(&mut cena, caixa(100.0, 100.0, 100.0, Some(1)));
    let m0 = adicionar_malha(&mut cena, caixa(100.0, 100.0, 100.0, Some(0)));
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    adicionar_no(&mut cena, Some(raiz), "Um", IDENTIDADE, Some(m1), None);
    adicionar_no(&mut cena, Some(raiz), "Dois", IDENTIDADE, Some(m0), None);
    let blocos = indice(&cena);
    let do_raiz = blocos.blocos[0].material.as_ref().expect("material");
    assert_eq!(do_raiz.nome, "Primeiro");
}

#[test]
fn texto_com_quebra_e_longo_e_limpo_e_cortado_e_guid_vazio_vira_none() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    cena.materiais = vec![material(&"m".repeat(400), [1.0, 1.0, 1.0, 1.0])];
    let m = adicionar_malha(&mut cena, caixa(10.0, 10.0, 10.0, Some(0)));
    let extras = json!({"skp": {
        "definicao": "a".repeat(400),
        "etiqueta": "x\u{7}y",
        "guid": ""
    }});
    adicionar_no(
        &mut cena,
        None,
        "Linha1\nLinha2",
        IDENTIDADE,
        Some(m),
        Some(extras),
    );
    let blocos = indice(&cena);
    let bloco = &blocos.blocos[0];
    assert_eq!(bloco.nome, "Linha1 Linha2");
    assert_eq!(bloco.definicao, Some("a".repeat(300)));
    assert_eq!(bloco.etiqueta, Some("x y".to_string()));
    assert_eq!(bloco.guid, None);
    let nome_do_material = &bloco.material.as_ref().expect("material").nome;
    assert_eq!(nome_do_material.chars().count(), 300);
}

#[test]
fn cadeia_de_3000_nos_termina_e_repete_os_mesmos_bytes() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m = adicionar_malha(
        &mut cena,
        vec![tri([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], None)],
    );
    let mut pai = None;
    for i in 0..3000 {
        let no = adicionar_no(&mut cena, pai, &format!("N{i}"), IDENTIDADE, Some(m), None);
        pai = Some(no);
    }
    let blocos = indice(&cena);
    assert_eq!(blocos.blocos.len(), 3000);
    let primeiro = blocos.para_json().expect("json");
    let segundo = indice(&cena).para_json().expect("json");
    assert_eq!(primeiro, segundo);
}

#[test]
fn leque_de_3000_nos_termina_e_repete_os_mesmos_bytes() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m = adicionar_malha(
        &mut cena,
        vec![tri([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], None)],
    );
    let raiz = adicionar_no(&mut cena, None, "Raiz", IDENTIDADE, None, None);
    for i in 0..3000 {
        adicionar_no(
            &mut cena,
            Some(raiz),
            &format!("F{i}"),
            IDENTIDADE,
            Some(m),
            None,
        );
    }
    let blocos = indice(&cena);
    assert_eq!(blocos.blocos.len(), 3001);
    let primeiro = blocos.para_json().expect("json");
    let segundo = indice(&cena).para_json().expect("json");
    assert_eq!(primeiro, segundo);
}

#[test]
fn mais_de_100_mil_blocos_recusa_com_o_erro_do_indice() {
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m = adicionar_malha(
        &mut cena,
        vec![tri([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], None)],
    );
    for _ in 0..=100_000 {
        adicionar_no(&mut cena, None, "", IDENTIDADE, Some(m), None);
    }
    let resultado = indice_de_blocos_da_cena(&cena, Vetor3D::novo(0.0, 0.0, 0.0));
    assert_eq!(
        resultado,
        Err(ErroDoIndice::Invalido {
            bloco: None,
            motivo: "blocos demais",
        })
    );
}

#[test]
fn mm_por_unidade_invalido_da_indice_vazio() {
    for mm in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut cena = cena_do_balcao(false);
        cena.mm_por_unidade = mm;
        assert!(indice(&cena).blocos.is_empty(), "mm = {mm}");
    }
}

/// Um disco de `lados` lados numa malha só: um leque de triângulos a partir do centro, no plano z = 0.
fn disco(lados: usize, raio: f64) -> Vec<Triangulo> {
    let ponto = |i: usize| {
        let a = i as f64 * TAU / lados as f64;
        [raio * a.cos(), raio * a.sin(), 0.0]
    };
    (0..lados)
        .map(|i| tri([0.0, 0.0, 0.0], ponto(i), ponto((i + 1) % lados), None))
        .collect()
}

/// Disco de 20.000 lados numa malha só. Conta à mão: raio 10.000 mm, sem deslocamento, a caixa vai de
/// −10.000 a 10.000 em X e em Y, com Z 0. O contorno sai com no máximo 64 pontos, em menos de 5 s.
#[test]
fn disco_de_20_mil_lados_numa_malha_so_sai_com_caixa_certa_e_rapido() {
    let inicio = std::time::Instant::now();
    let mut cena = cena_vazia(Eixo::Z, 1.0);
    let m = adicionar_malha(&mut cena, disco(20_000, 10_000.0));
    adicionar_no(&mut cena, None, "Disco", IDENTIDADE, Some(m), None);
    let blocos = indice(&cena);
    let tempo = inicio.elapsed();
    eprintln!("disco de 20 mil lados: {:.2} s", tempo.as_secs_f64());
    assert!(
        tempo.as_secs_f64() < 5.0,
        "demorou {:.2} s",
        tempo.as_secs_f64()
    );
    assert_eq!(blocos.blocos.len(), 1);
    let bloco = &blocos.blocos[0];
    assert!(
        bloco.contorno.len() <= 64,
        "pontos: {}",
        bloco.contorno.len()
    );
    let xs = bloco.contorno.iter().map(|p| p.x);
    let ys = bloco.contorno.iter().map(|p| p.y);
    let (min_x, max_x) = (
        xs.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
    );
    let (min_y, max_y) = (
        ys.clone().fold(f64::INFINITY, f64::min),
        ys.fold(f64::NEG_INFINITY, f64::max),
    );
    assert!(
        (min_x + 10_000.0).abs() <= 0.5 && (max_x - 10_000.0).abs() <= 0.5,
        "x: {min_x} a {max_x}"
    );
    assert!(
        (min_y + 10_000.0).abs() <= 0.5 && (max_y - 10_000.0).abs() <= 0.5,
        "y: {min_y} a {max_y}"
    );
}
