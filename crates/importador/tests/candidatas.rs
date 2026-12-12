//! Testes de integração da medição de candidatas a chapa.
//!
//! As malhas são construídas por código: caixa, prisma extrudado de um polígono (com
//! furos opcionais, triangulado por ear clipping), poliedros simples, rotação
//! arbitrária, espelho do sentido dos triângulos e embaralhamento da ordem.

mod comum;
use comum::*;
use importador::candidatas::OrigemVeio;

// ---------------------------------------------------------------------------
// Testes dos auxiliares (a triangulação precisa estar certa para os demais valerem)
// ---------------------------------------------------------------------------

#[test]
fn triangulacao_cobre_exatamente_a_area() {
    let l = vec![
        [0.0, 0.0],
        [720.0, 0.0],
        [720.0, 300.0],
        [300.0, 300.0],
        [300.0, 560.0],
        [0.0, 560.0],
    ];
    let soma: f64 = triangular(&l, &[]).iter().map(|t| area2_assinada(t)).sum();
    assert!(perto(soma, 720.0 * 300.0 + 300.0 * 260.0, 1e-6));

    let furo = retangulo_em(100.0, 100.0, 200.0, 150.0);
    let com_furo = triangular(&retangulo(720.0, 560.0), std::slice::from_ref(&furo));
    let soma: f64 = com_furo.iter().map(|t| area2_assinada(t)).sum();
    assert!(perto(soma, 720.0 * 560.0 - 100.0 * 50.0, 1e-6));
    assert!(com_furo.iter().all(|t| area2_assinada(t) > 0.0));
}

#[test]
fn prisma_tem_normais_para_fora() {
    let malha = prisma(&retangulo(100.0, 50.0), &[], 10.0);
    let volume: f64 = malha
        .iter()
        .map(|t| {
            let [a, b, c] = t.posicoes;
            dot(a, cruz(b, c)) / 6.0
        })
        .sum();
    assert!(perto(volume, 100.0 * 50.0 * 10.0, 1e-6));
    // Área de superfície: duas tampas + perímetro x espessura.
    assert!(perto(area_total(&malha), 2.0 * 5000.0 + 300.0 * 10.0, 1e-6));
}

#[test]
fn rebaixo_tem_volume_correto() {
    let malha = caixa_com_rebaixo(
        720.0,
        560.0,
        18.0,
        &retangulo_em(100.0, 100.0, 300.0, 200.0),
        8.0,
    );
    let volume: f64 = malha
        .iter()
        .map(|t| {
            let [a, b, c] = t.posicoes;
            dot(a, cruz(b, c)) / 6.0
        })
        .sum();
    assert!(perto(
        volume,
        720.0 * 560.0 * 18.0 - 200.0 * 100.0 * 8.0,
        1e-4
    ));
}

// ---------------------------------------------------------------------------
// Caixa
// ---------------------------------------------------------------------------

#[test]
fn caixa_alinhada() {
    let c = medir_ok(&caixa(720.0, 560.0, 18.0));
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
    for (obtido, esperado) in [
        (c.eixo_comprimento, [1.0, 0.0, 0.0]),
        (c.eixo_largura, [0.0, 1.0, 0.0]),
        (c.eixo_espessura, [0.0, 0.0, 1.0]),
        (c.centro, [360.0, 280.0, 9.0]),
    ] {
        for i in 0..3 {
            assert!(
                perto(obtido[i], esperado[i], 1e-9),
                "{obtido:?} != {esperado:?}"
            );
        }
    }
    assert!(c.retangular);
    assert!(c.espessura_constante);
    assert_eq!(c.material, None);
    assert_eq!(c.veio, None);
}

