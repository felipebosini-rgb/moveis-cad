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
/// o primeiro ponto). Ponto de vértice ou de origem não é arredondado nem alinhado: sai do núcleo como está.
pub fn ponto_do_desenho(inicio: Option<DVec3>, captura: &Captura) -> DVec3 {
    if matches!(captura.tipo, TipoCaptura::Ponta | TipoCaptura::Origem) {
        return captura.ponto_objeto;
    }
    let p = arredondar_se_proximo(captura.ponto_objeto);
    match inicio {
        Some(i) => alinhar_ao_eixo(i, p),
        None => p,
    }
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
}
