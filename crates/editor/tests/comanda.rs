//! Comanda (E5b): a regra pura de ligar as luzes às teclas de um interruptor. Sem tela.

use std::collections::BTreeSet;

use cad2d::vistas::Escopo;
use editor::planta::{AlvoDaEdicao, Cardinal, OpcaoDeVista};
use editor::planta::{Ferramenta2D, Verbo};
use editor::planta::{InstalacoesNaPlanta, Mundo, Planta, QueMostrar, TeclaDeComando};
use editor::{Item, Modificadores, ModoSelecao, Selecao, planta::comanda::tecla_do_texto};
use modelo::Laje;
use modelo::{Ambiente, Historico, LadoReferencia, Parede, Ponto2D, PontoPlanta as PPlanta};

use editor::planta::comanda::{EfeitoDaComanda, comandar, letra_livre};
use modelo::{
    ApoioDoPonto, Comodo, Erro, Fase, Id, Nivel, Ponto, PontoPlanta, Projeto, TipoDePonto,
};

fn comodo_no(nivel: Id<Nivel>) -> Comodo {
    Comodo {
        nome: "Sala".to_owned(),
        nivel,
        ambiente: None,
        contorno: vec![
            PontoPlanta {
                x: -10_000.0,
                y: -10_000.0,
            },
            PontoPlanta {
                x: 30_000.0,
                y: -10_000.0,
            },
            PontoPlanta {
                x: 30_000.0,
                y: 30_000.0,
            },
            PontoPlanta {
                x: -10_000.0,
                y: 30_000.0,
            },
        ],
        pe_direito: None,
        etiquetas: vec![],
        medidas_travadas: vec![],
    }
}

/// Um nível com um cômodo. Os pontos no piso desse cômodo ficam nesse nível.
fn nivel_com_comodo(projeto: &mut Projeto, nome: &str) -> Id<Comodo> {
    projeto
        .transacao("nivel", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: nome.to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let comodo = tx.inserir(comodo_no(nivel));
            Ok::<_, Erro>(comodo)
        })
        .unwrap()
        .0
}

fn ponto(
    projeto: &mut Projeto,
    comodo: Id<Comodo>,
    tipo: TipoDePonto,
    fase: Fase,
    comandos: &[&str],
) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta { x: 0.0, y: 0.0 },
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: None,
        comandos: s(comandos),
        circuito: None,
        observacao: String::new(),
        fase,
        etiquetas: vec![],
    };
    projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap()
        .0
}

fn inter(projeto: &mut Projeto, comodo: Id<Comodo>, comandos: &[&str]) -> Id<Ponto> {
    ponto(
        projeto,
        comodo,
        TipoDePonto::Interruptor,
        Fase::Existente,
        comandos,
    )
}

fn luz(projeto: &mut Projeto, comodo: Id<Comodo>, comandos: &[&str]) -> Id<Ponto> {
    ponto(
        projeto,
        comodo,
        TipoDePonto::LuzDeTeto,
        Fase::Existente,
        comandos,
    )
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|c| (*c).to_owned()).collect()
}

fn ok(r: Result<EfeitoDaComanda, String>) -> EfeitoDaComanda {
    r.expect("a regra deveria aceitar o clique")
}

fn recusa(r: Result<EfeitoDaComanda, String>) -> String {
    r.expect_err("a regra deveria recusar o clique")
}

// ------------------------------------------------------------------ letra livre

#[test]
fn letra_livre_comeca_em_a() {
    assert_eq!(letra_livre(&BTreeSet::new()).unwrap(), "a");
}

#[test]
fn letra_livre_depois_de_z_vai_para_aa() {
    let usadas: BTreeSet<String> = ('a'..='z').map(|c| c.to_string()).collect();
    assert_eq!(letra_livre(&usadas).unwrap(), "aa");
}

#[test]
fn letra_livre_depois_de_az_vai_para_ba() {
    let mut usadas: BTreeSet<String> = ('a'..='z').map(|c| c.to_string()).collect();
    for s in 'a'..='z' {
        usadas.insert(format!("a{s}"));
    }
    assert_eq!(letra_livre(&usadas).unwrap(), "ba");
}

#[test]
fn letra_livre_com_todas_usadas_recusa() {
    let mut usadas: BTreeSet<String> = BTreeSet::new();
    for p in 'a'..='z' {
        usadas.insert(p.to_string());
        for s in 'a'..='z' {
            usadas.insert(format!("{p}{s}"));
        }
    }
    assert_eq!(
        letra_livre(&usadas).unwrap_err(),
        "Acabaram as letras deste nível."
    );
}

#[test]
fn letra_usada_por_interruptor_ou_luz_a_demolir_nao_e_livre() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let _demolir = ponto(&mut p, c, TipoDePonto::LuzDeTeto, Fase::Demolir, &["b"]);
    let l = luz(&mut p, c, &[]);
    let e = ok(comandar(&p, i, None, l));
    assert_eq!(e.tecla.as_deref(), Some("c"));
}

#[test]
fn letra_de_outro_nivel_e_livre() {
    let mut p = Projeto::novo("Comanda");
    let c1 = nivel_com_comodo(&mut p, "Térreo");
    let c2 = nivel_com_comodo(&mut p, "Segundo");
    let i = inter(&mut p, c1, &[]);
    let _outra = luz(&mut p, c2, &["a"]);
    let l = luz(&mut p, c1, &[]);
    let e = ok(comandar(&p, i, None, l));
    assert_eq!(e.tecla.as_deref(), Some("a"));
}

// ------------------------------------------------------------------ regra pura

#[test]
fn tecla_com_quatro_luzes_tirar_uma_mantem_as_outras_e_a_tecla() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let l1 = luz(&mut p, c, &["a"]);
    let _ = luz(&mut p, c, &["a"]);
    let _ = luz(&mut p, c, &["a"]);
    let _ = luz(&mut p, c, &["a"]);
    let e = ok(comandar(&p, i, Some("a"), l1));
    assert_eq!(
        e,
        EfeitoDaComanda {
            interruptor: None,
            luz: Some(vec![]),
            tecla: Some("a".to_owned()),
            mensagem: "Tecla a: 3 luzes.".to_owned(),
        }
    );
}

#[test]
fn tirar_a_ultima_luz_apaga_a_tecla_so_deste_interruptor() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let paralelo = inter(&mut p, c, &["a"]);
    let l1 = luz(&mut p, c, &["a"]);
    let e = ok(comandar(&p, i, Some("a"), l1));
    assert_eq!(
        e,
        EfeitoDaComanda {
            interruptor: Some(vec![]),
            luz: Some(vec![]),
            tecla: None,
            mensagem: "Tecla a apagada: não acende mais luz nenhuma.".to_owned(),
        }
    );
    // O paralelo fica com a tecla: a regra não toca nos outros interruptores.
    assert_eq!(p.pontos().obter(paralelo).unwrap().comandos, s(&["a"]));
}

#[test]
fn paralelo_acende_a_luz_de_outra_tecla() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let l = luz(&mut p, c, &["b"]);
    let e = ok(comandar(&p, i, None, l));
    assert_eq!(
        e,
        EfeitoDaComanda {
            interruptor: Some(s(&["a", "b"])),
            luz: None,
            tecla: Some("b".to_owned()),
            mensagem: "Tecla b: acende esta luz (paralelo).".to_owned(),
        }
    );
}

