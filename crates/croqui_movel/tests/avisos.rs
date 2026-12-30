//! Avisos do móvel na parede (`avisos`): um teste por aviso, com o caso que avisa e o vizinho que
//! não avisa; a ordem da lista; as frases por inteiro. Números escritos à mão.
//!
//! Na parede de baixo da `cena`, vista de dentro, a distância de um ponto é `4075 − posicao` e a de
//! uma abertura é `4075 − posicao − largura` (a origem da parede é 4075).

mod comum;

use chapas::IdsAleatorios;
use comum::{
    Cena, Planta, Sentido, balcao_em_l, cena, chapa, face_de, mover_linha_x, mover_linha_y, perto,
    planta, pt, ret, sala_girada,
};
use croqui::elevacao::{Canto, Face, face, face_no_toque};
use croqui_movel::{
    AvisoDoMovel, MovelDaFace, Retangulo, TipoDeMovel, avisos, criar_movel, moveis_da_face,
};
use editor::Sessao;
use modelo::{
    Abertura, ApoioDoPonto, Chapa, Fase, Fitas, Id, LadoReferencia, Movel, Origem, Papel, Ponto,
    TipoAbertura, TipoDePonto, Transformacao, Veio,
};
use modelo::{LadoDoArremate, LadoDoTamponamento, Medida, Parede, PontoPlanta};

/// O lado de referência que faz o ponto aparecer na face da parede de baixo da `cena`.
const LADO_QUE_APARECE: bool = true;

/// Cria o móvel na face da parede de baixo da `cena` (toque em x 2000, y −75).
fn criar(c: &mut Cena, tipo: TipoDeMovel, r: Retangulo) -> Id<Movel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) =
        criar_movel(&mut c.projeto, &f, tipo, &r, &mut IdsAleatorios).expect("o móvel é criado");
    criado.movel
}

/// Uma abertura da parede de baixo, com a `distancia` do canto esquerdo da face.
fn abertura(
    c: &mut Cena,
    distancia: f64,
    largura: f64,
    altura: f64,
    peitoril: f64,
    tipo: TipoAbertura,
    fase: Fase,
) -> Id<Abertura> {
    let baixo = c.baixo;
    let posicao = 4075.0 - distancia - largura;
    c.projeto
        .transacao("abertura de teste", |tx| {
            Ok(tx.inserir(Abertura {
                parede: baixo,
                tipo,
                posicao,
                largura,
                altura,
                peitoril,
                sentido: None,
                detalhe: None,
                fase,
                etiquetas: vec![],
            }))
        })
        .expect("abertura de teste")
        .0
}

