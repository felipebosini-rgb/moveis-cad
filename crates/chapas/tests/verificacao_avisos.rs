//! Verificações de nível aviso (CH010 a CH017): para cada uma, um caso que dispara e o vizinho
//! no limite exato que não dispara.

mod verificacao;

use chapas::verificacao::{ChavesPrevistas, Codigo, Contexto, Nivel, verificar_com};
use modelo::*;
use verificacao::*;

// ---------- CH010: furo perto da borda ----------

fn com_furo_manual(y: f64) -> Vec<chapas::verificacao::Achado> {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR)
        .usinagens
        .push(furo(Face::Principal, 300.0, y, 5.0, 8.0));
    c.verificar()
}

#[test]
fn ch010_furo_a_menos_de_8_mm_da_borda_dispara() {
    // A parede do furo de Ø5 em y = 10,4 fica a 7,9 mm da borda C1.
    let achados = com_furo_manual(10.4);
    let a = dispara(&achados, Codigo::FuroPertoDaBorda, &[chapa(LATERAL_DIR)]);
    assert_eq!(a.nivel, Nivel::Aviso);
    assert!(a.mensagem.contains("7,9 mm"), "{}", a.mensagem);
    assert!(a.mensagem.contains("C1"), "{}", a.mensagem);
    assert!(a.mensagem.contains("8,0 mm"), "{}", a.mensagem);
}

#[test]
fn ch010_furo_a_exatamente_8_mm_nao_dispara() {
    nao_dispara(&com_furo_manual(10.5), Codigo::FuroPertoDaBorda);
}

#[test]
fn ch010_olha_as_quatro_bordas() {
    let monta = |x: f64, y: f64| {
        let mut c = Cenario::armario();
        c.chapa(LATERAL_DIR)
            .usinagens
            .push(furo(Face::Principal, x, y, 5.0, 8.0));
        c.verificar()
    };
    // Lateral de 720 × 560.
    for (x, y, borda) in [
        (10.4, 300.0, "L1"),
        (709.6, 300.0, "L2"),
        (300.0, 10.4, "C1"),
        (300.0, 549.6, "C2"),
    ] {
        let achados = monta(x, y);
        let a = dispara(&achados, Codigo::FuroPertoDaBorda, &[chapa(LATERAL_DIR)]);
        assert!(a.mensagem.contains(borda), "{borda}: {}", a.mensagem);
    }
    nao_dispara(&monta(709.5, 549.5), Codigo::FuroPertoDaBorda);
}

#[test]
fn ch010_furo_de_borda_nao_entra() {
    let mut c = Cenario::armario();
    // Furo de Ø2 pela borda L1, a 1 mm da face (dentro da espessura de 15).
    c.chapa(LATERAL_DIR)
        .usinagens
        .push(furo(Face::L1, 300.0, 2.0, 2.0, 8.0));
    nao_dispara(&c.verificar(), Codigo::FuroPertoDaBorda);
}

#[test]
fn ch010_furo_que_sai_da_peca_e_assunto_do_erro_e_nao_repete() {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_DIR)
        .usinagens
        .push(furo(Face::Principal, 2.0, 300.0, 5.0, 8.0));
    let achados = c.verificar();
    dispara(&achados, Codigo::UsinagemForaDaPeca, &[chapa(LATERAL_DIR)]);
    nao_dispara(&achados, Codigo::FuroPertoDaBorda);
}

#[test]
fn ch010_o_caneco_da_dobradica_fica_isento_mas_o_manual_igual_nao() {
    // O armário correto tem o caneco a 5 mm da borda da porta e não gera aviso (ver o teste
    // do armário correto). O mesmo furo, manual, gera.
    let mut c = Cenario::armario();
    c.chapa(PORTA)
        .usinagens
        .push(furo(Face::Principal, 300.0, 22.5, 35.0, 12.5));
    let achados = c.verificar();
    let a = dispara(&achados, Codigo::FuroPertoDaBorda, &[chapa(PORTA)]);
    assert!(a.mensagem.contains("5,0 mm"), "{}", a.mensagem);
}

