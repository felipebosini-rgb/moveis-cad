//! Verificações de nível erro (CH001 a CH009): para cada uma, um caso que dispara e o vizinho
//! no limite exato que não dispara.

mod verificacao;

use chapas::verificacao::{Codigo, Nivel, pode_exportar};
use modelo::*;
use verificacao::*;

// ---------- CH001: peça maior que a chapa inteira ----------
// Chapa de 2750 × 1850 com refilo de 10: útil de 2730 × 1830.

#[test]
fn ch001_peca_maior_que_a_chapa_dispara() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_ESQ).comprimento = mm(2730.1);
    let achados = c.verificar();
    let a = dispara(&achados, Codigo::PecaMaiorQueChapa, &[chapa(LATERAL_ESQ)]);
    assert_eq!(a.nivel, Nivel::Erro);
    assert!(a.mensagem.contains("2730,1 mm"), "{}", a.mensagem);
    assert!(a.mensagem.contains("2730,0 mm"), "{}", a.mensagem);
    assert!(!pode_exportar(&achados));
}

#[test]
fn ch001_peca_do_tamanho_da_chapa_util_nao_dispara() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_ESQ).comprimento = mm(2730.0);
    nao_dispara(&c.verificar(), Codigo::PecaMaiorQueChapa);
}

#[test]
fn ch001_considera_o_refilo_dos_dois_lados() {
    let mut c = Cenario::armario();
    // Sem refilo a peça de 2740 caberia; com 10 mm de cada lado, não.
    c.chapa(LATERAL_ESQ).comprimento = mm(2740.0);
    dispara(
        &c.verificar(),
        Codigo::PecaMaiorQueChapa,
        &[chapa(LATERAL_ESQ)],
    );
    if let TipoMaterial::Chapa { refilo, .. } = &mut c.material(MDF15).tipo {
        *refilo = mm(5.0);
    }
    nao_dispara(&c.verificar(), Codigo::PecaMaiorQueChapa);
}

#[test]
fn ch001_a_fita_sai_da_medida_de_corte() {
    let mut c = Cenario::armario();
    // Final de 2731 mm com fita de 1 mm nas duas bordas curtas: corte de 2729 mm, que cabe.
    let l = c.chapa(LATERAL_ESQ);
    l.comprimento = mm(2731.0);
    l.fitas.l1 = Some(id(FITA));
    l.fitas.l2 = Some(id(FITA));
    nao_dispara(&c.verificar(), Codigo::PecaMaiorQueChapa);
    // Sem fita nelas, não cabe.
    let l = c.chapa(LATERAL_ESQ);
    l.fitas.l1 = None;
    l.fitas.l2 = None;
    dispara(
        &c.verificar(),
        Codigo::PecaMaiorQueChapa,
        &[chapa(LATERAL_ESQ)],
    );
}

/// Peça de 1800 × 2500 (comprimento × largura) numa chapa útil de 2730 × 1830: só cabe com a
/// largura da peça ao longo do comprimento da chapa.
fn peca_comprida_na_largura(veio: Veio, tem_veio: bool) -> Vec<chapas::verificacao::Achado> {
    let mut c = Cenario::armario();
    if let TipoMaterial::Chapa { tem_veio: t, .. } = &mut c.material(MDF18).tipo {
        *t = tem_veio;
    }
    let p = c.chapa(PORTA);
    p.comprimento = mm(1800.0);
    p.largura = mm(2500.0);
    p.fitas = Fitas::default();
    p.veio = veio;
    c.verificar()
}

#[test]
fn ch001_peca_com_veio_nao_pode_girar() {
    // Veio ao longo do comprimento da peça: a peça de 1800 teria de ficar ao longo dos 2730 e
    // a de 2500 ao longo dos 1830 da chapa. Não cabe.
    let achados = peca_comprida_na_largura(Veio::Comprimento, true);
    let a = dispara(&achados, Codigo::PecaMaiorQueChapa, &[chapa(PORTA)]);
    assert!(a.mensagem.contains("não pode girar"), "{}", a.mensagem);
}

#[test]
fn ch001_veio_na_largura_cabe_com_a_largura_ao_longo_da_chapa() {
    nao_dispara(
        &peca_comprida_na_largura(Veio::Largura, true),
        Codigo::PecaMaiorQueChapa,
    );
}

#[test]
fn ch001_veio_indiferente_ou_material_sem_veio_pode_girar() {
    nao_dispara(
        &peca_comprida_na_largura(Veio::Indiferente, true),
        Codigo::PecaMaiorQueChapa,
    );
    nao_dispara(
        &peca_comprida_na_largura(Veio::Comprimento, false),
        Codigo::PecaMaiorQueChapa,
    );
}

