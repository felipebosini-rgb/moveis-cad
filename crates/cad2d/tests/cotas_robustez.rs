//! Cotas com entrada ruim (números que não são finitos, enormes, pontos iguais, ajustes e textos
//! quaisquer): o programa devolve erro ou um desenho, nunca pânico, e o que ele gera grava e lê
//! de volta (o teste exige que a gravação dê certo: a revisão do PR 32, achado I3, mostrou que a
//! versão anterior deixava passar o erro calada). Etapa 2 do CAD 2D; sem equivalente no Pascal
//! (que levantava exceção).

mod comum;

use cad2d::cotas::{
    ErroCota, atualizar_cotas, gerar_bloco_cota, gravar_dxf_com_cotas, largura_do_texto,
    metade_da_caixa_do_texto, nova_cota_alinhada, nova_cota_linear, redesenhar_bloco_cota,
    texto_da_cota,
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
            // Cota que o programa aceitou: o documento tem de gravar e reler (antes, NaN e
            // infinito entravam e o documento inteiro deixava de gravar).
            let g = gravar_dxf_com_cotas(&d);
            prop_assert!(g.is_ok(), "cota aceita, documento não grava: {:?}", g.err());
            let mut c = cota_de(&d, n.id);
            c.texto = texto;
            for (codigo, valor) in &ajustes {
                c.ajustar(*codigo, valor);
            }
            let _ = texto_da_cota(&d, &c);
            // Redesenhar com ajuste ruim devolve erro (e deixa tudo como estava) ou refaz.
            let _ = gerar_bloco_cota(&mut d, &mut c);
            guardar_cota(&mut d, n.id, c);
            let g = gravar_dxf_com_cotas(&d);
            prop_assert!(g.is_ok(), "depois dos ajustes não grava: {:?}", g.err());
            prop_assert!(ler_dxf(&g.unwrap().bytes).is_ok());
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

// Revisão do PR 32, achado I3 (sonda s07): `nova_cota_*` com NaN ou infinito devolvia `Ok`, a cota
// entrava no modelo e o documento inteiro deixava de gravar em DXF. Agora é erro e o documento
// não muda.
#[test]
fn cota_nova_com_numero_nao_finito_e_recusada() {
    let ruins = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    for ruim in ruins {
        let casos = [
            ((ruim, 0.0), (100.0, 0.0), (50.0, 10.0), 0.0),
            ((0.0, 0.0), (ruim, 0.0), (50.0, 10.0), 0.0),
            ((0.0, 0.0), (100.0, 0.0), (50.0, ruim), 0.0),
            ((0.0, 0.0), (100.0, 0.0), (50.0, 10.0), ruim),
        ];
        for (p1, p2, linha, rotacao) in casos {
            let mut d = Documento2D::novo();
            let blocos = d.blocos.len();
            let linear = nova_cota_linear(&mut d, p1, p2, linha, rotacao, "Standard");
            assert_eq!(
                linear.err(),
                Some(ErroCota::NumeroInvalido),
                "{p1:?} {p2:?}"
            );
            if rotacao.is_finite() {
                // A alinhada não tem rotação.
                let alinhada = nova_cota_alinhada(&mut d, p1, p2, linha, "Standard");
                assert_eq!(
                    alinhada.err(),
                    Some(ErroCota::NumeroInvalido),
                    "{p1:?} {p2:?}"
                );
            }
            assert!(d.modelo.is_empty(), "nenhuma cota entrou");
            assert_eq!(d.blocos.len(), blocos, "nenhum bloco entrou");
            assert!(
                gravar_dxf_com_cotas(&d).is_ok(),
                "o documento continua gravando"
            );
        }
    }
    assert!(ErroCota::NumeroInvalido.to_string().contains("finito"));
}

// A cota que já está no documento com ponto não finito (vinda do JSON de outro programa, por
// exemplo) também não é redesenhada: o erro volta e a cota e o bloco ficam como estavam.
#[test]
fn redesenho_de_cota_com_numero_nao_finito_e_recusado() {
    let mut d = Documento2D::novo();
    let n = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 10.0),
        0.0,
        "Standard",
    )
    .expect("cota");
    let mut c = cota_de(&d, n.id);
    let bloco_antes = d.bloco(&c.nome_bloco).cloned();
    c.ponto14.x = f64::NAN;
    assert_eq!(
        redesenhar_bloco_cota(&mut d, &mut c).err(),
        Some(ErroCota::NumeroInvalido)
    );
    assert_eq!(
        gerar_bloco_cota(&mut d, &mut c).err(),
        Some(ErroCota::NumeroInvalido)
    );
    assert_eq!(d.bloco(&c.nome_bloco).cloned(), bloco_antes);
    assert_eq!(d.blocos.len(), 1, "nenhum bloco novo");
    // Pelo documento: cota com NaN guardada e marcada como desatualizada: `atualizar_cotas` não
    // refaz (e não pára), e o documento grava (a cota sai sem o desenho novo, com aviso).
    let mut c = cota_de(&d, n.id);
    c.ponto14.x = f64::NAN;
    guardar_cota(&mut d, n.id, c);
    let r = atualizar_cotas(&mut d);
    assert_eq!(r.refeitas, 0);
}

// Revisão do PR 32, achado M1 (sonda s05): DIMRND 1e-310 (subnormal) fazia `v / passo` estourar e
// o texto da cota sair "inf". Agora o arredondamento é ignorado.
#[test]
fn dimrnd_minusculo_nao_vira_inf() {
    let mut d = Documento2D::novo();
    let n = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 10.0),
        0.0,
        "Standard",
    )
    .expect("cota");
    for passo in ["1e-310", "5e-324", "1e-300", "1e-200"] {
        let mut c = cota_de(&d, n.id);
        c.ajustar(45, passo);
        assert_eq!(texto_da_cota(&d, &c), "100", "DIMRND {passo}");
    }
    // Um DIMRND normal continua arredondando.
    let mut c = cota_de(&d, n.id);
    c.ajustar(45, "30");
    assert_eq!(texto_da_cota(&d, &c), "90");
}