#[test]
fn caixa_girada_e_deslocada() {
    let (rx, ry, rz) = (0.4, -1.1, 2.3);
    let deslocamento = [1000.0, -250.0, 80.0];
    let malha = rotacionar(&caixa(720.0, 560.0, 18.0), rx, ry, rz, deslocamento);
    let c = medir_ok(&malha);
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-6);
    afirmar_base_ortonormal(&c);
    assert!(paralelo(
        c.eixo_comprimento,
        girar_ponto([1.0, 0.0, 0.0], rx, ry, rz)
    ));
    assert!(paralelo(
        c.eixo_largura,
        girar_ponto([0.0, 1.0, 0.0], rx, ry, rz)
    ));
    assert!(paralelo(
        c.eixo_espessura,
        girar_ponto([0.0, 0.0, 1.0], rx, ry, rz)
    ));
    let g = girar_ponto([360.0, 280.0, 9.0], rx, ry, rz);
    for i in 0..3 {
        assert!(perto(c.centro[i], g[i] + deslocamento[i], 1e-6));
    }
    assert!(c.retangular && c.espessura_constante);
}

#[test]
fn sentido_invertido_da_o_mesmo_resultado() {
    let malha = rotacionar(&caixa(720.0, 560.0, 18.0), 0.3, 0.9, -0.5, [5.0, 6.0, 7.0]);
    let normal = medir_ok(&malha);
    let espelhada = medir_ok(&inverter_sentido(&malha));
    assert!(quase_igual(&normal, &espelhada, 1e-9));
}

#[test]
fn pe_40_x_40_x_700() {
    let c = medir_ok(&caixa(40.0, 40.0, 700.0));
    afirmar_medidas(&c, 700.0, 40.0, 40.0, 1e-9);
    afirmar_base_ortonormal(&c);
    assert!(paralelo(c.eixo_comprimento, [0.0, 0.0, 1.0]));
    assert!(c.retangular && c.espessura_constante);
}

#[test]
fn cubo_tem_resultado_deterministico() {
    let cubo = caixa(100.0, 100.0, 100.0);
    let referencia = medir_ok(&cubo);
    afirmar_medidas(&referencia, 100.0, 100.0, 100.0, 1e-9);
    for semente in [1, 2, 3, 99] {
        assert_eq!(medir_ok(&embaralhar(&cubo, semente)), referencia);
        assert_eq!(
            medir_ok(&inverter_sentido(&embaralhar(&cubo, semente))),
            referencia
        );
    }
    // Girado: a ordem dos triângulos também não pode mudar o resultado.
    let girado = rotacionar(&cubo, 0.7, 0.2, -1.3, [10.0, 20.0, 30.0]);
    let a = medir_ok(&embaralhar(&girado, 5));
    let b = medir_ok(&embaralhar(&girado, 6));
    assert!(quase_igual(&a, &b, 1e-9), "{a:?} vs {b:?}");
}

#[test]
fn ordem_dos_triangulos_nao_importa_em_peca_comum() {
    let malha = rotacionar(&caixa(720.0, 560.0, 18.0), 0.3, 0.9, -0.5, [5.0, 6.0, 7.0]);
    let a = medir_ok(&embaralhar(&malha, 11));
    let b = medir_ok(&embaralhar(&malha, 12));
    assert!(quase_igual(&a, &b, 1e-9));
}

#[test]
fn quadrado_chato_tem_desempate_estavel() {
    let a = medir_ok(&caixa(300.0, 300.0, 18.0));
    afirmar_medidas(&a, 300.0, 300.0, 18.0, 1e-9);
    for semente in [3, 4] {
        assert_eq!(
            medir_ok(&embaralhar(&caixa(300.0, 300.0, 18.0), semente)),
            a
        );
    }
}

// ---------------------------------------------------------------------------
// Contornos que não são retângulo
// ---------------------------------------------------------------------------

