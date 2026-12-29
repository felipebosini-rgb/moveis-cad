//! Legenda da planta de instalações (E2b): o símbolo e a quantidade de cada tipo que a planta desenha, o
//! traço de eletroduto que a planta desenhou, a frase fixa em duas linhas (sem a hidráulica), os Ids da
//! legenda e as caixas dos textos. A contagem é só do que a planta desenha: o ponto de outro nível, ou
//! de parede sem corpo, não entra.

use std::collections::{BTreeSet, HashSet};

use cad2d::vistas::{Escopo, ParametrosVista, camadas, gerar_planta, gerar_planta_do_caderno};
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

fn id_comodo(i: u128) -> Id<Comodo> {
    Id::de_uuid(Uuid::from_u128(i))
}

/// Um ponto no piso do cômodo `comodo`, em `(x, y)` mm.
fn ponto(comodo: Id<Comodo>, tipo: TipoDePonto, (x, y): (f64, f64), altura: Option<f64>) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta::novo(x, y),
        },
        altura,
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// Um ponto na parede 13, do ambiente 12 (que é do nível 1): a planta de só o ambiente 2 não a desenha.
fn ponto_na_parede_do_outro_ambiente(tipo: TipoDePonto, posicao: f64) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede: Id::de_uuid(Uuid::from_u128(13)),
            posicao,
            lado_referencia: true,
        },
        altura: Some(300.0),
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// Um ponto na parede 3, que é do nível 2 e tem o ambiente do nível 1: a planta do nível 1 não a desenha.
fn ponto_na_parede(tipo: TipoDePonto, posicao: f64) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede: Id::de_uuid(Uuid::from_u128(3)),
            posicao,
            lado_referencia: true,
        },
        altura: Some(300.0),
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

fn eletroduto(a: usize, b: usize, percurso: PercursoDoEletroduto) -> Eletroduto {
    Eletroduto {
        a: Id::de_uuid(Uuid::from_u128(100 + a as u128)),
        b: Id::de_uuid(Uuid::from_u128(100 + b as u128)),
        percurso,
        flecha: 0.0,
        estado: EstadoDoEletroduto::Manual,
    }
}

/// Dois cômodos no nível 1 (Ids 5 e 10), um cômodo no nível 2 (Id 11), e uma parede (Id 3) do nível 2
/// com o ambiente do nível 1. Ponto `i` tem o Id `100 + i`; eletroduto `i`, o Id `200 + i`.
fn projeto_com(pontos: Vec<Ponto>, eletrodutos: Vec<Eletroduto>) -> Projeto {
    let mut p = Projeto::novo("Legenda");
    p.transacao("legenda de instalações", |tx| {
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
        let quadrado = |x0: f64| {
            vec![
                PontoPlanta::novo(x0, 0.0),
                PontoPlanta::novo(x0 + 3600.0, 0.0),
                PontoPlanta::novo(x0 + 3600.0, 2800.0),
                PontoPlanta::novo(x0, 2800.0),
            ]
        };
        for (id, x0) in [(5, 0.0), (10, 3600.0)] {
            tx.inserir_com_id(
                id_comodo(id),
                Comodo {
                    nome: format!("Cômodo {id}"),
                    nivel,
                    ambiente: Some(amb),
                    pe_direito: None,
                    contorno: quadrado(x0),
                    etiquetas: vec![],
                    medidas_travadas: Vec::new(),
                },
            )?;
        }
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
            id_comodo(11),
            Comodo {
                nome: "Suíte".into(),
                nivel: nivel_2,
                ambiente: Some(amb_2),
                pe_direito: None,
                contorno: quadrado(0.0),
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            },
        )?;
        tx.inserir_com_id(
            Id::de_uuid(Uuid::from_u128(3)),
            Parede {
                ambiente: amb,
                nivel: Some(nivel_2),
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
        let amb_b = Id::de_uuid(Uuid::from_u128(12));
        tx.inserir_com_id(
            amb_b,
            Ambiente {
                nome: "Outra".into(),
                pe_direito: 2700.0,
                ordem: 2,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 3,
            },
        )?;
        tx.inserir_com_id(
            Id::de_uuid(Uuid::from_u128(13)),
            Parede {
                ambiente: amb_b,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 3000.0),
                fim: PontoPlanta::novo(3600.0, 3000.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            },
        )?;
        for (i, p_) in pontos.into_iter().enumerate() {
            tx.inserir_com_id(Id::de_uuid(Uuid::from_u128(100 + i as u128)), p_)?;
        }
        for (i, e) in eletrodutos.into_iter().enumerate() {
            tx.inserir_com_id(Id::de_uuid(Uuid::from_u128(200 + i as u128)), e)?;
        }
        Ok::<(), modelo::Erro>(())
    })
    .unwrap();
    p
}

fn planta_vista(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    conteudo: ConteudoDaPlanta,
) -> cad2d::vistas::Vista {
    gerar_planta_do_caderno(
        projeto,
        Escopo::Nivel(Some(nivel)),
        conteudo,
        &ParametrosVista::default(),
    )
}

fn planta(projeto: &Projeto, nivel: Id<Nivel>, conteudo: ConteudoDaPlanta) -> Documento2D {
    planta_vista(projeto, nivel, conteudo).documento
}

/// Os textos da planta, com a posição (x, y) de cada um.
fn textos(doc: &Documento2D) -> Vec<(String, f64, f64)> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some((t.valor.clone(), t.posicao.x, t.posicao.y)),
            _ => None,
        })
        .collect()
}

