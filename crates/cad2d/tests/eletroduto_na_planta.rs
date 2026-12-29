//! Eletroduto na planta de instalações (E2a): curva, traço por percurso, o que sai e o que não sai, e
//! os textos do rótulo (letras, potência e circuito). Os números são conferidos à mão nos comentários.
//!
//! Os pontos ficam no piso de um cômodo do nível, ou numa parede do nível 1. A posição de um ponto de
//! piso é a própria coordenada dele.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, camadas, gerar_elevacao, gerar_planta};
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, ConteudoDaPlanta, Documento2D, Eletroduto, EstadoDoEletroduto,
    Fase, Forma2D, Id, LadoReferencia, Nivel, Parede, PercursoDoEletroduto, Ponto, PontoPlanta,
    Projeto, TipoDePonto, Uuid,
};

fn id_nivel() -> Id<Nivel> {
    Id::de_uuid(Uuid::from_u128(1))
}

fn id_nivel_2() -> Id<Nivel> {
    Id::de_uuid(Uuid::from_u128(9))
}

fn id_comodo() -> Id<Comodo> {
    Id::de_uuid(Uuid::from_u128(5))
}

fn id_comodo_2() -> Id<Comodo> {
    Id::de_uuid(Uuid::from_u128(10))
}

fn id_parede() -> Id<Parede> {
    Id::de_uuid(Uuid::from_u128(3))
}

fn id_ponto(i: usize) -> Id<Ponto> {
    Id::de_uuid(Uuid::from_u128(100 + i as u128))
}

fn id_eletroduto(i: usize) -> Id<Eletroduto> {
    Id::de_uuid(Uuid::from_u128(200 + i as u128))
}

/// Um ponto no piso do `comodo`, na posição `(x, y)` em mm.
fn ponto_em_comodo(
    comodo: Id<Comodo>,
    tipo: TipoDePonto,
    (x, y): (f64, f64),
    altura: Option<f64>,
    comandos: &[&str],
    potencia_w: Option<u32>,
    circuito: Option<&str>,
) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta::novo(x, y),
        },
        altura,
        cano: Vec::new(),
        potencia_w,
        comandos: comandos.iter().map(|c| (*c).to_owned()).collect(),
        circuito: circuito.map(str::to_owned),
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// Um ponto no piso do cômodo 1, no nível 1.
fn ponto_no_piso(
    tipo: TipoDePonto,
    xy: (f64, f64),
    altura: Option<f64>,
    comandos: &[&str],
    potencia_w: Option<u32>,
    circuito: Option<&str>,
) -> Ponto {
    ponto_em_comodo(
        id_comodo(),
        tipo,
        xy,
        altura,
        comandos,
        potencia_w,
        circuito,
    )
}

/// Um ponto apoiado na parede do nível 1, na posição `posicao` ao longo dela, em mm.
fn ponto_na_parede(tipo: TipoDePonto, posicao: f64) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede: id_parede(),
            posicao,
            lado_referencia: true,
        },
        altura: None,
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

fn eletroduto(
    a: usize,
    b: usize,
    percurso: PercursoDoEletroduto,
    flecha: f64,
    estado: EstadoDoEletroduto,
) -> Eletroduto {
    Eletroduto {
        a: id_ponto(a),
        b: id_ponto(b),
        percurso,
        flecha,
        estado,
    }
}

