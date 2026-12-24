//! A conta pura do desenho no modo de edição do modelo livre (2B): quais coordenadas um ponto leva e, depois, em que
//! plano um retângulo ou um círculo cai. Nada de janela nem de projeto: só vetores em metros do sistema do objeto.
//!
//! **Pontos (B2).** Ponto de vértice ou de origem capturado entra bit a bit. Os demais: cada coordenada a menos de
//! 1e-9 m de um micrômetro inteiro vai para ele (tira o ruído da conta, sem sair do plano da face). Quando o ponto
//! anda só num eixo a partir do início (trava ou captura de eixo), as outras coordenadas ficam iguais às do início.

use modelo_livre::DVec3;

use crate::inferencia::{Captura, TipoCaptura};

/// Um micrômetro, em metros: a grade dos pontos digitados e capturados.
const MICROMETRO_M: f64 = 1e-6;

/// Quanto uma coordenada pode ficar de um micrômetro inteiro e ainda ser levada a ele (m).
const TOLERANCIA_MICROMETRO_M: f64 = 1e-9;

/// Quanto as outras coordenadas podem diferir do início e o ponto ainda ser tido como sobre o eixo (m).
const TOLERANCIA_EIXO_M: f64 = 1e-9;

/// Cada coordenada a menos de `TOLERANCIA_MICROMETRO_M` de um micrômetro inteiro vai para ele. Mais que isso não se
/// arredonda: o ponto sairia do plano da face.
pub fn arredondar_se_proximo(p: DVec3) -> DVec3 {
    let um = |x: f64| {
        let inteiro = (x / MICROMETRO_M).round() * MICROMETRO_M;
        if (x - inteiro).abs() < TOLERANCIA_MICROMETRO_M {
            inteiro
        } else {
            x
        }
    };
    DVec3::new(um(p.x), um(p.y), um(p.z))
}

/// Se `ponto` anda só num eixo a partir de `inicio` (as outras coordenadas iguais, a menos de 1e-9 m), as outras
/// coordenadas saem exatamente iguais às de `inicio`. Caso contrário, `ponto` não muda.
pub fn alinhar_ao_eixo(inicio: DVec3, ponto: DVec3) -> DVec3 {
    let d = [
        (ponto.x - inicio.x).abs(),
        (ponto.y - inicio.y).abs(),
        (ponto.z - inicio.z).abs(),
    ];
    let maior = (0..3).max_by(|&i, &j| d[i].total_cmp(&d[j])).unwrap_or(0);
    let outras_iguais = (0..3)
        .filter(|&i| i != maior)
        .all(|i| d[i] < TOLERANCIA_EIXO_M);
    if !outras_iguais {
        return ponto;
    }
    let mut q = ponto.to_array();
    let base = inicio.to_array();
    for i in 0..3 {
        if i != maior {
            q[i] = base[i];
        }
    }
    DVec3::from_array(q)
}

/// O ponto (metros do objeto) que um clique ou uma medida dá. `inicio` é o ponto anterior do mesmo trecho (`None` para
/// o primeiro ponto). Ponto de vértice, de origem ou de guia não é arredondado nem alinhado: sai como está (arredondar
/// tiraria o ponto da guia).
pub fn ponto_do_desenho(inicio: Option<DVec3>, captura: &Captura) -> DVec3 {
    if matches!(
        captura.tipo,
        TipoCaptura::Ponta | TipoCaptura::Origem | TipoCaptura::PontoGuia | TipoCaptura::Guia
    ) {
        return captura.ponto_objeto;
    }
    let p = arredondar_se_proximo(captura.ponto_objeto);
    match inicio {
        Some(i) => alinhar_ao_eixo(i, p),
        None => p,
    }
}

