//! Conteúdos de instalação da planta (formato 30): o que cada planta desenha e lista, o símbolo e o
//! rótulo do quadro (QD), e a garantia de que potência, letras e eletroduto não mudam o desenho.
//!
//! A montagem usa Ids fixos, para que dois projetos com os mesmos objetos gerem o mesmo documento.

use std::collections::BTreeSet;

use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta, gerar_planta_do_caderno};
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, ConteudoDaPlanta, Documento2D, Eletroduto, EstadoDoEletroduto,
    Fase, Forma2D, Id, LadoReferencia, Nivel, Parede, PercursoDoEletroduto, Ponto, PontoPlanta,
    Projeto, TipoDePonto, Uuid,
};

/// Os 20 tipos de ponto com a sigla de cada um (lista escrita à mão).
const TIPOS: [(TipoDePonto, &str); 20] = [
    (TipoDePonto::TomadaBaixa, "TB"),
    (TipoDePonto::TomadaMedia, "TM"),
    (TipoDePonto::TomadaAlta, "TA"),
    (TipoDePonto::TomadaDeUsoEspecifico, "TUE"),
    (TipoDePonto::Interruptor, "S"),
    (TipoDePonto::InterruptorParalelo, "S3"),
    (TipoDePonto::LuzDeTeto, "LT"),
    (TipoDePonto::LuzDeParede, "LP"),
    (TipoDePonto::Arandela, "AR"),
    (TipoDePonto::AguaFria, "AF"),
    (TipoDePonto::AguaQuente, "AQ"),
    (TipoDePonto::Esgoto, "ESG"),
    (TipoDePonto::Ralo, "RL"),
    (TipoDePonto::Gas, "GAS"),
    (TipoDePonto::ArCondicionado, "AC"),
    (TipoDePonto::Dados, "DD"),
    (TipoDePonto::Tv, "TV"),
    (TipoDePonto::RegistroDeAgua, "RA"),
    (TipoDePonto::RegistroDeGas, "RG"),
    (TipoDePonto::Quadro, "QD"),
];

fn id_nivel() -> Id<Nivel> {
    Id::de_uuid(Uuid::from_u128(1))
}

fn id_parede_norte() -> Id<Parede> {
    Id::de_uuid(Uuid::from_u128(3))
}

fn id_comodo() -> Id<Comodo> {
    Id::de_uuid(Uuid::from_u128(5))
}

fn id_ponto(i: usize) -> Id<Ponto> {
    Id::de_uuid(Uuid::from_u128(100 + i as u128))
}

fn ponto_na_parede(
    tipo: TipoDePonto,
    posicao: f64,
    altura: Option<f64>,
    observacao: &str,
) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede: id_parede_norte(),
            posicao,
            lado_referencia: true,
        },
        altura,
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: observacao.to_owned(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// Um projeto com um cômodo de 3600 x 2800 mm e os pontos dados, com Ids fixos (ponto `i` tem o Id
/// `100 + i`). Os pontos entram na ordem dada.
fn projeto_com(pontos: Vec<Ponto>) -> Projeto {
    let mut p = Projeto::novo("Conteudos");
    p.transacao("conteudos de instalação", |tx| {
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
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            },
        )?;
        let mk_parede = |a: (f64, f64), b: (f64, f64)| Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(a.0, a.1),
            fim: PontoPlanta::novo(b.0, b.1),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        tx.inserir_com_id(
            id_parede_norte(),
            mk_parede((0.0, 2800.0), (3600.0, 2800.0)),
        )?;
        tx.inserir_com_id(
            Id::de_uuid(Uuid::from_u128(4)),
            mk_parede((3600.0, 0.0), (0.0, 0.0)),
        )?;
        tx.inserir_com_id(
            Id::de_uuid(Uuid::from_u128(6)),
            mk_parede((3600.0, 2800.0), (3600.0, 0.0)),
        )?;
        tx.inserir_com_id(
            Id::de_uuid(Uuid::from_u128(7)),
            mk_parede((0.0, 0.0), (0.0, 2800.0)),
        )?;
        tx.inserir_com_id(
            id_comodo(),
            Comodo {
                nome: "Cozinha".into(),
                nivel,
                ambiente: Some(amb),
                pe_direito: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(3600.0, 0.0),
                    PontoPlanta::novo(3600.0, 2800.0),
                    PontoPlanta::novo(0.0, 2800.0),
                ],
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            },
        )?;
        for (i, ponto) in pontos.iter().enumerate() {
            tx.inserir_com_id(id_ponto(i), ponto.clone())?;
        }
        Ok::<_, modelo::Erro>(())
    })
    .expect("cômodo válido");
    p
}