/// Um projeto com um cômodo de 3600 x 2800 mm no nível 1 (com uma parede no topo), um segundo cômodo
/// no mesmo nível e um cômodo no nível 2. Os pontos e eletrodutos dados: ponto `i` tem o Id `100 + i`;
/// eletroduto `i`, o Id `200 + i`.
fn projeto_com(pontos: Vec<(usize, Ponto)>, eletrodutos: Vec<(usize, Eletroduto)>) -> Projeto {
    let mut p = Projeto::novo("Eletrodutos");
    p.transacao("eletrodutos na planta", |tx| {
        let nivel = id_nivel();
        tx.inserir_com_id(
            nivel,
            Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            },
        )?;
        let amb = Id::de_uuid(Uuid::from_u128(2));
        tx.inserir_com_id(
            amb,
            Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            },
        )?;
        tx.inserir_com_id(
            id_comodo(),
            Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(amb),
                pe_direito: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(3600.0, 0.0),
                    PontoPlanta::novo(3600.0, 4200.0),
                    PontoPlanta::novo(0.0, 4200.0),
                ],
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            },
        )?;
        tx.inserir_com_id(
            id_comodo_2(),
            Comodo {
                nome: "Varanda".into(),
                nivel,
                ambiente: Some(amb),
                pe_direito: None,
                contorno: vec![
                    PontoPlanta::novo(3600.0, 0.0),
                    PontoPlanta::novo(5000.0, 0.0),
                    PontoPlanta::novo(5000.0, 2800.0),
                    PontoPlanta::novo(3600.0, 2800.0),
                ],
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            },
        )?;
        tx.inserir_com_id(
            id_parede(),
            Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 2800.0),
                fim: PontoPlanta::novo(3600.0, 2800.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            },
        )?;
        let nivel_2 = id_nivel_2();
        tx.inserir_com_id(
            nivel_2,
            Nivel {
                nome: "Pavimento".into(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            },
        )?;
        let amb_2 = Id::de_uuid(Uuid::from_u128(8));
        tx.inserir_com_id(
            amb_2,
            Ambiente {
                nome: "Suíte".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(nivel_2),
                etiquetas: vec![],
                codigo: 2,
            },
        )?;
        tx.inserir_com_id(
            Id::de_uuid(Uuid::from_u128(11)),
            Comodo {
                nome: "Suíte".into(),
                nivel: nivel_2,
                ambiente: Some(amb_2),
                pe_direito: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(3000.0, 0.0),
                    PontoPlanta::novo(3000.0, 3000.0),
                    PontoPlanta::novo(0.0, 3000.0),
                ],
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            },
        )?;
        for (i, ponto) in pontos {
            tx.inserir_com_id(id_ponto(i), ponto)?;
        }
        for (i, e) in eletrodutos {
            tx.inserir_com_id(id_eletroduto(i), e)?;
        }
        Ok::<(), modelo::Erro>(())
    })
    .unwrap();
    p
}

/// A planta de luz do nível 1, com os eletrodutos e os textos.
fn planta_de_luz(projeto: &Projeto) -> Documento2D {
    planta_do(projeto, ConteudoDaPlanta::Luz)
}

fn planta_do(projeto: &Projeto, conteudo: ConteudoDaPlanta) -> Documento2D {
    planta_do_nivel(projeto, id_nivel(), conteudo)
}

fn planta_do_nivel(projeto: &Projeto, nivel: Id<Nivel>, conteudo: ConteudoDaPlanta) -> Documento2D {
    // Sem legenda: a legenda de instalações (E2b) também desenha na camada AX-ELETRODUTO, e a
    // contagem destes testes é só dos eletrodutos da planta.
    let parametros = ParametrosVista {
        moveis: false,
        instalacoes: Some(conteudo),
        ..ParametrosVista::default()
    };
    gerar_planta(projeto, Escopo::Nivel(Some(nivel)), &parametros).documento
}

/// As entidades de eletroduto (a camada `AX-ELETRODUTO`), em ordem de desenho.
fn eletrodutos(doc: &Documento2D) -> Vec<&modelo::Entidade2D> {
    doc.modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ELETRODUTO)
        .collect()
}

fn quantos_eletrodutos(projeto: &Projeto, conteudo: ConteudoDaPlanta) -> usize {
    eletrodutos(&planta_do(projeto, conteudo)).len()
}

fn textos(doc: &Documento2D) -> Vec<String> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
}

/// Ponto do arco no ângulo `graus`, a partir do centro e do raio.
fn ponto_do_arco(centro: (f64, f64), raio: f64, graus: f64) -> (f64, f64) {
    let r = graus.to_radians();
    (centro.0 + raio * r.cos(), centro.1 + raio * r.sin())
}

/// Um arco de eletroduto medido: raio, os pontos de início e fim, e o meio do arco varrido.
struct ArcoMedido {
    raio: f64,
    inicio: (f64, f64),
    fim: (f64, f64),
    meio: (f64, f64),
}