#[test]
fn luz_de_outra_tecla_recusa_a_tecla_escolhida() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let l = luz(&mut p, c, &["b"]);
    assert_eq!(
        recusa(comandar(&p, i, Some("a"), l)),
        "Esta luz já é da tecla b."
    );
}

#[test]
fn luz_com_letra_que_o_interruptor_ja_tem_recusa_tecla_nova() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a", "b"]);
    let l = luz(&mut p, c, &["b"]);
    assert_eq!(
        recusa(comandar(&p, i, None, l)),
        "Esta luz já é da tecla b deste interruptor."
    );
}

#[test]
fn interruptor_com_3_teclas_recusa_tecla_nova() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a", "b", "c"]);
    let l = luz(&mut p, c, &[]);
    assert_eq!(
        recusa(comandar(&p, i, None, l)),
        "Este interruptor já tem 3 teclas."
    );
}

#[test]
fn tecla_nova_com_luz_sem_letra_pega_a_primeira_livre() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let _ = luz(&mut p, c, &["a"]);
    let l2 = luz(&mut p, c, &[]);
    let e = ok(comandar(&p, i, None, l2));
    assert_eq!(
        e,
        EfeitoDaComanda {
            interruptor: Some(s(&["a", "b"])),
            luz: Some(s(&["b"])),
            tecla: Some("b".to_owned()),
            mensagem: "Tecla b: 1 luz.".to_owned(),
        }
    );
}

#[test]
fn tecla_existente_com_luz_sem_letra_recebe_a_tecla_e_conta() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let _ = luz(&mut p, c, &["a"]);
    let l2 = luz(&mut p, c, &[]);
    let e = ok(comandar(&p, i, Some("a"), l2));
    assert_eq!(
        e,
        EfeitoDaComanda {
            interruptor: None,
            luz: Some(s(&["a"])),
            tecla: Some("a".to_owned()),
            mensagem: "Tecla a: 2 luzes.".to_owned(),
        }
    );
}

#[test]
fn tecla_existente_com_uma_luz_no_singular() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let l = luz(&mut p, c, &[]);
    let e = ok(comandar(&p, i, Some("a"), l));
    assert_eq!(e.mensagem, "Tecla a: 1 luz.");
    assert_eq!(e.luz, Some(s(&["a"])));
}

#[test]
fn tecla_que_o_interruptor_nao_tem_mais_vale_como_nova() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let l = luz(&mut p, c, &[]);
    // "z" saiu do interruptor (um desfazer tirou): vale como tecla nova, e vira "b".
    let e = ok(comandar(&p, i, Some("z"), l));
    assert_eq!(e.interruptor, Some(s(&["a", "b"])));
    assert_eq!(e.tecla.as_deref(), Some("b"));
    assert_eq!(e.mensagem, "Tecla b: 1 luz.");
}

#[test]
fn interruptor_inexistente_recusa() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let sumido = inter(&mut p, c, &["a"]);
    p.transacao("remover", |tx| {
        tx.remover(sumido)?;
        Ok::<_, Erro>(())
    })
    .unwrap();
    let l = luz(&mut p, c, &[]);
    assert_eq!(
        recusa(comandar(&p, sumido, None, l)),
        "Esse interruptor não existe mais."
    );
}

#[test]
fn clique_que_nao_e_luz_recusa() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &[]);
    let tomada = ponto(&mut p, c, TipoDePonto::TomadaBaixa, Fase::Existente, &[]);
    assert_eq!(recusa(comandar(&p, i, None, tomada)), "Clique numa luz.");
}

#[test]
fn luz_a_demolir_recusa() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &[]);
    let l = ponto(&mut p, c, TipoDePonto::LuzDeTeto, Fase::Demolir, &[]);
    assert_eq!(recusa(comandar(&p, i, None, l)), "Esta luz é a demolir.");
}

#[test]
fn luz_de_outro_nivel_recusa() {
    let mut p = Projeto::novo("Comanda");
    let c1 = nivel_com_comodo(&mut p, "Térreo");
    let c2 = nivel_com_comodo(&mut p, "Segundo");
    let i = inter(&mut p, c1, &[]);
    let l = luz(&mut p, c2, &[]);
    assert_eq!(
        recusa(comandar(&p, i, None, l)),
        "A luz está em outro nível."
    );
}

// ------------------------------------------------------------------ regra: projeto sem nível e texto da tecla

#[test]
fn projeto_sem_nivel_acende_a_luz_com_a_primeira_letra() {
    // Ambiente e parede sem nível, e o projeto sem nenhum nível: `nivel_do_ponto` dá `None` aos dois pontos.
    let mut p = Projeto::novo("Comanda");
    let (parede, _) = p
        .transacao("sem nivel", |tx| {
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".to_owned(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 1,
            });
            let parede = tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PPlanta { x: 0.0, y: 0.0 },
                fim: PPlanta { x: 4000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            Ok::<_, Erro>(parede)
        })
        .unwrap();
    let na_parede = |p: &mut Projeto, tipo: TipoDePonto, posicao: f64, comandos: &[&str]| {
        let valor = Ponto {
            tipo,
            apoio: ApoioDoPonto::Parede {
                parede,
                posicao,
                lado_referencia: false,
            },
            altura: Some(1200.0),
            cano: vec![],
            potencia_w: None,
            comandos: s(comandos),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        p.transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
            .unwrap()
            .0
    };
    let i = na_parede(&mut p, TipoDePonto::Interruptor, 1000.0, &["a"]);
    let l = na_parede(&mut p, TipoDePonto::LuzDeTeto, 2000.0, &[]);
    let e = ok(comandar(&p, i, None, l));
    assert_eq!(e.tecla.as_deref(), Some("b"));
    assert_eq!(e.luz, Some(s(&["b"])));
}

#[test]
fn clique_que_nao_e_interruptor_recusa_com_a_mensagem_de_selecao() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let tomada = ponto(&mut p, c, TipoDePonto::TomadaBaixa, Fase::Existente, &[]);
    let l = luz(&mut p, c, &[]);
    assert_eq!(
        recusa(comandar(&p, tomada, None, l)),
        "Selecione um interruptor e chame Comanda de novo."
    );
}

#[test]
fn tecla_do_texto_aceita_letra_n_e_nova_e_recusa_o_que_falta() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = ponto(
        &mut p,
        c,
        TipoDePonto::Interruptor,
        Fase::Existente,
        &["a", "b"],
    );
    assert_eq!(tecla_do_texto(&p, i, "a"), Ok(Some("a".to_owned())));
    assert_eq!(tecla_do_texto(&p, i, " B "), Ok(Some("b".to_owned())));
    assert_eq!(tecla_do_texto(&p, i, "N"), Ok(None));
    assert_eq!(tecla_do_texto(&p, i, "nova"), Ok(None));
    assert_eq!(
        tecla_do_texto(&p, i, "z"),
        Err("Este interruptor não tem a tecla z.".to_owned())
    );
    // Com a tecla `n` no interruptor, `N` é ela e `NOVA` é a nova.
    let j = ponto(&mut p, c, TipoDePonto::Interruptor, Fase::Existente, &["n"]);
    assert_eq!(tecla_do_texto(&p, j, "n"), Ok(Some("n".to_owned())));
    assert_eq!(tecla_do_texto(&p, j, "NOVA"), Ok(None));
    let cheio = ponto(
        &mut p,
        c,
        TipoDePonto::Interruptor,
        Fase::Existente,
        &["a", "b", "c"],
    );
    assert_eq!(
        tecla_do_texto(&p, cheio, "nova"),
        Err("Este interruptor já tem 3 teclas.".to_owned())
    );
}