/// A direção unitária de um vetor (no sistema do objeto) para a medida digitada (B2): sobre um eixo do objeto, sai o
/// eixo exato, com sinal (as outras coordenadas são zero, sem ruído de ponto flutuante); senão, o vetor normalizado.
/// `None` se o vetor é nulo.
pub fn direcao_da_medida(v: DVec3) -> Option<DVec3> {
    if v.length() < 1e-300 {
        return None;
    }
    let unitario = v.normalize();
    Some(match eixo_do_objeto(unitario) {
        Some((i, sinal)) => EIXOS_DO_OBJETO[i] * sinal,
        None => unitario,
    })
}

/// Ângulo (em radianos) abaixo do qual a câmera olha "quase de lado" para o plano XY do objeto: o plano passa a ser um
/// vertical, mais de frente. 10 graus.
const LIMITE_DE_LADO: f64 = 10.0 * std::f64::consts::PI / 180.0;

/// Quanto um vetor pode errar de um eixo do objeto e ainda ser tido como o eixo (1e-6, em módulo).
const TOLERANCIA_DE_EIXO: f64 = 1e-6;

/// Os três eixos do objeto, no sistema do objeto.
pub const EIXOS_DO_OBJETO: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

/// Se `n` (unitário, no sistema do objeto) é um eixo do objeto, com sinal: `(índice, +1.0 ou -1.0)`. A tolerância é de
/// 1e-6 no vetor.
pub fn eixo_do_objeto(n: DVec3) -> Option<(usize, f64)> {
    for (i, e) in EIXOS_DO_OBJETO.iter().enumerate() {
        for sinal in [1.0, -1.0] {
            if (n - *e * sinal).length() < TOLERANCIA_DE_EIXO {
                return Some((i, sinal));
            }
        }
    }
    None
}

/// A normal do plano de um desenho, no sistema do objeto (B4, na ordem): a trava de eixo, se há; senão a face sob o
/// cursor no primeiro clique (`normal_da_face`); senão o plano XY do objeto, ou, se a câmera olha quase de lado para
/// ele, o plano vertical (XZ ou YZ) mais de frente. `vista` é a direção do plano até o olho.
pub fn normal_do_plano(trava: Option<usize>, normal_da_face: Option<DVec3>, vista: DVec3) -> DVec3 {
    if let Some(i) = trava {
        return EIXOS_DO_OBJETO[i];
    }
    if let Some(n) = normal_da_face {
        return n;
    }
    let z = DVec3::Z;
    let vista = vista.normalize_or_zero();
    if vista.dot(z).abs() >= LIMITE_DE_LADO.sin() {
        return z;
    }
    // Vertical: XZ (normal Y) ou YZ (normal X), o que a câmera vê de mais frente.
    if vista.dot(DVec3::Y).abs() >= vista.dot(DVec3::X).abs() {
        DVec3::Y
    } else {
        DVec3::X
    }
}

/// Os dois lados de um retângulo num plano de normal `n`, em ordem (`u` primeiro, `v` depois). Se `n` é um eixo do
/// objeto, são os outros dois eixos dele, na ordem X, Y, Z. Senão, `u` é a horizontal do plano (perpendicular ao
/// "para cima" `subida`, no sistema do objeto) e `v` é a perpendicular a ela no plano. Os dois são unitários e
/// `u × v` dá `n` ou `-n`: quem monta os cantos ajusta o sentido.
pub fn lados_do_plano(n: DVec3, subida: DVec3) -> (DVec3, DVec3) {
    if let Some((i, _)) = eixo_do_objeto(n) {
        let outros: Vec<usize> = (0..3).filter(|&k| k != i).collect();
        return (EIXOS_DO_OBJETO[outros[0]], EIXOS_DO_OBJETO[outros[1]]);
    }
    let horizontal = subida.cross(n);
    let u = if horizontal.length() > 1e-9 {
        horizontal.normalize()
    } else {
        // Plano quase horizontal (a normal é a "subida"): a horizontal some, e o eixo X do objeto tomado no plano serve.
        (DVec3::X - n * DVec3::X.dot(n)).normalize()
    };
    let v = n.cross(u).normalize();
    (u, v)
}