/// O único arco de eletroduto do desenho, com o meio do arco varrido (anti-horário, do início ao fim).
fn arco_de(doc: &Documento2D) -> ArcoMedido {
    let arcos: Vec<_> = eletrodutos(doc)
        .into_iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Arco(arco) => Some(arco),
            _ => None,
        })
        .collect();
    assert_eq!(arcos.len(), 1, "um arco de eletroduto");
    let arco = arcos[0];
    let centro = (arco.centro.x, arco.centro.y);
    let ini = arco.angulo_inicio;
    let fim = arco.angulo_fim;
    let varrido = (fim - ini).rem_euclid(360.0);
    let meio = ponto_do_arco(centro, arco.raio, ini + varrido / 2.0);
    ArcoMedido {
        raio: arco.raio,
        inicio: ponto_do_arco(centro, arco.raio, ini),
        fim: ponto_do_arco(centro, arco.raio, fim),
        meio,
    }
}

/// Flecha 300 de (0,0) a (2000,0), no teto.
///
/// Conta à mão: d = 2000, d²/4 = 1 000 000, f² = 90 000, R = (1 000 000 + 90 000) / 600 =
/// 1816,667; o meio da reta é (1000, 0), a normal à esquerda de a para b é (0, 1), e o centro fica em
/// (1000, 300 − 1816,667) = (1000, −1516,667). O meio afastado é (1000, 300), a 1816,667 do centro.
/// Com f > 0 o arco vai de b para a, anti-horário.
#[test]
fn arco_com_flecha_positiva_passa_pelo_meio_e_liga_os_pontos() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            300.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let ArcoMedido {
        raio,
        inicio,
        fim,
        meio,
    } = arco_de(&doc);
    assert!((raio - 1816.6666667).abs() < 1e-3, "raio {raio}");
    assert!(perto(inicio, (2000.0, 0.0)), "começa em b: {inicio:?}");
    assert!(perto(fim, (0.0, 0.0)), "termina em a: {fim:?}");
    assert!(
        perto(meio, (1000.0, 300.0)),
        "meio do arco varrido: {meio:?}"
    );
}

/// Flecha −300 de (0,0) a (2000,0): o arco fica do outro lado, e vai de a para b.
///
/// Conta à mão: o centro é (1000, 1516,667) e o meio afastado é (1000, −300).
#[test]
fn arco_com_flecha_negativa_vai_de_a_para_b_pelo_outro_lado() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            -300.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let ArcoMedido {
        inicio, fim, meio, ..
    } = arco_de(&doc);
    assert!(perto(inicio, (0.0, 0.0)), "começa em a: {inicio:?}");
    assert!(perto(fim, (2000.0, 0.0)), "termina em b: {fim:?}");
    assert!(
        perto(meio, (1000.0, -300.0)),
        "meio do arco varrido: {meio:?}"
    );
}

/// Flecha 5000 passa da metade de d = 2000: vale 1000 (o limite d/2). O arco é um semicírculo de
/// raio 1000 com centro (1000, 0).
///
/// Sem o limite, R = (1 000 000 + 25 000 000) / 10 000 = 2600, e o raio sairia errado.
#[test]
fn flecha_maior_que_metade_da_distancia_e_limitada_a_metade() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            5000.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let ArcoMedido { raio, meio, .. } = arco_de(&doc);
    assert!((raio - 1000.0).abs() < 1e-6, "raio {raio}");
    assert!(
        perto(meio, (1000.0, 1000.0)),
        "meio do semicírculo: {meio:?}"
    );
}

/// Flecha zero é reta: uma linha de a a b, sem arco.
#[test]
fn flecha_zero_e_linha_reta() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let linhas: Vec<_> = eletrodutos(&doc)
        .into_iter()
        .filter(|e| matches!(e.forma, Forma2D::Linha(_)))
        .collect();
    assert_eq!(linhas.len(), 1, "uma linha reta");
    assert!(
        !eletrodutos(&doc)
            .iter()
            .any(|e| matches!(e.forma, Forma2D::Arco(_)))
    );
}