// ------------------------------------------------------------------ comando por clique e por texto

struct Cena {
    projeto: Projeto,
    nivel: Id<Nivel>,
    comodo: Id<Comodo>,
    parede: Id<Parede>,
}

/// Uma parede sul (0,0)-(4000,0) num cômodo de 4000 x 3000, no "Térreo" (cópia do E5a).
fn cena_com_parede() -> Cena {
    let mut projeto = Projeto::novo("Comanda");
    let (nivel, comodo, parede) = projeto
        .transacao("cena", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".to_owned(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let parede = tx.inserir(Parede {
                ambiente,
                nivel: Some(nivel),
                inicio: PPlanta { x: 0.0, y: 0.0 },
                fim: PPlanta { x: 4000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            let comodo = tx.inserir(Comodo {
                nome: "Sala".to_owned(),
                nivel,
                ambiente: Some(ambiente),
                contorno: vec![
                    PPlanta { x: 0.0, y: 0.0 },
                    PPlanta { x: 4000.0, y: 0.0 },
                    PPlanta {
                        x: 4000.0,
                        y: 3000.0,
                    },
                    PPlanta { x: 0.0, y: 3000.0 },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            });
            Ok::<_, Erro>((nivel, comodo, parede))
        })
        .unwrap()
        .0;
    Cena {
        projeto,
        nivel,
        comodo,
        parede,
    }
}

/// Um ponto no piso do cômodo da cena (cópia do E5a, sem comandos).
fn no_piso(c: &mut Cena, tipo: TipoDePonto, x: f64, y: f64, comandos: &[&str]) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo: c.comodo,
            ponto: PontoPlanta { x, y },
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: None,
        comandos: s(comandos),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    c.projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap()
        .0
}

/// Um ponto apoiado na parede da cena, `posicao` mm ao longo dela (cópia do E5a).
fn na_parede(c: &mut Cena, tipo: TipoDePonto, posicao: f64, comandos: &[&str]) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede: c.parede,
            posicao,
            lado_referencia: false,
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: None,
        comandos: s(comandos),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    c.projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap()
        .0
}

/// A planta do nível da cena, mostrando a planta (cópia do E5a).
fn planta_da(c: &Cena) -> Planta {
    let mut planta = Planta::nova();
    planta.definir_tamanho(1000.0, 700.0);
    planta.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(c.nivel))));
    planta
}

fn clicar(planta: &mut Planta, mundo: &mut Mundo<'_>, x: f64, y: f64) {
    planta.clicar_em(mundo, Ponto2D::novo(x, y), Modificadores::NENHUM);
}

fn ultima_mensagem(planta: &Planta) -> String {
    planta.linha_de_comando().ultimas(3).join(" | ")
}

#[test]
fn comanda_recusa_sem_luz_em_instalacoes() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.linha_enter(&mut mundo, "COMANDA");
    assert!(planta.comando_ativo().is_none());
    assert!(
        ultima_mensagem(&planta).contains("Escolha Luz em Instalações para ligar luzes às teclas.")
    );
}

#[test]
fn comanda_recusa_selecao_que_nao_e_um_interruptor() {
    let mut c = cena_com_parede();
    let tomada = no_piso(&mut c, TipoDePonto::TomadaBaixa, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(tomada), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    assert!(planta.comando_ativo().is_none());
    assert!(ultima_mensagem(&planta).contains("Selecione um interruptor e chame Comanda de novo."));
}

#[test]
fn comanda_tres_cliques_viram_tres_passos_e_a_tecla_acende_as_luzes() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l1 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let l2 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1500.0, &[]);
    let l3 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2500.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        assert!(planta.comanda_em_curso().is_some());
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 1 luz."));
        clicar(&mut planta, &mut mundo, 2000.0, 1500.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 2 luzes."));
        clicar(&mut planta, &mut mundo, 2500.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 3 luzes."));
        assert!(planta.comando_ativo().is_some(), "o comando continua");
        assert!(sel.contem(Item::Ponto(i)), "a seleção não muda");
    }
    assert_eq!(c.projeto.pontos().obter(i).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l1).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l2).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l3).unwrap().comandos, s(&["a"]));
    assert_eq!(h.passos_desfazer(), 3, "um passo por clique que mudou algo");
}

#[test]
fn comanda_clique_numa_tomada_recusa_e_nao_cria_passo() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &["a"]);
    let _ = no_piso(&mut c, TipoDePonto::TomadaBaixa, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Clique numa luz."));
    }
    assert_eq!(h.passos_desfazer(), 0);
}

#[test]
fn comanda_esc_encerra_e_a_comanda_em_curso_some() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    assert!(planta.comanda_em_curso().is_some());
    planta.tecla(&mut mundo, TeclaDeComando::Esc);
    assert!(planta.comanda_em_curso().is_none());
    assert!(planta.comando_ativo().is_none());
}

#[test]
fn comanda_texto_com_letra_que_o_interruptor_nao_tem_recusa_e_o_comando_continua() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &["a"]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    planta.linha_enter(&mut mundo, "T");
    planta.linha_enter(&mut mundo, "z");
    assert!(ultima_mensagem(&planta).contains("Este interruptor não tem a tecla z."));
    assert!(planta.comando_ativo().is_some());
}

#[test]
fn teclas_da_comanda_com_0_2_e_3_letras() {
    for (letras, esperado) in [
        (vec![], vec![None]),
        (
            vec!["a", "b"],
            vec![None, Some("a".to_owned()), Some("b".to_owned())],
        ),
        (
            vec!["a", "b", "c"],
            vec![
                Some("a".to_owned()),
                Some("b".to_owned()),
                Some("c".to_owned()),
            ],
        ),
    ] {
        let mut c = cena_com_parede();
        let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &letras);
        let mut h = Historico::default();
        let mut sel = Selecao::default();
        sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
        let mut planta = planta_da(&c);
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        assert_eq!(
            planta.teclas_da_comanda(mundo.projeto),
            esperado,
            "{letras:?}"
        );
    }
}

#[test]
fn comanda_acha_luz_numa_parede() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = na_parede(&mut c, TipoDePonto::LuzDeParede, 2000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        // O símbolo da luz de parede fica na face da parede (y = -75 mm: meia espessura de 150 mm).
        clicar(&mut planta, &mut mundo, 2000.0, -75.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 1 luz."));
    }
    assert_eq!(c.projeto.pontos().obter(l).unwrap().comandos, s(&["a"]));
}

// ------------------------------------------------------------------ fecho da E5b