fn valores(doc: &Documento2D) -> Vec<String> {
    textos(doc).into_iter().map(|(v, _, _)| v).collect()
}

/// A frase sai em duas linhas de texto (uma por período): as duas precisam aparecer.
fn tem_frase(valores: &[String]) -> bool {
    valores.iter().any(|s| s == "Planta orientativa de pontos.")
        && valores
            .iter()
            .any(|s| s == "Não substitui o projeto elétrico.")
}

/// Uma das duas linhas da frase.
fn parte_da_frase(v: &str) -> bool {
    v.starts_with("Planta orientativa") || v.starts_with("Não substitui")
}

/// Três tomadas baixas: duas no cômodo 5 e uma no cômodo 10, no nível 1. Uma no nível 2, que não conta
/// na planta do nível 1. Com 3 pontos na planta, a legenda diz "(3)".
fn tres_tomadas_e_uma_de_outro_nivel() -> Projeto {
    let tb = |c: u128, x: f64| {
        ponto(
            id_comodo(c),
            TipoDePonto::TomadaBaixa,
            (x, 500.0),
            Some(300.0),
        )
    };
    projeto_com(
        vec![tb(5, 500.0), tb(5, 1500.0), tb(10, 4000.0), tb(11, 500.0)],
        Vec::new(),
    )
}

/// Contagem certa: 3 tomadas em dois cômodos, e a da suíte (nível 2) fora da planta do nível 1.
/// Mutação "contar pontos de todos os níveis": a legenda diria "(4)" e este teste falha.
#[test]
fn contagem_e_so_do_nivel_da_planta() {
    let doc = planta(
        &tres_tomadas_e_uma_de_outro_nivel(),
        id_nivel(),
        ConteudoDaPlanta::Forca,
    );
    let esperado = format!("TB - {} (3)", TipoDePonto::TomadaBaixa.nome());
    assert!(valores(&doc).contains(&esperado), "{:?}", valores(&doc));
}

/// Conta só o que a planta desenha: com o escopo de um ambiente só, a tomada na parede do outro
/// ambiente do mesmo nível não sai, e por isso não entra na legenda. Duas tomadas no piso do ambiente e
/// uma na parede do outro: a planta mostra 2 e a legenda diz "(2)".
#[test]
fn conta_so_o_ponto_que_a_planta_desenha() {
    let p = projeto_com(
        vec![
            ponto(
                id_comodo(5),
                TipoDePonto::TomadaBaixa,
                (500.0, 500.0),
                Some(300.0),
            ),
            ponto(
                id_comodo(5),
                TipoDePonto::TomadaBaixa,
                (1500.0, 500.0),
                Some(300.0),
            ),
            ponto_na_parede_do_outro_ambiente(TipoDePonto::TomadaBaixa, 1000.0),
        ],
        Vec::new(),
    );
    let vista = gerar_planta_do_caderno(
        &p,
        Escopo::Ambiente(Id::de_uuid(Uuid::from_u128(2))),
        ConteudoDaPlanta::Forca,
        &ParametrosVista::default(),
    );
    let esperado = format!("TB - {} (2)", TipoDePonto::TomadaBaixa.nome());
    assert!(
        valores(&vista.documento).contains(&esperado),
        "{:?}",
        valores(&vista.documento)
    );
    let uuid_da_parede = Uuid::from_u128(102);
    assert!(
        !vista.origens.values().any(|u| *u == uuid_da_parede),
        "a planta não desenha o ponto de parede"
    );
}