/// Piso tracejado; teto contínuo. O tipo de linha da entidade é o que separa os dois.
#[test]
fn piso_sai_tracejado_e_teto_continuo() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
        (
            2,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 1000.0), None, &[], None, None),
        ),
        (
            3,
            ponto_no_piso(
                TipoDePonto::LuzDeTeto,
                (2000.0, 1000.0),
                None,
                &[],
                None,
                None,
            ),
        ),
    ];
    let e = vec![
        (
            0,
            eletroduto(
                0,
                1,
                PercursoDoEletroduto::Teto,
                0.0,
                EstadoDoEletroduto::Manual,
            ),
        ),
        (
            1,
            eletroduto(
                2,
                3,
                PercursoDoEletroduto::Piso,
                0.0,
                EstadoDoEletroduto::Manual,
            ),
        ),
    ];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let tipos: Vec<&str> = eletrodutos(&doc)
        .iter()
        .map(|e| e.comuns.tipo_linha.as_str())
        .collect();
    assert_eq!(tipos.len(), 2, "dois eletrodutos");
    assert_eq!(tipos[0], "", "teto: contínuo (o tipo da camada)");
    assert_eq!(tipos[1], "DASHED", "piso: tracejado");
}

/// Recusado não sai. Um ponto de outra família (tomada, na planta de luz) também não.
#[test]
fn recusado_e_ponto_de_outra_familia_nao_saem() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
        (
            2,
            ponto_no_piso(
                TipoDePonto::TomadaBaixa,
                (0.0, 1000.0),
                None,
                &[],
                None,
                None,
            ),
        ),
        (
            3,
            ponto_no_piso(
                TipoDePonto::LuzDeTeto,
                (2000.0, 1000.0),
                None,
                &[],
                None,
                None,
            ),
        ),
    ];
    let e = vec![
        (
            0,
            eletroduto(
                0,
                1,
                PercursoDoEletroduto::Teto,
                0.0,
                EstadoDoEletroduto::Recusado,
            ),
        ),
        (
            1,
            eletroduto(
                2,
                3,
                PercursoDoEletroduto::Teto,
                0.0,
                EstadoDoEletroduto::Manual,
            ),
        ),
    ];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    assert!(
        eletrodutos(&doc).is_empty(),
        "nem o recusado nem o de outra família"
    );
}

/// Eletroduto só sai nas plantas de luz, força e dados e TV. LT-LT só em luz; TB-TB só em força; DD-DD
/// só em dados e TV, e na força enquanto a opção de dados em folha própria está desligada (o padrão).
/// Pontos, sem móveis, demolir e construir e hidráulica não levam eletroduto.
#[test]
fn eletroduto_so_sai_em_luz_forca_e_dados_e_tv() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
        (
            2,
            ponto_no_piso(
                TipoDePonto::TomadaBaixa,
                (0.0, 1000.0),
                Some(300.0),
                &[],
                None,
                None,
            ),
        ),
        (
            3,
            ponto_no_piso(
                TipoDePonto::TomadaBaixa,
                (2000.0, 1000.0),
                Some(300.0),
                &[],
                None,
                None,
            ),
        ),
        (
            4,
            ponto_no_piso(TipoDePonto::Dados, (0.0, 2000.0), None, &[], None, None),
        ),
        (
            5,
            ponto_no_piso(TipoDePonto::Dados, (2000.0, 2000.0), None, &[], None, None),
        ),
    ];
    let e = vec![
        (
            0,
            eletroduto(
                0,
                1,
                PercursoDoEletroduto::Teto,
                0.0,
                EstadoDoEletroduto::Manual,
            ),
        ),
        (
            1,
            eletroduto(
                2,
                3,
                PercursoDoEletroduto::Teto,
                0.0,
                EstadoDoEletroduto::Manual,
            ),
        ),
        (
            2,
            eletroduto(
                4,
                5,
                PercursoDoEletroduto::Teto,
                0.0,
                EstadoDoEletroduto::Manual,
            ),
        ),
    ];
    let p = projeto_com(pontos, e);
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Luz),
        1,
        "luz: só o LT-LT"
    );
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Forca),
        2,
        "força: TB-TB e DD-DD (opção desligada)"
    );
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::DadosETv),
        1,
        "dados e TV: só o DD-DD"
    );
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Pontos),
        0,
        "pontos: nenhum"
    );
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::SemMoveis),
        0,
        "sem móveis: nenhum"
    );
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::DemolirEConstruir),
        0,
        "demolir e construir: nenhum"
    );
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Hidraulica),
        0,
        "hidráulica: nenhum"
    );
}

