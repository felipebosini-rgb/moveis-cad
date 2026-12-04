//! Testes de integração da separação de uma malha em corpos soltos.
//!
//! As montagens são feitas de caixas de 12 triângulos (em mm): a caixa `i` da lista
//! ocupa os índices `12 i .. 12 i + 12`, então o resultado esperado é a lista das
//! faixas de cada peça.

mod comum;
use comum::*;
use importador::candidatas::separar_corpos;

fn corpos(malha: &[Triangulo]) -> Vec<Vec<usize>> {
    separar_corpos(malha, &tol())
}

/// Junta as caixas numa malha só.
fn juntar(pecas: &[Vec<Triangulo>]) -> Vec<Triangulo> {
    pecas.iter().flatten().copied().collect()
}

/// Uma faixa de índices por peça, na ordem das peças.
fn faixas(pecas: &[Vec<Triangulo>]) -> Vec<Vec<usize>> {
    let mut inicio = 0;
    pecas
        .iter()
        .map(|p| {
            let f: Vec<usize> = (inicio..inicio + p.len()).collect();
            inicio += p.len();
            f
        })
        .collect()
}

/// Partição na forma canônica da saída: grupos crescentes, ordenados pelo menor índice.
fn canonica(mut grupos: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
    for g in &mut grupos {
        g.sort_unstable();
    }
    grupos.sort_unstable_by_key(|g| g.first().copied());
    grupos
}

/// Gerador congruencial simples (determinístico).
struct Sorteio(u64);

impl Sorteio {
    fn proximo(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }

