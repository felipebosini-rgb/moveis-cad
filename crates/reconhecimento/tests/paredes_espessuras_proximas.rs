//! Regressão do pânico no reconhecer (PR 107a B1): paredes soltas com espessuras muito
//! próximas (140 a 152 mm) não podem derrubar o agrupamento de paredes.
//!
//! Antes, o comparador de pares de `paredes.rs` tratava espessuras a até 2 mm como empate, o
//! que não é transitivo; o `sort_by` do Rust (>= 1.81) pode entrar em pânico com isso.

use modelo::{Camada, Documento2D, Entidade2D, Forma2D, Linha, Propriedades, Vetor3D};
use reconhecimento::{PerfilDeReconhecimento, reconhecer};

fn linha(x1: f64, y1: f64, x2: f64, y2: f64) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x1, y1, 0.0),
            fim: Vetor3D::novo(x2, y2, 0.0),
        }),
        Propriedades {
            camada: "ALVENARIA".to_string(),
            ..Propriedades::default()
        },
    )
}

fn documento() -> Documento2D {
    let mut d = Documento2D {
        unidade: 4,
        ..Documento2D::default()
    };
    for n in ["ALVENARIA", "PORTAS", "TEXTO", "COTAS"] {
        d.camadas.push(Camada::nova(n));
    }
    d
}

#[test]
fn reconhecer_nao_entra_em_panico_com_espessuras_entre_140_e_152_mm() {
    // Gerador pseudoaleatório determinístico (mesma semente em toda execução).
    let mut semente: u64 = 42;
    let mut sorteio = || {
        semente = semente
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((semente >> 11) as f64) / ((1u64 << 53) as f64)
    };
    let perfil = PerfilDeReconhecimento::padrao();
    for n in [50usize, 200, 1000] {
        for _ in 0..5 {
            let mut d = documento();
            for i in 0..n {
                let x0 = (i % 40) as f64 * 10_000.0;
                let y0 = (i / 40) as f64 * 10_000.0;
                let comprimento = 1000.0 + sorteio() * 6000.0;
                let espessura = 140.0 + sorteio() * 12.0;
                d.modelo.push(linha(x0, y0, x0 + comprimento, y0));
                d.modelo
                    .push(linha(x0, y0 + espessura, x0 + comprimento, y0 + espessura));
            }
            // Um pânico aqui derruba o teste: é a asserção.
            let _ = reconhecer(&d, &perfil);
        }
    }
}