/// Quadro e luz: o eletroduto QD-LT sai só em luz, porque a planta de força não desenha a luz.
#[test]
fn quadro_luz_sai_em_luz_e_nao_em_forca() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(
                TipoDePonto::Quadro,
                (0.0, 0.0),
                Some(1500.0),
                &[],
                None,
                None,
            ),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let p = projeto_com(pontos, e);
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Luz),
        1,
        "luz: QD-LT"
    );
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Forca),
        0,
        "força: a luz não sai"
    );
}

/// Quadro e quadro: o eletroduto QD-QD sai nas três plantas (luz, força e dados e TV).
#[test]
fn quadro_quadro_sai_nas_tres() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(
                TipoDePonto::Quadro,
                (0.0, 0.0),
                Some(1500.0),
                &[],
                None,
                None,
            ),
        ),
        (
            1,
            ponto_no_piso(
                TipoDePonto::Quadro,
                (2000.0, 0.0),
                Some(1500.0),
                &[],
                None,
                None,
            ),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let p = projeto_com(pontos, e);
    assert_eq!(quantos_eletrodutos(&p, ConteudoDaPlanta::Luz), 1, "luz");
    assert_eq!(quantos_eletrodutos(&p, ConteudoDaPlanta::Forca), 1, "força");
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::DadosETv),
        1,
        "dados e TV"
    );
}

/// Ponto apoiado na parede: o eletroduto dele sai, do ponto de parede ao ponto de piso.
#[test]
fn pontos_de_parede_ligados_saem() {
    let pontos = vec![
        (0, ponto_na_parede(TipoDePonto::LuzDeTeto, 1000.0)),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let p = projeto_com(pontos, e);
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Luz),
        1,
        "parede e piso: a linha sai"
    );
}

/// Ponto de outro nível não entra no eletroduto da planta deste nível, nem o contrário.
#[test]
fn niveis_diferentes_nao_saem() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_em_comodo(
                id_comodo_2(),
                TipoDePonto::LuzDeTeto,
                (4000.0, 500.0),
                None,
                &[],
                None,
                None,
            ),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let p = projeto_com(pontos, e);
    // O ponto 1 está no cômodo 2, que é do nível 1: o eletroduto sai nele.
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Luz),
        1,
        "os dois no nível 1"
    );
    // Agora o ponto 1 no nível 2: o eletroduto não sai na planta do nível 1, nem na do nível 2.
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_em_comodo(
                Id::de_uuid(Uuid::from_u128(11)),
                TipoDePonto::LuzDeTeto,
                (500.0, 500.0),
                None,
                &[],
                None,
                None,
            ),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let p = projeto_com(pontos, e);
    assert_eq!(
        eletrodutos(&planta_do(&p, ConteudoDaPlanta::Luz)).len(),
        0,
        "nível 1: o ponto 1 é de outro nível"
    );
    assert_eq!(
        eletrodutos(&planta_do_nivel(&p, id_nivel_2(), ConteudoDaPlanta::Luz)).len(),
        0,
        "nível 2: o ponto 0 é de outro nível"
    );
}

/// Textos da planta de luz: "S h=110cm a,b" (interruptor com todas as letras; potência ignorada) e
/// "LT A DEFINIR a 100 W C1" (luz: só a primeira letra; potência e circuito).
#[test]
fn textos_de_luz_com_letras_potencia_e_circuito() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(
                TipoDePonto::Interruptor,
                (0.0, 0.0),
                Some(1100.0),
                &["a", "b"],
                Some(60),
                None,
            ),
        ),
        (
            1,
            ponto_no_piso(
                TipoDePonto::LuzDeTeto,
                (1000.0, 0.0),
                None,
                &["a", "b"],
                Some(100),
                Some("C1"),
            ),
        ),
    ];
    let doc = planta_de_luz(&projeto_com(pontos, Vec::new()));
    let t = textos(&doc);
    assert!(t.iter().any(|s| s == "S h=110cm a,b"), "{t:?}");
    assert!(t.iter().any(|s| s == "LT A DEFINIR a 100 W C1"), "{t:?}");
}

