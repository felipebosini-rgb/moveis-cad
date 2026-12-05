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
    // Pelo documento: cota com NaN guardada (pela API de dados, sem passar por `mudar_ponto`, que
    // recusa) e marcada como desatualizada: `atualizar_cotas` não refaz e não pára. Já o documento
    // **não grava**: qualquer entidade com número que não é finito impede a gravação em DXF (a
    // política é anterior ao PR 32, e a revisão da segunda passada, achado N7, pediu que o
    // comentário dissesse isto e que `mudar_ponto` não deixasse o NaN entrar).
    let mut c = cota_de(&d, n.id);
    c.ponto14.x = f64::NAN;
    c.desatualizada = true;
    guardar_cota(&mut d, n.id, c);
    let r = atualizar_cotas(&mut d);
    assert_eq!(r.refeitas, 0);
    let erro = gravar_dxf_com_cotas(&d).expect_err("não grava com NaN");
    assert!(erro.to_string().contains("NaN"), "{erro}");
}

// Segunda revisão do PR 32, achado N7 (sonda t11): `mudar_ponto` aceitava NaN e infinito, a cota
// ficava com um ponto que nenhum desenho aguenta e o documento inteiro deixava de gravar. Agora o
// ponto não finito é recusado (`false`) e nada muda, nem a marca de desatualizada.
#[test]
fn mudar_ponto_recusa_numero_nao_finito() {
    use cad2d::documento::{CotaExt, Vetor3D};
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
    let original = cota_de(&d, n.id);
    for grupo in [10, 11, 13, 14, 15, 16] {
        for ruim in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for p in [
                Vetor3D::novo(ruim, 1.0, 0.0),
                Vetor3D::novo(1.0, ruim, 0.0),
                Vetor3D::novo(1.0, 1.0, ruim),
            ] {
                let mut c = original.clone();
                assert!(!c.mudar_ponto(grupo, p), "grupo {grupo} {p:?}");
                assert_eq!(c, original, "grupo {grupo}: nada muda");
                assert!(!c.desatualizada);
            }
        }
        // O ponto bom continua valendo e marca o bloco.
        let mut c = original.clone();
        assert!(c.mudar_ponto(grupo, Vetor3D::novo(7.0, 8.0, 0.0)));
        assert!(c.desatualizada, "grupo {grupo}");
    }
    // Pelo documento: a mudança recusada não deixa a cota para refazer, e o documento grava.
    let mut c = original.clone();
    assert!(!c.mudar_ponto(14, Vetor3D::novo(f64::NAN, 0.0, 0.0)));
    guardar_cota(&mut d, n.id, c);
    let r = atualizar_cotas(&mut d);
    assert_eq!((r.refeitas, r.avisos.len()), (0, 0));
    assert!(
        gravar_dxf_com_cotas(&d).is_ok(),
        "o documento continua gravando"
    );
}

// Segunda revisão do PR 32, achado N7 (sonda t12): o desenho recusado por número que sai não
// finito deixava para trás a camada `Defpoints` (e os blocos de seta que criou). Agora o
// documento fica como estava.
#[test]
fn desenho_recusado_nao_deixa_camada_nem_bloco_para_tras() {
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
    let boa = cota_de(&d, n.id);
    // DIMSCALE e DIMASZ enormes: o desenho sairia com infinito. Setas nomeadas pedem blocos.
    let mut ruim = boa.clone();
    ruim.ajustar(40, "1e308");
    ruim.ajustar(41, "1e308");
    ruim.ajustar(5, "_ArchTick");
    ruim.ajustar(6, "_ArchTick");
    ruim.ajustar(342, "_ArchTick");
    ruim.nome_bloco.clear();
    // Documento sem a camada nem os blocos: a falha não pode deixar nenhum dos dois.
    let mut limpo = Documento2D::novo();
    let (camadas, blocos) = (limpo.camadas.clone(), limpo.blocos.clone());
    let mut c = ruim.clone();
    assert_eq!(
        gerar_bloco_cota(&mut limpo, &mut c).err(),
        Some(ErroCota::NumeroInvalido)
    );
    assert_eq!(limpo.camadas, camadas, "sem camada Defpoints sobrando");
    assert_eq!(limpo.blocos, blocos, "sem bloco sobrando");
    assert_eq!(c, ruim, "a cota não muda");
    // O redesenho no mesmo bloco: tira a camada Defpoints do documento da cota e recusa.
    let mut d2 = d.clone();
    d2.camadas.retain(|l| l.nome != "Defpoints");
    let (camadas, blocos) = (d2.camadas.clone(), d2.blocos.clone());
    let mut c = ruim.clone();
    c.nome_bloco = boa.nome_bloco.clone();
    assert_eq!(
        redesenhar_bloco_cota(&mut d2, &mut c).err(),
        Some(ErroCota::NumeroInvalido)
    );
    assert_eq!(d2.camadas, camadas, "sem camada Defpoints sobrando");
    assert_eq!(d2.blocos, blocos, "o bloco da cota fica como estava");
    // Uma cota boa continua desenhando (e criando a camada) depois disso.
    let mut c = boa.clone();
    assert!(redesenhar_bloco_cota(&mut d2, &mut c).is_ok());
    assert!(d2.camada("Defpoints").is_some());
}

// Segunda revisão do PR 32, achado N6 (sonda t13): o aviso "ganhou o bloco próprio" (cota que
// dividia o `*D` com outra) se perdia no gancho (`redesenhar_cota` devolvia só `bool`) e não
// chegava a `atualizar_cotas`, à gravação nem à exibição.
#[test]
fn aviso_do_bloco_dividido_chega_por_atualizar_gravar_e_exibir() {
    use cad2d::documento::{CotaExt, Id, Vetor3D, cota_por_id_mut};
    use cad2d::exibicao::{Exibicao, OpcoesExibicao};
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
    // Uma segunda cota usa o mesmo bloco `*D`.
    let mut copia = d.modelo.last().expect("a cota").clone();
    copia.id = Id::novo();
    d.modelo.push(copia);
    assert!(
        cota_por_id_mut(&mut d, n.id)
            .expect("cota")
            .mudar_ponto(14, Vetor3D::novo(300.0, 0.0, 0.0))
    );
    let blocos = d.blocos.len();
    let tem = |avisos: &[String]| avisos.iter().any(|a| a.contains("ganhou o bloco próprio"));

    let mut a = d.clone();
    let r = atualizar_cotas(&mut a);
    assert_eq!(r.refeitas, 1);
    assert!(tem(&r.avisos), "atualizar_cotas: {:?}", r.avisos);
    assert_eq!(a.blocos.len(), blocos + 1, "a cota ganhou o bloco próprio");

    let g = gravar_dxf_com_cotas(&d).expect("grava");
    assert!(tem(&g.avisos), "gravar: {:?}", g.avisos);

    let mut e = d.clone();
    let x = Exibicao::montar_com_cotas(&mut e, &OpcoesExibicao::default());
    assert!(tem(&x.avisos), "exibição: {:?}", x.avisos);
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