#[test]
fn comanda_valor_do_pedido_mostra_nova_e_a_tecla_atual() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        assert!(
            planta.prompt().contains("nova"),
            "pedido: {}",
            planta.prompt()
        );
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(
            planta.prompt().contains("<a>"),
            "pedido: {}",
            planta.prompt()
        );
    }
    assert_eq!(c.projeto.pontos().obter(l).unwrap().comandos, s(&["a"]));
}

#[test]
fn comanda_texto_vazio_mantem_a_tecla_sem_erro() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &["a"]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    planta.linha_enter(&mut mundo, "T");
    planta.linha_enter(&mut mundo, "a");
    planta.linha_enter(&mut mundo, "T");
    planta.linha_enter(&mut mundo, "");
    assert!(planta.comando_ativo().is_some());
    assert_eq!(
        planta.comanda_em_curso().unwrap().tecla.as_deref(),
        Some("a")
    );
    assert!(!ultima_mensagem(&planta).contains("não tem a tecla"));
}

#[test]
fn comanda_somente_leitura_recusa() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h)
        .somente_leitura(true)
        .com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    assert!(planta.comando_ativo().is_none());
    assert!(ultima_mensagem(&planta).contains("O projeto está aberto somente para leitura."));
}

#[test]
fn comanda_interruptor_removido_no_meio_erra_e_termina() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l1 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let l2 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1500.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
    }
    c.projeto
        .transacao("remover", |tx| {
            tx.remover(i)?;
            Ok::<_, Erro>(())
        })
        .unwrap();
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        clicar(&mut planta, &mut mundo, 2000.0, 1500.0);
    }
    assert!(ultima_mensagem(&planta).contains("Esse interruptor não existe mais."));
    assert!(planta.comando_ativo().is_none());
    assert!(c.projeto.pontos().obter(l2).unwrap().comandos.is_empty());
    assert_eq!(c.projeto.pontos().obter(l1).unwrap().comandos, s(&["a"]));
}

#[test]
fn comanda_desfazer_um_e_o_clique_seguinte_vale() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l1 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let l2 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1500.0, &[]);
    let l3 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2500.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        clicar(&mut planta, &mut mundo, 2000.0, 1500.0);
        clicar(&mut planta, &mut mundo, 2500.0, 1000.0);
        mundo.desfazer().unwrap();
        assert!(
            planta.comando_ativo().is_some(),
            "o comando continua depois de desfazer"
        );
        clicar(&mut planta, &mut mundo, 2500.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 3 luzes."));
    }
    assert_eq!(c.projeto.pontos().obter(l1).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l2).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l3).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(i).unwrap().comandos, s(&["a"]));
}

#[test]
fn comanda_desfazer_a_tecla_inteira_e_clicar_de_novo_cria_a_tecla() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l1 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let l2 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1500.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        mundo.desfazer().unwrap();
        // A tecla "a" sumiu com o desfazer: o clique seguinte vale como tecla nova.
        clicar(&mut planta, &mut mundo, 2000.0, 1500.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 1 luz."));
    }
    assert_eq!(c.projeto.pontos().obter(i).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l2).unwrap().comandos, s(&["a"]));
    assert!(c.projeto.pontos().obter(l1).unwrap().comandos.is_empty());
}

// ------------------------------------------------------------------ correções da revisão (E5b, rodada 1)

#[test]
fn luz_com_duas_letras_perde_a_lista_toda() {
    let mut p = Projeto::novo("Comanda");
    let c = nivel_com_comodo(&mut p, "Térreo");
    let i = inter(&mut p, c, &["a"]);
    let l = luz(&mut p, c, &["a", "b"]);
    let e = ok(comandar(&p, i, Some("a"), l));
    assert_eq!(e.luz, Some(vec![]));
}

#[test]
fn comanda_salto_ligado_acha_a_luz_fora_da_grade() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 1370.0, 1430.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    planta.modos_mut().entrada.modos.definir_salto(true);
    planta.modos_mut().entrada.modos.passo = 1000.0;
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 1370.0, 1430.0);
        assert!(
            ultima_mensagem(&planta).contains("Tecla a: 1 luz."),
            "{}",
            ultima_mensagem(&planta)
        );
    }
    assert_eq!(c.projeto.pontos().obter(l).unwrap().comandos, s(&["a"]));
}

#[test]
fn comanda_seletor_trocado_no_meio_recusa_sem_gravar_e_volta_a_valer() {
    for opcao in [InstalacoesNaPlanta::SoSimbolos, InstalacoesNaPlanta::Forca] {
        let mut c = cena_com_parede();
        let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
        let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
        let mut h = Historico::default();
        let mut sel = Selecao::default();
        sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
        let mut planta = planta_da(&c);
        {
            let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
            planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
            planta.linha_enter(&mut mundo, "COMANDA");
            planta.mostrar_instalacoes(&mut mundo, opcao);
            clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
            assert!(
                ultima_mensagem(&planta)
                    .contains("Escolha Luz em Instalações para ligar luzes às teclas."),
                "{opcao:?}: {}",
                ultima_mensagem(&planta)
            );
            assert!(
                planta.comando_ativo().is_some(),
                "{opcao:?}: o comando segue ativo"
            );
        }
        assert_eq!(h.passos_desfazer(), 0, "{opcao:?}: nada gravado");
        assert!(
            c.projeto.pontos().obter(l).unwrap().comandos.is_empty(),
            "{opcao:?}"
        );
        {
            let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
            planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
            clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
            assert!(
                ultima_mensagem(&planta).contains("Tecla a: 1 luz."),
                "{opcao:?}"
            );
        }
        assert_eq!(h.passos_desfazer(), 1, "{opcao:?}");
        assert_eq!(
            c.projeto.pontos().obter(l).unwrap().comandos,
            s(&["a"]),
            "{opcao:?}"
        );
    }
}

#[test]
fn tecla_em_vigor_ctrl_z_devolve_a_tecla_e_o_clique_seguinte_vale() {
    let mut c = cena_com_parede();
    let i = no_piso(
        &mut c,
        TipoDePonto::Interruptor,
        1000.0,
        1000.0,
        &["a", "b", "c"],
    );
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &["a"]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        assert_eq!(
            planta.comanda_em_curso().unwrap().tecla.as_deref(),
            Some("a")
        );
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a apagada"));
        planta.tecla(&mut mundo, TeclaDeComando::CtrlZ);
        assert_eq!(
            planta.comanda_em_curso().unwrap().tecla.as_deref(),
            Some("a")
        );
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a apagada"));
    }
    assert_eq!(
        c.projeto.pontos().obter(i).unwrap().comandos,
        s(&["b", "c"])
    );
    assert!(c.projeto.pontos().obter(l).unwrap().comandos.is_empty());
}

#[test]
fn desfazer_a_criacao_da_tecla_volta_o_pedido_para_nova() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 1 luz."));
        planta.tecla(&mut mundo, TeclaDeComando::CtrlZ);
        assert!(planta.prompt().contains("<nova>"), "{}", planta.prompt());
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 1 luz."));
    }
    assert_eq!(c.projeto.pontos().obter(i).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l).unwrap().comandos, s(&["a"]));
}

#[test]
fn interruptor_que_sumiu_no_meio_erra_e_o_comando_termina() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
    }
    c.projeto
        .transacao("remover", |tx| {
            tx.remover(i)?;
            Ok::<_, Erro>(())
        })
        .unwrap();
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        clicar(&mut planta, &mut mundo, 2500.0, 2500.0);
    }
    assert!(ultima_mensagem(&planta).contains("Esse interruptor não existe mais."));
    assert!(planta.comando_ativo().is_none());
}