/// Sem ponto desenhado, não há legenda nem frase: o único ponto da força está numa parede de outro nível.
#[test]
fn sem_ponto_desenhado_nao_tem_legenda_nem_frase() {
    let p = projeto_com(
        vec![ponto_na_parede(TipoDePonto::TomadaBaixa, 1000.0)],
        Vec::new(),
    );
    let v = valores(&planta(&p, id_nivel(), ConteudoDaPlanta::Forca));
    assert!(!v.iter().any(|s| s.contains(" - ")), "{v:?}");
    assert!(
        !tem_frase(&v) && !v.iter().any(|s| parte_da_frase(s)),
        "{v:?}"
    );
}

/// Só o que aparece: com tomadas baixas só, a legenda tem um item (o de TB) e nenhum outro tipo.
#[test]
fn so_o_que_aparece_na_legenda() {
    let doc = planta(
        &tres_tomadas_e_uma_de_outro_nivel(),
        id_nivel(),
        ConteudoDaPlanta::Forca,
    );
    let itens: Vec<String> = valores(&doc)
        .into_iter()
        .filter(|s| s.contains(" - "))
        .collect();
    assert_eq!(itens.len(), 1, "um item só: {itens:?}");
    assert!(itens[0].starts_with("TB - "), "{itens:?}");
}

/// Traço de piso só se há um eletroduto de piso desenhado: com o de piso, a legenda leva "Eletroduto no
/// piso" e um traço tracejado; sem ele, não leva.
#[test]
fn traco_de_piso_so_se_ha_piso_desenhado() {
    let pontos = || {
        vec![
            ponto(id_comodo(5), TipoDePonto::LuzDeTeto, (0.0, 0.0), None),
            ponto(id_comodo(5), TipoDePonto::LuzDeTeto, (2000.0, 0.0), None),
        ]
    };
    let com = planta(
        &projeto_com(pontos(), vec![eletroduto(0, 1, PercursoDoEletroduto::Piso)]),
        id_nivel(),
        ConteudoDaPlanta::Luz,
    );
    assert!(
        valores(&com).iter().any(|s| s == "Eletroduto no piso"),
        "{:?}",
        valores(&com)
    );
    let tracejados = com
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ELETRODUTO && e.comuns.tipo_linha == "DASHED")
        .count();
    assert_eq!(tracejados, 2, "o eletroduto de piso e o traço da legenda");
    let sem = planta(
        &projeto_com(pontos(), Vec::new()),
        id_nivel(),
        ConteudoDaPlanta::Luz,
    );
    assert!(
        !valores(&sem).iter().any(|s| s == "Eletroduto no piso"),
        "{:?}",
        valores(&sem)
    );
}

/// A frase sai nas plantas de luz, força e dados e TV, e não na de hidráulica.
#[test]
fn frase_nas_tres_e_nao_na_hidraulica() {
    let luz = projeto_com(
        vec![ponto(
            id_comodo(5),
            TipoDePonto::LuzDeTeto,
            (0.0, 0.0),
            None,
        )],
        Vec::new(),
    );
    let forca = projeto_com(
        vec![ponto(
            id_comodo(5),
            TipoDePonto::TomadaBaixa,
            (0.0, 0.0),
            None,
        )],
        Vec::new(),
    );
    let dados = projeto_com(
        vec![ponto(id_comodo(5), TipoDePonto::Dados, (0.0, 0.0), None)],
        Vec::new(),
    );
    let hidraulica = projeto_com(
        vec![ponto(id_comodo(5), TipoDePonto::AguaFria, (0.0, 0.0), None)],
        Vec::new(),
    );
    for (p, c) in [
        (&luz, ConteudoDaPlanta::Luz),
        (&forca, ConteudoDaPlanta::Forca),
        (&dados, ConteudoDaPlanta::DadosETv),
    ] {
        assert!(tem_frase(&valores(&planta(p, id_nivel(), c))), "{c:?}");
    }
    assert!(!tem_frase(&valores(&planta(
        &hidraulica,
        id_nivel(),
        ConteudoDaPlanta::Hidraulica
    ))));
}

