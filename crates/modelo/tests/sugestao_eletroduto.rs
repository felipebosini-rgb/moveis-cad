//! Testes da sugestão de eletrodutos (E4, parte 1): `sugerir_eletrodutos`, `flecha_padrao` e
//! `nivel_do_ponto`, sem tela e sem gravação. Os identificadores são fixos, para que os desempates
//! saiam sempre iguais.

use std::time::Instant;

use modelo::{
    Ambiente, ApoioDoPonto, Comodo, Eletroduto, Erro, EstadoDoEletroduto, FamiliaDoPonto, Fase, Id,
    LadoReferencia, Nivel, Parede, PercursoDoEletroduto, Ponto, PontoPlanta, Projeto, TipoDePonto,
    Uuid, flecha_padrao, nivel_do_ponto, sugerir_eletrodutos,
};

// Identificadores de nível, cômodo, ambiente e parede ficam fora da faixa dos pontos (1 a 1500).
const NIVEL1: u128 = 0x1000;
const NIVEL2: u128 = 0x1001;
const SALA: u128 = 0x2000;
const QUARTO: u128 = 0x2001;
const SUPERIOR: u128 = 0x2002;
const AMBIENTE: u128 = 0x3000;
const PAREDE: u128 = 0x4000;

fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

fn num(i: Id<Ponto>) -> u128 {
    i.uuid().as_u128()
}

fn nivel_obra(elevacao: f64, ordem: u32) -> Nivel {
    Nivel {
        nome: format!("Nível {ordem}"),
        elevacao,
        pe_direito: 2700.0,
        ordem,
        etiquetas: vec![],
    }
}

/// Cômodo com um contorno que cobre todos os pontos dos testes (até 30.000 mm). A parede de teste
/// fica em y = -50.000 mm, fora dele, para que os pontos de parede não achem cômodo.
fn comodo_em(nivel: u128) -> Comodo {
    Comodo {
        nome: "Cômodo".to_owned(),
        nivel: id(nivel),
        ambiente: None,
        contorno: vec![
            PontoPlanta::novo(-10_000.0, -10_000.0),
            PontoPlanta::novo(30_000.0, -10_000.0),
            PontoPlanta::novo(30_000.0, 30_000.0),
            PontoPlanta::novo(-10_000.0, 30_000.0),
        ],
        pe_direito: None,
        etiquetas: vec![],
        medidas_travadas: vec![],
    }
}

/// Um ponto apoiado no piso de um cômodo, em planta (mm).
fn ponto(
    tipo: TipoDePonto,
    comodo: u128,
    x: f64,
    y: f64,
    circuito: Option<&str>,
    comandos: &[&str],
) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo: id(comodo),
            ponto: PontoPlanta::novo(x, y),
        },
        altura: None,
        cano: Vec::new(),
        potencia_w: None,
        comandos: comandos.iter().map(|c| (*c).to_owned()).collect(),
        circuito: circuito.map(str::to_owned),
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

fn demolir(mut p: Ponto) -> Ponto {
    p.fase = Fase::Demolir;
    p
}

/// Um ponto de luz numa parede sem cômodo em volta (só o nível mais baixo dela).
fn na_parede(posicao: f64) -> Ponto {
    let mut p = ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &[]);
    p.apoio = ApoioDoPonto::Parede {
        parede: id(PAREDE),
        posicao,
        lado_referencia: true,
    };
    p
}

fn el(a: u128, b: u128, estado: EstadoDoEletroduto, flecha: f64) -> Eletroduto {
    Eletroduto {
        a: id(a),
        b: id(b),
        percurso: PercursoDoEletroduto::Teto,
        flecha,
        estado,
    }
}