#[test]
fn ch010_limite_vem_do_padrao_do_movel() {
    let mut c = Cenario::armario();
    c.receita().padrao.limites.distancia_minima_furo_borda = mm(5.0);
    c.chapa(LATERAL_DIR)
        .usinagens
        .push(furo(Face::Principal, 300.0, 10.4, 5.0, 8.0));
    nao_dispara(&c.verificar(), Codigo::FuroPertoDaBorda);
}

// ---------- CH011: prateleira com vão livre grande ----------

fn com_prateleira(vao: f64, material: u128) -> Vec<chapas::verificacao::Achado> {
    let mut c = Cenario::armario();
    let espessura = if material == MDF15 { 15.0 } else { 18.0 };
    let p = chapa_alinhada(
        Papel::PrateleiraRegulavel,
        7,
        [vao, 540.0, espessura],
        [(0, true), (1, true), (2, true)],
        [15.0, 0.0, 300.0],
        material,
    );
    c.chapas.insert(410, p);
    c.verificar()
}

#[test]
fn ch011_prateleira_acima_do_limite_dispara() {
    let achados = com_prateleira(900.1, MDF15);
    let a = dispara(&achados, Codigo::PrateleiraComVaoGrande, &[chapa(410)]);
    assert_eq!(a.nivel, Nivel::Aviso);
    assert!(a.mensagem.contains("900,1 mm"), "{}", a.mensagem);
    assert!(a.mensagem.contains("900,0 mm"), "{}", a.mensagem);
}

#[test]
fn ch011_prateleira_no_limite_nao_dispara() {
    nao_dispara(
        &com_prateleira(900.0, MDF15),
        Codigo::PrateleiraComVaoGrande,
    );
}

#[test]
fn ch011_o_limite_depende_da_espessura() {
    // Em 18 mm o limite é 1000 mm.
    nao_dispara(
        &com_prateleira(1000.0, MDF18),
        Codigo::PrateleiraComVaoGrande,
    );
    dispara(
        &com_prateleira(1000.1, MDF18),
        Codigo::PrateleiraComVaoGrande,
        &[chapa(410)],
    );
}

#[test]
fn ch011_prateleira_fixa_tambem_conta_e_o_vao_e_o_de_x_no_movel() {
    let mut c = Cenario::armario();
    // Prateleira girada: comprimento ao longo de Y (profundidade) e largura ao longo de X.
    // A espessura vai para baixo, para a troca de eixos ser rotação de verdade.
    let p = chapa_alinhada(
        Papel::PrateleiraFixa,
        7,
        [540.0, 950.0, 15.0],
        [(1, true), (0, true), (2, false)],
        [15.0, 0.0, 300.0],
        MDF15,
    );
    c.chapas.insert(410, p);
    dispara(
        &c.verificar(),
        Codigo::PrateleiraComVaoGrande,
        &[chapa(410)],
    );
}

#[test]
fn ch011_espessura_sem_limite_cadastrado_nao_avalia() {
    let mut c = Cenario::armario();
    c.receita().padrao.limites.vao_maximo_prateleira.clear();
    let p = chapa_alinhada(
        Papel::PrateleiraFixa,
        7,
        [2000.0, 540.0, 15.0],
        [(0, true), (1, true), (2, true)],
        [15.0, 0.0, 300.0],
        MDF15,
    );
    c.chapas.insert(410, p);
    nao_dispara(&c.verificar(), Codigo::PrateleiraComVaoGrande);
}

// ---------- CH012: porta com poucas dobradiças ----------

#[test]
fn ch012_porta_com_menos_dobradicas_que_a_tabela_dispara() {
    // Porta de 717 mm de altura: a tabela pede 2. Com 1 dispara.
    let mut c = Cenario::armario();
    c.remover_ferragem(DOB2);
    let achados = c.verificar();
    let a = dispara(
        &achados,
        Codigo::PortaComPoucasDobradicas,
        &[chapa(PORTA), ferragem(DOB1)],
    );
    assert_eq!(a.nivel, Nivel::Aviso);
    assert!(a.mensagem.contains("1 dobradiça"), "{}", a.mensagem);
    assert!(a.mensagem.contains("pede 2"), "{}", a.mensagem);
}