#[test]
fn interruptor_que_virou_tomada_erra_e_o_comando_termina() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
    }
    c.projeto
        .transacao("mudar", |tx| {
            tx.alterar(i, |p| p.tipo = TipoDePonto::TomadaBaixa)?;
            Ok::<_, Erro>(())
        })
        .unwrap();
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
    }
    assert!(ultima_mensagem(&planta).contains("Selecione um interruptor e chame Comanda de novo."));
    assert!(planta.comando_ativo().is_none());
    assert_eq!(h.passos_desfazer(), 0);
    assert!(c.projeto.pontos().obter(l).unwrap().comandos.is_empty());
}

#[test]
fn interruptor_a_demolir_no_meio_erra_e_o_comando_termina() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let _l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
    }
    c.projeto
        .transacao("demolir", |tx| {
            tx.alterar(i, |p| p.fase = Fase::Demolir)?;
            Ok::<_, Erro>(())
        })
        .unwrap();
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
    }
    assert!(ultima_mensagem(&planta).contains("Selecione um interruptor e chame Comanda de novo."));
    assert!(planta.comando_ativo().is_none());
}

#[test]
fn interruptor_paralelo_funciona_como_o_interruptor() {
    let mut c = cena_com_parede();
    let i = no_piso(
        &mut c,
        TipoDePonto::InterruptorParalelo,
        1000.0,
        1000.0,
        &[],
    );
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(ultima_mensagem(&planta).contains("Tecla a: 1 luz."));
    }
    assert_eq!(c.projeto.pontos().obter(i).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l).unwrap().comandos, s(&["a"]));
}

#[test]
fn escolher_tecla_da_comanda_valida_inexistente_nova_com_3_e_sem_comando() {
    let mut c = cena_com_parede();
    let i = no_piso(
        &mut c,
        TipoDePonto::Interruptor,
        1000.0,
        1000.0,
        &["a", "b"],
    );
    let _ = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        planta.escolher_tecla_da_comanda(mundo.projeto, Some("b".to_owned()));
        assert_eq!(
            planta.comanda_em_curso().unwrap().tecla.as_deref(),
            Some("b")
        );
        planta.escolher_tecla_da_comanda(mundo.projeto, Some("z".to_owned()));
        assert_eq!(
            planta.comanda_em_curso().unwrap().tecla.as_deref(),
            Some("b")
        );
    }
    let mut c3 = cena_com_parede();
    let i3 = no_piso(
        &mut c3,
        TipoDePonto::Interruptor,
        1000.0,
        1000.0,
        &["a", "b", "c"],
    );
    let mut h3 = Historico::default();
    let mut sel3 = Selecao::default();
    sel3.clicar_objeto_do_modelo(Item::Ponto(i3), ModoSelecao::Somar);
    let mut planta3 = planta_da(&c3);
    {
        let mut mundo = Mundo::novo(&mut c3.projeto, &mut h3).com_selecao_do_modelo(&mut sel3);
        planta3.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta3.linha_enter(&mut mundo, "COMANDA");
        planta3.escolher_tecla_da_comanda(mundo.projeto, None);
        assert_eq!(
            planta3.comanda_em_curso().unwrap().tecla.as_deref(),
            Some("a")
        );
    }
    let semcomando = planta_da(&c3);
    let mut semcomando = semcomando;
    semcomando.escolher_tecla_da_comanda(&c3.projeto, Some("a".to_owned()));
    assert!(semcomando.comanda_em_curso().is_none());
}

#[test]
fn comanda_com_3_teclas_comeca_na_primeira() {
    let mut c = cena_com_parede();
    let i = no_piso(
        &mut c,
        TipoDePonto::Interruptor,
        1000.0,
        1000.0,
        &["b", "c", "d"],
    );
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    assert_eq!(
        planta.comanda_em_curso().unwrap().tecla.as_deref(),
        Some("b")
    );
}

#[test]
fn comanda_enter_encerra_e_enter_de_novo_repete_com_o_mesmo_interruptor() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    planta.tecla(&mut mundo, TeclaDeComando::Enter);
    assert!(planta.comando_ativo().is_none());
    planta.tecla(&mut mundo, TeclaDeComando::Enter);
    assert_eq!(planta.comando_ativo(), Some(Verbo::Comanda));
    assert_eq!(planta.comanda_em_curso().unwrap().interruptor, i);
}

#[test]
fn outro_comando_encerra_a_comanda() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    planta.acionar(&mut mundo, Ferramenta2D::Zoom);
    assert!(planta.comanda_em_curso().is_none());
}

#[test]
fn comanda_nivel_trocado_no_meio_recusa_sem_passo() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let (_c2, nivel2) = c
        .projeto
        .transacao("nivel 2", |tx| {
            let nivel2 = tx.inserir(Nivel {
                nome: "Segundo".to_owned(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let comodo2 = tx.inserir(Comodo {
                nome: "Quarto".to_owned(),
                nivel: nivel2,
                ambiente: None,
                contorno: vec![
                    PPlanta { x: 5000.0, y: 0.0 },
                    PPlanta { x: 7000.0, y: 0.0 },
                    PPlanta {
                        x: 7000.0,
                        y: 2000.0,
                    },
                    PPlanta {
                        x: 5000.0,
                        y: 2000.0,
                    },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            });
            Ok::<_, Erro>((comodo2, nivel2))
        })
        .unwrap()
        .0;
    let _l2 = c
        .projeto
        .transacao("luz 2", |tx| {
            Ok::<_, Erro>(tx.inserir(Ponto {
                tipo: TipoDePonto::LuzDeTeto,
                apoio: ApoioDoPonto::Piso {
                    comodo: _c2,
                    ponto: PPlanta {
                        x: 6000.0,
                        y: 1000.0,
                    },
                },
                altura: Some(1200.0),
                cano: vec![],
                potencia_w: None,
                comandos: vec![],
                circuito: None,
                observacao: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            }))
        })
        .unwrap()
        .0;
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        planta.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel2))));
        clicar(&mut planta, &mut mundo, 6000.0, 1000.0);
        assert!(
            ultima_mensagem(&planta).contains("A luz está em outro nível."),
            "{}",
            ultima_mensagem(&planta)
        );
    }
    assert_eq!(h.passos_desfazer(), 0);
}

#[test]
fn comanda_recusa_sem_selecao_e_com_dois_itens() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let t = no_piso(&mut c, TipoDePonto::TomadaBaixa, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        assert!(
            ultima_mensagem(&planta).contains("Selecione um interruptor e chame Comanda de novo.")
        );
    }
    assert!(planta.comando_ativo().is_none());
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    sel.clicar_objeto_do_modelo(Item::Ponto(t), ModoSelecao::Somar);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.linha_enter(&mut mundo, "COMANDA");
        assert!(
            ultima_mensagem(&planta).contains("Selecione um interruptor e chame Comanda de novo.")
        );
    }
    assert!(planta.comando_ativo().is_none());
}

