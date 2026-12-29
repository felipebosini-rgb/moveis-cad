//! Testes dos defeitos conhecidos da biblioteca manifold-rust, na própria conta da união (`unir_pecas`), sem modelo.
//! Os dados estão em `tests/dados_manifold/` (ver `LEIA-ME.md`). Metros e m³.
//!
//! Nada aqui afrouxa a união: o que a biblioteca erra tem de virar recusa (`trava ...`) ou resultado certo.

use super::*;

const DADO_UNION_A: &str = include_str!("../tests/dados_manifold/minkowski-641145-union-a.txt");
const DADO_UNION_B: &str = include_str!("../tests/dados_manifold/minkowski-641145-union-b.txt");
const DADO_NARY: &str = include_str!("../tests/dados_manifold/nary-union-abutting-tools.txt");

/// Volume (m³) das oito peças de `nary` juntas, e a folga (m³) para ele.
const VOLUME_NARY_M3: f64 = 0.2262647;
const TOLERANCIA_M3: f64 = 1e-7;
/// Distância (m) abaixo da qual um ponto de saída tem de ser idêntico, bit a bit, a um vértice de entrada.
const DISTANCIA_VERTICE_M: f64 = 1e-9;
/// Folga (m³) do volume da saída contra a soma das peças, no sorteio do vértice de entrada.
const FOLGA_GIRO_M3: f64 = 1e-11;
/// Casos do sorteio da semente 0xE7.
const CASOS_DO_TOPO: usize = 40;

/// Sorteio de semente fixa (xorshift de 64 bits, como em `sonda_modos`): valores em [0, 1).
struct Sorteio(u64);