#[test]
fn prisma_em_l() {
    let l = vec![
        [0.0, 0.0],
        [720.0, 0.0],
        [720.0, 300.0],
        [300.0, 300.0],
        [300.0, 560.0],
        [0.0, 560.0],
    ];
    let malha = prisma(&l, &[], 18.0);
    let c = medir_ok(&malha);
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
    assert!(!c.retangular);
    assert!(c.espessura_constante);
    // Também com sentido invertido e girado.
    let girada = rotacionar(&inverter_sentido(&malha), 1.0, 0.5, 0.25, [3.0, 2.0, 1.0]);
    let g = medir_ok(&girada);
    afirmar_medidas(&g, 720.0, 560.0, 18.0, 1e-6);
    assert!(!g.retangular);
}

#[test]
fn prisma_com_furo_passante_retangular() {
    let furo = retangulo_em(200.0, 200.0, 300.0, 250.0);
    let malha = prisma(&retangulo(720.0, 560.0), &[furo], 18.0);
    let c = medir_ok(&malha);
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
    assert!(!c.retangular);
    assert!(c.espessura_constante);
}

#[test]
fn prisma_com_canto_arredondado() {
    let raio = 40.0;
    let mut contorno = vec![[0.0, 0.0], [720.0, 0.0], [720.0, 560.0 - raio]];
    // Arco poligonal do canto (720, 560): centro em (720 - r, 560 - r).
    for k in 0..=8 {
        let a = std::f64::consts::FRAC_PI_2 * f64::from(k) / 8.0;
        contorno.push([720.0 - raio + raio * a.cos(), 560.0 - raio + raio * a.sin()]);
    }
    contorno.push([0.0, 560.0]);
    // O primeiro ponto do arco repete (720, 560 - r): remove a duplicata.
    contorno.remove(3);
    let c = medir_ok(&prisma(&contorno, &[], 18.0));
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
    assert!(!c.retangular);
    assert!(c.espessura_constante);
}

#[test]
fn tampo_redondo_de_48_lados() {
    let raio = 300.0;
    let contorno: Vec<P2> = (0..48)
        .map(|k| {
            let a = std::f64::consts::TAU * f64::from(k) / 48.0;
            [raio * a.cos(), raio * a.sin()]
        })
        .collect();
    let malha = prisma(&contorno, &[], 25.0);
    let c = medir_ok(&malha);
    // Retângulo de área mínima: alinhado a um lado do polígono (apótema).
    let lado = 2.0 * raio * (std::f64::consts::PI / 48.0).cos();
    afirmar_medidas(&c, lado, lado, 25.0, 1e-6);
    assert!(!c.retangular);
    assert!(c.espessura_constante);
    // Estável com a ordem e o sentido.
    let outra = medir_ok(&inverter_sentido(&embaralhar(&malha, 8)));
    assert!(quase_igual(&c, &outra, 1e-9), "{c:?} vs {outra:?}");
}

#[test]
fn caixa_com_rebaixo_nao_e_espessura_constante() {
    let malha = caixa_com_rebaixo(
        720.0,
        560.0,
        18.0,
        &retangulo_em(100.0, 100.0, 300.0, 200.0),
        8.0,
    );
    let c = medir_ok(&malha);
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
    assert!(!c.espessura_constante);
    // Item 4 da revisão: as paredes do rebaixo (laterais) não estão sobre os lados
    // do retângulo, então `retangular` é false mesmo com a face de baixo inteira.
    // (Antes era true, só pelo teste de área.)
    assert!(!c.retangular);
}

#[test]
fn rasgo_que_atravessa_a_largura_tambem_e_rebaixo() {
    // Perfil em "U" raso extrudado ao longo da largura: a direção de menor espessura
    // continua sendo a de 18 mm, e há uma face paralela intermediária.
    let perfil: Vec<P2> = vec![
        [0.0, 0.0],
        [720.0, 0.0],
        [720.0, 18.0],
        [400.0, 18.0],
        [400.0, 10.0],
        [300.0, 10.0],
        [300.0, 18.0],
        [0.0, 18.0],
    ];
    // Extrude o perfil (plano xy) ao longo de z por 560 e mede.
    let c = medir_ok(&prisma(&perfil, &[], 560.0));
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
    assert!(!c.espessura_constante);
}