#[test]
fn ch012_quantidade_igual_a_da_tabela_nao_dispara() {
    nao_dispara(
        &Cenario::armario().verificar(),
        Codigo::PortaComPoucasDobradicas,
    );
}

#[test]
fn ch012_a_altura_decide_a_faixa_da_tabela() {
    // Até 900 mm: 2; acima: 3. A porta tem 2 dobradiças.
    let monta = |altura: f64| {
        let mut c = Cenario::armario();
        c.chapa(PORTA).comprimento = mm(altura);
        c.verificar()
    };
    nao_dispara(&monta(900.0), Codigo::PortaComPoucasDobradicas);
    let achados = monta(900.1);
    dispara(
        &achados,
        Codigo::PortaComPoucasDobradicas,
        &[chapa(PORTA), ferragem(DOB1), ferragem(DOB2)],
    );
}

#[test]
fn ch021_porta_sem_nenhuma_dobradica_e_erro_e_nao_ch012() {
    // Achado 1 da revisão: porta de receita sem nenhuma dobradiça é erro (CH021), não o aviso
    // de "poucas dobradiças"; com ou sem dobradiça indicada na frente.
    let mut c = Cenario::armario();
    c.remover_ferragem(DOB1);
    c.remover_ferragem(DOB2);
    let achados = c.verificar();
    dispara(&achados, Codigo::PortaSemDobradica, &[chapa(PORTA)]);
    nao_dispara(&achados, Codigo::PortaComPoucasDobradicas);
    c.receita().trechos[0].frentes[0].dobradica = None;
    let achados = c.verificar();
    dispara(&achados, Codigo::PortaSemDobradica, &[chapa(PORTA)]);
    nao_dispara(&achados, Codigo::PortaComPoucasDobradicas);
}

#[test]
fn ch012_basculante_conta_pela_largura() {
    // Largura da porta de 950 mm, altura de 717: porta de abrir pede 2, basculante pede 3.
    let monta = |tipo: TipoFrente| {
        let mut c = Cenario::armario();
        c.chapa(PORTA).largura = mm(950.0);
        c.receita().trechos[0].frentes[0].tipo = tipo;
        c.verificar()
    };
    nao_dispara(
        &monta(TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        }),
        Codigo::PortaComPoucasDobradicas,
    );
    dispara(
        &monta(TipoFrente::Basculante),
        Codigo::PortaComPoucasDobradicas,
        &[chapa(PORTA), ferragem(DOB1), ferragem(DOB2)],
    );
}

// ---------- CH013: porta larga ----------

#[test]
fn ch013_porta_mais_larga_que_o_limite_dispara() {
    let monta = |largura: f64| {
        let mut c = Cenario::armario();
        c.chapa(PORTA).largura = mm(largura);
        c.verificar()
    };
    let achados = monta(600.1);
    let a = dispara(&achados, Codigo::PortaLarga, &[chapa(PORTA)]);
    assert!(a.mensagem.contains("600,1 mm"), "{}", a.mensagem);
    assert!(a.mensagem.contains("600,0 mm"), "{}", a.mensagem);
    // Porta única de móvel reto: a saída é o par de portas, como sempre.
    assert!(a.mensagem.contains("par de portas"), "{}", a.mensagem);
    assert!(!a.mensagem.contains("porta de canto"), "{}", a.mensagem);
    // No limite exato, não.
    nao_dispara(&monta(600.0), Codigo::PortaLarga);
}