/// A obra dos testes: um nível térreo com a sala e o quarto, uma parede sem nível e um ambiente.
/// `superior` acrescenta um nível de 3000 mm com um cômodo. Os pontos e os eletrodutos entram
/// numa transação só.
fn obra(superior: bool, pontos: Vec<(u128, Ponto)>, eletrodutos: Vec<Eletroduto>) -> Projeto {
    let mut p = Projeto::novo("Eletrodutos E4");
    p.transacao("obra", |tx| {
        tx.inserir_com_id(id(NIVEL1), nivel_obra(0.0, 0))?;
        tx.inserir_com_id(id(SALA), comodo_em(NIVEL1))?;
        tx.inserir_com_id(id(QUARTO), comodo_em(NIVEL1))?;
        tx.inserir_com_id(
            id(AMBIENTE),
            Ambiente {
                nome: "Sala".to_owned(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 1,
            },
        )?;
        tx.inserir_com_id(
            id(PAREDE),
            Parede {
                ambiente: id(AMBIENTE),
                nivel: None,
                inicio: PontoPlanta::novo(0.0, -50_000.0),
                fim: PontoPlanta::novo(4000.0, -50_000.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Construir,
                etiquetas: vec![],
            },
        )?;
        if superior {
            tx.inserir_com_id(id(NIVEL2), nivel_obra(3000.0, 1))?;
            tx.inserir_com_id(id(SUPERIOR), comodo_em(NIVEL2))?;
        }
        for (n, p) in pontos {
            tx.inserir_com_id(id(n), p)?;
        }
        for e in eletrodutos {
            tx.inserir(e);
        }
        Ok::<(), Erro>(())
    })
    .unwrap();
    p
}

/// Os eletrodutos como (ponta a, ponta b, flecha), em ordem: a comparação não depende da ordem
/// em que a sugestão os devolve. Confere também o percurso e o estado de cada um.
fn resumo(v: &[Eletroduto]) -> Vec<(u128, u128, f64)> {
    let mut r: Vec<(u128, u128, f64)> = v
        .iter()
        .map(|e| {
            assert_eq!(e.percurso, PercursoDoEletroduto::Teto);
            assert_eq!(e.estado, EstadoDoEletroduto::Sugerido);
            (num(e.a), num(e.b), e.flecha)
        })
        .collect();
    r.sort_by(|x, y| x.partial_cmp(y).unwrap());
    r
}

fn sugere(p: &Projeto, nivel: u128, familia: FamiliaDoPonto) -> Vec<(u128, u128, f64)> {
    resumo(&sugerir_eletrodutos(p, Some(id(nivel)), familia))
}

/// Os quatro pontos do exemplo da D12, em mm: quadro (0, 0); L1 (2000, 1000) e L2 (5000, 1000) na
/// sala, sem circuito; L3 (2000, 5000) no quarto.
fn exemplo_d12() -> Vec<(u128, Ponto)> {
    vec![
        (1, ponto(TipoDePonto::Quadro, SALA, 0.0, 0.0, None, &[])),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 2000.0, 1000.0, None, &[]),
        ),
        (
            3,
            ponto(TipoDePonto::LuzDeTeto, SALA, 5000.0, 1000.0, None, &[]),
        ),
        (
            4,
            ponto(TipoDePonto::LuzDeTeto, QUARTO, 2000.0, 5000.0, None, &[]),
        ),
    ]
}

// ---- O exemplo da D12 e a ordem ----

#[test]
fn exemplo_da_d12_da_tres_pares_com_flechas_335_450_e_600() {
    let p = obra(false, exemplo_d12(), vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(1, 2, 335.0), (2, 3, 450.0), (2, 4, 600.0)]
    );
}

#[test]
fn rodar_duas_vezes_da_o_mesmo_resultado() {
    let p = obra(false, exemplo_d12(), vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz)
    );
}

#[test]
fn ordem_de_insercao_trocada_da_o_mesmo_resultado() {
    let normal = obra(false, exemplo_d12(), vec![]);
    let mut invertido = exemplo_d12();
    invertido.reverse();
    let trocada = obra(false, invertido, vec![]);
    assert_eq!(
        sugere(&normal, NIVEL1, FamiliaDoPonto::Luz),
        sugere(&trocada, NIVEL1, FamiliaDoPonto::Luz)
    );
}

// ---- Já ligado e recusados ----