// ---------------------------------------------------------------------------
// Não candidatas
// ---------------------------------------------------------------------------

#[test]
fn cunha_nao_e_candidata() {
    // Base retangular com topo plano inclinado nas duas direções.
    let (a, b, h, sx, sy) = (400.0, 300.0, 50.0, 0.1, 0.07);
    let topo = |x: f64, y: f64| [x, y, h + sx * x + sy * y];
    let mut malha = Vec::new();
    malha.extend(leque(&[
        [0.0, 0.0, 0.0],
        [0.0, b, 0.0],
        [a, b, 0.0],
        [a, 0.0, 0.0],
    ]));
    malha.extend(leque(&[
        topo(0.0, 0.0),
        topo(a, 0.0),
        topo(a, b),
        topo(0.0, b),
    ]));
    malha.extend(leque(&[
        [0.0, 0.0, 0.0],
        [a, 0.0, 0.0],
        topo(a, 0.0),
        topo(0.0, 0.0),
    ]));
    malha.extend(leque(&[
        [0.0, b, 0.0],
        topo(0.0, b),
        topo(a, b),
        [a, b, 0.0],
    ]));
    malha.extend(leque(&[
        [0.0, 0.0, 0.0],
        topo(0.0, 0.0),
        topo(0.0, b),
        [0.0, b, 0.0],
    ]));
    malha.extend(leque(&[
        [a, 0.0, 0.0],
        [a, b, 0.0],
        topo(a, b),
        topo(a, 0.0),
    ]));
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn face_unica_nao_e_candidata() {
    let malha = quad(
        [0.0, 0.0, 0.0],
        [720.0, 0.0, 0.0],
        [720.0, 560.0, 0.0],
        [0.0, 560.0, 0.0],
    );
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn duas_faces_paralelas_sem_laterais_nao_e_candidata() {
    let mut malha = quad(
        [0.0, 0.0, 0.0],
        [720.0, 0.0, 0.0],
        [720.0, 560.0, 0.0],
        [0.0, 560.0, 0.0],
    );
    malha.extend(quad(
        [0.0, 0.0, 18.0],
        [720.0, 0.0, 18.0],
        [720.0, 560.0, 18.0],
        [0.0, 560.0, 18.0],
    ));
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn esfera_nao_e_candidata() {
    assert_eq!(medir(&esfera_uv(100.0, 12, 16), &tol()), None);
}

#[test]
fn esfera_grande_nao_e_candidata_e_e_rapida() {
    let malha = esfera_uv(100.0, 100, 200);
    assert!(malha.len() > 30_000);
    let inicio = std::time::Instant::now();
    assert_eq!(medir(&malha, &tol()), None);
    assert!(
        inicio.elapsed() < std::time::Duration::from_secs(10),
        "demorou {:?}",
        inicio.elapsed()
    );
}

#[test]
fn piramide_nao_e_candidata() {
    let topo = [200.0, 200.0, 300.0];
    let base = [
        [0.0, 0.0, 0.0],
        [400.0, 0.0, 0.0],
        [400.0, 400.0, 0.0],
        [0.0, 400.0, 0.0],
    ];
    let mut malha = leque(&base);
    for i in 0..4 {
        malha.push(tri(base[i], base[(i + 1) % 4], topo));
    }
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn lista_vazia() {
    assert_eq!(medir(&[], &tol()), None);
}

#[test]
fn so_triangulos_degenerados() {
    let p = [1.0, 2.0, 3.0];
    assert_eq!(
        medir(&[tri(p, p, p), tri(p, p, [4.0, 5.0, 6.0])], &tol()),
        None
    );
}

#[test]
fn posicoes_com_nan_ou_infinito() {
    for ruim in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut malha = caixa(720.0, 560.0, 18.0);
        malha[5].posicoes[1][2] = ruim;
        assert_eq!(medir(&malha, &tol()), None, "{ruim}");
    }
}

#[test]
fn nan_em_triangulo_degenerado_tambem_invalida() {
    let mut malha = caixa(720.0, 560.0, 18.0);
    malha.push(tri([f64::NAN; 3], [0.0; 3], [0.0; 3]));
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn tolerancias_invalidas_dao_none() {
    let malha = caixa(720.0, 560.0, 18.0);
    for t in [
        Tolerancias {
            linear_mm: f64::NAN,
            ..tol()
        },
        Tolerancias {
            linear_mm: -1.0,
            ..tol()
        },
        Tolerancias {
            angular_graus: 60.0,
            ..tol()
        },
        Tolerancias {
            angular_graus: -0.1,
            ..tol()
        },
        Tolerancias {
            veio_graus: f64::INFINITY,
            ..tol()
        },
    ] {
        assert_eq!(medir(&malha, &t), None, "{t:?}");
    }
}

#[test]
fn triangulo_degenerado_e_ignorado() {
    let mut malha = caixa(720.0, 560.0, 18.0);
    let sem = medir_ok(&malha);
    // Triângulo colapsado e longe da peça: não pode afetar o retângulo.
    malha.push(tri(
        [9000.0, 9000.0, 9000.0],
        [9000.0, 9000.0, 9000.0],
        [9001.0, 9000.0, 9000.0],
    ));
    assert_eq!(medir_ok(&malha), sem);
}

// ---------------------------------------------------------------------------
// Material
// ---------------------------------------------------------------------------

#[test]
fn material_vem_das_faces_grandes() {
    // Faces 0 e 1 (base e topo) com material 2; laterais com material 5 (maior índice
    // e, somadas, bem mais triângulos).
    let malha = com_material(&caixa(720.0, 560.0, 18.0), |i| {
        Some(if i < 4 { 2 } else { 5 })
    });
    assert_eq!(medir_ok(&malha).material, Some(2));
}

#[test]
fn material_ausente() {
    assert_eq!(medir_ok(&caixa(720.0, 560.0, 18.0)).material, None);
}

#[test]
fn material_empate_fica_com_menor_indice() {
    // Base com material 7 e topo com material 3, mesma área.
    let malha = com_material(&caixa(720.0, 560.0, 18.0), |i| match i {
        0 | 1 => Some(7),
        2 | 3 => Some(3),
        _ => Some(1),
    });
    assert_eq!(medir_ok(&malha).material, Some(3));
}

#[test]
fn material_de_maior_area_vence() {
    let malha = com_material(&caixa(720.0, 560.0, 18.0), |i| match i {
        0 => Some(4),
        1 => Some(4),
        2 => Some(9),
        3 => Some(9),
        _ => None,
    });
    // Topo (2 triângulos: 2 e 3) com 9; base (0 e 1) com 4: mesma área, vence o menor.
    assert_eq!(medir_ok(&malha).material, Some(4));
    let mais = com_material(&caixa(720.0, 560.0, 18.0), |i| match i {
        0 => Some(4),
        _ => Some(9),
    });
    // Base metade 4, resto 9 nas faces grandes: 9 domina.
    assert_eq!(medir_ok(&mais).material, Some(9));
}

// ---------------------------------------------------------------------------
// Veio
// ---------------------------------------------------------------------------

fn eixo_do_angulo(graus: f64) -> (V3, V3) {
    let (s, c) = graus.to_radians().sin_cos();
    ([c, s, 0.0], [-s, c, 0.0])
}

#[test]
fn veio_ao_longo_do_comprimento() {
    let (eu, ev) = eixo_do_angulo(0.0);
    let c = medir_ok(&com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0));
    let veio = c.veio.expect("veio");
    assert_eq!(veio.origem, OrigemVeio::TexturaU);
    assert!(paralelo(veio.direcao, c.eixo_comprimento));
    assert!(paralelo(veio.direcao, [1.0, 0.0, 0.0]));
    assert!(dot(veio.direcao, c.eixo_espessura).abs() < 1e-9);
}

#[test]
fn veio_ao_longo_da_largura() {
    let (eu, ev) = eixo_do_angulo(90.0);
    let c = medir_ok(&com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0));
    let veio = c.veio.expect("veio");
    assert!(paralelo(veio.direcao, c.eixo_largura));
    assert!(paralelo(veio.direcao, [0.0, 1.0, 0.0]));
}

#[test]
fn veio_a_37_graus() {
    let (eu, ev) = eixo_do_angulo(37.0);
    let c = medir_ok(&com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0));
    let veio = c.veio.expect("veio");
    assert!(paralelo(veio.direcao, eu), "{:?}", veio.direcao);
    assert!(dot(veio.direcao, c.eixo_espessura).abs() < 1e-9);
    // Canonizado: componente de maior módulo positiva.
    assert!(veio.direcao[0] > 0.0);
}

#[test]
fn veio_acompanha_a_rotacao_da_peca() {
    let (eu, ev) = eixo_do_angulo(37.0);
    let girada = rotacionar(&caixa(720.0, 560.0, 18.0), 0.5, 0.2, 1.1, [3.0, 4.0, 5.0]);
    let g = |v: V3| girar_ponto(v, 0.5, 0.2, 1.1);
    let c = medir_ok(&com_uv(&girada, g(eu), g(ev), 1.0 / 720.0));
    let veio = c.veio.expect("veio");
    assert!(paralelo(veio.direcao, g(eu)));
}

#[test]
fn sem_uv_nao_tem_veio() {
    assert_eq!(medir_ok(&caixa(720.0, 560.0, 18.0)).veio, None);
}

#[test]
fn uv_distorcido_nao_tem_veio() {
    let (eu, ev) = eixo_do_angulo(0.0);
    let (eu2, ev2) = eixo_do_angulo(90.0);
    let mut malha = com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0);
    // Topo = triângulos 2 e 3. O segundo recebe textura girada 90 graus.
    let girado = com_uv(&malha[3..4], eu2, ev2, 1.0 / 720.0);
    malha[3] = girado[0];
    assert_eq!(medir_ok(&malha).veio, None);
}