impl Sorteio {
    fn acaso(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Giro ao acaso: três ângulos de 0 a 6 rad, em XYZ.
fn giro_ao_acaso(s: &mut Sorteio) -> DQuat {
    let x = s.acaso() * 6.0;
    let y = s.acaso() * 6.0;
    let z = s.acaso() * 6.0;
    DQuat::from_euler(glam::EulerRot::XYZ, x, y, z)
}

/// Caixa de `l` (m) a partir de `o`, girada por `q`: a base no plano z = 0 sobe por `l.z`.
fn caixa(o: DVec3, l: DVec3, q: DQuat) -> Vec<Poly> {
    let base: Vec<DVec3> = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
        .iter()
        .map(|(x, y)| q * (o + DVec3::new(x * l.x, y * l.y, 0.0)))
        .collect();
    csg::prism(&base, q * DVec3::new(0.0, 0.0, l.z), None)
}

/// Prisma de `n` lados: círculo (ou elipse) centrado em `c`, nos eixos `u` e `w`, varrido por `h`.
fn prisma(c: DVec3, u: DVec3, w: DVec3, r1: f64, r2: f64, n: usize, h: DVec3) -> Vec<Poly> {
    let base: Vec<DVec3> = (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            c + u * (r1 * a.cos()) + w * (r2 * a.sin())
        })
        .collect();
    csg::prism(&base, h, None)
}

/// Desloca todos os polígonos de `ps` por `d` (m).
fn deslocar(ps: &mut [Poly], d: DVec3) {
    for p in ps {
        p.shift(d);
    }
}

/// Lê uma malha: cabeçalho (quantidade de vértices e de triângulos; o que vier depois é ignorado, como a tolerância
/// do arquivo de 8 sólidos), os vértices e os triângulos.
fn le_malha(linhas: &mut std::str::Lines<'_>) -> Vec<[DVec3; 3]> {
    let cabecalho: Vec<usize> = linhas
        .next()
        .expect("cabeçalho")
        .split_whitespace()
        .take(2)
        .map(|s| s.parse().expect("contagem"))
        .collect();
    let (nv, nt) = (cabecalho[0], cabecalho[1]);
    let vertices: Vec<DVec3> = linhas
        .by_ref()
        .take(nv)
        .map(|l| {
            let c: Vec<f64> = numeros(l);
            DVec3::new(c[0], c[1], c[2])
        })
        .collect();
    linhas
        .by_ref()
        .take(nt)
        .map(|l| {
            let i: Vec<usize> = numeros(l);
            [vertices[i[0]], vertices[i[1]], vertices[i[2]]]
        })
        .collect()
}

/// Lê os sólidos de um arquivo: a quantidade na primeira linha e, para cada sólido, uma malha.
fn le_operandos(texto: &str) -> Vec<Vec<[DVec3; 3]>> {
    let mut linhas = texto.lines();
    let quantidade: usize = linhas
        .next()
        .expect("quantidade")
        .trim()
        .parse()
        .expect("quantidade");
    (0..quantidade).map(|_| le_malha(&mut linhas)).collect()
}

/// Números de uma linha, separados por espaço.
fn numeros<T: std::str::FromStr>(linha: &str) -> Vec<T>
where
    T::Err: std::fmt::Debug,
{
    linha
        .split_whitespace()
        .map(|s| s.parse::<T>().expect("número"))
        .collect()
}

/// Fator que faz a maior dimensão do conjunto (todas as malhas juntas) dar 1 m.
fn fator_para_um_metro(conjuntos: &[&[[DVec3; 3]]]) -> f64 {
    let mut menor = DVec3::splat(f64::INFINITY);
    let mut maior = DVec3::splat(f64::NEG_INFINITY);
    for conjunto in conjuntos {
        for triangulo in conjunto.iter() {
            for v in triangulo {
                menor = menor.min(*v);
                maior = maior.max(*v);
            }
        }
    }
    1.0 / (maior - menor).max_element()
}

/// Polígonos dos triângulos, já multiplicados pelo fator. Triângulo sem área não entra.
fn polis(triangulos: &[[DVec3; 3]], fator: f64) -> Vec<Poly> {
    triangulos
        .iter()
        .filter_map(|t| Poly::new(t.iter().map(|v| *v * fator).collect(), None))
        .collect()
}

/// Ponto de referência de um conjunto de polígonos: o primeiro vértice do primeiro polígono.
fn referencia_de(ps: &[Poly]) -> DVec3 {
    ps.first()
        .and_then(|p| p.pts.first())
        .copied()
        .unwrap_or(DVec3::ZERO)
}

/// Volume (m³) contado a partir de um ponto da peça, não da origem do modelo.
fn volume_da_peca(ps: &[Poly]) -> f64 {
    volume_deslocado(ps, referencia_de(ps))
}

/// Um par de peças de 0,4 × 0,3 × 0,02 m e um cilindro de 180 lados em pé no topo da caixa (centro do topo), girados
/// por `q`, com o raio `raio` (m) e os dois deslocados por `d` (m).
fn par_do_topo(q: DQuat, raio: f64, d: DVec3) -> Vec<Vec<Poly>> {
    let mut caixa_girada = caixa(DVec3::ZERO, DVec3::new(0.4, 0.3, 0.02), q);
    let centro = DVec3::new(0.2, 0.15, 0.02);
    let mut cilindro = prisma(
        q * centro,
        q * DVec3::X,
        q * DVec3::Y,
        raio,
        raio,
        180,
        q * DVec3::new(0.0, 0.0, 0.1),
    );
    deslocar(&mut caixa_girada, d);
    deslocar(&mut cilindro, d);
    vec![caixa_girada, cilindro]
}

/// Os 40 casos do sorteio (semente 0xE7). Por caso, nesta ordem: giro (três ângulos, `giro_ao_acaso`); raio do cilindro,
/// de 0,03 a 0,08 m; deslocamento, de 0 a 2 m em cada eixo.
fn casos_do_topo() -> Vec<Vec<Vec<Poly>>> {
    let mut s = Sorteio(0xE7);
    (0..CASOS_DO_TOPO)
        .map(|_| {
            let q = giro_ao_acaso(&mut s);
            let raio = 0.03 + 0.05 * s.acaso();
            let d = DVec3::new(s.acaso() * 2.0, s.acaso() * 2.0, s.acaso() * 2.0);
            par_do_topo(q, raio, d)
        })
        .collect()
}

/// Todos os vértices de entrada (bit a bit, na ordem em que aparecem) das peças.
fn vertices_de_entrada(pecas: &[Vec<Poly>]) -> Vec<DVec3> {
    pecas
        .iter()
        .flatten()
        .flat_map(|p| p.pts.iter().copied())
        .collect()
}

/// Regra da volta: o vértice de entrada mais perto de `p` está a mais de `DISTANCIA_VERTICE_M`, ou é idêntico a `p`.
fn volta_identica(p: DVec3, entrada: &[DVec3]) -> bool {
    let mais_perto = entrada
        .iter()
        .map(|e| (p - *e).length())
        .fold(f64::INFINITY, f64::min);
    if mais_perto > DISTANCIA_VERTICE_M {
        return true;
    }
    entrada.iter().any(|e| ch(*e) == ch(p))
}

#[test]
fn d1_solido_perdido_ao_lado_de_aba_e_recusado() {
    let a = le_malha(&mut DADO_UNION_A.lines());
    let b = le_malha(&mut DADO_UNION_B.lines());
    let fator = fator_para_um_metro(&[a.as_slice(), b.as_slice()]);
    let pa = polis(&a, fator);
    let pb = polis(&b, fator);
    let erro = match unir_pecas(&[pa, pb], true, &|| Ok(())) {
        Ok(_) => panic!("as duas peças da aba tinham de ser recusadas"),
        Err(e) => e.to_string(),
    };
    println!("d1 recusa: {erro}");
    assert!(
        erro.starts_with("trava 3"),
        "tinha de recusar pela trava 3: {erro:?}"
    );
}

#[test]
fn d2_oito_pecas_que_se_encostam() {
    let operandos = le_operandos(DADO_NARY);
    assert_eq!(operandos.len(), 8, "o arquivo tem 8 sólidos");
    let conjuntos: Vec<&[[DVec3; 3]]> = operandos.iter().map(|o| o.as_slice()).collect();
    let fator = fator_para_um_metro(&conjuntos);
    let pecas: Vec<Vec<Poly>> = operandos.iter().map(|t| polis(t, fator)).collect();
    let invertida: Vec<Vec<Poly>> = pecas.iter().rev().cloned().collect();
    let ordens = [
        ("ordem do arquivo", &pecas),
        ("ordem invertida", &invertida),
    ];
    let mut oks = 0;
    for (nome, ordem) in ordens {
        match unir_pecas(ordem, true, &|| Ok(())) {
            Ok((saida, _)) => {
                let volume = volume_da_peca(&saida);
                println!("d2 {nome}: Ok, volume {volume:.9} m³");
                assert!(
                    (volume - VOLUME_NARY_M3).abs() < TOLERANCIA_M3,
                    "{nome}: volume {volume:.9} m³, esperado {VOLUME_NARY_M3} m³"
                );
                oks += 1;
            }
            Err(e) => println!("d2 {nome}: recusa: {e}"),
        }
    }
    assert!(oks >= 1, "ao menos uma ordem tinha de dar Ok");
}

#[test]
fn vertice_de_entrada_volta_identico() {
    let mut conferidos = 0usize;
    for (i, pecas) in casos_do_topo().iter().enumerate() {
        let entrada = vertices_de_entrada(pecas);
        let (saida, _) = match unir_pecas(pecas, true, &|| Ok(())) {
            Ok(r) => r,
            Err(e) => panic!("caso {i}: a união tinha de dar Ok: {e}"),
        };
        for p in pontos_distintos(&saida) {
            assert!(
                volta_identica(p, &entrada),
                "caso {i}: o ponto {} está a menos de {DISTANCIA_VERTICE_M:e} m de um vértice de entrada, sem ser igual",
                texto(p)
            );
            conferidos += 1;
        }
    }
    println!("vértices de saída conferidos: {conferidos}");
    assert!(conferidos > 0, "nenhum ponto de saída conferido");
}

/// Miolo de 0,3 × 0,2 × 0,25 m com um cilindro de 96 lados em cada uma de três faces: no topo (eixo z), no lado +x (eixo
/// x) e no lado +y (eixo y). Tudo girado por `q` e deslocado por `d` (m). `raios` (m) é o de cada cilindro, na ordem.
fn miolo_com_tres_cilindros(q: DQuat, raios: [f64; 3], d: DVec3) -> Vec<Vec<Poly>> {
    let mut miolo = caixa(DVec3::ZERO, DVec3::new(0.3, 0.2, 0.25), q);
    let mut topo = prisma(
        q * DVec3::new(0.15, 0.1, 0.25),
        q * DVec3::X,
        q * DVec3::Y,
        raios[0],
        raios[0],
        96,
        q * DVec3::new(0.0, 0.0, 0.1),
    );
    let mut lado_x = prisma(
        q * DVec3::new(0.3, 0.1, 0.125),
        q * DVec3::Y,
        q * DVec3::Z,
        raios[1],
        raios[1],
        96,
        q * DVec3::new(0.1, 0.0, 0.0),
    );
    let mut lado_y = prisma(
        q * DVec3::new(0.15, 0.2, 0.125),
        q * DVec3::X,
        q * DVec3::Z,
        raios[2],
        raios[2],
        96,
        q * DVec3::new(0.0, 0.1, 0.0),
    );
    deslocar(&mut miolo, d);
    deslocar(&mut topo, d);
    deslocar(&mut lado_x, d);
    deslocar(&mut lado_y, d);
    vec![miolo, topo, lado_x, lado_y]
}

/// Os 20 casos (semente 0xE8) do miolo com três cilindros. Por caso, nesta ordem: giro (três ângulos, `giro_ao_acaso`);
/// um raio por cilindro, de 0,03 a 0,06 m, na ordem topo, +x, +y; deslocamento, de 0 a 2 m em cada eixo.
fn casos_do_miolo() -> Vec<Vec<Vec<Poly>>> {
    let mut s = Sorteio(0xE8);
    (0..20)
        .map(|_| {
            let q = giro_ao_acaso(&mut s);
            let raios = [
                0.03 + 0.03 * s.acaso(),
                0.03 + 0.03 * s.acaso(),
                0.03 + 0.03 * s.acaso(),
            ];
            let d = DVec3::new(s.acaso() * 2.0, s.acaso() * 2.0, s.acaso() * 2.0);
            miolo_com_tres_cilindros(q, raios, d)
        })
        .collect()
}

#[test]
fn vertice_de_entrada_volta_identico_com_tres_pecas() {
    let mut conferidos = 0usize;
    for (i, pecas) in casos_do_miolo().iter().enumerate() {
        let entrada = vertices_de_entrada(pecas);
        let (saida, _) = match unir_pecas(pecas, true, &|| Ok(())) {
            Ok(r) => r,
            Err(e) => panic!("caso {i}: a união tinha de dar Ok: {e}"),
        };
        for p in pontos_distintos(&saida) {
            assert!(
                volta_identica(p, &entrada),
                "caso {i}: o ponto {} está a menos de {DISTANCIA_VERTICE_M:e} m de um vértice de entrada, sem ser igual",
                texto(p)
            );
            conferidos += 1;
        }
    }
    println!("vértices de saída conferidos (três peças): {conferidos}");
    assert!(conferidos > 0, "nenhum ponto de saída conferido");
}

#[test]
fn giro_nao_muda_o_volume_antes_da_solda() {
    for (i, pecas) in casos_do_topo().iter().enumerate() {
        let soma: f64 = pecas.iter().map(|p| volume_da_peca(p)).sum();
        let (saida, _) = match unir_pecas(pecas, true, &|| Ok(())) {
            Ok(r) => r,
            Err(e) => panic!("caso {i}: a união tinha de dar Ok: {e}"),
        };
        let volume = volume_da_peca(&saida);
        assert!(
            (volume - soma).abs() <= FOLGA_GIRO_M3,
            "caso {i}: volume da saída {volume:.12} m³, soma das peças {soma:.12} m³"
        );
    }
}