/// Um ponto apoiado numa parede, na posição `posicao` (mm do início da parede), com o lado dado.
fn ponto_em(
    c: &mut Cena,
    parede: Id<modelo::Parede>,
    posicao: f64,
    lado_referencia: bool,
    altura: Option<f64>,
    tipo: TipoDePonto,
) -> Id<Ponto> {
    c.projeto
        .transacao("ponto de teste", |tx| {
            Ok(tx.inserir(Ponto {
                tipo,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao,
                    lado_referencia,
                },
                altura,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("ponto de teste")
        .0
}

/// Um ponto na parede de baixo, a `distancia` do canto esquerdo da face (que aparece na face).
fn ponto(c: &mut Cena, distancia: f64, altura: Option<f64>, tipo: TipoDePonto) -> Id<Ponto> {
    let baixo = c.baixo;
    ponto_em(c, baixo, 4075.0 - distancia, LADO_QUE_APARECE, altura, tipo)
}

/// Os avisos do móvel `id` na face `f` (a face que se passa, já pegada).
fn avisos_na(c: &Cena, f: &Face, id: Id<Movel>) -> Vec<AvisoDoMovel> {
    avisos(&c.projeto, f, id).expect("o móvel está na parede")
}

/// Os avisos do móvel `id` na face da parede de baixo (pegada agora).
fn avisos_de(c: &Cena, id: Id<Movel>) -> Vec<AvisoDoMovel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    avisos_na(c, &f, id)
}

fn balcao(c: &mut Cena, x0: f64, x1: f64) -> Id<Movel> {
    criar(c, TipoDeMovel::Base, ret(x0, x1, 40.0, 870.0))
}

#[test]
fn janela_avisa_o_que_encosta_nela_e_nao_o_balcao_baixo() {
    // Janela de 800 a 500 mm do canto, peitoril 1100, altura 800 (até 1900).
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    abertura(
        &mut c,
        500.0,
        800.0,
        800.0,
        1100.0,
        TipoAbertura::Janela,
        Fase::Existente,
    );
    assert!(
        avisos_de(&c, balcao_baixo).is_empty(),
        "balcão de 870 não avisa"
    );

    let mut c = cena(0.0);
    let torre = criar(&mut c, TipoDeMovel::Torre, ret(500.0, 1300.0, 40.0, 2100.0));
    let janela = abertura(
        &mut c,
        500.0,
        800.0,
        800.0,
        1100.0,
        TipoAbertura::Janela,
        Fase::Existente,
    );
    assert_eq!(
        avisos_de(&c, torre),
        vec![AvisoDoMovel::NaFrenteDaAbertura {
            abertura: janela,
            tipo: TipoAbertura::Janela,
        }],
        "torre de 2100 avisa a janela"
    );
}

#[test]
fn abertura_em_demolicao_nao_avisa() {
    let mut c = cena(0.0);
    let torre = criar(&mut c, TipoDeMovel::Torre, ret(500.0, 1300.0, 40.0, 2100.0));
    abertura(
        &mut c,
        500.0,
        800.0,
        800.0,
        1100.0,
        TipoAbertura::Janela,
        Fase::Demolir,
    );
    assert!(avisos_de(&c, torre).is_empty());
}

#[test]
fn porta_so_encostada_de_lado_nao_avisa() {
    // Porta de 1300 a 2100: encosta no balcão de 500 a 1300 sem sobrepor (0 mm).
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    abertura(
        &mut c,
        1300.0,
        800.0,
        2100.0,
        0.0,
        TipoAbertura::Porta,
        Fase::Existente,
    );
    assert!(avisos_de(&c, balcao_baixo).is_empty());
}

#[test]
fn porta_que_sobrepoe_avisa_na_frente_de_uma_porta() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    let porta = abertura(
        &mut c,
        1000.0,
        800.0,
        2100.0,
        0.0,
        TipoAbertura::Porta,
        Fase::Existente,
    );
    assert_eq!(
        avisos_de(&c, balcao_baixo),
        vec![AvisoDoMovel::NaFrenteDaAbertura {
            abertura: porta,
            tipo: TipoAbertura::Porta,
        }]
    );
}

#[test]
fn ponto_na_borda_exata_avisa_e_um_milimetro_fora_nao() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    let na_borda = ponto(&mut c, 500.0, Some(400.0), TipoDePonto::TomadaBaixa);
    assert_eq!(
        avisos_de(&c, balcao_baixo),
        vec![AvisoDoMovel::CobrePonto {
            ponto: na_borda,
            tipo: TipoDePonto::TomadaBaixa,
            altura_a_definir: false,
        }]
    );

    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    ponto(&mut c, 499.0, Some(400.0), TipoDePonto::TomadaBaixa);
    ponto(&mut c, 1301.0, Some(400.0), TipoDePonto::TomadaBaixa);
    assert!(
        avisos_de(&c, balcao_baixo).is_empty(),
        "1 mm fora não avisa"
    );
}

#[test]
fn ponto_a_1100_do_piso_atras_de_balcao_de_870_nao_avisa() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    ponto(&mut c, 800.0, Some(1100.0), TipoDePonto::TomadaAlta);
    assert!(avisos_de(&c, balcao_baixo).is_empty());
}

#[test]
fn ponto_sem_altura_avisa_com_altura_a_definir() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    let sem_altura = ponto(&mut c, 800.0, None, TipoDePonto::TomadaBaixa);
    let avisos = avisos_de(&c, balcao_baixo);
    assert_eq!(
        avisos,
        vec![AvisoDoMovel::CobrePonto {
            ponto: sem_altura,
            tipo: TipoDePonto::TomadaBaixa,
            altura_a_definir: true,
        }]
    );
    assert_eq!(
        avisos[0].frase(),
        "Tomada baixa pode ficar atrás do móvel: altura a definir."
    );
}

#[test]
fn ponto_do_outro_lado_da_parede_nao_avisa() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    let baixo = c.baixo;
    ponto_em(
        &mut c,
        baixo,
        4075.0 - 800.0,
        !LADO_QUE_APARECE,
        Some(400.0),
        TipoDePonto::TomadaBaixa,
    );
    assert!(avisos_de(&c, balcao_baixo).is_empty());
}