#[test]
fn ch013_so_porta_conta_e_o_limite_vem_do_padrao() {
    let mut c = Cenario::armario();
    c.receita().padrao.limites.largura_maxima_porta = mm(500.0);
    let achados = c.verificar();
    dispara(&achados, Codigo::PortaLarga, &[chapa(PORTA)]);
    // A base tem 570 mm de largura e não é porta.
    assert_eq!(do_codigo(&achados, Codigo::PortaLarga).len(), 1);
}

// ---------- CH014: frentes vizinhas com veio diferente ----------

/// Duas portas de 297 mm lado a lado, com a folga dada entre elas.
fn par_de_portas(folga: f64, veio_da_segunda: Veio) -> Cenario {
    let mut c = Cenario::armario();
    c.remover_ferragem(DOB1);
    c.remover_ferragem(DOB2);
    c.receita().trechos[0].frentes[0].dobradica = None;
    let mut primeira = chapa_alinhada(
        Papel::Porta,
        1,
        [717.0, 297.0, 18.0],
        [(2, true), (0, true), (1, true)],
        [1.5, -18.0, 1.5],
        MDF18,
    );
    primeira.veio = Veio::Comprimento;
    primeira.fitas = Fitas::todas(Some(id(FITA)));
    let mut segunda = chapa_alinhada(
        Papel::Porta,
        1,
        [717.0, 297.0, 18.0],
        [(2, true), (0, true), (1, true)],
        [1.5 + 297.0 + folga, -18.0, 1.5],
        MDF18,
    );
    segunda.origem = Origem::Gerada {
        chave: Chave::nova(1, Papel::Porta, 1),
    };
    segunda.veio = veio_da_segunda;
    segunda.fitas = Fitas::todas(Some(id(FITA)));
    c.chapas.insert(PORTA, primeira);
    c.chapas.insert(411, segunda);
    c
}

#[test]
fn ch014_frentes_vizinhas_com_veio_em_sentidos_diferentes_dispara() {
    // A segunda porta tem o veio ao longo da largura dela (horizontal no móvel).
    let achados = par_de_portas(3.0, Veio::Largura).verificar();
    let a = dispara(
        &achados,
        Codigo::FrentesComVeioDiferente,
        &[chapa(PORTA), chapa(411)],
    );
    assert!(a.mensagem.contains("na vertical"), "{}", a.mensagem);
    assert!(a.mensagem.contains("na horizontal"), "{}", a.mensagem);
}

#[test]
fn ch014_mesmo_sentido_nao_dispara() {
    nao_dispara(
        &par_de_portas(3.0, Veio::Comprimento).verificar(),
        Codigo::FrentesComVeioDiferente,
    );
}

#[test]
fn ch014_o_sentido_conta_no_espaco_do_movel_e_nao_o_nome_do_veio() {
    // Porta girada: a largura dela fica na vertical. Veio "Largura" na segunda porta passa a
    // ser vertical, igual ao da primeira ("Comprimento", vertical).
    let mut c = par_de_portas(3.0, Veio::Largura);
    let segunda = c.chapa(411);
    segunda.comprimento = mm(297.0);
    segunda.largura = mm(717.0);
    *segunda = {
        let mut girada = chapa_alinhada(
            Papel::Porta,
            1,
            [297.0, 717.0, 18.0],
            // Local x na horizontal (X), local y na vertical (Z).
            [(0, true), (2, true), (1, false)],
            [1.5 + 297.0 + 3.0, -18.0, 1.5],
            MDF18,
        );
        girada.origem = Origem::Gerada {
            chave: Chave::nova(1, Papel::Porta, 1),
        };
        girada.veio = Veio::Largura;
        girada.fitas = Fitas::todas(Some(id(FITA)));
        girada
    };
    nao_dispara(&c.verificar(), Codigo::FrentesComVeioDiferente);
}