#[test]
fn uv_com_faces_de_rotacoes_diferentes_nao_tem_veio() {
    let (eu, ev) = eixo_do_angulo(0.0);
    let (eu2, ev2) = eixo_do_angulo(90.0);
    let mut malha = com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0);
    // Base (triângulos 0 e 1) com textura girada em relação ao topo.
    let base = com_uv(&malha[..2], eu2, ev2, 1.0 / 720.0);
    malha[..2].copy_from_slice(&base);
    assert_eq!(medir_ok(&malha).veio, None);
}

#[test]
fn veio_dentro_da_tolerancia_angular() {
    let (eu, ev) = eixo_do_angulo(0.0);
    let (eu2, ev2) = eixo_do_angulo(0.3);
    let mut malha = com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0);
    let leve = com_uv(&malha[3..4], eu2, ev2, 1.0 / 720.0);
    malha[3] = leve[0];
    // 0,3 grau < 0,5 grau: concordam.
    let veio = medir_ok(&malha).veio.expect("veio");
    assert!(perto(
        veio.direcao[1].atan2(veio.direcao[0]).to_degrees(),
        0.15,
        0.1
    ));
    // Com tolerância menor, passam a discordar.
    let apertada = Tolerancias {
        veio_graus: 0.1,
        ..tol()
    };
    assert_eq!(medir(&malha, &apertada).expect("candidata").veio, None);
}