/// Os 20 tipos, um de cada. Luz de teto no forro e ralo no piso; os outros na parede norte, com
/// altura (A DEFINIR no forro); o quadro por último, com altura de 1500 mm.
fn vinte_pontos() -> Vec<Ponto> {
    TIPOS
        .iter()
        .enumerate()
        .map(|(i, (tipo, _))| {
            let posicao = 100.0 + (i as f64) * 160.0;
            let altura = Some(300.0 + (i as f64) * 10.0);
            match tipo {
                TipoDePonto::LuzDeTeto => Ponto {
                    apoio: ApoioDoPonto::Forro {
                        comodo: id_comodo(),
                        ponto: PontoPlanta::novo(1800.0, 1400.0),
                    },
                    altura: None,
                    ..ponto_na_parede(*tipo, posicao, None, "")
                },
                TipoDePonto::Ralo => Ponto {
                    apoio: ApoioDoPonto::Piso {
                        comodo: id_comodo(),
                        ponto: PontoPlanta::novo(2400.0, 2200.0),
                    },
                    altura: Some(0.0),
                    ..ponto_na_parede(*tipo, posicao, None, "")
                },
                TipoDePonto::Quadro => ponto_na_parede(*tipo, posicao, Some(1500.0), ""),
                _ => ponto_na_parede(*tipo, posicao, altura, ""),
            }
        })
        .collect()
}

fn escopo() -> Escopo {
    Escopo::Nivel(Some(id_nivel()))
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

/// Siglas dos pontos escritas no desenho: o texto que começa por uma sigla e não é item de legenda.
fn siglas_no_desenho(doc: &Documento2D) -> BTreeSet<String> {
    let siglas: BTreeSet<&str> = TIPOS.iter().map(|(_, s)| *s).collect();
    textos(doc)
        .into_iter()
        .filter(|t| !t.contains(" - "))
        .filter_map(|t| {
            let primeira = t.split_whitespace().next()?.to_owned();
            siglas.contains(primeira.as_str()).then_some(primeira)
        })
        .collect()
}

/// Siglas da legenda: os textos `SIGLA - Nome`.
fn siglas_na_legenda(doc: &Documento2D) -> BTreeSet<String> {
    let siglas: BTreeSet<&str> = TIPOS.iter().map(|(_, s)| *s).collect();
    textos(doc)
        .into_iter()
        .filter_map(|t| {
            let (sigla, _) = t.split_once(" - ")?;
            siglas.contains(sigla).then(|| sigla.to_owned())
        })
        .collect()
}

fn conjunto(siglas: &[&str]) -> BTreeSet<String> {
    siglas.iter().map(|s| (*s).to_owned()).collect()
}

fn todas() -> BTreeSet<String> {
    TIPOS.iter().map(|(_, s)| (*s).to_owned()).collect()
}

fn planta_do_caderno(p: &Projeto, conteudo: ConteudoDaPlanta) -> Documento2D {
    gerar_planta_do_caderno(p, escopo(), conteudo, &ParametrosVista::default()).documento
}

#[test]
fn planta_comum_e_pontos_mostram_os_20_tipos_no_desenho() {
    let p = projeto_com(vinte_pontos());
    let comum = gerar_planta(&p, escopo(), &ParametrosVista::default());
    assert_eq!(siglas_no_desenho(&comum.documento), todas());
    assert!(siglas_na_legenda(&comum.documento).is_empty());

    let pontos = planta_do_caderno(&p, ConteudoDaPlanta::Pontos);
    assert_eq!(siglas_no_desenho(&pontos), todas());
    assert_eq!(siglas_na_legenda(&pontos), todas());
}

#[test]
fn cada_conteudo_desenha_e_lista_so_as_siglas_dele() {
    let p = projeto_com(vinte_pontos());
    let luz = conjunto(&["LT", "LP", "AR", "S", "S3", "QD"]);
    let forca = conjunto(&["TB", "TM", "TA", "TUE", "AC", "DD", "TV", "QD"]);
    let dados_e_tv = conjunto(&["DD", "TV", "QD"]);
    let hidraulica = conjunto(&["AF", "AQ", "ESG", "RL", "GAS", "RA", "RG"]);

    for (conteudo, esperado) in [
        (ConteudoDaPlanta::Luz, luz.clone()),
        (ConteudoDaPlanta::Forca, forca.clone()),
        (ConteudoDaPlanta::DadosETv, dados_e_tv.clone()),
        (ConteudoDaPlanta::Hidraulica, hidraulica.clone()),
    ] {
        let doc = planta_do_caderno(&p, conteudo);
        assert_eq!(siglas_no_desenho(&doc), esperado, "desenho de {conteudo:?}");
        assert_eq!(siglas_na_legenda(&doc), esperado, "legenda de {conteudo:?}");
    }

    // Força com a opção do caderno ligada: dados e TV saem na folha própria.
    let mut com_folha = p.clone();
    com_folha
        .transacao("folha própria", |tx| {
            tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = true);
            Ok::<_, modelo::Erro>(())
        })
        .unwrap();
    let doc = planta_do_caderno(&com_folha, ConteudoDaPlanta::Forca);
    let sem_dados = conjunto(&["TB", "TM", "TA", "TUE", "AC", "QD"]);
    assert_eq!(
        siglas_no_desenho(&doc),
        sem_dados,
        "força com folha própria"
    );
    assert_eq!(
        siglas_na_legenda(&doc),
        sem_dados,
        "legenda de força com folha própria"
    );
    // A folha de dados e TV continua mostrando os dois.
    let doc_dados = planta_do_caderno(&com_folha, ConteudoDaPlanta::DadosETv);
    assert_eq!(siglas_no_desenho(&doc_dados), dados_e_tv);

    // Os conteúdos que mostram tudo: todos os 20 tipos no desenho.
    for conteudo in [
        ConteudoDaPlanta::DemolirEConstruir,
        ConteudoDaPlanta::SemMoveis,
    ] {
        let doc = planta_do_caderno(&p, conteudo);
        assert_eq!(siglas_no_desenho(&doc), todas(), "desenho de {conteudo:?}");
        assert!(
            siglas_na_legenda(&doc).is_empty(),
            "legenda de {conteudo:?}"
        );
    }
}

