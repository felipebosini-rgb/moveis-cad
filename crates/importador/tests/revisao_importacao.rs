//! Regressões da revisão do importador: malhas não-manifold, custo da soldagem,
//! triangulação de polígonos que se cruzam, leitura de arquivos que não são comuns,
//! mensagens, nomes de recursos e documentação das variantes.

// O módulo comum reexporta mais do que este arquivo usa.
#![allow(unused_imports)]

mod comum;
use comum::*;

use importador::candidatas::separar_corpos;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, Opcoes, montar};

// ---------------------------------------------------------------------------
// Itens 1 e 2: malha não-manifold nunca vira chapa errada
// ---------------------------------------------------------------------------

type Medidas = (f64, f64, f64);

fn juntar(pecas: &[Vec<Triangulo>]) -> Vec<Triangulo> {
    pecas.iter().flatten().copied().collect()
}

fn medidas_de(c: &Candidata) -> Medidas {
    (c.comprimento_mm, c.largura_mm, c.espessura_mm)
}

fn e_uma_das(c: &Candidata, verdadeiras: &[Medidas]) -> bool {
    let (a, b, e) = medidas_de(c);
    verdadeiras
        .iter()
        .any(|v| perto(a, v.0, 1e-3) && perto(b, v.1, 1e-3) && perto(e, v.2, 1e-3))
}

fn cena_de_um_no(triangulos: Vec<Triangulo>) -> importador::Cena {
    montar(
        CenaBruta {
            formato: Formato::Obj,
            nos: vec![NoBruto {
                nome: None,
                filhos: vec![],
                matriz_local: matriz_identidade(),
                malha: Some(0),
                extras: None,
            }],
            raizes: vec![0],
            malhas: vec![Malha {
                nome: None,
                triangulos,
                extras: None,
            }],
            materiais: vec![],
            texturas: vec![],
            mm_por_unidade: 1.0,
            unidade_informada: false,
            eixo_para_cima: Eixo::Y,
            avisos: vec![],
            gerador: None,
            extras: None,
        },
        &Opcoes::default(),
    )
    .expect("cena válida")
}

/// A malha tem mais de uma peça: a malha inteira nunca é uma candidata (nem em
/// `medir`, nem em `No::candidata`), e todo corpo que for candidata tem as medidas de
/// uma das chapas `verdadeiras`.
fn nenhuma_candidata_errada(malha: &[Triangulo], verdadeiras: &[Medidas]) {
    assert_eq!(medir(malha, &tol()), None, "medir na malha inteira");
    for grupo in separar_corpos(malha, &tol()) {
        let do_corpo: Vec<Triangulo> = grupo.iter().map(|&i| malha[i]).collect();
        if let Some(c) = medir(&do_corpo, &tol()) {
            assert!(
                e_uma_das(&c, verdadeiras),
                "medir no corpo {grupo:?} deu {:?}",
                medidas_de(&c)
            );
        }
    }
    let cena = cena_de_um_no(malha.to_vec());
    let no = &cena.nos[0];
    assert_eq!(no.candidata, None, "No::candidata");
    for corpo in &no.corpos {
        if let Some(c) = &corpo.candidata {
            assert!(
                e_uma_das(c, verdadeiras),
                "No::corpos deu {:?}",
                medidas_de(c)
            );
        }
    }
}

const A_300: Medidas = (300.0, 100.0, 18.0);
const B_100: Medidas = (100.0, 100.0, 18.0);
const LATERAL: Medidas = (700.0, 400.0, 18.0);

fn caixa_a() -> Vec<Triangulo> {
    caixa_em(0.0, 0.0, 0.0, 300.0, 100.0, 18.0)
}

fn caixa_b() -> Vec<Triangulo> {
    caixa_em(300.0, 0.0, 0.0, 400.0, 100.0, 18.0)
}

#[test]
fn lasca_na_aresta_de_contato_nao_funde_duas_chapas_numa_de_400() {
    // O topo da caixa A em leque a partir de um ponto a 0,02 mm da aresta x = 300.
    let mut a = caixa_a();
    a.drain(2..4);
    let (pa, pb, pc, pd) = (
        [0.0, 0.0, 18.0],
        [300.0, 0.0, 18.0],
        [300.0, 100.0, 18.0],
        [0.0, 100.0, 18.0],
    );
    let p = [299.98, 50.0, 18.0];
    a.extend([
        tri(pa, pb, p),
        tri(pb, pc, p),
        tri(pc, pd, p),
        tri(pd, pa, p),
    ]);
    nenhuma_candidata_errada(&juntar(&[a, caixa_b()]), &[A_300, B_100]);
}

#[test]
fn triangulo_duplicado_no_contato_nao_funde_duas_chapas() {
    let mut a = caixa_a();
    let t = a[10];
    a.push(t);
    nenhuma_candidata_errada(&juntar(&[a, caixa_b()]), &[A_300, B_100]);
}