#[test]
fn movel_de_2800_em_pe_direito_2700_avisa_100() {
    let mut c = cena(0.0);
    let torre = criar(&mut c, TipoDeMovel::Torre, ret(500.0, 1300.0, 40.0, 2800.0));
    let avisos = avisos_de(&c, torre);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    match avisos[0] {
        AvisoDoMovel::PassaDoPeDireito { quanto } => {
            assert!(perto(quanto, 100.0), "quanto {quanto}")
        }
        ref outro => panic!("aviso inesperado: {outro:?}"),
    }
}

#[test]
fn dois_balcoes_lado_a_lado_nao_avisam() {
    let mut c = cena(0.0);
    let esquerdo = balcao(&mut c, 500.0, 1300.0);
    let direito = balcao(&mut c, 1300.0, 2100.0);
    assert!(avisos_de(&c, esquerdo).is_empty());
    assert!(avisos_de(&c, direito).is_empty());
}

#[test]
fn dois_balcoes_sobrepostos_avisam_cada_um_com_o_nome_do_outro() {
    let mut c = cena(0.0);
    let primeiro = balcao(&mut c, 500.0, 1300.0);
    let segundo = balcao(&mut c, 1200.0, 2000.0);
    assert_eq!(
        avisos_de(&c, primeiro),
        vec![AvisoDoMovel::NoLugarDeOutroMovel {
            movel: segundo,
            nome: "Balcão".into(),
        }]
    );
    assert_eq!(
        avisos_de(&c, segundo),
        vec![AvisoDoMovel::NoLugarDeOutroMovel {
            movel: primeiro,
            nome: "Balcão".into(),
        }]
    );
}

#[test]
fn aereo_sobre_balcao_nao_avisa() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    let aereo = criar(
        &mut c,
        TipoDeMovel::Aereo,
        ret(500.0, 1300.0, 1400.0, 2100.0),
    );
    assert!(avisos_de(&c, balcao_baixo).is_empty());
    assert!(avisos_de(&c, aereo).is_empty());
}

#[test]
fn parede_que_andou_para_fora_avisa_120_mm_da_parede() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    mover_linha_y(&mut c.projeto, -75.0, -195.0);
    let avisos = {
        let f = face_de(&c, c.baixo, 2000.0, -195.0);
        avisos_na(&c, &f, balcao_baixo)
    };
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].frase(), "O móvel está a 120 mm da parede.");
}

#[test]
fn parede_que_andou_para_dentro_avisa_120_mm_para_dentro() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    mover_linha_y(&mut c.projeto, -75.0, 45.0);
    let avisos = {
        let f = face_de(&c, c.baixo, 2000.0, 45.0);
        avisos_na(&c, &f, balcao_baixo)
    };
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(
        avisos[0].frase(),
        "O móvel está 120 mm para dentro da parede."
    );
}

#[test]
fn parede_que_encolheu_faz_o_movel_passar_do_canto_direito() {
    // Balcão de x 0 a 800 do mundo (o canto direito de quem olha é o x = 0). A parede do lado
    // oeste anda 120 mm para leste: a face fica 120 mm mais estreita e o balcão passa do canto.
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 3200.0, 4000.0);
    mover_linha_x(&mut c.projeto, -75.0, 45.0);
    let avisos = {
        let f = face_de(&c, c.baixo, 2000.0, -75.0);
        avisos_na(&c, &f, balcao_baixo)
    };
    assert_eq!(
        avisos,
        vec![AvisoDoMovel::PassaDoCanto {
            canto: Canto::Direito,
            quanto: 120.0,
        }]
    );
    assert_eq!(
        avisos[0].frase(),
        "O móvel passa 120 mm do canto direito da parede."
    );
}