#[test]
fn ch014_frentes_afastadas_ou_so_de_canto_nao_sao_vizinhas() {
    // Folga de 3 mm entre portas: vizinhas. Com 3,1 mm já passa da folga do padrão (3 mm mais
    // 0,05 mm de tolerância).
    nao_dispara(
        &par_de_portas(3.1, Veio::Largura).verificar(),
        Codigo::FrentesComVeioDiferente,
    );
    // Segunda porta mais alta, só tocando o canto da primeira.
    let mut c = par_de_portas(3.0, Veio::Largura);
    c.chapa(411).posicao.translacao[2] = 1.5 + 717.0 + 3.0;
    nao_dispara(&c.verificar(), Codigo::FrentesComVeioDiferente);
}

#[test]
fn ch014_material_sem_veio_ou_veio_indiferente_nao_conta() {
    let mut c = par_de_portas(3.0, Veio::Largura);
    if let TipoMaterial::Chapa { tem_veio, .. } = &mut c.material(MDF18).tipo {
        *tem_veio = false;
    }
    nao_dispara(&c.verificar(), Codigo::FrentesComVeioDiferente);
    nao_dispara(
        &par_de_portas(3.0, Veio::Indiferente).verificar(),
        Codigo::FrentesComVeioDiferente,
    );
}

// ---------- CH015: borda à vista sem fita ----------

#[test]
fn ch015_borda_da_frente_da_caixa_sem_fita_dispara() {
    let mut c = Cenario::armario();
    c.chapa(BASE).fitas.c1 = None;
    let achados = c.verificar();
    let a = dispara(&achados, Codigo::BordaAVistaSemFita, &[chapa(BASE)]);
    assert_eq!(a.nivel, Nivel::Aviso);
    assert!(a.mensagem.contains("C1"), "{}", a.mensagem);
    // A borda dos fundos não precisa de fita: só uma achado, a da frente.
    assert_eq!(do_codigo(&achados, Codigo::BordaAVistaSemFita).len(), 1);
}

#[test]
fn ch015_com_a_fita_na_frente_e_sem_nas_outras_nao_dispara() {
    // O armário correto só tem fita na frente da caixa.
    nao_dispara(&Cenario::armario().verificar(), Codigo::BordaAVistaSemFita);
}

#[test]
fn ch015_frente_pede_as_quatro_bordas() {
    let mut c = Cenario::armario();
    c.chapa(PORTA).fitas.l2 = None;
    let achados = c.verificar();
    let a = dispara(&achados, Codigo::BordaAVistaSemFita, &[chapa(PORTA)]);
    assert!(a.mensagem.contains("L2"), "{}", a.mensagem);
}

#[test]
fn ch015_lateral_a_vista_pede_tres_bordas() {
    let mut c = Cenario::armario();
    c.receita().trechos[0].caixa.lateral_a_vista = [true, false];
    // Só a frente tem fita: faltam as duas bordas curtas (topo e base da lateral); a traseira
    // não precisa.
    let achados = c.verificar();
    let a = dispara(&achados, Codigo::BordaAVistaSemFita, &[chapa(LATERAL_ESQ)]);
    assert!(a.mensagem.contains("L1, L2"), "{}", a.mensagem);
    assert!(!a.mensagem.contains("C2"), "{}", a.mensagem);
    // A direita não está à vista.
    assert!(
        do_codigo(&achados, Codigo::BordaAVistaSemFita)
            .iter()
            .all(|a| a.objetos != vec![chapa(LATERAL_DIR)])
    );
    let l = c.chapa(LATERAL_ESQ);
    l.fitas.l1 = Some(id(FITA));
    l.fitas.l2 = Some(id(FITA));
    nao_dispara(&c.verificar(), Codigo::BordaAVistaSemFita);
}

#[test]
fn ch015_regra_do_padrao_manda() {
    let mut c = Cenario::armario();
    c.receita().padrao.fita.caixa = BordasComFita::Nenhuma;
    c.chapa(BASE).fitas.c1 = None;
    nao_dispara(&c.verificar(), Codigo::BordaAVistaSemFita);
    c.receita().padrao.fita.caixa = BordasComFita::Todas;
    dispara(&c.verificar(), Codigo::BordaAVistaSemFita, &[chapa(BASE)]);
}