#[test]
fn casca_aberta_longe_nao_faz_chapas_coplanares_virarem_uma() {
    // Duas chapas coplanares encostadas e uma casca aberta, enorme e virada para
    // dentro, que inverte o sinal do volume da malha.
    let mut m = juntar(&[caixa_a(), caixa_b()]);
    let casca = rotacionar(
        &esfera_uv(3000.0, 12, 16),
        0.0,
        0.0,
        0.0,
        [9000.0, 0.0, 0.0],
    );
    let mut grande = inverter_sentido(&casca);
    grande.drain(0..4);
    m.extend(grande);
    assert_eq!(medir(&m, &tol()), None);
    let cena = cena_de_um_no(m.clone());
    assert_eq!(cena.nos[0].candidata, None);
    for corpo in &cena.nos[0].corpos {
        if let Some(c) = &corpo.candidata {
            assert!(
                e_uma_das(c, &[A_300, B_100]),
                "No::corpos deu {:?}",
                medidas_de(c)
            );
        }
    }
}

#[test]
fn face_de_contato_compartilhada_uma_so_vez_nao_vira_chapa_errada() {
    // Estilo SketchUp: a face x = 300 existe uma vez só (é a da caixa A).
    let a = caixa_a();
    let mut b = caixa_b();
    b.drain(8..10);
    nenhuma_candidata_errada(&juntar(&[a, b]), &[A_300, B_100]);
}

#[test]
fn tjuncao_na_face_de_contato_nao_funde_duas_chapas() {
    // A face x = 300 da caixa A tem um vértice no meio da aresta de baixo (T-junção
    // dentro da própria peça): a peça sozinha continua sendo uma chapa.
    let mut a = caixa_a();
    a.drain(10..12);
    a.extend(leque(&[
        [300.0, 100.0, 18.0],
        [300.0, 0.0, 18.0],
        [300.0, 0.0, 0.0],
        [300.0, 50.0, 0.0],
        [300.0, 100.0, 0.0],
    ]));
    let sozinha = medir(&a, &tol()).expect("a peça com T-junção continua sendo chapa");
    assert!(e_uma_das(&sozinha, &[A_300]));
    nenhuma_candidata_errada(&juntar(&[a, caixa_b()]), &[A_300, B_100]);
}

#[test]
fn laterais_face_a_face_nao_viram_uma_de_36() {
    let mut a = caixa_em(0.0, 0.0, 0.0, 18.0, 400.0, 700.0);
    let b = caixa_em(18.0, 0.0, 0.0, 36.0, 400.0, 700.0);
    // Sem nada de errado na malha, as duas laterais coladas também não viram uma.
    nenhuma_candidata_errada(&juntar(&[a.clone(), b.clone()]), &[LATERAL]);
    // Com um triângulo da face de contato duplicado.
    let t = a[10];
    a.push(t);
    nenhuma_candidata_errada(&juntar(&[a, b]), &[LATERAL]);
}

#[test]
fn casos_legitimos_continuam_chapas() {
    // Caixa de dupla face.
    let mut dupla = caixa_a();
    dupla.extend(inverter_sentido(&caixa_a()));
    let c = medir(&dupla, &tol()).expect("dupla face");
    assert!(e_uma_das(&c, &[A_300]));
    // Triângulo duplicado numa peça solta.
    let mut com_duplicado = caixa_a();
    let t = com_duplicado[10];
    com_duplicado.push(t);
    let c = medir(&com_duplicado, &tol()).expect("triângulo duplicado");
    assert!(e_uma_das(&c, &[A_300]));
    // Peça com furo e peça com rebaixo (arestas de borda e de furo com 2 triângulos).
    let furada = prisma(
        &retangulo(600.0, 400.0),
        &[retangulo_em(100.0, 100.0, 200.0, 200.0)],
        18.0,
    );
    assert!(medir(&furada, &tol()).is_some());
}

#[test]
fn dois_corpos_deixam_a_candidata_do_no_vazia() {
    // Duas chapas afastadas: o nó tem dois corpos e a candidata do nó não vale.
    let m = juntar(&[caixa_a(), caixa_em(1000.0, 0.0, 0.0, 1400.0, 100.0, 18.0)]);
    let cena = cena_de_um_no(m);
    assert_eq!(cena.nos[0].corpos.len(), 2);
    assert_eq!(cena.nos[0].candidata, None);
    assert!(cena.nos[0].corpos.iter().all(|c| c.candidata.is_some()));
}

#[test]
fn um_corpo_continua_com_a_candidata_no_no() {
    let cena = cena_de_um_no(caixa_a());
    assert!(cena.nos[0].corpos.is_empty());
    let c = cena.nos[0].candidata.expect("candidata do nó");
    assert!(e_uma_das(&c, &[A_300]));
}

// ---------------------------------------------------------------------------
// Item 3: a soldagem não é quadrática com muitos vértices dentro da tolerância
// ---------------------------------------------------------------------------