#[test]
fn ordem_da_lista_com_abertura_ponto_e_movel_juntos() {
    // Balcão de 500 a 1300. Ponto em 700 (altura 400); porta de 1000 a 1800 e ponto em 1000
    // (empate: a porta vem antes); outro balcão de 1200 a 2000.
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    let ponto_700 = ponto(&mut c, 700.0, Some(400.0), TipoDePonto::TomadaBaixa);
    let porta = abertura(
        &mut c,
        1000.0,
        800.0,
        2100.0,
        0.0,
        TipoAbertura::Porta,
        Fase::Existente,
    );
    let ponto_1000 = ponto(&mut c, 1000.0, Some(400.0), TipoDePonto::Interruptor);
    let outro = balcao(&mut c, 1200.0, 2000.0);
    assert_eq!(
        avisos_de(&c, balcao_baixo),
        vec![
            AvisoDoMovel::CobrePonto {
                ponto: ponto_700,
                tipo: TipoDePonto::TomadaBaixa,
                altura_a_definir: false,
            },
            AvisoDoMovel::NaFrenteDaAbertura {
                abertura: porta,
                tipo: TipoAbertura::Porta,
            },
            AvisoDoMovel::CobrePonto {
                ponto: ponto_1000,
                tipo: TipoDePonto::Interruptor,
                altura_a_definir: false,
            },
            AvisoDoMovel::NoLugarDeOutroMovel {
                movel: outro,
                nome: "Balcão".into(),
            },
        ]
    );
}

#[test]
fn frases_por_inteiro() {
    let id_movel = Id::novo();
    let id_ponto = Id::novo();
    let id_abertura = Id::novo();
    assert_eq!(
        AvisoDoMovel::PassaDoCanto {
            canto: Canto::Esquerdo,
            quanto: 120.0
        }
        .frase(),
        "O móvel passa 120 mm do canto esquerdo da parede."
    );
    assert_eq!(
        AvisoDoMovel::PassaDoCanto {
            canto: Canto::Direito,
            quanto: 12.5
        }
        .frase(),
        "O móvel passa 12,5 mm do canto direito da parede."
    );
    assert_eq!(
        AvisoDoMovel::PassaDoPeDireito { quanto: 50.0 }.frase(),
        "O móvel passa 50 mm do pé-direito."
    );
    assert_eq!(
        AvisoDoMovel::LongeDaParede { quanto: 120.0 }.frase(),
        "O móvel está a 120 mm da parede."
    );
    assert_eq!(
        AvisoDoMovel::DentroDaParede { quanto: 120.0 }.frase(),
        "O móvel está 120 mm para dentro da parede."
    );
    assert_eq!(
        AvisoDoMovel::NaFrenteDaAbertura {
            abertura: id_abertura,
            tipo: TipoAbertura::Porta
        }
        .frase(),
        "O móvel fica na frente de uma porta."
    );
    assert_eq!(
        AvisoDoMovel::NaFrenteDaAbertura {
            abertura: id_abertura,
            tipo: TipoAbertura::Janela
        }
        .frase(),
        "O móvel fica na frente de uma janela."
    );
    assert_eq!(
        AvisoDoMovel::NaFrenteDaAbertura {
            abertura: id_abertura,
            tipo: TipoAbertura::Vao
        }
        .frase(),
        "O móvel fica na frente de um vão."
    );
    assert_eq!(
        AvisoDoMovel::CobrePonto {
            ponto: id_ponto,
            tipo: TipoDePonto::TomadaBaixa,
            altura_a_definir: false
        }
        .frase(),
        "Tomada baixa fica atrás do móvel."
    );
    assert_eq!(
        AvisoDoMovel::CobrePonto {
            ponto: id_ponto,
            tipo: TipoDePonto::TomadaBaixa,
            altura_a_definir: true
        }
        .frase(),
        "Tomada baixa pode ficar atrás do móvel: altura a definir."
    );
    assert_eq!(
        AvisoDoMovel::NoLugarDeOutroMovel {
            movel: id_movel,
            nome: "Balcão".into()
        }
        .frase(),
        "O móvel ocupa o mesmo lugar de \"Balcão\"."
    );
}