#[test]
fn manual_a1_b1_e_a2_b2_em_grupos_diferentes_da_o_mesmo_resultado_em_qualquer_ordem() {
    let pontos = || {
        vec![
            (
                1,
                ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, Some("a"), &[]),
            ),
            (
                2,
                ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 1000.0, Some("a"), &[]),
            ),
            (
                3,
                ponto(TipoDePonto::LuzDeTeto, QUARTO, 3000.0, 0.0, Some("b"), &[]),
            ),
            (
                4,
                ponto(
                    TipoDePonto::LuzDeTeto,
                    QUARTO,
                    3000.0,
                    1000.0,
                    Some("b"),
                    &[],
                ),
            ),
        ]
    };
    let manuais = || {
        vec![
            el(1, 3, EstadoDoEletroduto::Manual, 0.0),
            el(2, 4, EstadoDoEletroduto::Manual, 0.0),
        ]
    };
    let normal = obra(false, pontos(), manuais());
    let mut pontos_trocados = pontos();
    pontos_trocados.reverse();
    let mut manuais_trocados = manuais();
    manuais_trocados.reverse();
    let trocada = obra(false, pontos_trocados, manuais_trocados);
    let esperado = vec![(1, 2, 150.0)];
    assert_eq!(sugere(&normal, NIVEL1, FamiliaDoPonto::Luz), esperado);
    assert_eq!(sugere(&trocada, NIVEL1, FamiliaDoPonto::Luz), esperado);
}

#[test]
fn manual_entre_dois_grupos_conta_como_ligado_e_nao_gera_laco() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, Some("a"), &[]),
        ),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, Some("a"), &[]),
        ),
        (
            3,
            ponto(TipoDePonto::LuzDeTeto, QUARTO, 5000.0, 0.0, Some("b"), &[]),
        ),
    ];
    let p = obra(
        false,
        pontos,
        vec![el(2, 3, EstadoDoEletroduto::Manual, 0.0)],
    );
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![(1, 2, 150.0)]);
}

#[test]
fn par_recusado_nao_volta_e_o_ponto_usa_o_segundo_par() {
    let pontos = vec![
        (1, ponto(TipoDePonto::Quadro, SALA, 0.0, 0.0, None, &[])),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[]),
        ),
        (
            3,
            ponto(TipoDePonto::LuzDeTeto, SALA, 2000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(
        false,
        pontos,
        vec![el(1, 2, EstadoDoEletroduto::Recusado, 0.0)],
    );
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(1, 3, 300.0), (2, 3, 150.0)]
    );
}

#[test]
fn todos_os_pares_recusados_deixam_o_ponto_solto() {
    let pontos = vec![
        (1, ponto(TipoDePonto::Quadro, SALA, 0.0, 0.0, None, &[])),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(
        false,
        pontos,
        vec![el(1, 2, EstadoDoEletroduto::Recusado, 0.0)],
    );
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![]);
}

// ---- Grupos e quem entra ----

#[test]
fn circuito_c1_e_c1_com_espacos_em_dois_comodos_e_um_grupo_so() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, Some("C1"), &[]),
        ),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 2000.0, 0.0, None, &[]),
        ),
        (
            3,
            ponto(
                TipoDePonto::LuzDeTeto,
                QUARTO,
                4000.0,
                0.0,
                Some(" c1 "),
                &[],
            ),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(1, 2, 300.0), (1, 3, 600.0)]
    );
}

#[test]
fn tue_entra_com_as_tomadas() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::TomadaBaixa, SALA, 0.0, 0.0, None, &[]),
        ),
        (
            2,
            ponto(
                TipoDePonto::TomadaDeUsoEspecifico,
                SALA,
                1000.0,
                0.0,
                None,
                &[],
            ),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Forca),
        vec![(1, 2, 150.0)]
    );
}

#[test]
fn ponto_sem_comodo_forma_um_grupo_do_nivel() {
    let pontos = vec![(20, na_parede(1000.0)), (21, na_parede(3000.0))];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(20, 21, 300.0)]
    );
}

#[test]
fn ponto_a_demolir_fica_fora() {
    let pontos = vec![
        (1, ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &[])),
        (
            2,
            demolir(ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[])),
        ),
        (
            3,
            ponto(TipoDePonto::LuzDeTeto, SALA, 2000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![(1, 3, 300.0)]);
}