/// Textos da planta de força: "TB h=30cm 600 W C3" (circuito com espaços nas pontas sai sem eles; letra
/// de tomada é ignorada) e "TM h=30cm" (sem extras, o texto de hoje).
#[test]
fn textos_de_forca_com_circuito_com_espacos_e_sem_extras() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(
                TipoDePonto::TomadaBaixa,
                (0.0, 0.0),
                Some(300.0),
                &["a"],
                Some(600),
                Some(" C3 "),
            ),
        ),
        (
            1,
            ponto_no_piso(
                TipoDePonto::TomadaMedia,
                (1000.0, 0.0),
                Some(300.0),
                &[],
                None,
                None,
            ),
        ),
    ];
    let doc = planta_do(&projeto_com(pontos, Vec::new()), ConteudoDaPlanta::Forca);
    let t = textos(&doc);
    assert!(t.iter().any(|s| s == "TB h=30cm 600 W C3"), "{t:?}");
    assert!(t.iter().any(|s| s == "TM h=30cm"), "{t:?}");
}

/// Na planta de pontos (sem eletrodutos), o rótulo fica com o texto de hoje.
#[test]
fn planta_de_pontos_nao_leva_extras_nem_eletroduto() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(
                TipoDePonto::LuzDeTeto,
                (0.0, 0.0),
                None,
                &["a"],
                Some(100),
                Some("C1"),
            ),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            300.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_do(&projeto_com(pontos, e), ConteudoDaPlanta::Pontos);
    assert!(
        eletrodutos(&doc).is_empty(),
        "a planta de pontos não leva eletroduto"
    );
    let t = textos(&doc);
    assert!(t.iter().any(|s| s == "LT A DEFINIR"), "{t:?}");
    assert!(!t.iter().any(|s| s.contains("100 W")), "{t:?}");
}

/// A planta comum, de pontos, sem móveis e de demolir e construir sai igual com e sem eletroduto,
/// potência e letras: o que a planta de pontos desenha não muda com esses dados.
#[test]
fn planta_comum_pontos_semmoveis_e_demolir_iguais_com_e_sem_eletroduto_potencia_e_letras() {
    let com = projeto_com(
        vec![
            (
                0,
                ponto_no_piso(
                    TipoDePonto::LuzDeTeto,
                    (0.0, 0.0),
                    None,
                    &["a"],
                    Some(100),
                    Some("C1"),
                ),
            ),
            (
                1,
                ponto_no_piso(
                    TipoDePonto::LuzDeTeto,
                    (2000.0, 0.0),
                    None,
                    &["a"],
                    Some(100),
                    Some("C1"),
                ),
            ),
            (
                2,
                ponto_no_piso(
                    TipoDePonto::Interruptor,
                    (0.0, 1000.0),
                    Some(1100.0),
                    &["a", "b"],
                    Some(60),
                    None,
                ),
            ),
        ],
        vec![(
            0,
            eletroduto(
                0,
                1,
                PercursoDoEletroduto::Teto,
                300.0,
                EstadoDoEletroduto::Manual,
            ),
        )],
    );
    let sem = projeto_com(
        vec![
            (
                0,
                ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
            ),
            (
                1,
                ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
            ),
            (
                2,
                ponto_no_piso(
                    TipoDePonto::Interruptor,
                    (0.0, 1000.0),
                    Some(1100.0),
                    &[],
                    None,
                    None,
                ),
            ),
        ],
        Vec::new(),
    );
    for conteudo in [
        ConteudoDaPlanta::Pontos,
        ConteudoDaPlanta::SemMoveis,
        ConteudoDaPlanta::DemolirEConstruir,
    ] {
        assert_eq!(
            planta_do(&com, conteudo),
            planta_do(&sem, conteudo),
            "{conteudo:?}"
        );
    }
}

/// Dados com a opção de dados e TV em folha própria ligada: o eletroduto DD-DD sai na planta de dados e
/// TV, e não na de força (a força só leva dados quando a opção está desligada).
#[test]
fn dados_com_a_opcao_ligada_saem_so_em_dados_e_tv() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::Dados, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::Dados, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let mut com_folha = projeto_com(pontos, e);
    com_folha
        .transacao("folha própria", |tx| {
            tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = true);
            Ok::<_, modelo::Erro>(())
        })
        .unwrap();
    assert_eq!(
        quantos_eletrodutos(&com_folha, ConteudoDaPlanta::Forca),
        0,
        "força: dados saem na folha própria"
    );
    assert_eq!(
        quantos_eletrodutos(&com_folha, ConteudoDaPlanta::DadosETv),
        1,
        "dados e TV: o DD-DD"
    );
}