/// Os quatro cantos de um retângulo de `origem` com lados `a` ao longo de `u` e `b` ao longo de `v`, no sentido em que
/// `u × v` aponta para `desejada` (a normal que a face deve ter). Quatro pontos em ordem de contorno.
pub fn cantos_do_retangulo(
    origem: DVec3,
    u: DVec3,
    v: DVec3,
    a: f64,
    b: f64,
    desejada: DVec3,
) -> [DVec3; 4] {
    let p0 = origem;
    let p1 = origem + u * a;
    let p2 = origem + u * a + v * b;
    let p3 = origem + v * b;
    if u.cross(v).dot(desejada) < 0.0 {
        [p0, p3, p2, p1]
    } else {
        [p0, p1, p2, p3]
    }
}

/// A normal que a face deve ter (B4): a da face sob o cursor, se o plano veio de uma face; para cima, se o plano é
/// horizontal e solto; senão, a que aponta para a câmera. `n` é a normal do plano; `subida` é "para cima" no objeto.
pub fn normal_desejada(n: DVec3, da_face: Option<DVec3>, subida: DVec3, vista: DVec3) -> DVec3 {
    if let Some(nf) = da_face {
        return nf;
    }
    if n.dot(subida).abs() > 1.0 - TOLERANCIA_DE_EIXO {
        return subida;
    }
    if n.dot(vista) >= 0.0 { n } else { -n }
}

/// O ponto onde o raio (`origem`, `direcao` unitária) corta o plano (`origem_do_plano`, `normal`), a até `alcance`
/// metros da origem do raio. `None` se o raio é paralelo, o plano fica atrás da câmera, ou o corte está longe demais.
pub fn intersecao_raio_plano(
    origem: DVec3,
    direcao: DVec3,
    origem_do_plano: DVec3,
    normal: DVec3,
    alcance: f64,
) -> Option<DVec3> {
    let den = direcao.dot(normal);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = (origem_do_plano - origem).dot(normal) / den;
    if !t.is_finite() || t <= 0.0 || t > alcance {
        return None;
    }
    Some(origem + direcao * t)
}

/// `p` levado ao plano (`origem_do_plano`, `normal`) na perpendicular. Um ponto que já está no plano não muda.
pub fn projetar_no_plano(p: DVec3, origem_do_plano: DVec3, normal: DVec3) -> DVec3 {
    let d = (p - origem_do_plano).dot(normal);
    if d == 0.0 { p } else { p - normal * d }
}

/// Quanto um ponto pode ficar fora de um plano, ou de uma face, e ainda estar nele (1e-3 mm, em metros).
pub const TOLERANCIA_DO_PLANO_M: f64 = 1e-6;

/// A distância de `p` ao triângulo `t` (metros): o ponto mais perto do triângulo, dentro dele ou na borda.
pub fn distancia_ao_triangulo(p: DVec3, t: &[DVec3; 3]) -> f64 {
    (p - ponto_mais_perto_no_triangulo(p, t[0], t[1], t[2])).length()
}