#[test]
fn v_invertido_nao_muda_o_veio() {
    let (eu, ev) = eixo_do_angulo(37.0);
    let normal = medir_ok(&com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0));
    let mut malha = com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0);
    for t in &mut malha {
        if let Some(uvs) = &mut t.uvs {
            for uv in uvs.iter_mut() {
                uv[1] = 1.0 - uv[1];
            }
        }
    }
    let invertido = medir_ok(&malha);
    let (a, b) = (normal.veio.expect("a"), invertido.veio.expect("b"));
    assert!(paralelo(a.direcao, b.direcao));
    assert_eq!(a.direcao, b.direcao);
}

#[test]
fn uv_degenerado_e_ignorado() {
    // Todos os UVs iguais: sem veio, mas ainda candidata.
    let malha: Vec<Triangulo> = caixa(720.0, 560.0, 18.0)
        .into_iter()
        .map(|t| Triangulo {
            uvs: Some([[0.5, 0.5]; 3]),
            ..t
        })
        .collect();
    assert_eq!(medir_ok(&malha).veio, None);
}

#[test]
fn veio_com_sentido_invertido_e_espelhado() {
    let (eu, ev) = eixo_do_angulo(37.0);
    let malha = com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 1.0 / 720.0);
    let a = medir_ok(&malha).veio.expect("a");
    let b = medir_ok(&inverter_sentido(&malha)).veio.expect("b");
    assert!(paralelo(a.direcao, b.direcao));
}