#[test]
fn ch015_movel_livre_nao_avalia() {
    let mut c = Cenario::armario();
    c.chapa(BASE).fitas.c1 = None;
    c.chapa(PORTA).fitas = Fitas::default();
    c.tornar_livre();
    nao_dispara(&c.verificar(), Codigo::BordaAVistaSemFita);
}

// ---------- CH016: chapas que se atravessam ----------

#[test]
fn ch016_chapas_que_se_atravessam_disparam() {
    // A base entra 5 mm na lateral esquerda.
    let mut c = Cenario::armario();
    c.chapa(BASE).posicao.translacao[0] = 10.0;
    let achados = c.verificar();
    let a = dispara(
        &achados,
        Codigo::ChapasSeAtravessam,
        &[chapa(LATERAL_ESQ), chapa(BASE)],
    );
    assert_eq!(a.nivel, Nivel::Aviso);
    assert!(a.mensagem.contains("5,0 mm"), "{}", a.mensagem);
}

#[test]
fn ch016_encostar_ou_entrar_dentro_da_tolerancia_nao_dispara() {
    // Encostadas: o armário correto. Entrando 0,04 mm (menos que a tolerância de 0,05 mm).
    let mut c = Cenario::armario();
    c.chapa(BASE).posicao.translacao[0] = 14.96;
    nao_dispara(&c.verificar(), Codigo::ChapasSeAtravessam);
    // Entrando 0,06 mm: acusa.
    c.chapa(BASE).posicao.translacao[0] = 14.94;
    dispara(
        &c.verificar(),
        Codigo::ChapasSeAtravessam,
        &[chapa(LATERAL_ESQ), chapa(BASE)],
    );
}

#[test]
fn ch016_fundo_entrando_no_rasgo_e_esperado_mas_alem_da_profundidade_nao() {
    // O fundo do armário correto entra 8 mm em cada rasgo (profundidade 8): sem aviso. Se o
    // fundo entra 10 mm na lateral esquerda, passa da profundidade do rasgo.
    nao_dispara(&Cenario::armario().verificar(), Codigo::ChapasSeAtravessam);
    let mut c = Cenario::armario();
    c.chapa(FUNDO).posicao.translacao[0] = 5.0;
    let achados = c.verificar();
    dispara(
        &achados,
        Codigo::ChapasSeAtravessam,
        &[chapa(LATERAL_ESQ), chapa(FUNDO)],
    );
}

#[test]
fn ch016_fundo_sem_rasgo_na_outra_chapa_e_aviso() {
    let mut c = Cenario::armario();
    c.chapa(TAMPO).usinagens.clear();
    dispara(
        &c.verificar(),
        Codigo::ChapasSeAtravessam,
        &[chapa(TAMPO), chapa(FUNDO)],
    );
}

#[test]
fn ch016_rotacao_fora_de_90_graus_nao_e_avaliada() {
    let mut c = Cenario::armario();
    c.chapa(BASE).posicao = Transformacao::rotacao_z(30.0).com_translacao(15.0, 0.0, 0.0);
    // A base girada em 30° não é avaliada: nenhum achado de travessia envolve a base.
    let achados = c.verificar();
    assert!(
        do_codigo(&achados, Codigo::ChapasSeAtravessam)
            .iter()
            .all(|a| !a.objetos.contains(&chapa(BASE)))
    );
}

// ---------- CH017: ajuste órfão ----------

fn ajuste_em(chave: Chave, ferragem: bool, mudanca: Mudanca) -> Ajuste {
    Ajuste {
        alvo: if ferragem {
            Alvo::Ferragem(chave_ferragem(TipoFerragem::Dobradica, chave))
        } else {
            Alvo::Chapa(chave)
        },
        mudanca,
    }
}