    /// Número em [-1, 1].
    fn simetrico(&mut self) -> f64 {
        (self.proximo() as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }
}

/// Embaralha a ordem dos triângulos e desloca cada vértice (cada cópia, de forma
/// independente) em menos que a tolerância: duas cópias do mesmo vértice ficam a
/// menos de `linear_mm` uma da outra. Devolve a malha nova e, para cada posição
/// nova, o índice original.
fn embaralhar_com_ruido(malha: &[Triangulo], semente: u64) -> (Vec<Triangulo>, Vec<usize>) {
    let mut s = Sorteio(semente);
    let mut ordem: Vec<usize> = (0..malha.len()).collect();
    for i in (1..ordem.len()).rev() {
        let j = (s.proximo() as usize) % (i + 1);
        ordem.swap(i, j);
    }
    // Cada componente em [-r, r]: |deslocamento| <= r * raiz(3) < linear / 2.
    let r = 0.99 * tol().linear_mm / (2.0 * 3f64.sqrt());
    let nova = ordem
        .iter()
        .map(|&i| Triangulo {
            posicoes: malha[i].posicoes.map(|p| p.map(|x| x + r * s.simetrico())),
            ..malha[i]
        })
        .collect();
    (nova, ordem)
}

/// Confere que a montagem dá os corpos esperados como está, com todas as faces
/// invertidas, embaralhada com ruído (nos dois sentidos) e girada.
fn confere_variantes(pecas: &[Vec<Triangulo>]) {
    let malha = juntar(pecas);
    let esperado = faixas(pecas);
    assert_eq!(corpos(&malha), esperado, "malha original");
    assert_eq!(
        corpos(&inverter_sentido(&malha)),
        esperado,
        "faces invertidas"
    );
    for (semente, base) in [(7, malha.clone()), (11, inverter_sentido(&malha))] {
        let (nova, ordem) = embaralhar_com_ruido(&base, semente);
        let devolvidos: Vec<Vec<usize>> = corpos(&nova)
            .into_iter()
            .map(|g| g.into_iter().map(|j| ordem[j]).collect())
            .collect();
        assert_eq!(
            canonica(devolvidos),
            esperado,
            "embaralhada, semente {semente}"
        );
    }
    let girada = rotacionar(&malha, 0.3, -0.7, 1.1, [1234.5, -88.0, 3.25]);
    assert_eq!(corpos(&girada), esperado, "girada");
}

fn medir_corpos(malha: &[Triangulo]) -> Vec<Option<Candidata>> {
    corpos(malha)
        .iter()
        .map(|g| {
            let parte: Vec<Triangulo> = g.iter().map(|&i| malha[i]).collect();
            medir(&parte, &tol())
        })
        .collect()
}

/// Laterais 18 x 400 x 700 e tampo 600 x 400 x 18 por cima, com as arestas externas
/// e os cantos coincidentes.
fn armario_simples() -> Vec<Vec<Triangulo>> {
    vec![
        caixa_em(0.0, 0.0, 0.0, 18.0, 400.0, 700.0),
        caixa_em(582.0, 0.0, 0.0, 600.0, 400.0, 700.0),
        caixa_em(0.0, 0.0, 700.0, 600.0, 400.0, 718.0),
    ]
}

/// Duas laterais, base entre elas, tampo por cima, fundo atrás e uma prateleira.
fn armario_completo() -> Vec<Vec<Triangulo>> {
    vec![
        caixa_em(0.0, 0.0, 0.0, 18.0, 400.0, 700.0),
        caixa_em(582.0, 0.0, 0.0, 600.0, 400.0, 700.0),
        caixa_em(18.0, 0.0, 0.0, 582.0, 400.0, 18.0),
        caixa_em(0.0, 0.0, 700.0, 600.0, 400.0, 718.0),
        caixa_em(0.0, 400.0, 0.0, 600.0, 418.0, 718.0),
        caixa_em(18.0, 0.0, 300.0, 582.0, 400.0, 318.0),
    ]
}

// ---------------------------------------------------------------------------
// Casos básicos
// ---------------------------------------------------------------------------

#[test]
fn malha_vazia_nao_tem_corpos() {
    assert!(corpos(&[]).is_empty());
}

#[test]
fn uma_caixa_e_um_corpo() {
    let pecas = vec![caixa(600.0, 400.0, 18.0)];
    assert_eq!(corpos(&pecas[0]), vec![(0..12).collect::<Vec<_>>()]);
    confere_variantes(&pecas);
}

#[test]
fn duas_caixas_afastadas_sao_dois_corpos() {
    let pecas = vec![
        caixa_em(0.0, 0.0, 0.0, 100.0, 50.0, 18.0),
        caixa_em(300.0, 0.0, 0.0, 400.0, 50.0, 18.0),
    ];
    confere_variantes(&pecas);
}

#[test]
fn caixas_encostadas_por_uma_face_inteira_sao_dois_corpos() {
    let pecas = vec![
        caixa_em(0.0, 0.0, 0.0, 100.0, 100.0, 18.0),
        caixa_em(100.0, 0.0, 0.0, 200.0, 100.0, 18.0),
    ];
    confere_variantes(&pecas);
}

#[test]
fn tampo_sobre_duas_laterais_sao_tres_chapas() {
    let pecas = armario_simples();
    confere_variantes(&pecas);
    let medidas = medir_corpos(&juntar(&pecas));
    assert_eq!(medidas.len(), 3);
    let c: Vec<Candidata> = medidas
        .into_iter()
        .map(|m| m.expect("cada corpo é uma chapa"))
        .collect();
    afirmar_medidas(&c[0], 700.0, 400.0, 18.0, 1e-6);
    afirmar_medidas(&c[1], 700.0, 400.0, 18.0, 1e-6);
    afirmar_medidas(&c[2], 600.0, 400.0, 18.0, 1e-6);
}

#[test]
fn prateleira_em_t_no_meio_da_lateral_sao_dois_corpos() {
    let pecas = vec![
        caixa_em(0.0, 0.0, 0.0, 18.0, 400.0, 700.0),
        caixa_em(18.0, 20.0, 300.0, 500.0, 380.0, 318.0),
    ];
    confere_variantes(&pecas);
}

#[test]
fn caixas_que_se_tocam_so_por_uma_aresta_sao_dois_corpos() {
    let pecas = vec![
        caixa_em(0.0, 0.0, 0.0, 100.0, 100.0, 18.0),
        caixa_em(100.0, 100.0, 0.0, 200.0, 200.0, 18.0),
    ];
    confere_variantes(&pecas);
}

#[test]
fn caixas_que_se_tocam_so_por_um_vertice_sao_dois_corpos() {
    let pecas = vec![
        caixa_em(0.0, 0.0, 0.0, 100.0, 100.0, 18.0),
        caixa_em(100.0, 100.0, 18.0, 200.0, 200.0, 36.0),
    ];
    confere_variantes(&pecas);
}

#[test]
fn quatro_caixas_em_volta_de_uma_aresta_sao_quatro_corpos() {
    // Oito triângulos na aresta x = y = 100.
    let pecas = vec![
        caixa_em(0.0, 0.0, 0.0, 100.0, 100.0, 18.0),
        caixa_em(100.0, 0.0, 0.0, 200.0, 100.0, 18.0),
        caixa_em(100.0, 100.0, 0.0, 200.0, 200.0, 18.0),
        caixa_em(0.0, 100.0, 0.0, 100.0, 200.0, 18.0),
    ];
    confere_variantes(&pecas);
}

#[test]
fn armario_completo_sao_seis_chapas() {
    let pecas = armario_completo();
    confere_variantes(&pecas);
    let medidas = medir_corpos(&juntar(&pecas));
    assert_eq!(medidas.len(), 6);
    let esperadas = [
        (700.0, 400.0),
        (700.0, 400.0),
        (564.0, 400.0),
        (600.0, 400.0),
        (718.0, 600.0),
        (564.0, 400.0),
    ];
    for (m, (c, l)) in medidas.iter().zip(esperadas) {
        let m = m.as_ref().expect("cada corpo é uma chapa");
        afirmar_medidas(m, c, l, 18.0, 1e-6);
    }
}

// ---------------------------------------------------------------------------
// Degenerados, entradas ruins e determinismo
// ---------------------------------------------------------------------------

#[test]
fn triangulos_degenerados_nao_aparecem_em_corpo_nenhum() {
    let mut malha = caixa(100.0, 50.0, 18.0);
    let ruins = [
        // Dois vértices iguais.
        tri([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
        // Colinear (área nula).
        tri([0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
        // Dois vértices a menos da tolerância (soldados no mesmo).
        tri([0.0, 0.0, 0.0], [0.01, 0.0, 0.0], [0.0, 50.0, 0.0]),
        // Valores não finitos.
        tri([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        tri([0.0, 0.0, 0.0], [f64::INFINITY, 0.0, 0.0], [0.0, 1.0, 0.0]),
        tri(
            [0.0, 0.0, 0.0],
            [1.0, f64::NEG_INFINITY, 0.0],
            [0.0, 1.0, 0.0],
        ),
    ];
    malha.splice(5..5, ruins);
    let esperado: Vec<usize> = (0..5).chain(11..18).collect();
    assert_eq!(corpos(&malha), vec![esperado]);
    // Só degenerados: nenhum corpo.
    assert!(corpos(&ruins).is_empty());
}

#[test]
fn coordenadas_enormes_nao_dao_panico() {
    let mut malha = caixa(100.0, 50.0, 18.0);
    malha.push(tri(
        [1e300, 0.0, 0.0],
        [-1e300, 1.0, 0.0],
        [0.0, 1e308, 0.0],
    ));
    malha.push(tri(
        [f64::MAX, 0.0, 0.0],
        [0.0, f64::MAX, 0.0],
        [0.0, 0.0, 1.0],
    ));
    assert_eq!(corpos(&malha), vec![(0..12).collect::<Vec<_>>()]);
}

#[test]
fn tolerancias_invalidas_dao_um_corpo_so() {
    let malha = juntar(&armario_simples());
    let ruim = Tolerancias {
        linear_mm: f64::NAN,
        ..Tolerancias::default()
    };
    assert_eq!(
        separar_corpos(&malha, &ruim),
        vec![(0..malha.len()).collect::<Vec<_>>()]
    );
}

#[test]
fn armario_em_metros_com_float_de_32_bits() {
    // Como num arquivo em metros com float de 32 bits, convertido para mm.
    let pecas = armario_completo();
    let malha = transformar(
        &em_metros_f32(&juntar(&pecas)),
        &matriz_identidade(),
        1000.0,
    );
    assert_eq!(corpos(&malha), faixas(&pecas));
}

#[test]
fn resultado_e_deterministico() {
    let malha = juntar(&armario_completo());
    let primeiro = corpos(&malha);
    for _ in 0..3 {
        assert_eq!(corpos(&malha), primeiro);
    }
}

// ---------------------------------------------------------------------------
// Sentido inconsistente: na dúvida, fundir
// ---------------------------------------------------------------------------

#[test]
fn caixa_invertida_encostada_em_caixa_certa_funde() {
    // Tamanhos diferentes: o volume total tem sinal definido (o da caixa maior).
    let certa = caixa_em(0.0, 0.0, 0.0, 300.0, 100.0, 18.0);
    let invertida = inverter_sentido(&caixa_em(300.0, 0.0, 0.0, 400.0, 100.0, 18.0));
    let malha = juntar(&[certa, invertida]);
    assert_eq!(corpos(&malha), vec![(0..24).collect::<Vec<_>>()]);
}

#[test]
fn caixas_iguais_uma_invertida_funde() {
    // Volume total nulo: o lado do material é desconhecido.
    let malha = juntar(&[
        caixa_em(0.0, 0.0, 0.0, 100.0, 100.0, 18.0),
        inverter_sentido(&caixa_em(100.0, 0.0, 0.0, 200.0, 100.0, 18.0)),
    ]);
    assert_eq!(corpos(&malha), vec![(0..24).collect::<Vec<_>>()]);
}

#[test]
fn caixa_invertida_entre_caixas_certas_nao_vira_pedacos() {
    // A do meio está invertida; as três se encostam por arestas e faces.
    let malha = juntar(&[
        caixa_em(0.0, 0.0, 0.0, 300.0, 100.0, 18.0),
        inverter_sentido(&caixa_em(300.0, 0.0, 0.0, 400.0, 100.0, 18.0)),
        caixa_em(400.0, 0.0, 0.0, 700.0, 100.0, 18.0),
    ]);
    let grupos = corpos(&malha);
    // A caixa invertida (12..24) fica inteira num corpo só.
    let dono = grupos
        .iter()
        .position(|g| g.contains(&12))
        .expect("caixa presente");
    assert!((12..24).all(|i| grupos[dono].contains(&i)), "{grupos:?}");
    assert_eq!(grupos.len(), 1, "{grupos:?}");
}

#[test]
fn um_triangulo_invertido_na_aresta_de_contato_funde() {
    let mut a = caixa_em(0.0, 0.0, 0.0, 300.0, 100.0, 18.0);
    let b = caixa_em(300.0, 0.0, 0.0, 400.0, 100.0, 18.0);
    // Inverte um triângulo da face x = 300 da caixa a (face 5: índices 10 e 11).
    let t = a[10];
    a[10] = tri(t.posicoes[0], t.posicoes[2], t.posicoes[1]);
    let malha = juntar(&[a, b]);
    assert_eq!(corpos(&malha), vec![(0..24).collect::<Vec<_>>()]);
}

#[test]
fn caixa_de_dupla_face_encostada_nao_separa_as_cascas() {
    // Uma caixa com cada face repetida em sentido contrário (dupla face), encostada
    // numa caixa comum maior. As duas cascas da dupla face não podem virar corpos
    // separados (cada uma pareceria uma chapa).
    let dupla = caixa_em(300.0, 0.0, 0.0, 400.0, 100.0, 18.0);
    let mut dupla_face = dupla.clone();
    dupla_face.extend(inverter_sentido(&dupla));
    let malha = juntar(&[caixa_em(0.0, 0.0, 0.0, 300.0, 100.0, 18.0), dupla_face]);
    let grupos = corpos(&malha);
    let dono = grupos
        .iter()
        .position(|g| g.contains(&12))
        .expect("caixa presente");
    assert!((12..36).all(|i| grupos[dono].contains(&i)), "{grupos:?}");
}

#[test]
fn caixa_de_dupla_face_solta_e_um_corpo() {
    let dupla = caixa(100.0, 50.0, 18.0);
    let mut malha = dupla.clone();
    malha.extend(inverter_sentido(&dupla));
    assert_eq!(corpos(&malha), vec![(0..24).collect::<Vec<_>>()]);
    afirmar_medidas(&medir_ok(&malha), 100.0, 50.0, 18.0, 1e-6);
}

#[test]
fn faces_encostadas_com_diagonais_diferentes_sao_dois_corpos() {
    // A caixa b tem a face x = 100 triangulada pela outra diagonal.
    let a = caixa_em(0.0, 0.0, 0.0, 100.0, 100.0, 18.0);
    let mut b = caixa_em(100.0, 0.0, 0.0, 200.0, 100.0, 18.0);
    let (p0, p4, p7, p3) = (
        [100.0, 0.0, 0.0],
        [100.0, 0.0, 18.0],
        [100.0, 100.0, 18.0],
        [100.0, 100.0, 0.0],
    );
    b[8] = tri(p0, p4, p3);
    b[9] = tri(p4, p7, p3);
    confere_variantes(&[a, b]);
}

#[test]
fn sopa_de_triangulos_com_valores_ruins_nao_da_panico() {
    let mut s = Sorteio(42);
    let especiais = [f64::NAN, f64::INFINITY, -0.0, 1e-300, 1e300, 0.0];
    let malha: Vec<Triangulo> = (0..3000)
        .map(|_| {
            let mut ponto = || {
                [0, 1, 2].map(|_| {
                    let x = s.proximo();
                    if x.is_multiple_of(17) {
                        especiais[(x / 17) as usize % especiais.len()]
                    } else {
                        // Coordenadas numa grade grossa: muitas arestas repetidas.
                        f64::from((x % 5) as u32) * 10.0
                    }
                })
            };
            tri(ponto(), ponto(), ponto())
        })
        .collect();
    let grupos = corpos(&malha);
    let mut todos: Vec<usize> = grupos.iter().flatten().copied().collect();
    todos.sort_unstable();
    todos.dedup();
    assert_eq!(todos.len(), grupos.iter().map(Vec::len).sum::<usize>());
    assert!(todos.iter().all(|&i| i < malha.len()));
    assert_eq!(corpos(&malha), grupos);
}

// ---------------------------------------------------------------------------
// Desempenho
// ---------------------------------------------------------------------------

#[test]
#[cfg_attr(debug_assertions, ignore = "rodar com --release")]
fn duzentos_mil_triangulos_em_menos_de_dois_segundos() {
    // Grade de 26 x 26 x 25 caixas encostadas face com face (16 900 caixas,
    // 202 800 triângulos): quase toda aresta é de contato entre caixas.
    let mut pecas = Vec::new();
    for i in 0..26 {
        for j in 0..26 {
            for k in 0..25 {
                let (x, y, z) = (
                    f64::from(i) * 50.0,
                    f64::from(j) * 40.0,
                    f64::from(k) * 18.0,
                );
                pecas.push(caixa_em(x, y, z, x + 50.0, y + 40.0, z + 18.0));
            }
        }
    }
    let malha = juntar(&pecas);
    assert!(malha.len() >= 200_000);
    let inicio = std::time::Instant::now();
    let grupos = corpos(&malha);
    let tempo = inicio.elapsed();
    assert_eq!(grupos, faixas(&pecas));
    assert!(tempo < std::time::Duration::from_secs(2), "{tempo:?}");
}
