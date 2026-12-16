//! Contorno cortado: a interseção do plano de corte com os triângulos da cena (mm). É a linha que o corte deixa
//! no papel, em destaque. Feito aqui, nosso: o `hidden` do SketchCraft só desenha o que se vê.
//!
//! Tolerância: um vértice a até `TOLERANCIA_MM` do plano está **no** plano. Um triângulo só corta com vértices
//! estritamente dos dois lados. Assim uma peça apoiada no plano (a base de um aéreo no corte de 1500 mm, por
//! exemplo) não vira "cortada", e um vértice no plano com os outros dois do lado retirado não gera traço nulo.

use crate::plano::{Plano, V3};

/// Distância (mm) abaixo da qual um vértice conta como no plano, e um segmento como de comprimento zero.
pub(crate) const TOLERANCIA_MM: f64 = 1e-6;

/// Os segmentos em que o plano corta os triângulos (mm). Um triângulo com vértices estritamente dos dois lados
/// dá um segmento (um ponto por vértice no plano e um por aresta que cruza). Os que não cortam não dão nada, e
/// os de comprimento menor que `TOLERANCIA_MM` são descartados.
pub fn segmentos_do_corte(triangulos: &[[V3; 3]], plano: &Plano) -> Vec<(V3, V3)> {
    let mut saida = Vec::new();
    for tri in triangulos {
        let d = tri.map(|p| plano.distancia(p));
        let lado: [i8; 3] = d.map(|x| {
            if x > TOLERANCIA_MM {
                1
            } else if x < -TOLERANCIA_MM {
                -1
            } else {
                0
            }
        });
        // Sem vértice estritamente dos dois lados, o triângulo não corta (encosta ou fica inteiro de um lado).
        if !(lado.contains(&1) && lado.contains(&-1)) {
            continue;
        }
        // Com um vértice de cada lado, sai exatamente 2 pontos: um por vértice no plano e um por aresta que
        // liga um vértice de cada lado estrito.
        let mut pontos: Vec<V3> = Vec::with_capacity(2);
        for a in 0..3 {
            let b = (a + 1) % 3;
            if lado[a] == 0 {
                pontos.push(tri[a]);
            }
            if lado[a] * lado[b] < 0 {
                let f = d[a] / (d[a] - d[b]);
                pontos.push(interpolar(tri[a], tri[b], f));
            }
        }
        let segmento = match pontos[..] {
            [p, q] if distancia_entre(p, q) > TOLERANCIA_MM => Some((p, q)),
            _ => None,
        };
        saida.extend(segmento);
    }
    saida
}

/// O ponto `a + (b - a) * f`.
fn interpolar(a: V3, b: V3, f: f64) -> V3 {
    [
        a[0] + (b[0] - a[0]) * f,
        a[1] + (b[1] - a[1]) * f,
        a[2] + (b[2] - a[2]) * f,
    ]
}

fn distancia_entre(p: V3, q: V3) -> f64 {
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Plano horizontal em z = 1500, com o que fica abaixo (z menor).
    fn corte_1500() -> Plano {
        Plano::horizontal(1500.0).unwrap()
    }

    #[test]
    fn vertice_no_plano_e_os_outros_do_lado_retirado_nao_geram_traco_nulo() {
        let tri = [
            [0.0, 0.0, 1500.0],
            [500.0, 0.0, 2000.0],
            [0.0, 500.0, 2000.0],
        ];
        assert!(segmentos_do_corte(&[tri], &corte_1500()).is_empty());
    }

    #[test]
    fn triangulo_inteiro_no_plano_nao_corta() {
        let tri = [
            [0.0, 0.0, 1500.0],
            [500.0, 0.0, 1500.0],
            [0.0, 500.0, 1500.0],
        ];
        assert!(segmentos_do_corte(&[tri], &corte_1500()).is_empty());
    }

    #[test]
    fn peca_apoiada_no_plano_com_o_resto_do_lado_que_fica_nao_corta() {
        // Dois vértices no plano e um abaixo: o lado que fica encosta no plano, não atravessa.
        let tri = [
            [0.0, 0.0, 1500.0],
            [500.0, 0.0, 1500.0],
            [0.0, 500.0, 1000.0],
        ];
        assert!(segmentos_do_corte(&[tri], &corte_1500()).is_empty());
    }

    #[test]
    fn vertice_no_plano_com_um_de_cada_lado_gera_um_segmento_que_passa_por_ele() {
        // A no plano, B do lado que fica (z 1000), C do lado retirado (z 2000). O corte vai de A até o meio de BC.
        let (a, b, c) = (
            [0.0, 0.0, 1500.0],
            [500.0, 0.0, 1000.0],
            [0.0, 500.0, 2000.0],
        );
        let segs = segmentos_do_corte(&[[a, b, c]], &corte_1500());
        assert_eq!(segs.len(), 1);
        let (p, q) = segs[0];
        let pontos = [p, q];
        assert!(
            pontos.iter().any(|x| distancia_entre(*x, a) < 1e-9),
            "{pontos:?}"
        );
        assert!(
            pontos
                .iter()
                .any(|x| distancia_entre(*x, [250.0, 250.0, 1500.0]) < 1e-9),
            "{pontos:?}"
        );
    }

    #[test]
    fn corte_comum_de_um_triangulo_gera_um_segmento() {
        let (a, b, c) = (
            [0.0, 0.0, 1000.0],
            [500.0, 0.0, 2000.0],
            [0.0, 500.0, 2000.0],
        );
        assert_eq!(segmentos_do_corte(&[[a, b, c]], &corte_1500()).len(), 1);
    }
}
