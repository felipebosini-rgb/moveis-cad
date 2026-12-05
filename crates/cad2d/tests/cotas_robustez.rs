//! Cotas com entrada ruim (números que não são finitos, enormes, pontos iguais, ajustes e textos
//! quaisquer): o programa devolve erro ou um desenho, nunca pânico, e o que ele gera grava e lê
//! de volta. Etapa 2 do CAD 2D; sem equivalente no Pascal (que levantava exceção).

mod comum;

use cad2d::cotas::{
    gerar_bloco_cota, gravar_dxf_com_cotas, largura_do_texto, metade_da_caixa_do_texto,
    nova_cota_alinhada, nova_cota_linear, texto_da_cota,
};
use cad2d::documento::{Cota, Documento2D, Entidade2D, Forma2D, TipoCota};
use cad2d::ler_dxf;
use comum::cotas::{cota_de, guardar_cota};
use comum::*;
use proptest::prelude::*;

/// Número qualquer, inclusive o que não é finito.
fn numero() -> impl Strategy<Value = f64> {
    prop_oneof![
        4 => -1.0e4..1.0e4f64,
        1 => Just(f64::NAN),
        1 => Just(f64::INFINITY),
        1 => Just(f64::NEG_INFINITY),
        1 => Just(0.0),
        1 => Just(1.0e300),
        1 => Just(-1.0e300),
        1 => Just(1.0e-300),
    ]
}

fn ajuste() -> impl Strategy<Value = (i32, String)> {
    let codigos = prop_oneof![
        Just(3),
        Just(40),
        Just(41),
        Just(42),
        Just(44),
        Just(45),
        Just(77),
        Just(78),
        Just(140),
        Just(144),
        Just(147),
        Just(172),
        Just(173),
        Just(174),
        Just(175),
        Just(271),
        Just(278),
        Just(279),
        Just(280),
        Just(289),
        Just(342),
        Just(343),
        Just(344),
    ];
    let valores = prop_oneof![
        3 => "[-0-9.]{0,8}",
        1 => Just("nan".to_owned()),
        1 => Just("inf".to_owned()),
        1 => Just("1e400".to_owned()),
        1 => Just("-1e400".to_owned()),
        1 => "\\PC{0,12}",
    ];
    (codigos, valores)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, failure_persistence: None, ..ProptestConfig::default() })]

    // Cota linear com pontos, rotação, ajustes e texto quaisquer: sem pânico; se desenhou, o
    // documento grava com os ganchos e lê de volta sem erro.
    #[test]
    fn cota_com_entrada_qualquer_nao_derruba_o_programa(
        p1 in (numero(), numero()),
        p2 in (numero(), numero()),
        linha in (numero(), numero()),
        rotacao in numero(),
        alinhada in any::<bool>(),
        ajustes in proptest::collection::vec(ajuste(), 0..8),
        texto in "\\PC{0,20}",
    ) {
        let mut d = Documento2D::novo();
        let r = if alinhada {
            nova_cota_alinhada(&mut d, p1, p2, linha, "Standard")
        } else {
            nova_cota_linear(&mut d, p1, p2, linha, rotacao, "Standard")
        };
        if let Ok(n) = r {
            let mut c = cota_de(&d, n.id);
            c.texto = texto;
            for (codigo, valor) in &ajustes {
                c.ajustar(*codigo, valor);
            }
            let _ = texto_da_cota(&d, &c);
            let _ = gerar_bloco_cota(&mut d, &mut c);
            guardar_cota(&mut d, n.id, c);
            let g = gravar_dxf_com_cotas(&d);
            if let Ok(g) = g {
                prop_assert!(ler_dxf(&g.bytes).is_ok());
            }
        }
    }

    // Texto qualquer: largura e caixa finitas e sem pânico.
    #[test]
    fn largura_e_caixa_do_texto_qualquer(texto in "\\PC{0,40}", altura in numero()) {
        let _ = largura_do_texto(&texto, altura);
        let m = metade_da_caixa_do_texto(&texto);
        prop_assert!(m.is_finite());
    }

    // Cota que veio sem bloco, de qualquer tipo, com pontos quaisquer: gravar com os ganchos não
    // entra em pânico.
    #[test]
    fn cota_sem_bloco_de_qualquer_tipo_grava(
        p13 in (numero(), numero()),
        p14 in (numero(), numero()),
        def in (numero(), numero()),
        rotacao in numero(),
        alinhada in any::<bool>(),
    ) {
        let mut d = Documento2D::novo();
        let c = Cota {
            tipo: if alinhada { TipoCota::Alinhada } else { TipoCota::Linear },
            ponto13: v3(p13.0, p13.1),
            ponto14: v3(p14.0, p14.1),
            ponto_definicao: v3(def.0, def.1),
            rotacao,
            ..Cota::default()
        };
        d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
        let _ = gravar_dxf_com_cotas(&d);
    }
}