/// `n` triângulos aleatórios (determinísticos) dentro de um cubo de `lado` mm com um
/// canto em `origem`: todos os vértices ficam a menos da tolerância linear uns dos
/// outros.
fn nuvem_densa(n: usize, lado: f64, origem: [f64; 3]) -> Vec<Triangulo> {
    let mut s = 12345u64;
    let mut r = move || {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (s >> 11) as f64 / (1u64 << 53) as f64 * lado
    };
    let mut p = move || {
        let a = r();
        let b = r();
        let c = r();
        [origem[0] + a, origem[1] + b, origem[2] + c]
    };
    (0..n).map(|_| tri(p(), p(), p())).collect()
}

#[test]
fn separar_corpos_nao_e_quadratico_com_vertices_todos_proximos() {
    let m = nuvem_densa(20_000, 0.01, [0.0; 3]);
    let inicio = std::time::Instant::now();
    let corpos = separar_corpos(&m, &tol());
    let tempo = inicio.elapsed();
    // Resultado seguro: tudo num corpo só (nunca peças separadas por engano).
    assert!(corpos.len() <= 1, "{} corpos", corpos.len());
    assert!(
        tempo < std::time::Duration::from_secs(1),
        "separar_corpos levou {tempo:?}"
    );
}

// ---------------------------------------------------------------------------
// Item 4: polígono que se cruza não vira triângulos com área inventada
// ---------------------------------------------------------------------------

fn obj_com_face(pontos: &[[f64; 3]]) -> Vec<u8> {
    let mut s = String::new();
    for p in pontos {
        s.push_str(&format!("v {} {} {}\n", p[0], p[1], p[2]));
    }
    s.push('f');
    for i in 1..=pontos.len() {
        s.push_str(&format!(" {i}"));
    }
    s.push('\n');
    s.into_bytes()
}

fn area_do_triangulo(t: &Triangulo) -> f64 {
    let [a, b, c] = t.posicoes;
    norma(cruz(sub(b, a), sub(c, a))) / 2.0
}

fn area_de_newell(p: &[[f64; 3]]) -> f64 {
    let mut n = [0.0; 3];
    for k in 0..p.len() {
        let c = cruz(p[k], p[(k + 1) % p.len()]);
        n = [n[0] + c[0], n[1] + c[1], n[2] + c[2]];
    }
    norma(n) / 2.0
}

fn ler_face(pontos: &[[f64; 3]]) -> Option<importador::Cena> {
    importador::obj::ler_obj(
        &obj_com_face(pontos),
        &importador::recursos::SemRecursos,
        &Opcoes::default(),
    )
    .ok()
}

#[test]
fn face_obj_que_se_cruza_e_pulada() {
    let cruzado = [
        [3.0, 2.0, 0.0],
        [3.0, 6.0, 0.0],
        [5.0, 4.0, 0.0],
        [4.0, 5.0, 0.0],
        [4.0, 4.0, 0.0],
        [0.0, 6.0, 0.0],
    ];
    let cena = ler_face(&cruzado).expect("o arquivo é lido; só a face é pulada");
    let triangulos: usize = cena.malhas.iter().map(|m| m.triangulos.len()).sum();
    assert_eq!(triangulos, 0);
}

#[test]
fn face_obj_com_mais_de_dez_mil_vertices_e_recusada_sem_demora() {
    // Pente com 44 mil vértices (metade deles reflexos): levava 7 s para triangular.
    let m = 22_000usize;
    let mut p = vec![[0.0, 0.0, 0.0], [m as f64, 0.0, 0.0]];
    for i in (0..=m).rev() {
        p.push([i as f64, if i % 2 == 0 { 10.0 } else { 9.0 }, 0.0]);
    }
    let inicio = std::time::Instant::now();
    let _ = ler_face(&p);
    assert!(inicio.elapsed() < std::time::Duration::from_secs(1));
}

#[test]
fn faces_obj_aleatorias_nunca_ganham_area() {
    // Polígonos pequenos com vértices numa grade 7 x 7, simples ou não: quando a face
    // é aceita, a soma das áreas dos triângulos é a área do polígono.
    let mut estado = 99u64;
    let mut r = move || {
        estado = estado
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((estado >> 11) % 7) as f64
    };
    for _ in 0..30_000 {
        let n = 4 + (r() as usize % 4);
        let p: Vec<[f64; 3]> = (0..n).map(|_| [r(), r(), 0.0]).collect();
        let alvo = area_de_newell(&p);
        if alvo < 1e-9 {
            continue;
        }
        let Some(cena) = ler_face(&p) else { continue };
        let soma: f64 = cena
            .malhas
            .iter()
            .flat_map(|m| &m.triangulos)
            .map(area_do_triangulo)
            .sum();
        // Pode ser pulada (soma 0); aceita, a área tem de bater com a do polígono.
        assert!(
            soma == 0.0 || (soma - alvo).abs() <= 1e-9 * alvo.max(1.0),
            "polígono {p:?}: soma {soma}, área {alvo}"
        );
    }
}