#[test]
fn comanda_recusa_desenho_livre_e_interruptor_a_demolir_no_comeco() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    planta.mostrar(QueMostrar::Desenho);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
    }
    assert!(planta.comando_ativo().is_none());
    assert!(
        ultima_mensagem(&planta)
            .contains("Escolha a Planta no seletor para ligar as luzes às teclas.")
    );
    c.projeto
        .transacao("demolir", |tx| {
            tx.alterar(i, |p| p.fase = Fase::Demolir)?;
            Ok::<_, Erro>(())
        })
        .unwrap();
    let mut planta2 = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta2.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta2.linha_enter(&mut mundo, "COMANDA");
    }
    assert!(planta2.comando_ativo().is_none());
    assert!(
        ultima_mensagem(&planta2).contains("Selecione um interruptor e chame Comanda de novo.")
    );
}

#[test]
fn comanda_recusa_na_elevacao_sem_gravar() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta
            .escolher_vista(&mundo, OpcaoDeVista::Elevacao(Cardinal::Sul), None)
            .unwrap();
        planta.linha_enter(&mut mundo, "COMANDA");
        assert!(planta.comando_ativo().is_none());
        assert!(
            ultima_mensagem(&planta).contains("somente leitura"),
            "{}",
            ultima_mensagem(&planta)
        );
    }
    assert_eq!(h.passos_desfazer(), 0);
}

#[test]
fn comanda_recusa_na_edicao_de_vista_e_na_prancha_com_a_mensagem_de_construcao() {
    for alvo in [
        AlvoDaEdicao::Vista {
            vista: Id::novo(),
            denominador: 50,
        },
        AlvoDaEdicao::Papel {
            desenho: Id::novo(),
            folha: 0,
        },
    ] {
        let mut c = cena_com_parede();
        let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
        let mut h = Historico::default();
        let mut sel = Selecao::default();
        sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
        let mut planta = planta_da(&c);
        planta.definir_alvo(alvo);
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        assert!(planta.comando_ativo().is_none());
        assert!(
            ultima_mensagem(&planta).contains("COMANDA")
                && ultima_mensagem(&planta).contains("só valem na aba Planta"),
            "{}",
            ultima_mensagem(&planta)
        );
        drop(mundo);
        assert_eq!(h.passos_desfazer(), 0);
    }
}

#[test]
fn luz_de_teto_sob_laje_ainda_e_achada() {
    let mut c = cena_com_parede();
    let nivel = c.nivel;
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    c.projeto
        .transacao("laje", |tx| {
            tx.inserir(Laje {
                nome: "Laje".to_owned(),
                nivel,
                ambiente: None,
                material: None,
                contorno: vec![
                    PPlanta { x: 0.0, y: 0.0 },
                    PPlanta { x: 4000.0, y: 0.0 },
                    PPlanta {
                        x: 4000.0,
                        y: 3000.0,
                    },
                    PPlanta { x: 0.0, y: 3000.0 },
                ],
                aberturas: vec![],
                elevacao_topo: 2700.0,
                espessura: 150.0,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok::<_, Erro>(())
        })
        .unwrap();
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
        assert!(
            ultima_mensagem(&planta).contains("Tecla a: 1 luz."),
            "{}",
            ultima_mensagem(&planta)
        );
    }
    assert_eq!(c.projeto.pontos().obter(l).unwrap().comandos, s(&["a"]));
}

#[test]
fn duas_luzes_no_mesmo_lugar_so_uma_ganha_a_letra_e_o_clique_repetido_age_nela() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l1 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let l2 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1020.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1010.0);
        assert!(
            ultima_mensagem(&planta).contains("Tecla a: 1 luz."),
            "{}",
            ultima_mensagem(&planta)
        );
    }
    let com_letra: Vec<Id<Ponto>> = [l1, l2]
        .into_iter()
        .filter(|id| c.projeto.pontos().obter(*id).unwrap().comandos == s(&["a"]))
        .collect();
    assert_eq!(com_letra.len(), 1, "só uma das duas luzes ganha a letra");
    let escolhida = com_letra[0];
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        clicar(&mut planta, &mut mundo, 2000.0, 1010.0);
        assert!(
            ultima_mensagem(&planta).contains("Tecla a apagada"),
            "{}",
            ultima_mensagem(&planta)
        );
    }
    assert!(
        c.projeto
            .pontos()
            .obter(escolhida)
            .unwrap()
            .comandos
            .is_empty()
    );
    let outra = if escolhida == l1 { l2 } else { l1 };
    assert!(c.projeto.pontos().obter(outra).unwrap().comandos.is_empty());
}

// ------------------------------------------------------------------ rodada 3: pedido, desfazer, refazer, sincronizar, mira

fn pedidos(planta: &Planta) -> usize {
    planta
        .linha_de_comando()
        .ultimas(500)
        .iter()
        .filter(|m| m.contains("Clique nas luzes da tecla"))
        .count()
}

fn comandos_de(c: &Cena, id: Id<Ponto>) -> Vec<String> {
    c.projeto.pontos().obter(id).unwrap().comandos.clone()
}

#[test]
fn clique_que_grava_acrescenta_uma_linha_de_pedido_e_mostra_a_tecla() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let _l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    let antes = pedidos(&planta);
    clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
    assert_eq!(
        pedidos(&planta) - antes,
        1,
        "um clique que grava: uma linha de pedido"
    );
    assert!(
        planta.prompt().contains("<a>"),
        "pedido: {}",
        planta.prompt()
    );
}

#[test]
fn tecla_por_texto_valida_vazia_e_recusada_acrescentam_uma_linha_de_pedido() {
    for texto in ["a", "", "z"] {
        let mut c = cena_com_parede();
        let i = no_piso(
            &mut c,
            TipoDePonto::Interruptor,
            1000.0,
            1000.0,
            &["a", "b"],
        );
        let _l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
        let mut h = Historico::default();
        let mut sel = Selecao::default();
        sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
        let mut planta = planta_da(&c);
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        planta.linha_enter(&mut mundo, "T");
        let antes = pedidos(&planta);
        planta.linha_enter(&mut mundo, texto);
        assert_eq!(
            pedidos(&planta) - antes,
            1,
            "texto {texto:?}: uma linha de pedido"
        );
    }
}