fn previsao_da_receita() -> PrevisaoFalsa {
    let mut p = ChavesPrevistas::default();
    for papel in [
        Papel::LateralEsquerda,
        Papel::LateralDireita,
        Papel::Base,
        Papel::Tampo,
        Papel::Fundo,
    ] {
        p.chapas.insert(Chave::nova(0, papel, 0));
    }
    p.chapas.insert(Chave::nova(1, Papel::Porta, 0));
    p.ferragens.insert(chave_ferragem(
        TipoFerragem::Dobradica,
        Chave::nova(1, Papel::Porta, 0),
    ));
    p.ferragens.insert(chave_ferragem(
        TipoFerragem::Dobradica,
        Chave::nova(1, Papel::Porta, 1),
    ));
    PrevisaoFalsa(Some(p))
}

fn verificar_com_previsao(
    c: &Cenario,
    previsao: &PrevisaoFalsa,
) -> Vec<chapas::verificacao::Achado> {
    verificar_com(&c.construir(), &Contexto::default().com_previsao(previsao))
}

#[test]
fn ch017_ajuste_cuja_chave_nao_e_mais_gerada_dispara() {
    let mut c = Cenario::armario();
    c.movel().ajustes = vec![
        ajuste_em(
            Chave::nova(9, Papel::PrateleiraRegulavel, 2),
            false,
            Mudanca::Suprimir,
        ),
        ajuste_em(
            Chave::nova(8, Papel::Porta, 0),
            true,
            Mudanca::Reposicionar(mm(10.0)),
        ),
    ];
    let achados = verificar_com_previsao(&c, &previsao_da_receita());
    let a = dispara(&achados, Codigo::AjusteOrfao, &[movel()]);
    assert_eq!(a.nivel, Nivel::Aviso);
    assert!(
        a.mensagem.contains("nó 9 / prateleira regulável / 2"),
        "{}",
        a.mensagem
    );
    assert!(a.mensagem.contains("supressão"), "{}", a.mensagem);
    assert!(a.mensagem.contains("ferragem"), "{}", a.mensagem);
    assert!(a.mensagem.contains("nó 8 / porta / 0"), "{}", a.mensagem);
}

#[test]
fn ch017_ajuste_com_chave_prevista_nao_dispara() {
    let mut c = Cenario::armario();
    c.movel().ajustes = vec![
        ajuste_em(
            Chave::nova(1, Papel::Porta, 0),
            false,
            Mudanca::Veio(Veio::Largura),
        ),
        ajuste_em(
            Chave::nova(1, Papel::Porta, 1),
            true,
            Mudanca::Reposicionar(mm(10.0)),
        ),
    ];
    nao_dispara(
        &verificar_com_previsao(&c, &previsao_da_receita()),
        Codigo::AjusteOrfao,
    );
}

#[test]
fn ch017_chapa_suprimida_nao_deixa_os_outros_ajustes_orfaos() {
    // A previsão é antes dos ajustes: a chapa suprimida continua prevista.
    let mut c = Cenario::armario();
    let chave = Chave::nova(0, Papel::Tampo, 0);
    c.movel().ajustes = vec![
        ajuste_em(chave.clone(), false, Mudanca::Suprimir),
        ajuste_em(chave, false, Mudanca::Nota("sem tampo".into())),
    ];
    nao_dispara(
        &verificar_com_previsao(&c, &previsao_da_receita()),
        Codigo::AjusteOrfao,
    );
}

#[test]
fn ch017_sem_previsao_ou_sem_receita_nao_avalia() {
    let mut c = Cenario::armario();
    c.movel().ajustes = vec![ajuste_em(
        Chave::nova(9, Papel::Base, 0),
        false,
        Mudanca::Suprimir,
    )];
    // Previsão espelho do cenário (prevê o alvo do ajuste).
    nao_dispara(&c.verificar(), Codigo::AjusteOrfao);
    // A previsão não sabe prever este móvel.
    nao_dispara(
        &verificar_com_previsao(&c, &PrevisaoFalsa(None)),
        Codigo::AjusteOrfao,
    );
    // Móvel livre.
    c.tornar_livre();
    nao_dispara(
        &verificar_com_previsao(&c, &previsao_da_receita()),
        Codigo::AjusteOrfao,
    );
}