// ---------- CH002: usinagem fora da peça, furo não passante que atravessa ----------

fn com_usinagem(u: Usinagem) -> Vec<chapas::verificacao::Achado> {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR).usinagens.push(u);
    c.verificar()
}

#[test]
fn ch002_furo_que_sai_da_face_dispara_e_encostar_na_borda_nao() {
    // Lateral de 720 × 560 × 15; furo de Ø5.
    let achados = com_usinagem(furo(Face::Principal, 2.4, 300.0, 5.0, 8.0));
    let a = dispara(&achados, Codigo::UsinagemForaDaPeca, &[chapa(LATERAL_DIR)]);
    assert!(a.mensagem.contains("sai da peça"), "{}", a.mensagem);
    // A parede toca a borda (2,5 − 2,5 = 0): ainda dentro.
    nao_dispara(
        &com_usinagem(furo(Face::Principal, 2.5, 300.0, 5.0, 8.0)),
        Codigo::UsinagemForaDaPeca,
    );
    // Pelo outro lado.
    dispara(
        &com_usinagem(furo(Face::Principal, 717.6, 300.0, 5.0, 8.0)),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(
        &com_usinagem(furo(Face::Principal, 717.5, 300.0, 5.0, 8.0)),
        Codigo::UsinagemForaDaPeca,
    );
}

#[test]
fn ch002_furo_de_borda_alem_da_espessura_dispara() {
    // Na borda L1 a face tem 560 × 15 (largura × espessura).
    dispara(
        &com_usinagem(furo(Face::L1, 280.0, 13.0, 5.0, 20.0)),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(
        &com_usinagem(furo(Face::L1, 280.0, 12.5, 5.0, 20.0)),
        Codigo::UsinagemForaDaPeca,
    );
}

#[test]
fn ch002_furo_nao_passante_que_atravessa_a_espessura_dispara() {
    // Espessura de 15: profundidade 15 atravessa; 14,9 não.
    let achados = com_usinagem(furo(Face::Principal, 300.0, 300.0, 5.0, 15.0));
    let a = dispara(&achados, Codigo::UsinagemForaDaPeca, &[chapa(LATERAL_DIR)]);
    assert!(a.mensagem.contains("atravessa"), "{}", a.mensagem);
    nao_dispara(
        &com_usinagem(furo(Face::Principal, 300.0, 300.0, 5.0, 14.9)),
        Codigo::UsinagemForaDaPeca,
    );
    // Passante de propósito: sem problema.
    let mut passante = furo(Face::Principal, 300.0, 300.0, 5.0, 15.0);
    if let Usinagem::Furo { passante: p, .. } = &mut passante {
        *p = true;
    }
    nao_dispara(&com_usinagem(passante), Codigo::UsinagemForaDaPeca);
}

#[test]
fn ch002_furo_de_borda_que_atravessa_o_comprimento_dispara() {
    // Pela borda L1 o furo anda ao longo do comprimento (720).
    dispara(
        &com_usinagem(furo(Face::L1, 280.0, 7.5, 5.0, 720.0)),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(
        &com_usinagem(furo(Face::L1, 280.0, 7.5, 5.0, 719.9)),
        Codigo::UsinagemForaDaPeca,
    );
}

#[test]
fn ch002_rasgo_que_sai_da_peca_dispara() {
    let r = |ate_x: f64, y: f64| {
        rasgo(
            Face::Principal,
            (0.0, y),
            (ate_x, y),
            6.0,
            5.0,
            OrigemUsinagem::Manual,
        )
    };
    dispara(
        &com_usinagem(r(720.1, 300.0)),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(&com_usinagem(r(720.0, 300.0)), Codigo::UsinagemForaDaPeca);
    // Largura de 6 centrada em y = 2,9 sai pela borda C1; em 3,0 encosta.
    dispara(
        &com_usinagem(r(100.0, 2.9)),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(&com_usinagem(r(100.0, 3.0)), Codigo::UsinagemForaDaPeca);
}

#[test]
fn ch002_rasgo_mais_fundo_que_a_peca_dispara() {
    let r = |profundidade: f64| {
        rasgo(
            Face::Principal,
            (0.0, 300.0),
            (100.0, 300.0),
            6.0,
            profundidade,
            OrigemUsinagem::Manual,
        )
    };
    dispara(
        &com_usinagem(r(15.1)),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(&com_usinagem(r(15.0)), Codigo::UsinagemForaDaPeca);
}

#[test]
fn ch002_rasgo_inclinado_usa_o_retangulo_girado() {
    let r = |ate: (f64, f64)| {
        rasgo(
            Face::Principal,
            (100.0, 100.0),
            ate,
            10.0,
            5.0,
            OrigemUsinagem::Manual,
        )
    };
    nao_dispara(&com_usinagem(r((200.0, 200.0))), Codigo::UsinagemForaDaPeca);
    // Rasgo diagonal que termina em y = 562 (a peça tem 560 de largura).
    dispara(
        &com_usinagem(r((200.0, 562.0))),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
}

#[test]
fn ch002_rebaixo_e_recorte_fora_da_peca_disparam() {
    let quadrado = |x0: f64, x1: f64| {
        vec![
            Ponto2::novo(mm(x0), mm(100.0)),
            Ponto2::novo(mm(x1), mm(100.0)),
            Ponto2::novo(mm(x1), mm(150.0)),
            Ponto2::novo(mm(x0), mm(150.0)),
        ]
    };
    let rebaixo = |x1: f64| Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: quadrado(10.0, x1),
        profundidade: mm(3.0),
        origem: OrigemUsinagem::Manual,
    };
    dispara(
        &com_usinagem(rebaixo(720.5)),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(&com_usinagem(rebaixo(720.0)), Codigo::UsinagemForaDaPeca);
    let recorte = |x0: f64| Usinagem::Recorte {
        contorno: quadrado(x0, 200.0),
        origem: OrigemUsinagem::Manual,
        fita: None,
    };
    dispara(
        &com_usinagem(recorte(-0.5)),
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(&com_usinagem(recorte(0.0)), Codigo::UsinagemForaDaPeca);
    // Contorno vazio não tem o que sair da peça.
    nao_dispara(
        &com_usinagem(Usinagem::Recorte {
            contorno: vec![],
            origem: OrigemUsinagem::Manual,
            fita: None,
        }),
        Codigo::UsinagemForaDaPeca,
    );
}

#[test]
fn ch002_furo_de_ferragem_envolve_a_ferragem_nas_pecas() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_ESQ)
        .usinagens
        .push(furo_de(DOB1, Face::Principal, 1.0, 300.0, 5.0, 8.0));
    let achados = c.verificar();
    dispara(
        &achados,
        Codigo::UsinagemForaDaPeca,
        &[chapa(LATERAL_ESQ), ferragem(DOB1)],
    );
}

// ---------- CH003: duas usinagens sobrepostas ----------

#[test]
fn ch003_furos_sobrepostos_disparam_e_tangentes_nao() {
    let dois = |segundo_x: f64| {
        let mut c = Cenario::armario();
        let l = c.chapa(LATERAL_DIR);
        l.usinagens
            .push(furo(Face::Principal, 300.0, 300.0, 5.0, 8.0));
        l.usinagens
            .push(furo(Face::Principal, segundo_x, 300.0, 5.0, 8.0));
        c.verificar()
    };
    let achados = dois(304.0);
    let a = dispara(
        &achados,
        Codigo::UsinagensSobrepostas,
        &[chapa(LATERAL_DIR)],
    );
    assert!(a.mensagem.contains("se sobrepõe"), "{}", a.mensagem);
    // Centros a 5 mm com diâmetros de 5 mm: a parede de um toca a do outro.
    nao_dispara(&dois(305.0), Codigo::UsinagensSobrepostas);
    nao_dispara(&dois(320.0), Codigo::UsinagensSobrepostas);
}

#[test]
fn ch003_furos_de_faces_opostas_so_colidem_se_as_profundidades_se_cruzam() {
    let faces = |profundidade: f64| {
        let mut c = Cenario::armario();
        let l = c.chapa(LATERAL_DIR);
        l.usinagens
            .push(furo(Face::Principal, 300.0, 300.0, 5.0, profundidade));
        l.usinagens
            .push(furo(Face::Verso, 300.0, 300.0, 5.0, profundidade));
        c.verificar()
    };
    // Espessura de 15: 8 + 8 se cruzam; 7,5 + 7,5 só se encontram.
    dispara(
        &faces(8.0),
        Codigo::UsinagensSobrepostas,
        &[chapa(LATERAL_DIR)],
    );
    nao_dispara(&faces(7.5), Codigo::UsinagensSobrepostas);
}

#[test]
fn ch003_haste_pela_borda_encontra_o_tambor_da_mesma_ferragem_sem_problema() {
    // A lateral direita tem o rasgo do fundo a 538,75 de y; o tambor (face) e a haste (borda
    // C1) ficam longe dele e se encontram em x = 100, y = 34.
    let monta = |haste_da_mesma_ferragem: bool| {
        let mut c = Cenario::armario();
        c.adicionar_ferragem(
            310,
            MINIFIX,
            &[LATERAL_ESQ, BASE],
            Chave::nova(5, Papel::Base, 0),
        );
        c.adicionar_ferragem(
            311,
            MINIFIX,
            &[LATERAL_ESQ, BASE],
            Chave::nova(5, Papel::Base, 1),
        );
        let b = c.chapa(BASE);
        b.usinagens
            .push(furo_de(310, Face::Principal, 100.0, 34.0, 15.0, 12.5));
        b.usinagens.push(furo_de(
            if haste_da_mesma_ferragem { 310 } else { 311 },
            Face::C1,
            100.0,
            7.5,
            8.0,
            34.0,
        ));
        c.verificar()
    };
    nao_dispara(&monta(true), Codigo::UsinagensSobrepostas);
    // Ferragens diferentes: a colisão conta e envolve as duas ferragens.
    let achados = monta(false);
    dispara(
        &achados,
        Codigo::UsinagensSobrepostas,
        &[chapa(BASE), ferragem(310), ferragem(311)],
    );
}

#[test]
fn ch003_furo_contra_rasgo() {
    let monta = |y: f64| {
        let mut c = Cenario::armario();
        // O rasgo do fundo ocupa y de 535,5 a 542 na face principal da lateral direita, até
        // 8 mm de profundidade. Furo de Ø5 na mesma face.
        c.chapa(LATERAL_DIR)
            .usinagens
            .push(furo(Face::Principal, 300.0, y, 5.0, 10.0));
        c.verificar()
    };
    dispara(
        &monta(533.5),
        Codigo::UsinagensSobrepostas,
        &[chapa(LATERAL_DIR)],
    );
    // A parede do furo toca a lateral do rasgo (535,5 − 2,5 = 533).
    nao_dispara(&monta(533.0), Codigo::UsinagensSobrepostas);
    // Furo no verso, sem cruzar a profundidade do rasgo (8) nem a do furo (6).
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR)
        .usinagens
        .push(furo(Face::Verso, 300.0, 538.0, 5.0, 6.0));
    nao_dispara(&c.verificar(), Codigo::UsinagensSobrepostas);
}

// ---------- CH004: furo de borda em chapa fina ----------

#[test]
fn ch004_furo_de_borda_em_chapa_fina_dispara() {
    // Espessura de 15 mm e sobra mínima de 3 mm de cada lado: diâmetro máximo de 9 mm.
    let monta = |diametro: f64| {
        let mut c = Cenario::armario();
        c.chapa(LATERAL_DIR)
            .usinagens
            .push(furo(Face::L1, 280.0, 7.5, diametro, 20.0));
        c.verificar()
    };
    let achados = monta(9.1);
    let a = dispara(
        &achados,
        Codigo::FuroDeBordaEmChapaFina,
        &[chapa(LATERAL_DIR)],
    );
    assert!(a.mensagem.contains("9,1"), "{}", a.mensagem);
    nao_dispara(&monta(9.0), Codigo::FuroDeBordaEmChapaFina);
}

#[test]
fn ch004_furo_de_face_nao_entra() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR)
        .usinagens
        .push(furo(Face::Principal, 300.0, 300.0, 14.0, 8.0));
    nao_dispara(&c.verificar(), Codigo::FuroDeBordaEmChapaFina);
}

// ---------- CH005: ferragem sem chapas ou com regra que não serve ----------

#[test]
fn ch005_ferragem_sem_chapas_dispara() {
    let mut c = Cenario::armario();
    c.trocar_chapas_da_ferragem(DOB2, &[]);
    let achados = c.verificar();
    let a = dispara(&achados, Codigo::FerragemNaoServe, &[ferragem(DOB2)]);
    assert!(a.mensagem.contains("nenhuma chapa"), "{}", a.mensagem);
}

#[test]
fn ch005_quantidade_de_chapas_errada_para_o_modelo() {
    // Dobradiça com uma chapa só.
    let mut c = Cenario::armario();
    c.trocar_chapas_da_ferragem(DOB2, &[PORTA]);
    dispara(
        &c.verificar(),
        Codigo::FerragemNaoServe,
        &[ferragem(DOB2), chapa(PORTA)],
    );
    // Dobradiça com três.
    let mut c = Cenario::armario();
    c.trocar_chapas_da_ferragem(DOB2, &[PORTA, LATERAL_ESQ, BASE]);
    dispara(
        &c.verificar(),
        Codigo::FerragemNaoServe,
        &[
            ferragem(DOB2),
            chapa(PORTA),
            chapa(LATERAL_ESQ),
            chapa(BASE),
        ],
    );
    // Mesma chapa duas vezes.
    let mut c = Cenario::armario();
    c.trocar_chapas_da_ferragem(DOB2, &[PORTA, PORTA]);
    let achados = c.verificar();
    let a = dispara(
        &achados,
        Codigo::FerragemNaoServe,
        &[ferragem(DOB2), chapa(PORTA)],
    );
    assert!(a.mensagem.contains("mesma chapa"), "{}", a.mensagem);
}

#[test]
fn ch005_puxador_une_uma_chapa_e_as_demais_duas() {
    let mut c = Cenario::armario();
    c.adicionar_ferragem(320, PUXADOR, &[PORTA], Chave::nova(1, Papel::Porta, 5));
    nao_dispara(&c.verificar(), Codigo::FerragemNaoServe);
    // Puxador com duas chapas: erro.
    let mut c = Cenario::armario();
    c.adicionar_ferragem(
        320,
        PUXADOR,
        &[PORTA, LATERAL_ESQ],
        Chave::nova(1, Papel::Porta, 5),
    );
    dispara(
        &c.verificar(),
        Codigo::FerragemNaoServe,
        &[ferragem(320), chapa(PORTA), chapa(LATERAL_ESQ)],
    );
}

#[test]
fn ch005_caneco_que_atravessa_a_porta() {
    // Porta de 18 mm: profundidade de 18 atravessa, 17,9 não.
    let monta = |profundidade: f64| {
        let mut c = Cenario::armario();
        if let RegraFuracao::DobradicaCaneco(r) = &mut c.item(DOBRADICA).regra {
            r.profundidade_caneco = mm(profundidade);
        }
        c.verificar()
    };
    let achados = monta(18.0);
    let a = dispara(
        &achados,
        Codigo::FerragemNaoServe,
        &[ferragem(DOB1), chapa(PORTA), chapa(LATERAL_ESQ)],
    );
    assert!(a.mensagem.contains("caneco"), "{}", a.mensagem);
    dispara(
        &achados,
        Codigo::FerragemNaoServe,
        &[ferragem(DOB2), chapa(PORTA), chapa(LATERAL_ESQ)],
    );
    nao_dispara(&monta(17.9), Codigo::FerragemNaoServe);
}

#[test]
fn ch005_furo_do_calco_que_atravessa_a_lateral() {
    let monta = |profundidade: f64| {
        let mut c = Cenario::armario();
        if let RegraFuracao::DobradicaCaneco(r) = &mut c.item(DOBRADICA).regra {
            r.profundidade_furo_calco = mm(profundidade);
        }
        c.verificar()
    };
    dispara(
        &monta(15.0),
        Codigo::FerragemNaoServe,
        &[ferragem(DOB1), chapa(PORTA), chapa(LATERAL_ESQ)],
    );
    nao_dispara(&monta(14.9), Codigo::FerragemNaoServe);
}

fn com_minifix(espessura_base: f64) -> Vec<chapas::verificacao::Achado> {
    let mut c = Cenario::armario();
    c.adicionar_ferragem(
        310,
        MINIFIX,
        &[LATERAL_ESQ, BASE],
        Chave::nova(5, Papel::Base, 0),
    );
    c.chapa(BASE).espessura = mm(espessura_base);
    c.verificar()
}

#[test]
fn ch005_minifix_em_chapa_de_15_serve() {
    nao_dispara(&com_minifix(15.0), Codigo::FerragemNaoServe);
}

#[test]
fn ch005_minifix_sem_profundidade_de_tambor_para_a_espessura() {
    // A tabela de fábrica começa em 15 mm: 14,9 mm não tem linha.
    let achados = com_minifix(14.9);
    let a = dispara(
        &achados,
        Codigo::FerragemNaoServe,
        &[ferragem(310), chapa(LATERAL_ESQ), chapa(BASE)],
    );
    assert!(a.mensagem.contains("tambor"), "{}", a.mensagem);
}

#[test]
fn ch005_haste_de_borda_sem_espaco() {
    // Haste de Ø8 pede 8 + 6 = 14 mm de espessura. Tabela de tambor sem limite inferior para
    // isolar a haste.
    let monta = |espessura: f64| {
        let mut c = Cenario::armario();
        c.adicionar_ferragem(
            310,
            MINIFIX,
            &[LATERAL_ESQ, BASE],
            Chave::nova(5, Papel::Base, 0),
        );
        if let RegraFuracao::Minifix(r) = &mut c.item(MINIFIX).regra {
            r.profundidade_tambor = vec![ProfundidadeTambor {
                espessura_minima: mm(1.0),
                profundidade: mm(5.0),
            }];
        }
        c.chapa(BASE).espessura = mm(espessura);
        c.verificar()
    };
    let achados = monta(13.9);
    let a = dispara(
        &achados,
        Codigo::FerragemNaoServe,
        &[ferragem(310), chapa(LATERAL_ESQ), chapa(BASE)],
    );
    assert!(a.mensagem.contains("haste"), "{}", a.mensagem);
    nao_dispara(&monta(14.0), Codigo::FerragemNaoServe);
}

#[test]
fn ch005_pino_do_minifix_que_atravessa_a_lateral() {
    let monta = |profundidade: f64| {
        let mut c = Cenario::armario();
        c.adicionar_ferragem(
            310,
            MINIFIX,
            &[LATERAL_ESQ, BASE],
            Chave::nova(5, Papel::Base, 0),
        );
        if let RegraFuracao::Minifix(r) = &mut c.item(MINIFIX).regra {
            r.profundidade_pino = mm(profundidade);
        }
        c.verificar()
    };
    dispara(
        &monta(15.0),
        Codigo::FerragemNaoServe,
        &[ferragem(310), chapa(LATERAL_ESQ), chapa(BASE)],
    );
    nao_dispara(&monta(14.9), Codigo::FerragemNaoServe);
}

#[test]
fn ch005_cavilha_de_borda_sem_espaco_e_furo_de_face_que_atravessa() {
    let monta = |diametro: f64, profundidade_face: f64| {
        let mut c = Cenario::armario();
        c.adicionar_ferragem(
            312,
            CAVILHA,
            &[LATERAL_ESQ, BASE],
            Chave::nova(5, Papel::Base, 2),
        );
        if let RegraFuracao::Cavilha(r) = &mut c.item(CAVILHA).regra {
            r.diametro = mm(diametro);
            r.profundidade_face = mm(profundidade_face);
        }
        c.verificar()
    };
    let objetos = [ferragem(312), chapa(LATERAL_ESQ), chapa(BASE)];
    nao_dispara(&monta(9.0, 14.9), Codigo::FerragemNaoServe);
    dispara(&monta(9.1, 11.0), Codigo::FerragemNaoServe, &objetos);
    dispara(&monta(8.0, 15.0), Codigo::FerragemNaoServe, &objetos);
}

#[test]
fn ch005_corredica_e_suporte_com_furo_que_atravessa() {
    let mut c = Cenario::armario();
    c.adicionar_ferragem(
        330,
        CORREDICA,
        &[LATERAL_ESQ, LATERAL_DIR],
        Chave::nova(6, Papel::LateralGaveta, 0),
    );
    c.adicionar_ferragem(
        331,
        SUPORTE,
        &[LATERAL_ESQ, BASE],
        Chave::nova(7, Papel::PrateleiraRegulavel, 0),
    );
    nao_dispara(&c.verificar(), Codigo::FerragemNaoServe);
    if let RegraFuracao::CorredicaTelescopica(r) = &mut c.item(CORREDICA).regra {
        r.profundidade_furo = mm(15.0);
    }
    if let RegraFuracao::SuportePrateleira(r) = &mut c.item(SUPORTE).regra {
        r.profundidade = mm(15.0);
    }
    let achados = c.verificar();
    dispara(
        &achados,
        Codigo::FerragemNaoServe,
        &[ferragem(330), chapa(LATERAL_ESQ), chapa(LATERAL_DIR)],
    );
    dispara(
        &achados,
        Codigo::FerragemNaoServe,
        &[ferragem(331), chapa(LATERAL_ESQ), chapa(BASE)],
    );
}

// ---------- CH006: rasgo mais estreito que o fundo ----------

#[test]
fn ch006_rasgo_mais_estreito_que_o_fundo_dispara() {
    // Fundo de 6 mm.
    let monta = |largura: f64| {
        let mut c = Cenario::armario();
        if let Usinagem::Rasgo { largura: l, .. } = &mut c.chapa(LATERAL_DIR).usinagens[0] {
            *l = mm(largura);
        }
        c.verificar()
    };
    let achados = monta(5.9);
    let a = dispara(
        &achados,
        Codigo::RasgoMaisEstreitoQueFundo,
        &[chapa(LATERAL_DIR), chapa(FUNDO)],
    );
    assert!(a.mensagem.contains("5,9 mm"), "{}", a.mensagem);
    assert!(a.mensagem.contains("6,0 mm"), "{}", a.mensagem);
    // Largura igual à espessura serve.
    nao_dispara(&monta(6.0), Codigo::RasgoMaisEstreitoQueFundo);
}

#[test]
fn ch006_rasgo_manual_ou_de_ferragem_nao_conta() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR).usinagens.push(rasgo(
        Face::Verso,
        (0.0, 100.0),
        (100.0, 100.0),
        2.0,
        3.0,
        OrigemUsinagem::Manual,
    ));
    nao_dispara(&c.verificar(), Codigo::RasgoMaisEstreitoQueFundo);
}

#[test]
fn ch006_fundo_de_gaveta_se_compara_so_com_pecas_de_gaveta() {
    let monta = |largura_rasgo: f64| {
        let mut c = Cenario::armario();
        // Fundo de gaveta de 3 mm e lateral de gaveta com rasgo de origem da receita.
        let mut fundo = chapa_alinhada(
            Papel::FundoGaveta,
            6,
            [400.0, 300.0, 3.0],
            [(0, true), (1, true), (2, true)],
            [100.0, 100.0, 100.0],
            MDF6,
        );
        fundo.veio = Veio::Indiferente;
        c.chapas.insert(400, fundo);
        let mut lateral = chapa_alinhada(
            Papel::LateralGaveta,
            6,
            [450.0, 100.0, 15.0],
            [(1, true), (2, true), (0, true)],
            [100.0, 100.0, 100.0],
            MDF15,
        );
        lateral.usinagens.push(rasgo(
            Face::Principal,
            (0.0, 10.0),
            (450.0, 10.0),
            largura_rasgo,
            5.0,
            OrigemUsinagem::Receita,
        ));
        c.chapas.insert(401, lateral);
        c.verificar()
    };
    // Rasgo de 3 mm serve ao fundo de gaveta (3 mm), mesmo sendo menor que o fundo da caixa
    // (6 mm).
    nao_dispara(&monta(3.0), Codigo::RasgoMaisEstreitoQueFundo);
    let achados = monta(2.9);
    dispara(
        &achados,
        Codigo::RasgoMaisEstreitoQueFundo,
        &[chapa(401), chapa(400)],
    );
}

// ---------- CH007: dobradiça que não serve à sobreposição ----------

#[test]
fn ch007_dobradica_de_outra_sobreposicao_dispara() {
    let monta = |regra: Sobreposicao| {
        let mut c = Cenario::armario();
        if let RegraFuracao::DobradicaCaneco(r) = &mut c.item(DOBRADICA).regra {
            r.sobreposicao = regra;
        }
        c.verificar()
    };
    let achados = monta(Sobreposicao::Meia);
    let a = dispara(
        &achados,
        Codigo::DobradicaNaoServeASobreposicao,
        &[ferragem(DOB1), chapa(PORTA)],
    );
    assert!(a.mensagem.contains("meia"), "{}", a.mensagem);
    assert!(a.mensagem.contains("total"), "{}", a.mensagem);
    dispara(
        &achados,
        Codigo::DobradicaNaoServeASobreposicao,
        &[ferragem(DOB2), chapa(PORTA)],
    );
    nao_dispara(
        &monta(Sobreposicao::Total),
        Codigo::DobradicaNaoServeASobreposicao,
    );
}

#[test]
fn ch007_a_porta_pede_outra_sobreposicao() {
    let mut c = Cenario::armario();
    c.receita().trechos[0].frentes[0].sobreposicao = Sobreposicao::Embutida;
    dispara(
        &c.verificar(),
        Codigo::DobradicaNaoServeASobreposicao,
        &[ferragem(DOB1), chapa(PORTA)],
    );
    // Dobradiça e porta da mesma sobreposição.
    if let RegraFuracao::DobradicaCaneco(r) = &mut c.item(DOBRADICA).regra {
        r.sobreposicao = Sobreposicao::Embutida;
    }
    nao_dispara(&c.verificar(), Codigo::DobradicaNaoServeASobreposicao);
}

#[test]
fn ch007_movel_livre_nao_avalia() {
    let mut c = Cenario::armario();
    if let RegraFuracao::DobradicaCaneco(r) = &mut c.item(DOBRADICA).regra {
        r.sobreposicao = Sobreposicao::Meia;
    }
    c.tornar_livre();
    nao_dispara(&c.verificar(), Codigo::DobradicaNaoServeASobreposicao);
}

// ---------- CH008: corrediça mais comprida que a profundidade interna ----------

#[test]
fn ch008_corredica_mais_comprida_que_a_profundidade_dispara() {
    // Profundidade interna = profundidade − recuo do fundo (18) − fundo (6). A menor
    // corrediça da regra de fábrica tem 250 mm.
    let monta = |profundidade: f64| {
        let mut c = Cenario::armario();
        c.adicionar_ferragem(
            330,
            CORREDICA,
            &[LATERAL_ESQ, LATERAL_DIR],
            Chave::nova(6, Papel::LateralGaveta, 0),
        );
        c.receita().trechos[0].caixa.profundidade = mm(profundidade);
        c.verificar()
    };
    let achados = monta(273.9);
    let a = dispara(
        &achados,
        Codigo::CorredicaMaisCompridaQueAProfundidade,
        &[ferragem(330), chapa(LATERAL_ESQ), chapa(LATERAL_DIR)],
    );
    assert!(a.mensagem.contains("250,0 mm"), "{}", a.mensagem);
    assert!(a.mensagem.contains("249,9 mm"), "{}", a.mensagem);
    // Interna de 250 mm: cabe.
    nao_dispara(&monta(274.0), Codigo::CorredicaMaisCompridaQueAProfundidade);
}

#[test]
fn ch008_usa_o_comprimento_nominal_gravado() {
    // Interna de 536 mm (560 − 18 − 6). A de 500 cabe; a de 550 gravada não, embora a menor
    // da regra (250) coubesse.
    let monta = |nominal: f64| {
        let mut c = Cenario::armario();
        c.adicionar_ferragem(
            330,
            CORREDICA,
            &[LATERAL_ESQ, LATERAL_DIR],
            Chave::nova(6, Papel::LateralGaveta, 0),
        );
        c.ferragem(330).comprimento_nominal = Some(mm(nominal));
        c.verificar()
    };
    nao_dispara(&monta(500.0), Codigo::CorredicaMaisCompridaQueAProfundidade);
    let achados = monta(550.0);
    let a = dispara(
        &achados,
        Codigo::CorredicaMaisCompridaQueAProfundidade,
        &[ferragem(330), chapa(LATERAL_ESQ), chapa(LATERAL_DIR)],
    );
    assert!(
        a.mensagem.contains("escolhida tem 550,0 mm"),
        "{}",
        a.mensagem
    );
    assert!(a.mensagem.contains("536,0 mm"), "{}", a.mensagem);
}

#[test]
fn ch008_fundo_sobreposto_so_desconta_a_espessura() {
    let mut c = Cenario::armario();
    c.adicionar_ferragem(
        330,
        CORREDICA,
        &[LATERAL_ESQ, LATERAL_DIR],
        Chave::nova(6, Papel::LateralGaveta, 0),
    );
    c.receita().padrao.fundo = Fundo::Sobreposto;
    c.receita().trechos[0].caixa.profundidade = mm(256.0);
    nao_dispara(
        &c.verificar(),
        Codigo::CorredicaMaisCompridaQueAProfundidade,
    );
    c.receita().trechos[0].caixa.profundidade = mm(255.9);
    dispara(
        &c.verificar(),
        Codigo::CorredicaMaisCompridaQueAProfundidade,
        &[ferragem(330), chapa(LATERAL_ESQ), chapa(LATERAL_DIR)],
    );
}

// ---------- CH009: medida zero, negativa ou menor que o mínimo ----------

#[test]
fn ch009_medida_zero_dispara_e_nao_gera_enxurrada() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR).largura = Medida::ZERO;
    let achados = c.verificar();
    let a = dispara(&achados, Codigo::MedidaDaPeca, &[chapa(LATERAL_DIR)]);
    assert!(a.mensagem.contains("zero"), "{}", a.mensagem);
    // Peça com medida zero fica fora das verificações geométricas.
    for codigo in [
        Codigo::UsinagemForaDaPeca,
        Codigo::UsinagensSobrepostas,
        Codigo::ChapasSeAtravessam,
    ] {
        assert!(
            do_codigo(&achados, codigo)
                .iter()
                .all(|a| !a.objetos.contains(&chapa(LATERAL_DIR))),
            "{codigo}"
        );
    }
    assert!(!pode_exportar(&achados));
}