#[test]
fn ctrl_z_um_depois_todos_e_o_passo_de_antes_do_comando_fica() {
    let mut c = cena_com_parede();
    let comodo = c.comodo;
    let (tomada, registro) = c
        .projeto
        .transacao("antes", |tx| {
            Ok::<_, Erro>(tx.inserir(Ponto {
                tipo: TipoDePonto::TomadaBaixa,
                apoio: ApoioDoPonto::Piso {
                    comodo,
                    ponto: PPlanta {
                        x: 3000.0,
                        y: 2000.0,
                    },
                },
                altura: Some(1200.0),
                cano: vec![],
                potencia_w: None,
                comandos: vec![],
                circuito: None,
                observacao: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    let mut h = Historico::default();
    h.registrar(registro);
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l1 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let l2 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1500.0, &[]);
    let l3 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2500.0, 1000.0, &[]);
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
    clicar(&mut planta, &mut mundo, 2000.0, 1500.0);
    clicar(&mut planta, &mut mundo, 2500.0, 1000.0);
    planta.tecla(&mut mundo, TeclaDeComando::CtrlZ);
    assert_eq!(planta.comando_ativo(), Some(Verbo::Comanda));
    assert!(
        mundo
            .projeto
            .pontos()
            .obter(l3)
            .unwrap()
            .comandos
            .is_empty()
    );
    assert_eq!(
        mundo.projeto.pontos().obter(l2).unwrap().comandos,
        s(&["a"])
    );
    planta.tecla(&mut mundo, TeclaDeComando::CtrlZ);
    planta.tecla(&mut mundo, TeclaDeComando::CtrlZ);
    assert!(
        mundo
            .projeto
            .pontos()
            .obter(l1)
            .unwrap()
            .comandos
            .is_empty()
    );
    assert!(mundo.projeto.pontos().obter(i).unwrap().comandos.is_empty());
    planta.tecla(&mut mundo, TeclaDeComando::CtrlZ);
    assert!(
        mundo.projeto.pontos().obter(tomada).is_some(),
        "o passo de antes do comando não pode sumir com o comando ativo"
    );
}

#[test]
fn ctrl_y_com_comando_ativo_nao_refaz_e_depois_do_enter_refaz_e_o_pedido_acerta() {
    let mut c = cena_com_parede();
    let i = no_piso(
        &mut c,
        TipoDePonto::Interruptor,
        1000.0,
        1000.0,
        &["a", "b", "c"],
    );
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &["a"]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
    planta.tecla(&mut mundo, TeclaDeComando::CtrlZ);
    planta.tecla(&mut mundo, TeclaDeComando::CtrlY);
    assert_eq!(
        mundo.projeto.pontos().obter(i).unwrap().comandos,
        s(&["a", "b", "c"]),
        "Ctrl+Y com comando ativo não refaz"
    );
    planta.tecla(&mut mundo, TeclaDeComando::Enter);
    assert!(planta.comando_ativo().is_none());
    planta.tecla(&mut mundo, TeclaDeComando::CtrlY);
    assert_eq!(
        mundo.projeto.pontos().obter(i).unwrap().comandos,
        s(&["b", "c"])
    );
    assert!(mundo.projeto.pontos().obter(l).unwrap().comandos.is_empty());
    planta.linha_enter(&mut mundo, "COMANDA");
    assert_eq!(planta.comanda_em_curso().unwrap().tecla, None);
    assert!(
        planta.prompt().contains("<nova>"),
        "pedido: {}",
        planta.prompt()
    );
}

#[test]
fn refazer_pelo_botao_com_comanda_ativa_acerta_a_tecla_em_curso() {
    // O botão Refazer do app (planta_ui::refazer) chama `refazer_do_projeto` sem olhar a Comanda:
    // a tecla em curso e o pedido têm de acompanhar o desfazer e o refazer do botão.
    let mut c = cena_com_parede();
    let i = no_piso(
        &mut c,
        TipoDePonto::Interruptor,
        1000.0,
        1000.0,
        &["a", "b", "c"],
    );
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &["a"]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
    assert_eq!(
        mundo.projeto.pontos().obter(i).unwrap().comandos,
        s(&["b", "c"])
    );
    // Botão Desfazer: o interruptor volta a ter "a" e a tecla em curso é "a" de novo.
    planta.desfazer_do_projeto(&mut mundo);
    assert_eq!(
        mundo.projeto.pontos().obter(i).unwrap().comandos,
        s(&["a", "b", "c"])
    );
    assert_eq!(
        planta.comanda_em_curso().unwrap().tecla.as_deref(),
        Some("a")
    );
    // Botão Refazer: "a" sai de novo do interruptor, então a tecla em curso fica vazia e o
    // pedido volta a ser o de tecla nova.
    planta.refazer_do_projeto(&mut mundo);
    assert_eq!(
        mundo.projeto.pontos().obter(i).unwrap().comandos,
        s(&["b", "c"])
    );
    assert!(mundo.projeto.pontos().obter(l).unwrap().comandos.is_empty());
    assert_eq!(
        planta.comanda_em_curso().unwrap().tecla,
        None,
        "tecla em curso depois do refazer"
    );
    assert!(matches!(planta.comando_ativo(), Some(Verbo::Comanda)));
    assert!(
        planta.prompt().contains("<nova>"),
        "pedido: {}",
        planta.prompt()
    );
}

#[test]
fn sincronizar_acerta_a_tecla_depois_de_mudanca_por_fora() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let _l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1000.0);
    }
    assert_eq!(
        planta.comanda_em_curso().unwrap().tecla.as_deref(),
        Some("a")
    );
    c.projeto
        .transacao("apagar letra", |tx| {
            tx.alterar(i, |p| p.comandos.clear())?;
            Ok::<_, Erro>(())
        })
        .unwrap();
    {
        let mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.sincronizar(&mundo);
    }
    assert_eq!(planta.comanda_em_curso().unwrap().tecla, None);
    assert!(
        planta.prompt().contains("<nova>"),
        "pedido: {}",
        planta.prompt()
    );
}

#[test]
fn duas_luzes_no_mesmo_ponto_as_duas_caem_na_mira() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l1 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let l2 = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1020.0, &[]);
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(i), ModoSelecao::Somar);
    let mut planta = planta_da(&c);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.linha_enter(&mut mundo, "COMANDA");
        clicar(&mut planta, &mut mundo, 2000.0, 1010.0);
    }
    let vencedora = if comandos_de(&c, l1) == s(&["a"]) {
        l1
    } else {
        l2
    };
    let outra = if vencedora == l1 { l2 } else { l1 };
    assert_eq!(comandos_de(&c, vencedora), s(&["a"]));
    c.projeto
        .transacao("remover vencedora", |tx| {
            tx.remover(vencedora)?;
            Ok::<_, Erro>(())
        })
        .unwrap();
    planta.modelo_mudou();
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
        clicar(&mut planta, &mut mundo, 2000.0, 1010.0);
        assert!(
            ultima_mensagem(&planta).contains("Tecla a: 1 luz."),
            "a outra luz tem de estar na mira: {}",
            ultima_mensagem(&planta)
        );
    }
    assert_eq!(comandos_de(&c, outra), s(&["a"]));
}

/// Centro e raio do símbolo circular de um ponto, lidos da entidade gerada da planta (o anel de
/// 16 segmentos com o ponto selecionado). O centro não é a posição do ponto.
fn simbolo_do_ponto(planta: &mut Planta, c: &mut Cena, id: Id<Ponto>) -> (Ponto2D, f64) {
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(id), ModoSelecao::Somar);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    let q = planta.quadro(&mundo);
    let fundo = q.fundo.expect("a planta gerada");
    let mut por_entidade = std::collections::BTreeMap::new();
    for pr in &fundo.primitivas {
        if let (Some(origem), cad2d::exibicao::FormaPrimitiva::Segmento { a, b }) =
            (pr.origem, &pr.forma)
            && q.destacadas_do_modelo.contains(&origem)
        {
            let v: &mut Vec<Ponto2D> = por_entidade.entry(origem).or_default();
            v.push(*a);
            v.push(*b);
        }
    }
    // O símbolo circular é a entidade de 16 segmentos: 32 extremidades.
    let pontos: Vec<Ponto2D> = por_entidade
        .values()
        .find(|v| v.len() == 32)
        .cloned()
        .expect("o símbolo circular de 16 segmentos");
    let n = pontos.len() as f64;
    let cx = pontos.iter().map(|p| p.x).sum::<f64>() / n;
    let cy = pontos.iter().map(|p| p.y).sum::<f64>() / n;
    let raio = pontos
        .iter()
        .map(|p| ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt())
        .sum::<f64>()
        / n;
    (Ponto2D::novo(cx, cy), raio)
}