/// Ponto apoiado na parede do nível 1, na posição `posicao` ao longo dela, com altura e extras.
fn ponto_na_parede_com(
    tipo: TipoDePonto,
    posicao: f64,
    altura: Option<f64>,
    comandos: &[&str],
    potencia_w: Option<u32>,
    circuito: Option<&str>,
) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede: id_parede(),
            posicao,
            lado_referencia: true,
        },
        altura,
        cano: Vec::new(),
        potencia_w,
        comandos: comandos.iter().map(|c| (*c).to_owned()).collect(),
        circuito: circuito.map(str::to_owned),
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// A elevação da parede do nível 1 sai igual, inteira, com e sem eletroduto, potência, circuito e letras.
/// A elevação não desenha eletroduto nem texto extra: só o símbolo e a cota de cada ponto da parede.
#[test]
fn elevacao_igual_com_e_sem_eletroduto_potencia_circuito_e_letras() {
    let com_extras = projeto_com(
        vec![
            (
                0,
                ponto_na_parede_com(
                    TipoDePonto::Interruptor,
                    500.0,
                    Some(1100.0),
                    &["a", "b"],
                    Some(60),
                    None,
                ),
            ),
            (
                1,
                ponto_na_parede_com(
                    TipoDePonto::LuzDeTeto,
                    1500.0,
                    Some(2400.0),
                    &["a"],
                    Some(100),
                    Some("C1"),
                ),
            ),
            (
                2,
                ponto_na_parede_com(
                    TipoDePonto::LuzDeTeto,
                    2500.0,
                    Some(2400.0),
                    &["a"],
                    Some(100),
                    Some("C1"),
                ),
            ),
            (
                3,
                ponto_na_parede_com(
                    TipoDePonto::TomadaBaixa,
                    3000.0,
                    Some(300.0),
                    &["a"],
                    Some(600),
                    Some(" C3 "),
                ),
            ),
        ],
        vec![(
            0,
            eletroduto(
                1,
                2,
                PercursoDoEletroduto::Teto,
                300.0,
                EstadoDoEletroduto::Manual,
            ),
        )],
    );
    let sem_extras = projeto_com(
        vec![
            (
                0,
                ponto_na_parede_com(
                    TipoDePonto::Interruptor,
                    500.0,
                    Some(1100.0),
                    &[],
                    None,
                    None,
                ),
            ),
            (
                1,
                ponto_na_parede_com(
                    TipoDePonto::LuzDeTeto,
                    1500.0,
                    Some(2400.0),
                    &[],
                    None,
                    None,
                ),
            ),
            (
                2,
                ponto_na_parede_com(
                    TipoDePonto::LuzDeTeto,
                    2500.0,
                    Some(2400.0),
                    &[],
                    None,
                    None,
                ),
            ),
            (
                3,
                ponto_na_parede_com(
                    TipoDePonto::TomadaBaixa,
                    3000.0,
                    Some(300.0),
                    &[],
                    None,
                    None,
                ),
            ),
        ],
        Vec::new(),
    );
    let elevacao = |p: &Projeto| {
        gerar_elevacao(
            p,
            id_parede(),
            Olhar::ParaEsquerda,
            &ParametrosVista::default(),
        )
        .documento
    };
    assert!(
        !elevacao(&com_extras).modelo.is_empty(),
        "a elevação tem desenho"
    );
    assert_eq!(elevacao(&com_extras), elevacao(&sem_extras));
}

/// Diagonal: a = (0,0), b = (3000,4000), d = 5000, flecha 600. O meio é m = (1500, 2000); a normal à
/// esquerda de a para b é n = (−0,8; 0,6). O meio afastado é m + n·600 = (1500 − 480, 2000 + 360) =
/// (1020, 2360). O raio é (5000²/4 + 600²) / (2·600) = (6 250 000 + 360 000) / 1200 = 5508,3333.
#[test]
fn arco_na_diagonal_passa_pelo_meio_afastado() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(
                TipoDePonto::LuzDeTeto,
                (3000.0, 4000.0),
                None,
                &[],
                None,
                None,
            ),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            600.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let ArcoMedido {
        raio,
        inicio,
        fim,
        meio,
    } = arco_de(&doc);
    assert!((raio - 5508.3333333).abs() < 1e-3, "raio {raio}");
    assert!(perto(inicio, (3000.0, 4000.0)), "começa em b: {inicio:?}");
    assert!(perto(fim, (0.0, 0.0)), "termina em a: {fim:?}");
    assert!(
        perto(meio, (1020.0, 2360.0)),
        "meio do arco varrido: {meio:?}"
    );
}