/// O ponto do triângulo (`a`, `b`, `c`) mais perto de `p` (Ericson, "Real-Time Collision Detection", 5.1.5).
fn ponto_mais_perto_no_triangulo(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let soma = va + vb + vc;
    if soma.abs() < 1e-300 {
        // Triângulo sem área: o mais perto é um dos cantos.
        return [a, b, c]
            .into_iter()
            .min_by(|x, y| (p - *x).length().total_cmp(&(p - *y).length()))
            .unwrap_or(a);
    }
    let denom = 1.0 / soma;
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// `true` se `p` está numa face dada pelos seus triângulos (dentro ou na borda, com `TOLERANCIA_DO_PLANO_M`). Os
/// furos já são tirados dos triângulos, então um ponto dentro de um furo não conta.
pub fn esta_na_face(triangulos: &[[DVec3; 3]], p: DVec3) -> bool {
    triangulos
        .iter()
        .any(|t| distancia_ao_triangulo(p, t) <= TOLERANCIA_DO_PLANO_M)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::inferencia::AlvoDaCaptura;

    fn captura(tipo: TipoCaptura, p: DVec3) -> Captura {
        Captura {
            ponto: [0.0; 3],
            ponto_objeto: p,
            tipo,
            alvo: AlvoDaCaptura::Nenhum,
            distancia_px: 0.0,
            projetada: false,
        }
    }

    #[test]
    fn ruido_de_um_nanometro_vai_para_o_micrometro_e_o_resto_fica() {
        // 1,2 mm com ruído de 1e-12 m: vai para o micrômetro (1,2e-3 m exatamente, na grade).
        let quase = DVec3::new(1.2e-3 + 1e-12, 0.5, -3e-6 - 2e-10);
        let p = arredondar_se_proximo(quase);
        assert_eq!(p.x, (1.2e-3 / MICROMETRO_M).round() * MICROMETRO_M);
        assert!((p.y - 0.5).abs() < 1e-15, "0,5 m já está na grade");
        assert!((p.z - (-3e-6)).abs() < 1e-15);
        // A 0,4 µm de um micrômetro (acima de 1e-9 m): não se arredonda.
        let longe = DVec3::new(0.4e-6, 0.0, 0.0);
        assert_eq!(arredondar_se_proximo(longe).x, 0.4e-6);
    }

    #[test]
    fn ponto_que_anda_so_num_eixo_tem_as_outras_coordenadas_iguais_ao_inicio() {
        let inicio = DVec3::new(0.1, 0.2, 0.3);
        // Ruído de ponto flutuante nas outras coordenadas: sai exato.
        let ponto = DVec3::new(0.7 + 1e-16, 0.2 - 2e-16, 0.3 + 3e-16);
        let q = alinhar_ao_eixo(inicio, ponto);
        assert!((q.x - 0.7).abs() < 1e-15, "o eixo fica como foi medido");
        assert_eq!(
            (q.y, q.z),
            (0.2, 0.3),
            "as outras coordenadas são as do início, bit a bit"
        );
    }

    #[test]
    fn ponto_diagonal_nao_e_alinhado() {
        let inicio = DVec3::new(0.0, 0.0, 0.0);
        let ponto = DVec3::new(0.5, 0.5, 0.0);
        assert_eq!(alinhar_ao_eixo(inicio, ponto), ponto);
    }

    #[test]
    fn vertice_entra_bit_a_bit_e_origem_tambem() {
        let p = DVec3::new(0.1 + 1e-12, 0.3, 0.0);
        assert_eq!(
            ponto_do_desenho(None, &captura(TipoCaptura::Ponta, p)).to_array(),
            p.to_array(),
            "vértice não é arredondado"
        );
        assert_eq!(
            ponto_do_desenho(None, &captura(TipoCaptura::Origem, p)).to_array(),
            p.to_array()
        );
    }

    #[test]
    fn ponto_de_guia_sai_bit_a_bit_sem_arredondar() {
        // Um ponto de guia a 0,4 nm de um micrômetro: arredondar mudaria o ponto da guia (o teste pega isso bit a bit).
        let p = DVec3::new(0.3000000004, 0.1000000004, 0.72);
        assert_eq!(
            ponto_do_desenho(None, &captura(TipoCaptura::PontoGuia, p)).to_array(),
            p.to_array(),
            "ponto-guia não é arredondado"
        );
        assert_eq!(
            ponto_do_desenho(None, &captura(TipoCaptura::Guia, p)).to_array(),
            p.to_array(),
            "linha-guia não é arredondada"
        );
    }

    #[test]
    fn captura_de_aresta_ou_face_passa_pelo_micrometro_e_pelo_eixo() {
        let inicio = DVec3::new(0.25, 0.0, 0.0);
        let bruto = DVec3::new(0.9 + 1e-13, 1e-13, -1e-13);
        let p = ponto_do_desenho(Some(inicio), &captura(TipoCaptura::Aresta, bruto));
        assert!((p.x - 0.9).abs() < 1e-15, "{p:?}");
        assert_eq!(
            (p.y, p.z),
            (0.0, 0.0),
            "o eixo: as outras coordenadas são as do início"
        );
    }

    #[test]
    fn direcao_da_medida_sobre_eixo_sai_exata_com_ruido_de_ponto_flutuante() {
        // Um vetor quase no eixo X (ruído de 1e-17 nos outros eixos): a direção é o eixo exato, bit a bit.
        let d = direcao_da_medida(DVec3::new(0.3, 1e-17, -2e-17)).expect("direção");
        assert_eq!(d.to_array(), [1.0, 0.0, 0.0]);
        // Sentido negativo, também exato.
        let d = direcao_da_medida(DVec3::new(0.0, -0.4, 1e-18)).expect("direção");
        assert_eq!(d.to_array(), [0.0, -1.0, 0.0]);
        // Diagonal: não é eixo, sai normalizada.
        let d = direcao_da_medida(DVec3::new(1.0, 1.0, 0.0)).expect("direção");
        assert!((d.length() - 1.0).abs() < 1e-15);
        assert_eq!(d.z, 0.0);
        assert_eq!(direcao_da_medida(DVec3::ZERO), None);
    }

    #[test]
    fn eixo_do_objeto_com_sinal_e_so_com_tolerancia() {
        assert_eq!(eixo_do_objeto(DVec3::Z), Some((2, 1.0)));
        assert_eq!(eixo_do_objeto(-DVec3::Y), Some((1, -1.0)));
        assert_eq!(eixo_do_objeto(DVec3::new(1.0, 1.0, 0.0).normalize()), None);
    }

    #[test]
    fn normal_do_plano_segue_trava_face_e_a_vista() {
        let de_cima = DVec3::new(0.05, 0.02, 0.998);
        assert_eq!(
            normal_do_plano(Some(0), None, de_cima),
            DVec3::X,
            "a trava manda"
        );
        let face = DVec3::new(0.6, 0.8, 0.0);
        assert_eq!(
            normal_do_plano(None, Some(face), de_cima),
            face,
            "a face vem depois da trava"
        );
        assert_eq!(
            normal_do_plano(None, None, de_cima),
            DVec3::Z,
            "visto de cima: XY"
        );
        // Quase de lado (menos de 10 graus com o XY): o vertical mais de frente.
        assert_eq!(
            normal_do_plano(None, None, DVec3::new(0.05, 0.99, 0.0)),
            DVec3::Y
        );
        assert_eq!(
            normal_do_plano(None, None, DVec3::new(0.99, 0.05, 0.0)),
            DVec3::X
        );
    }

    #[test]
    fn regra_dos_10_graus_na_fronteira_e_o_alcance_de_100_metros() {
        // Fronteira da regra dos 10 graus: 9,9 graus com o XY é "quase de lado" (vertical), 10,1 graus já é o plano Z.
        let de_lado = |graus: f64| {
            let a = graus.to_radians();
            DVec3::new(a.cos(), 0.0, a.sin())
        };
        assert_eq!(normal_do_plano(None, None, de_lado(9.9)), DVec3::X);
        assert_eq!(normal_do_plano(None, None, de_lado(10.1)), DVec3::Z);

        // Alcance: o corte a 99,9 m existe; a 100,1 m não existe.
        let (origem, direcao, normal) = (DVec3::ZERO, DVec3::X, DVec3::X);
        assert!(
            intersecao_raio_plano(origem, direcao, DVec3::new(99.9, 0.0, 0.0), normal, 100.0)
                .is_some()
        );
        assert!(
            intersecao_raio_plano(origem, direcao, DVec3::new(100.1, 0.0, 0.0), normal, 100.0)
                .is_none()
        );
    }

    #[test]
    fn lados_do_retangulo_na_ordem_dos_eixos_e_horizontal_no_plano_inclinado() {
        assert_eq!(lados_do_plano(DVec3::Z, DVec3::Z), (DVec3::X, DVec3::Y));
        assert_eq!(lados_do_plano(DVec3::X, DVec3::Z), (DVec3::Y, DVec3::Z));
        assert_eq!(lados_do_plano(DVec3::Y, DVec3::Z), (DVec3::X, DVec3::Z));
        let n = DVec3::new(1.0, 0.0, 1.0).normalize();
        let (u, v) = lados_do_plano(n, DVec3::Z);
        assert!(
            (u - DVec3::Y).length() < 1e-12,
            "a horizontal do plano é Y: {u:?}"
        );
        assert!(v.dot(n).abs() < 1e-12 && u.dot(n).abs() < 1e-12);
        assert!((u.cross(v) - n).length() < 1e-12);
    }

    #[test]
    fn cantos_saem_no_sentido_da_normal_pedida() {
        let (u, v) = (DVec3::X, DVec3::Y);
        let a = 0.6;
        let b = 0.4;
        let p = cantos_do_retangulo(DVec3::ZERO, u, v, a, b, DVec3::Z);
        assert_eq!(p[1], DVec3::new(0.6, 0.0, 0.0));
        assert_eq!(p[2], DVec3::new(0.6, 0.4, 0.0));
        assert_eq!(p[3], DVec3::new(0.0, 0.4, 0.0));
        // Sentido oposto: a mesma figura, percorrida ao contrário (a normal vira -Z).
        let q = cantos_do_retangulo(DVec3::ZERO, u, v, a, b, -DVec3::Z);
        assert_eq!(q[1], DVec3::new(0.0, 0.4, 0.0));
        assert_eq!(q[3], DVec3::new(0.6, 0.0, 0.0));
    }

    #[test]
    fn normal_da_face_segue_a_face_ou_sobe_ou_olha_a_camera() {
        let face = DVec3::new(0.0, -1.0, 0.0);
        assert_eq!(
            normal_desejada(DVec3::X, Some(face), DVec3::Z, DVec3::X),
            face
        );
        assert_eq!(
            normal_desejada(DVec3::Z, None, DVec3::Z, -DVec3::Z),
            DVec3::Z,
            "horizontal solta: para cima"
        );
        assert_eq!(
            normal_desejada(-DVec3::Z, None, DVec3::Z, -DVec3::Z),
            DVec3::Z,
            "de baixo também sobe"
        );
        assert_eq!(
            normal_desejada(DVec3::X, None, DVec3::Z, DVec3::X),
            DVec3::X
        );
        assert_eq!(
            normal_desejada(DVec3::X, None, DVec3::Z, -DVec3::X),
            -DVec3::X
        );
    }

    #[test]
    fn raio_corta_o_plano_so_na_frente_e_ate_100_m() {
        let z0 = DVec3::ZERO;
        let z = DVec3::Z;
        let p = intersecao_raio_plano(DVec3::new(0.0, 0.0, 1.0), -DVec3::Z, z0, z, 100.0);
        assert_eq!(p, Some(DVec3::ZERO));
        assert_eq!(
            intersecao_raio_plano(DVec3::new(0.0, 0.0, 1.0), DVec3::Z, z0, z, 100.0),
            None,
            "atrás"
        );
        assert_eq!(
            intersecao_raio_plano(DVec3::new(0.0, 0.0, 1.0), DVec3::X, z0, z, 100.0),
            None,
            "paralelo"
        );
        assert_eq!(
            intersecao_raio_plano(DVec3::new(0.0, 0.0, 200.0), -DVec3::Z, z0, z, 100.0),
            None,
            "longe"
        );
    }

    #[test]
    fn projetar_tira_a_componente_da_normal() {
        assert_eq!(
            projetar_no_plano(DVec3::new(1.0, 2.0, 3.0), DVec3::ZERO, DVec3::Z),
            DVec3::new(1.0, 2.0, 0.0)
        );
        let no_plano = DVec3::new(0.5, 0.5, 0.0);
        assert_eq!(projetar_no_plano(no_plano, DVec3::ZERO, DVec3::Z), no_plano);
    }
}