#[test]
fn movel_que_nao_esta_na_parede_recusa() {
    let mut c = cena(0.0);
    balcao(&mut c, 500.0, 1300.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let erro = avisos(&c.projeto, &f, Id::novo()).expect_err("o móvel não está nesta parede");
    assert_eq!(erro, "Esse móvel não está nesta parede.");
}

#[test]
fn ponto_na_borda_do_balcao_na_sala_girada_avisa() {
    // Sala girada 30 graus: a conta em ponto flutuante pode dar 499,9999999999 para a borda de 500
    // (ou 1300,0000000001 para a de 1300). Os pontos nas duas bordas têm de avisar mesmo assim
    // (a folga de 1e-6 mm).
    for distancia in [500.0, 1300.0] {
        let mut p = sala_girada(Sentido::OesteLeste, LadoReferencia::Centro, 30.0, false);
        let baixo = p.paredes[3];
        let alvo =
            face_no_toque(&p.projeto, p.nivel, baixo, pt(2000.0, -75.0, 30.0)).expect("toque");
        let f = face(&p.projeto, p.nivel, &alvo).expect("face");
        let (criado, _) = criar_movel(
            &mut p.projeto,
            &f,
            TipoDeMovel::Base,
            &ret(500.0, 1300.0, 40.0, 870.0),
            &mut IdsAleatorios,
        )
        .expect("o balcão é criado");
        // Posição na parede = 4075 − distância do canto esquerdo (como em `ponto`).
        let ponto = p
            .projeto
            .transacao("ponto de teste", |tx| {
                Ok(tx.inserir(Ponto {
                    tipo: TipoDePonto::TomadaBaixa,
                    apoio: ApoioDoPonto::Parede {
                        parede: baixo,
                        posicao: 4075.0 - distancia,
                        lado_referencia: LADO_QUE_APARECE,
                    },
                    altura: Some(400.0),
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: vec![],
                }))
            })
            .expect("ponto de teste")
            .0;
        let f = face(&p.projeto, p.nivel, &alvo).expect("face");
        let lista = avisos(&p.projeto, &f, criado.movel).expect("o móvel está na parede");
        assert!(
            lista.contains(&AvisoDoMovel::CobrePonto {
                ponto,
                tipo: TipoDePonto::TomadaBaixa,
                altura_a_definir: false,
            }),
            "ponto a {distancia}: a lista {lista:?}"
        );
    }
}

/// Uma medida em mm, para o editor.
fn medida(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

/// Passa o projeto da cena pelo editor (a parede e o cômodo não mudam).
fn com_o_editor(c: &mut Cena, mudar: impl FnOnce(&mut Sessao)) {
    let mut s = Sessao::com_projeto(c.projeto.clone());
    mudar(&mut s);
    c.projeto = s.projeto().clone();
}

/// O móvel `id` como a face de baixo o vê, com as medidas.
fn medidas_de(c: &Cena, id: Id<Movel>) -> MovelDaFace {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    moveis_da_face(&c.projeto, &f)
        .expect("a face")
        .into_iter()
        .find(|m| m.movel == id)
        .expect("o móvel está na face")
}

#[test]
fn arremate_superior_nao_sobe_a_altura_nem_avisa_o_pe_direito() {
    // Torre de 2600 com arremate no teto de folga 100, em pé-direito 2700: a régua não conta.
    let mut c = cena(0.0);
    let torre = criar(&mut c, TipoDeMovel::Torre, ret(500.0, 1300.0, 40.0, 2600.0));
    com_o_editor(&mut c, |s| {
        s.alternar_arremate(torre, 0, LadoDoArremate::Superior, Some(medida(100.0)))
            .expect("o arremate entra");
    });
    let m = medidas_de(&c, torre);
    assert!(perto(m.base, 0.0), "base {}", m.base);
    assert!(perto(m.altura, 2600.0), "altura {}", m.altura);
    assert!(
        avisos_de(&c, torre).is_empty(),
        "{:?}",
        avisos_de(&c, torre)
    );
}

#[test]
fn tamponamento_de_um_lado_avisa_o_vizinho_que_invade_a_chapa() {
    // Balcão de 500 a 1300 com tamponamento do lado Direito: a chapa vai até 1318 e entra na conta.
    let mut c = cena(0.0);
    let tampado = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    com_o_editor(&mut c, |s| {
        s.alternar_tamponamento(tampado, 0, LadoDoTamponamento::Direito)
            .expect("o tamponamento entra");
    });
    let m = medidas_de(&c, tampado);
    assert!(perto(m.distancia, 500.0), "distancia {}", m.distancia);
    assert!(perto(m.largura, 818.0), "largura {}", m.largura);

    let vizinho = balcao(&mut c, 1300.0, 2100.0);
    assert!(
        avisos_de(&c, vizinho).iter().any(|a| matches!(
            a,
            AvisoDoMovel::NoLugarDeOutroMovel { movel, .. } if *movel == tampado
        )),
        "o vizinho avisa: {:?}",
        avisos_de(&c, vizinho)
    );
    assert!(
        avisos_de(&c, tampado).iter().any(|a| matches!(
            a,
            AvisoDoMovel::NoLugarDeOutroMovel { movel, .. } if *movel == vizinho
        )),
        "o tamponado avisa: {:?}",
        avisos_de(&c, tampado)
    );
}

#[test]
fn tamponamento_de_um_lado_nao_avisa_vizinho_encostado_na_chapa() {
    // Sem sobreposição: o vizinho começa em 1318, onde a chapa termina.
    let mut c = cena(0.0);
    let tampado = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    com_o_editor(&mut c, |s| {
        s.alternar_tamponamento(tampado, 0, LadoDoTamponamento::Direito)
            .expect("o tamponamento entra");
    });
    let vizinho = balcao(&mut c, 1318.0, 2118.0);
    assert!(
        avisos_de(&c, vizinho).is_empty(),
        "{:?}",
        avisos_de(&c, vizinho)
    );
    assert!(
        avisos_de(&c, tampado).is_empty(),
        "{:?}",
        avisos_de(&c, tampado)
    );
}

#[test]
fn parede_solta_sem_comodo_nao_avisa_pe_direito_pela_altura_da_parede() {
    // Parede solta de 1100 de altura, sem cômodo: a altura da parede não é o pé-direito do teto.
    let mut p: Planta = planta(&[(
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(3000.0, 0.0),
        LadoReferencia::Centro,
        150.0,
    )]);
    let parede = p.paredes[0];
    p.projeto
        .transacao("altura da parede", |tx| {
            tx.alterar(parede, |w: &mut Parede| w.altura = 1100.0)?;
            Ok(())
        })
        .expect("altura");
    let alvo = face_no_toque(&p.projeto, p.nivel, parede, PontoPlanta::novo(1500.0, 50.0))
        .expect("o toque acha a face");
    let f = face(&p.projeto, p.nivel, &alvo).expect("a face existe");
    let (criado, _) = criar_movel(
        &mut p.projeto,
        &f,
        TipoDeMovel::Torre,
        &ret(500.0, 1300.0, 40.0, 2100.0),
        &mut IdsAleatorios,
    )
    .expect("a torre é criada");
    let f = face(&p.projeto, p.nivel, &alvo).expect("a face existe");
    let avisos_da_torre = avisos(&p.projeto, &f, criado.movel).expect("o móvel está na parede");
    assert!(avisos_da_torre.is_empty(), "{avisos_da_torre:?}");
}

#[test]
fn parede_que_encolheu_com_o_leste_em_3775_passa_200_do_canto_esquerdo() {
    // Balcão de 100 a 900; a parede do leste vai para x = 3775 e o canto esquerdo fica em 3700.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(100.0, 900.0, 40.0, 870.0));
    mover_linha_x(&mut c.projeto, 4075.0, 3775.0);
    let avisos = avisos_de(&c, id);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    match avisos[0] {
        AvisoDoMovel::PassaDoCanto {
            canto: Canto::Esquerdo,
            quanto,
        } => assert!(perto(quanto, 200.0), "quanto {quanto}"),
        ref outro => panic!("aviso inesperado: {outro:?}"),
    }
}

#[test]
fn arremate_esquerdo_com_folga_30_nao_passa_do_canto() {
    // Balcão de 30 a 830 com arremate à esquerda de folga 30: a régua não passa do canto.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(30.0, 830.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto.clone());
    s.alternar_arremate(id, 0, LadoDoArremate::Esquerdo, Some(medida(30.0)))
        .expect("o arremate entra");
    c.projeto = s.projeto().clone();
    assert!(avisos_de(&c, id).is_empty(), "{:?}", avisos_de(&c, id));
}

/// Um balcão de 300 x 300 mm de costas para a parede de baixo da `cena`, como `movel_livre` mas
/// pequeno: dois tampos de 300 x 300 x 18, a 0 e a 802 (topo a 820). A origem local é o canto da
/// frente do lado leste: no mundo, `x_leste` e `y_frente`. As chapas ocupam x de `x_leste − 300` a
/// `x_leste` e y de `y_frente − 300` a `y_frente`. Cria o móvel e depois muda a posição e a parede
/// numa transação, como `balcao_em_l`.
fn balcao_de_300(c: &mut Cena, x_leste: f64, y_frente: f64) -> Id<Movel> {
    let (amb, baixo) = (c.amb, c.baixo);
    let mm = |v: f64| Medida::de_mm(v).expect("mm");
    let (id, _) = c
        .projeto
        .transacao("balcão de 300", |tx| {
            let material = tx.inserir(chapa("MDF-B18", "MDF Branco 18", 18, false));
            let movel = tx.inserir_movel(Movel {
                ambiente: amb,
                nome: "Pequeno".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: None,
            });
            for z in [0.0, 802.0] {
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Tampo,
                    comprimento: mm(300.0),
                    largura: mm(300.0),
                    espessura: mm(18.0),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao {
                        translacao: [0.0, 0.0, z],
                        ..Transformacao::identidade()
                    },
                    etiquetas: vec![],
                });
            }
            Ok(movel)
        })
        .expect("balcão de 300");
    c.projeto
        .transacao("balcão de 300 na parede", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                m.posicao = Transformacao {
                    translacao: [x_leste, y_frente, 0.0],
                    rotacao: [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
                };
                m.encostado_em = Some(baixo);
            })?;
            Ok(())
        })
        .expect("balcão de 300 na parede");
    id
}