// ---------------------------------------------------------------------------
// transformar
// ---------------------------------------------------------------------------

fn identidade() -> [f64; 16] {
    let mut m = [0.0; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}

#[test]
fn transformar_identidade_preserva_tudo() {
    let (eu, ev) = eixo_do_angulo(10.0);
    let malha = com_material(&com_uv(&caixa(720.0, 560.0, 18.0), eu, ev, 0.01), |i| {
        Some(i % 3)
    });
    assert_eq!(transformar(&malha, &identidade(), 1.0), malha);
}

#[test]
fn transformar_translada_e_nao_mexe_em_uv_e_material() {
    let (eu, ev) = eixo_do_angulo(10.0);
    let malha = com_material(&com_uv(&caixa(10.0, 20.0, 30.0), eu, ev, 0.01), Some);
    let mut m = identidade();
    m[12] = 100.0;
    m[13] = -50.0;
    m[14] = 7.0;
    let r = transformar(&malha, &m, 1.0);
    for (a, b) in malha.iter().zip(&r) {
        assert_eq!(a.uvs, b.uvs);
        assert_eq!(a.material, b.material);
        for k in 0..3 {
            assert!(perto(b.posicoes[k][0], a.posicoes[k][0] + 100.0, 1e-12));
            assert!(perto(b.posicoes[k][1], a.posicoes[k][1] - 50.0, 1e-12));
            assert!(perto(b.posicoes[k][2], a.posicoes[k][2] + 7.0, 1e-12));
        }
    }
}

#[test]
fn transformar_usa_ordem_coluna_maior() {
    // Rotação de 90 graus em torno de z: x -> y. Em coluna-maior, a primeira coluna
    // (m[0..4]) é a imagem do eixo x.
    let mut m = identidade();
    m[0] = 0.0;
    m[1] = 1.0;
    m[4] = -1.0;
    m[5] = 0.0;
    let r = transformar(
        &[tri([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0])],
        &m,
        1.0,
    );
    let p = r[0].posicoes;
    for (obtido, esperado) in p
        .iter()
        .flatten()
        .zip([0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0])
    {
        assert!(perto(*obtido, esperado, 1e-12), "{p:?}");
    }
}

#[test]
fn metros_para_milimetros() {
    let malha = caixa(0.72, 0.56, 0.018);
    let mm = transformar(&malha, &identidade(), 1000.0);
    let c = medir_ok(&mm);
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-9);
    assert!(c.retangular && c.espessura_constante);
    // Sem converter, 0,018 está abaixo da tolerância linear: a única direção que
    // serviria é a de um prisma de "espessura" 0,56 e largura 0,018, que a sanidade
    // da espessura recusa. Medida sem sentido nunca é aceita.
    assert_eq!(medir(&malha, &tol()), None);
}