/// Mesma diagonal com flecha −600: o meio afastado é m − n·600 = (1500 + 480, 2000 − 360) = (1980, 1640).
/// O arco vai de a para b.
#[test]
fn arco_na_diagonal_com_flecha_negativa() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(
                TipoDePonto::LuzDeTeto,
                (3000.0, 4000.0),
                None,
                &[],
                None,
                None,
            ),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            -600.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let ArcoMedido {
        inicio, fim, meio, ..
    } = arco_de(&doc);
    assert!(perto(inicio, (0.0, 0.0)), "começa em a: {inicio:?}");
    assert!(perto(fim, (3000.0, 4000.0)), "termina em b: {fim:?}");
    assert!(
        perto(meio, (1980.0, 1640.0)),
        "meio do arco varrido: {meio:?}"
    );
}

/// Dois pontos a 0,5 mm não formam eletroduto: a distância mínima para desenhar é de 1 mm.
#[test]
fn pontos_a_meio_milimetro_nao_saem() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.5, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let p = projeto_com(pontos, e);
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Luz),
        0,
        "0,5 mm: não sai"
    );
}

/// Tomada baixa e dado: os dois pontos saem na força (a opção de dados desligada), mas o tipo não liga
/// ao outro, então o eletroduto não sai.
#[test]
fn tomada_nao_liga_a_dado_na_forca() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(
                TipoDePonto::TomadaBaixa,
                (0.0, 0.0),
                Some(300.0),
                &[],
                None,
                None,
            ),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::Dados, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let p = projeto_com(pontos, e);
    assert_eq!(
        quantos_eletrodutos(&p, ConteudoDaPlanta::Forca),
        0,
        "TB e DD não ligam"
    );
}

/// Percurso parede: linha contínua (como o teto).
#[test]
fn percurso_parede_sai_continuo() {
    let pontos = vec![
        (
            0,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (0.0, 0.0), None, &[], None, None),
        ),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Parede,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let tipos: Vec<&str> = eletrodutos(&doc)
        .iter()
        .map(|e| e.comuns.tipo_linha.as_str())
        .collect();
    assert_eq!(tipos, vec![""], "um eletroduto de parede, contínuo");
}

/// Ponta do eletroduto de parede na face: a parede vai de (0, 2800) a (3600, 2800), com espessura 150,
/// e o lado de referência é o centro. A face do lado positivo fica a 75 mm da linha de centro, para o
/// lado da normal (0, 1): y = 2800 + 75 = 2875. Com o ponto de piso em (2000, 0) e a posição 1000 na
/// parede, a ponta vai de (1000, 2875) a (2000, 0).
#[test]
fn ponta_do_eletroduto_de_parede_fica_na_face() {
    let pontos = vec![
        (0, ponto_na_parede(TipoDePonto::LuzDeTeto, 1000.0)),
        (
            1,
            ponto_no_piso(TipoDePonto::LuzDeTeto, (2000.0, 0.0), None, &[], None, None),
        ),
    ];
    let e = vec![(
        0,
        eletroduto(
            0,
            1,
            PercursoDoEletroduto::Teto,
            0.0,
            EstadoDoEletroduto::Manual,
        ),
    )];
    let doc = planta_de_luz(&projeto_com(pontos, e));
    let linha = eletrodutos(&doc)
        .into_iter()
        .find_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(l),
            _ => None,
        })
        .expect("uma linha reta");
    assert!(
        perto((linha.inicio.x, linha.inicio.y), (1000.0, 2875.0)),
        "início: {:?}",
        linha.inicio
    );
    assert!(
        perto((linha.fim.x, linha.fim.y), (2000.0, 0.0)),
        "fim: {:?}",
        linha.fim
    );
}