#[test]
fn balcao_no_miolo_do_l_nao_avisa_nenhum_dos_dois() {
    // O L: trecho A de x 2000 a 3500 e y 0 a 560 (as portas dele vão até y 578); trecho B de x 2000
    // a 2560 e y 560 a 1610, com a lateral do lado leste em x 2560 a 2578. A caixa envolvente é x
    // 2000 a 3500 e y 0 a 1610. O balcão de 300 fica em x 2700 a 3000 e y 800 a 1100: na frente de
    // A (folga 800 − 578 = 222 mm), ao lado de B (folga 2700 − 2578 = 122 mm), dentro da caixa
    // envolvente e sem tocar nenhuma chapa do L. Na face: distância 4000 − 3000 = 1000, largura 300
    // e afastamento 1100 − 300 = 800.
    let mut c = cena(0.0);
    let l = balcao_em_l(&mut c);
    let pequeno = balcao_de_300(&mut c, 3000.0, 1100.0);
    assert!(
        !avisos_de(&c, l)
            .iter()
            .any(|a| matches!(a, AvisoDoMovel::NoLugarDeOutroMovel { .. })),
        "o L não avisa o balcão do miolo: {:?}",
        avisos_de(&c, l)
    );
    assert!(
        !avisos_de(&c, pequeno)
            .iter()
            .any(|a| matches!(a, AvisoDoMovel::NoLugarDeOutroMovel { .. })),
        "o balcão do miolo não avisa o L: {:?}",
        avisos_de(&c, pequeno)
    );
}