#[test]
fn dois_quadros_se_ligam_entre_si_sem_eletroduto() {
    let pontos = vec![
        (1, ponto(TipoDePonto::Quadro, SALA, 0.0, 0.0, None, &[])),
        (2, ponto(TipoDePonto::Quadro, SALA, 3000.0, 0.0, None, &[])),
        (
            3,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![(1, 3, 150.0)]);
}

#[test]
fn nenhum_quadro_usa_o_ponto_de_menor_id_para_sentido_e_flecha() {
    let pontos = vec![
        (1, ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &[])),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[]),
        ),
        (
            3,
            ponto(TipoDePonto::LuzDeTeto, SALA, 3000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(1, 2, 150.0), (2, 3, 300.0)]
    );
}

#[test]
fn um_ponto_so_nao_recebe_eletroduto() {
    let p = obra(
        false,
        vec![(1, ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &[]))],
        vec![],
    );
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![]);
}

#[test]
fn nivel_vazio_da_lista_vazia() {
    let p = obra(true, exemplo_d12(), vec![]);
    assert_eq!(sugere(&p, NIVEL2, FamiliaDoPonto::Luz), vec![]);
}

#[test]
fn tomada_baixa_e_media_sobrepostas_nao_ganham_eletroduto() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::TomadaBaixa, SALA, 0.0, 0.0, None, &[]),
        ),
        (
            2,
            ponto(TipoDePonto::TomadaMedia, SALA, 0.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Forca), vec![]);
}

#[test]
fn tomada_baixa_e_media_sobrepostas_com_quadro_tb_recusado_nao_criam_quadro_tm() {
    let pontos = vec![
        (1, ponto(TipoDePonto::Quadro, SALA, 0.0, 0.0, None, &[])),
        (
            2,
            ponto(TipoDePonto::TomadaBaixa, SALA, 1000.0, 0.0, None, &[]),
        ),
        (
            3,
            ponto(TipoDePonto::TomadaMedia, SALA, 1000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(
        false,
        pontos,
        vec![el(1, 2, EstadoDoEletroduto::Recusado, 0.0)],
    );
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Forca), vec![]);
}

// ---- Interruptor ----

#[test]
fn interruptor_com_par_recusado_vai_para_a_segunda_luz() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a"]),
        ),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 3000.0, 0.0, None, &["a"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
    ];
    let p = obra(
        false,
        pontos,
        vec![el(10, 1, EstadoDoEletroduto::Recusado, 0.0)],
    );
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(1, 2, 300.0), (10, 2, 450.0)]
    );
}

#[test]
fn dois_niveis_com_a_letra_a_o_interruptor_nao_busca_a_luz_do_superior() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a"]),
        ),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SUPERIOR, 500.0, 0.0, None, &["a"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
    ];
    let p = obra(true, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(10, 1, 150.0)]
    );
}

#[test]
fn interruptor_a_b_com_duas_luzes_unidas_pela_arvore_saem_os_dois() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a"]),
        ),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 2000.0, 0.0, None, &["b"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a", "b"]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(1, 2, 150.0), (10, 1, 150.0), (10, 2, 300.0)]
    );
}

#[test]
fn luz_com_a_b_e_interruptor_a_b_nao_falham_nem_repetem_par() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a", "b"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a", "b"]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(10, 1, 150.0)]
    );
}

#[test]
fn interruptor_na_mesma_posicao_da_luz_nao_cria_nada() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &["a"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![]);
}

#[test]
fn manual_do_interruptor_com_uma_luz_da_letra_deixa_a_letra_pronta() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a"]),
        ),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 3000.0, 0.0, None, &["a"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
    ];
    let p = obra(
        false,
        pontos,
        vec![el(10, 1, EstadoDoEletroduto::Manual, 150.0)],
    );
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![(1, 2, 300.0)]);
}

// ---- Família ----

#[test]
fn sugerir_em_luz_nao_mexe_nos_eletrodutos_de_forca() {
    let pontos = vec![
        (1, ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &[])),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[]),
        ),
        (
            3,
            ponto(TipoDePonto::TomadaBaixa, SALA, 0.0, 1000.0, None, &[]),
        ),
        (
            4,
            ponto(TipoDePonto::TomadaBaixa, SALA, 1000.0, 1000.0, None, &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![(1, 2, 150.0)]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Forca),
        vec![(3, 4, 150.0)]
    );
}