#[test]
fn escala_nao_uniforme_muda_as_medidas() {
    let malha = caixa(720.0, 560.0, 18.0);
    let mut m = identidade();
    m[5] = 2.0; // estica y: 560 -> 1120
    let c = medir_ok(&transformar(&malha, &m, 1.0));
    afirmar_medidas(&c, 1120.0, 720.0, 18.0, 1e-9);
    assert!(paralelo(c.eixo_comprimento, [0.0, 1.0, 0.0]));
    // Esticar a espessura também vale.
    let mut m = identidade();
    m[10] = 3.0;
    let c = medir_ok(&transformar(&malha, &m, 1.0));
    afirmar_medidas(&c, 720.0, 560.0, 54.0, 1e-9);
}

#[test]
fn espelho_por_matriz_da_o_mesmo_resultado() {
    let malha = rotacionar(&caixa(720.0, 560.0, 18.0), 0.2, 0.4, 0.6, [1.0, 2.0, 3.0]);
    let original = medir_ok(&malha);
    let mut m = identidade();
    m[0] = -1.0; // determinante negativo
    let espelhada = transformar(&malha, &m, 1.0);
    let c = medir_ok(&espelhada);
    afirmar_medidas(&c, 720.0, 560.0, 18.0, 1e-6);
    assert!(c.retangular && c.espessura_constante);
    for i in 0..3 {
        // O centro é espelhado em x.
        let esperado = if i == 0 {
            -original.centro[0]
        } else {
            original.centro[i]
        };
        assert!(perto(c.centro[i], esperado, 1e-6));
    }
    // E o mesmo com sentido corrigido à mão.
    let corrigida = inverter_sentido(&espelhada);
    assert!(quase_igual(&c, &medir_ok(&corrigida), 1e-9));
}

#[test]
fn cisalhamento_que_entorta_a_caixa_nao_e_candidata() {
    let malha = caixa(720.0, 560.0, 18.0);
    // Inclina o eixo da espessura nas duas direções do plano: as laterais deixam de
    // ser perpendiculares às faces grandes e a caixa não é prisma em direção alguma.
    let mut m = identidade();
    m[8] = 0.3; // x' = x + 0,3 z
    m[9] = 0.2; // y' = y + 0,2 z
    assert_eq!(medir(&transformar(&malha, &m, 1.0), &tol()), None);
}

#[test]
fn cisalhamento_em_um_so_eixo_nao_vira_prisma_em_outra_direcao() {
    // x' = x + 0,3 z mantém a caixa como prisma ao longo de y (perfil em paralelogramo
    // no plano xz), mas com espessura 560 e largura 18: não é chapa. Antes devolvia
    // uma "chapa" de espessura 560; erro silencioso é pior que None.
    let malha = caixa(720.0, 560.0, 18.0);
    let mut m = identidade();
    m[8] = 0.3;
    assert_eq!(medir(&transformar(&malha, &m, 1.0), &tol()), None);
}

#[test]
fn cisalhamento_no_plano_da_face_vira_paralelogramo() {
    let malha = caixa(720.0, 560.0, 18.0);
    let mut m = identidade();
    m[4] = 0.3; // x' = x + 0,3 y: continua sendo uma chapa, mas já não é retângulo
    let c = medir_ok(&transformar(&malha, &m, 1.0));
    assert!(!c.retangular);
    assert!(c.espessura_constante);
    assert!(perto(c.espessura_mm, 18.0, 1e-9));
}

#[test]
fn uv_sem_veio_nao_deduz_veio() {
    let mut malha = caixa(720.0, 560.0, 18.0);
    for t in &mut malha {
        t.uvs = Some(t.posicoes.map(|p| [p[0] / 720.0, p[1] / 560.0]));
        t.uv_para_veio = false;
    }
    let c = medir_ok(&malha);
    assert_eq!(
        c.veio, None,
        "UV marcado como uv_para_veio = false não deduz veio"
    );
}