#[test]
fn ch009_espessura_zero_dispara() {
    let mut c = Cenario::armario();
    c.chapa(PORTA).espessura = Medida::ZERO;
    dispara(&c.verificar(), Codigo::MedidaDaPeca, &[chapa(PORTA)]);
}

#[test]
fn ch009_menor_que_o_minimo_do_fornecedor_dispara() {
    let monta = |largura: f64| {
        let mut c = Cenario::armario();
        c.receita().padrao.limites.medida_minima_peca = Some(mm(50.0));
        c.chapa(PORTA).largura = mm(largura);
        c.verificar()
    };
    let achados = monta(49.9);
    let a = dispara(&achados, Codigo::MedidaDaPeca, &[chapa(PORTA)]);
    assert!(a.mensagem.contains("49,9 mm"), "{}", a.mensagem);
    assert!(a.mensagem.contains("50,0 mm"), "{}", a.mensagem);
    // Igual ao mínimo serve.
    nao_dispara(&monta(50.0), Codigo::MedidaDaPeca);
}

#[test]
fn ch009_sem_minimo_cadastrado_so_zero_e_negativa_contam() {
    let mut c = Cenario::armario();
    assert_eq!(c.receita().padrao.limites.medida_minima_peca, None);
    c.chapa(PORTA).largura = mm(1.0);
    nao_dispara(&c.verificar(), Codigo::MedidaDaPeca);
}