#[test]
fn familias_dados_e_hidraulica_dao_vazio() {
    let pontos = vec![
        (1, ponto(TipoDePonto::Dados, SALA, 0.0, 0.0, None, &[])),
        (2, ponto(TipoDePonto::Dados, SALA, 1000.0, 0.0, None, &[])),
        (3, ponto(TipoDePonto::AguaFria, SALA, 0.0, 0.0, None, &[])),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Dados), vec![]);
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Hidraulica), vec![]);
}

// ---- nivel_do_ponto e flecha_padrao ----

#[test]
fn nivel_do_ponto_de_piso_e_o_do_comodo() {
    let p = obra(true, vec![], vec![]);
    let no_superior = ponto(TipoDePonto::LuzDeTeto, SUPERIOR, 0.0, 0.0, None, &[]);
    let na_sala = ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &[]);
    assert!(nivel_do_ponto(&p, &no_superior) == Some(id(NIVEL2)));
    assert!(nivel_do_ponto(&p, &na_sala) == Some(id(NIVEL1)));
}

#[test]
fn nivel_do_ponto_de_parede_sem_nivel_cai_no_mais_baixo() {
    let p = obra(true, vec![], vec![]);
    let na_parede_sem_nivel = na_parede(1000.0);
    assert!(nivel_do_ponto(&p, &na_parede_sem_nivel) == Some(id(NIVEL1)));
}

#[test]
fn flecha_padrao_segue_os_exemplos_da_d14() {
    assert_eq!(flecha_padrao(2236.07), 335.0);
    assert_eq!(flecha_padrao(3000.0), 450.0);
    assert_eq!(flecha_padrao(4000.0), 600.0);
    assert_eq!(flecha_padrao(5000.0), 600.0);
    assert_eq!(flecha_padrao(150.0), 75.0);
}

#[test]
fn flecha_padrao_nunca_fica_abaixo_de_1_mm() {
    assert_eq!(flecha_padrao(0.0), 1.0);
    assert_eq!(flecha_padrao(1.0), 1.0);
}

// ---- Grupos: todos juntos, do mais curto ao mais longo ----

#[test]
fn grupos_decidem_todos_juntos_e_nao_um_de_cada_vez() {
    // A (0,0) tem um ponto de circuito "x" e um da sala; C (3000,0) também. O par A-C é o mais
    // longo do circuito "x". A-B (1000) e B-C (2000) são da sala: o mais curto vence, e A-C não sai.
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, Some("x"), &[]),
        ),
        (2, ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &[])),
        (
            3,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[]),
        ),
        (
            4,
            ponto(TipoDePonto::LuzDeTeto, SALA, 3000.0, 0.0, None, &[]),
        ),
        (
            5,
            ponto(TipoDePonto::LuzDeTeto, QUARTO, 3000.0, 0.0, Some("x"), &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(2, 3, 150.0), (3, 4, 300.0)]
    );
}

// ---- Revisão do Opus: interruptor, mesma posição, sentido e D13 ----

#[test]
fn recusado_entre_tomadas_nao_bloqueia_o_interruptor_na_luz() {
    // S e T1 na mesma vertical; LP e T2 na mesma vertical; T1-T2 recusado. O recusado só vale
    // entre pontos de Luz: S-LP tem de sair.
    let pontos = vec![
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
        (
            11,
            ponto(TipoDePonto::TomadaBaixa, SALA, 0.0, 0.0, None, &[]),
        ),
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a"]),
        ),
        (
            12,
            ponto(TipoDePonto::TomadaBaixa, SALA, 1000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(
        false,
        pontos,
        vec![el(11, 12, EstadoDoEletroduto::Recusado, 0.0)],
    );
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(10, 1, 150.0)]
    );
}

#[test]
fn dois_interruptores_na_mesma_posicao_com_a_mesma_letra_geram_um_eletroduto_so() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
        (
            11,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(10, 1, 150.0)]
    );
}