fn distancia(a: Ponto2D, b: Ponto2D) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

/// Interruptor sem teclas em (1000, 1000), luz `tipo` em (2000, 1000); COMANDA e clique em `alvo`.
fn comanda_com_clique_em(c: &mut Cena, planta: &mut Planta, interruptor: Id<Ponto>, alvo: Ponto2D) {
    let mut h = Historico::default();
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Ponto(interruptor), ModoSelecao::Somar);
    let mut mundo = Mundo::novo(&mut c.projeto, &mut h).com_selecao_do_modelo(&mut sel);
    planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    planta.linha_enter(&mut mundo, "COMANDA");
    clicar(planta, &mut mundo, alvo.x, alvo.y);
}

fn clique_no_centro_do_simbolo_liga(tipo: TipoDePonto) {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = no_piso(&mut c, tipo, 2000.0, 1000.0, &[]);
    let mut planta = planta_da(&c);
    let (centro, _) = simbolo_do_ponto(&mut planta, &mut c, l);
    comanda_com_clique_em(&mut c, &mut planta, i, centro);
    assert!(
        ultima_mensagem(&planta).contains("Tecla a: 1 luz."),
        "{}",
        ultima_mensagem(&planta)
    );
    assert_eq!(c.projeto.pontos().obter(i).unwrap().comandos, s(&["a"]));
    assert_eq!(c.projeto.pontos().obter(l).unwrap().comandos, s(&["a"]));
}

#[test]
fn clique_no_meio_do_simbolo_da_luz_de_parede_liga() {
    clique_no_centro_do_simbolo_liga(TipoDePonto::LuzDeParede);
}

#[test]
fn clique_no_meio_do_simbolo_da_arandela_liga() {
    clique_no_centro_do_simbolo_liga(TipoDePonto::Arandela);
}

#[test]
fn clique_num_quadrante_do_simbolo_da_lt_liga() {
    // Longe da cruz da luz de teto: a 45 graus e na metade do raio do círculo.
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = no_piso(&mut c, TipoDePonto::LuzDeTeto, 2000.0, 1000.0, &[]);
    let mut planta = planta_da(&c);
    let (centro, raio) = simbolo_do_ponto(&mut planta, &mut c, l);
    let meio = raio / 2.0;
    let k = std::f64::consts::FRAC_1_SQRT_2;
    let alvo = Ponto2D::novo(centro.x + meio * k, centro.y + meio * k);
    comanda_com_clique_em(&mut c, &mut planta, i, alvo);
    assert!(
        ultima_mensagem(&planta).contains("Tecla a: 1 luz."),
        "{}",
        ultima_mensagem(&planta)
    );
    assert_eq!(c.projeto.pontos().obter(l).unwrap().comandos, s(&["a"]));
}

#[test]
fn clique_logo_fora_do_raio_do_simbolo_continua_sem_luz() {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let l = no_piso(&mut c, TipoDePonto::LuzDeParede, 2000.0, 1000.0, &[]);
    let mut planta = planta_da(&c);
    let (centro, raio) = simbolo_do_ponto(&mut planta, &mut c, l);
    // Do lado oposto ao ponto, 60 mm além da borda do símbolo: fora do círculo e longe da linha.
    let p = Ponto2D::novo(2000.0, 1000.0);
    let d = distancia(centro, p);
    let alvo = Ponto2D::novo(
        centro.x + (centro.x - p.x) / d * (raio + 60.0),
        centro.y + (centro.y - p.y) / d * (raio + 60.0),
    );
    comanda_com_clique_em(&mut c, &mut planta, i, alvo);
    assert!(
        ultima_mensagem(&planta).contains("Clique numa luz."),
        "{}",
        ultima_mensagem(&planta)
    );
    assert!(c.projeto.pontos().obter(i).unwrap().comandos.is_empty());
    assert!(c.projeto.pontos().obter(l).unwrap().comandos.is_empty());
}

/// Duas luzes (parede e arandela) com os símbolos sobrepostos; o clique cai entre os centros, a
/// `fracao` do caminho do centro da primeira até o da segunda. Vale a de centro mais perto.
fn luzes_sobrepostas_vale_a_de_centro_mais_perto(fracao: f64, vence_a: bool) {
    let mut c = cena_com_parede();
    let i = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let a = no_piso(&mut c, TipoDePonto::LuzDeParede, 2000.0, 1000.0, &[]);
    let b = no_piso(&mut c, TipoDePonto::Arandela, 2030.0, 1000.0, &[]);
    let mut planta = planta_da(&c);
    let (ca, ra) = simbolo_do_ponto(&mut planta, &mut c, a);
    let (cb, rb) = simbolo_do_ponto(&mut planta, &mut c, b);
    assert!(
        distancia(ca, cb) < ra + rb,
        "os símbolos precisam se cruzar"
    );
    let alvo = Ponto2D::novo(ca.x + (cb.x - ca.x) * fracao, ca.y + (cb.y - ca.y) * fracao);
    assert!(
        distancia(alvo, ca) <= ra && distancia(alvo, cb) <= rb,
        "o clique cai nos dois"
    );
    comanda_com_clique_em(&mut c, &mut planta, i, alvo);
    let (ganha, perde) = if vence_a { (a, b) } else { (b, a) };
    assert_eq!(c.projeto.pontos().obter(ganha).unwrap().comandos, s(&["a"]));
    assert!(c.projeto.pontos().obter(perde).unwrap().comandos.is_empty());
}

#[test]
fn luzes_sobrepostas_clique_mais_perto_do_centro_da_primeira_vence_a_primeira() {
    luzes_sobrepostas_vale_a_de_centro_mais_perto(0.35, true);
}

#[test]
fn luzes_sobrepostas_clique_mais_perto_do_centro_da_segunda_vence_a_segunda() {
    luzes_sobrepostas_vale_a_de_centro_mais_perto(0.65, false);
}

#[test]
fn simbolo_de_interruptor_no_meio_nao_conta_como_luz() {
    let mut c = cena_com_parede();
    let i1 = no_piso(&mut c, TipoDePonto::Interruptor, 1000.0, 1000.0, &[]);
    let i2 = no_piso(&mut c, TipoDePonto::Interruptor, 3000.0, 1000.0, &[]);
    let mut planta = planta_da(&c);
    let (centro, _) = simbolo_do_ponto(&mut planta, &mut c, i2);
    comanda_com_clique_em(&mut c, &mut planta, i1, centro);
    assert!(
        ultima_mensagem(&planta).contains("Clique numa luz."),
        "{}",
        ultima_mensagem(&planta)
    );
    assert!(c.projeto.pontos().obter(i1).unwrap().comandos.is_empty());
    assert!(c.projeto.pontos().obter(i2).unwrap().comandos.is_empty());
}