/// A frase sai em duas linhas de texto, no mesmo passo de 8 mm de papel (400 mm a 1:50).
#[test]
fn frase_sai_em_duas_linhas_no_mesmo_passo() {
    let doc = planta(
        &tres_tomadas_e_uma_de_outro_nivel(),
        id_nivel(),
        ConteudoDaPlanta::Forca,
    );
    let frase: Vec<(String, f64)> = textos(&doc)
        .into_iter()
        .filter(|(v, _, _)| parte_da_frase(v))
        .map(|(v, _, y)| (v, y))
        .collect();
    assert_eq!(frase.len(), 2, "{frase:?}");
    assert_eq!(frase[0].0, "Planta orientativa de pontos.");
    assert_eq!(frase[1].0, "Não substitui o projeto elétrico.");
    assert!(
        (frase[0].1 - frase[1].1 - 8.0 * 50.0).abs() < 1e-6,
        "passo de 8 mm: {frase:?}"
    );
}

/// Nível sem ponto da planta: nada de legenda nem de frase. A planta de luz do nível 2 não tem luz.
#[test]
fn nivel_sem_ponto_da_planta_nao_tem_legenda() {
    let doc = planta(
        &tres_tomadas_e_uma_de_outro_nivel(),
        id_nivel_2(),
        ConteudoDaPlanta::Luz,
    );
    let v = valores(&doc);
    assert!(!v.iter().any(|s| s.contains(" - ")), "{v:?}");
    assert!(!tem_frase(&v), "{v:?}");
}

/// Os Ids da legenda são únicos na planta (nenhum coincide com o de um ponto ou de outro item) e saem
/// iguais em duas gerações.
#[test]
fn ids_da_legenda_sao_unicos_e_iguais_em_duas_geracoes() {
    let p = projeto_com(
        vec![
            ponto(id_comodo(5), TipoDePonto::LuzDeTeto, (0.0, 0.0), None),
            ponto(
                id_comodo(5),
                TipoDePonto::Interruptor,
                (1000.0, 0.0),
                Some(1100.0),
            ),
        ],
        vec![eletroduto(0, 1, PercursoDoEletroduto::Teto)],
    );
    let a = planta(&p, id_nivel(), ConteudoDaPlanta::Luz);
    let b = planta(&p, id_nivel(), ConteudoDaPlanta::Luz);
    let ids_a: Vec<_> = a.modelo.iter().map(|e| e.id).collect();
    let ids_b: Vec<_> = b.modelo.iter().map(|e| e.id).collect();
    assert_eq!(ids_a, ids_b, "duas gerações, mesmos ids");
    let unicos: HashSet<_> = ids_a.iter().collect();
    assert_eq!(unicos.len(), ids_a.len(), "nenhum id repetido");
}

/// Nenhuma entidade da legenda leva, na origem, o uuid de um ponto: a base dos Ids da legenda é a dela,
/// e um clique nela não seleciona um ponto. A legenda é o que a planta com legenda tem a mais que a sem.
#[test]
fn origem_da_legenda_nao_e_uuid_de_ponto() {
    let p = projeto_com(
        vec![
            ponto(id_comodo(5), TipoDePonto::LuzDeTeto, (0.0, 0.0), None),
            ponto(
                id_comodo(5),
                TipoDePonto::Interruptor,
                (1000.0, 0.0),
                Some(1100.0),
            ),
        ],
        vec![eletroduto(0, 1, PercursoDoEletroduto::Teto)],
    );
    let com = planta_vista(&p, id_nivel(), ConteudoDaPlanta::Luz);
    let parametros = ParametrosVista {
        moveis: false,
        instalacoes: Some(ConteudoDaPlanta::Luz),
        ..ParametrosVista::default()
    };
    let sem = gerar_planta(&p, Escopo::Nivel(Some(id_nivel())), &parametros).documento;
    let antes: BTreeSet<_> = sem.modelo.iter().map(|e| e.id).collect();
    let da_legenda: Vec<_> = com
        .documento
        .modelo
        .iter()
        .map(|e| e.id)
        .filter(|id| !antes.contains(id))
        .collect();
    assert!(!da_legenda.is_empty(), "a legenda desenha alguma coisa");
    let uuids_de_ponto: BTreeSet<Uuid> = p.pontos().iter().map(|(id, _)| id.uuid()).collect();
    for id in da_legenda {
        let origem = com
            .origens
            .get(&id)
            .expect("toda entidade da legenda tem origem");
        assert!(
            !uuids_de_ponto.contains(origem),
            "a origem da legenda é de ponto: {id:?}"
        );
    }
}