#[test]
fn duzentos_e_cinquenta_interruptores_e_luzes_da_mesma_letra_em_menos_de_um_segundo() {
    let mut pontos: Vec<(u128, Ponto)> = Vec::new();
    for i in 0..250u32 {
        // Espaçados de 100 mm: 250 pontos de cada lado cabem no contorno do cômodo (40 m).
        let x = f64::from(i) * 100.0;
        pontos.push((
            2000 + u128::from(i),
            ponto(TipoDePonto::Interruptor, SALA, x, 0.0, None, &["a"]),
        ));
        pontos.push((
            1000 + u128::from(i),
            ponto(TipoDePonto::LuzDeTeto, SALA, x + 50.0, 800.0, None, &["a"]),
        ));
    }
    let p = obra(false, pontos, vec![]);
    let inicio = Instant::now();
    let sugestao = sugere(&p, NIVEL1, FamiliaDoPonto::Luz);
    let tempo = inicio.elapsed();
    // 249 da árvore das luzes e 250, um por interruptor.
    assert_eq!(sugestao.len(), 499);
    assert!(tempo.as_secs_f64() < 1.0, "demorou {tempo:?}");
}

#[test]
fn sentido_com_quadro_vai_para_a_ponta_perto_do_quadro_mesmo_com_id_maior() {
    let pontos = vec![
        (3, ponto(TipoDePonto::Quadro, SALA, 0.0, 0.0, None, &[])),
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 3000.0, 0.0, None, &[]),
        ),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(2, 1, 300.0), (3, 2, 150.0)]
    );
}

#[test]
fn sentido_com_dois_quadros_usa_a_luz_mais_perto_do_segundo() {
    let pontos = vec![
        (10, ponto(TipoDePonto::Quadro, SALA, 0.0, 0.0, None, &[])),
        (11, ponto(TipoDePonto::Quadro, SALA, 5000.0, 0.0, None, &[])),
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 4000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(11, 1, 150.0)]
    );
}

#[test]
fn sentido_sem_quadro_segue_a_distancia_ao_ponto_de_menor_id_mesmo_fora_de_ordem() {
    let pontos = vec![
        (1, ponto(TipoDePonto::LuzDeTeto, SALA, 0.0, 0.0, None, &[])),
        (
            5,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &[]),
        ),
        (
            2,
            ponto(TipoDePonto::LuzDeTeto, SALA, 3000.0, 0.0, None, &[]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(1, 5, 150.0), (5, 2, 300.0)]
    );
}

#[test]
fn d13_a_luz_mais_perto_com_a_mesma_letra_vence_mesmo_com_id_maior() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 3000.0, 0.0, None, &["a"]),
        ),
        (
            5,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
    ];
    let p = obra(false, pontos, vec![]);
    assert_eq!(
        sugere(&p, NIVEL1, FamiliaDoPonto::Luz),
        vec![(1, 5, 300.0), (10, 5, 150.0)]
    );
}

// ---- Tempo ----

#[test]
fn quinhentos_pontos_saem_em_menos_de_um_segundo() {
    let pontos: Vec<(u128, Ponto)> = (0..500u32)
        .map(|i| {
            let x = f64::from(i % 25) * 1000.0;
            let y = f64::from(i / 25) * 1000.0;
            (
                1000 + u128::from(i),
                ponto(TipoDePonto::LuzDeTeto, SALA, x, y, None, &[]),
            )
        })
        .collect();
    let p = obra(false, pontos, vec![]);
    let inicio = Instant::now();
    let sugestao = sugere(&p, NIVEL1, FamiliaDoPonto::Luz);
    let tempo = inicio.elapsed();
    assert_eq!(sugestao.len(), 499);
    assert!(tempo.as_secs_f64() < 1.0, "demorou {tempo:?}");
}

// Acerto 1: a busca por Manual olha todos os interruptores da posição com a mesma letra. S2 tem o
// Id maior, mas o Manual com a luz basta para não sugerir S1-luz.
#[test]
fn manual_de_outro_interruptor_da_mesma_posicao_e_letra_impede_a_sugestao() {
    let pontos = vec![
        (
            1,
            ponto(TipoDePonto::LuzDeTeto, SALA, 1000.0, 0.0, None, &["a"]),
        ),
        (
            10,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
        (
            11,
            ponto(TipoDePonto::Interruptor, SALA, 0.0, 0.0, None, &["a"]),
        ),
    ];
    let p = obra(
        false,
        pontos,
        vec![el(11, 1, EstadoDoEletroduto::Manual, 0.0)],
    );
    assert_eq!(sugere(&p, NIVEL1, FamiliaDoPonto::Luz), vec![]);
}