#[test]
fn quadro_tem_metade_preenchida_e_retangulo_na_camada_de_pontos() {
    let p = projeto_com(vec![ponto_na_parede(
        TipoDePonto::Quadro,
        500.0,
        Some(1500.0),
        "",
    )]);
    let doc = gerar_planta(&p, escopo(), &ParametrosVista::default()).documento;
    let hachuras_solidas = doc
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-PONTOS")
        .filter(|e| matches!(&e.forma, Forma2D::Hachura(h) if h.solida))
        .count();
    assert_eq!(hachuras_solidas, 1, "uma hachura sólida para o QD");
    let retangulos = doc
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-PONTOS")
        .filter(
            |e| matches!(&e.forma, Forma2D::Polilinha(pl) if pl.fechada && pl.vertices.len() == 4),
        )
        .count();
    assert!(retangulos >= 1, "o retângulo do QD sai na camada AX-PONTOS");
}

#[test]
fn rotulo_do_quadro() {
    let casos = [
        ("", Some(1500.0), "QD h=150cm"),
        ("QD1", Some(1500.0), "QD1 h=150cm"),
        (
            "Quadro da área externa",
            Some(1500.0),
            "Quadro da ár h=150cm",
        ),
        ("Quadro sala 2", Some(1500.0), "Quadro sala h=150cm"),
        ("QD1", None, "QD1 A DEFINIR"),
        ("\nQD1", Some(1500.0), "QD1 h=150cm"),
        ("  QD1  \nsegunda linha", Some(1500.0), "QD1 h=150cm"),
    ];
    for (observacao, altura, esperado) in casos {
        let p = projeto_com(vec![ponto_na_parede(
            TipoDePonto::Quadro,
            500.0,
            altura,
            observacao,
        )]);
        let doc = gerar_planta(&p, escopo(), &ParametrosVista::default()).documento;
        assert!(
            textos(&doc).iter().any(|t| t == esperado),
            "observação {observacao:?}: rótulo {esperado:?} não está em {:?}",
            textos(&doc)
        );
    }
}

#[test]
fn potencia_letras_e_eletroduto_nao_mudam_a_planta_nem_a_de_pontos() {
    let sem_extras = projeto_com(vinte_pontos());

    let mut com_extras = vinte_pontos();
    com_extras[0].potencia_w = Some(600);
    com_extras[1].comandos = vec!["a".to_owned(), "b".to_owned()];
    let mut com_extras = projeto_com(com_extras);
    com_extras
        .transacao("eletroduto", |tx| {
            tx.inserir(Eletroduto {
                a: id_ponto(0),
                b: id_ponto(1),
                percurso: PercursoDoEletroduto::Teto,
                flecha: 300.0,
                estado: EstadoDoEletroduto::Sugerido,
            });
            Ok::<_, modelo::Erro>(())
        })
        .unwrap();

    let comum = |p: &Projeto| gerar_planta(p, escopo(), &ParametrosVista::default()).documento;
    assert_eq!(comum(&sem_extras), comum(&com_extras), "planta comum");
    assert_eq!(
        planta_do_caderno(&sem_extras, ConteudoDaPlanta::Pontos),
        planta_do_caderno(&com_extras, ConteudoDaPlanta::Pontos),
        "planta de pontos"
    );
}