/// Os textos da legenda não se sobrepõem: a distância vertical entre dois deles é pelo menos a altura
/// do texto (2,5 mm de papel, a 1:50 são 125 mm).
#[test]
fn textos_da_legenda_nao_se_sobrepoe() {
    let p = projeto_com(
        vec![
            ponto(
                id_comodo(5),
                TipoDePonto::TomadaBaixa,
                (0.0, 0.0),
                Some(300.0),
            ),
            ponto(
                id_comodo(5),
                TipoDePonto::TomadaMedia,
                (1000.0, 0.0),
                Some(300.0),
            ),
            ponto(id_comodo(5), TipoDePonto::Dados, (2000.0, 0.0), None),
        ],
        vec![eletroduto(0, 1, PercursoDoEletroduto::Piso)],
    );
    let doc = planta(&p, id_nivel(), ConteudoDaPlanta::Forca);
    // Só os textos da legenda: os itens, o eletroduto e a frase.
    let mut ys: Vec<f64> = textos(&doc)
        .into_iter()
        .filter(|(v, _, _)| {
            v.contains(" - ") || parte_da_frase(v) || v.starts_with("Eletroduto no")
        })
        .map(|(_, _, y)| y)
        .collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!(
        ys.len() >= 5,
        "TB, TM, DD, o eletroduto e as duas linhas da frase: {ys:?}"
    );
    let altura = 2.5 * 50.0;
    for par in ys.windows(2) {
        assert!(
            par[1] - par[0] >= altura - 1e-6,
            "textos sobrepostos: {par:?}"
        );
    }
}

/// Com a opção de dados e TV em folha própria ligada, o item de dados sai na planta de dados e TV, e não
/// na de força. Com a opção desligada (o padrão), ele sai na força.
#[test]
fn dados_na_folha_propria_saem_so_em_dados_e_tv() {
    let pontos = || {
        vec![
            ponto(
                id_comodo(5),
                TipoDePonto::TomadaBaixa,
                (0.0, 0.0),
                Some(300.0),
            ),
            ponto(id_comodo(5), TipoDePonto::Dados, (1000.0, 0.0), None),
        ]
    };
    let mut ligada = projeto_com(pontos(), Vec::new());
    ligada
        .transacao("folha própria", |tx| {
            tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = true);
            Ok::<_, modelo::Erro>(())
        })
        .unwrap();
    let item_tb = format!("TB - {} (1)", TipoDePonto::TomadaBaixa.nome());
    let item_dados = format!("DD - {} (1)", TipoDePonto::Dados.nome());
    let forca_ligada = valores(&planta(&ligada, id_nivel(), ConteudoDaPlanta::Forca));
    assert!(forca_ligada.contains(&item_tb), "{forca_ligada:?}");
    assert!(
        !forca_ligada.contains(&item_dados),
        "força com folha própria: {forca_ligada:?}"
    );
    let dados_ligada = valores(&planta(&ligada, id_nivel(), ConteudoDaPlanta::DadosETv));
    assert!(
        dados_ligada.contains(&item_dados),
        "dados e TV: {dados_ligada:?}"
    );
    let forca_desligada = valores(&planta(
        &projeto_com(pontos(), Vec::new()),
        id_nivel(),
        ConteudoDaPlanta::Forca,
    ));
    assert!(
        forca_desligada.contains(&item_dados),
        "força sem folha própria: {forca_desligada:?}"
    );
}