#[test]
fn balcao_sobre_as_chapas_do_trecho_b_avisa_nos_dois() {
    // O mesmo balcão, 400 mais para o lado de B: x 2300 a 2600 e y 800 a 1100. Ele sobrepõe o tampo
    // de B (x 2000 a 2560, z 100 a 118, e y 628 a 1592) e a lateral dele (x 2560 a 2578, y 611,5 a
    // 1108,5), mais de 1 mm nos três eixos. Na face: distância 4000 − 2600 = 1400 e largura 300.
    let mut c = cena(0.0);
    let l = balcao_em_l(&mut c);
    let pequeno = balcao_de_300(&mut c, 2600.0, 1100.0);
    assert!(
        avisos_de(&c, pequeno).contains(&AvisoDoMovel::NoLugarDeOutroMovel {
            movel: l,
            nome: "Balcão em L".into(),
        }),
        "o balcão avisa o L: {:?}",
        avisos_de(&c, pequeno)
    );
    assert!(
        avisos_de(&c, l).contains(&AvisoDoMovel::NoLugarDeOutroMovel {
            movel: pequeno,
            nome: "Pequeno".into(),
        }),
        "o L avisa o balcão: {:?}",
        avisos_de(&c, l)
    );
}

#[test]
fn registro_de_agua_atras_do_balcao_avisa_como_o_ponto() {
    let mut c = cena(0.0);
    let balcao_baixo = balcao(&mut c, 500.0, 1300.0);
    let registro = ponto(&mut c, 800.0, Some(400.0), TipoDePonto::RegistroDeAgua);
    assert_eq!(
        avisos_de(&c, balcao_baixo),
        vec![AvisoDoMovel::CobrePonto {
            ponto: registro,
            tipo: TipoDePonto::RegistroDeAgua,
            altura_a_definir: false,
        }]
    );
}
