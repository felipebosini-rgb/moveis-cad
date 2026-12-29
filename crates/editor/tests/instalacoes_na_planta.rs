//! Instalações na planta (E5a): o que a planta mostra (Luz, Força, Dados e TV, Hidráulica), a
//! potência e as letras do ponto, e a opção "Dados e TV em folha própria". Sem tela.

use std::collections::BTreeMap;

use cad2d::exibicao::{Exibicao, OpcoesExibicao};
use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta_com_caixas_p99};
use editor::planta::{InstalacoesNaPlanta, Mundo, Planta, QueMostrar};
use editor::sessao::{LugarDoPonto, PropriedadesDoPonto};
use editor::{
    Item, ModoSelecao, Selecao, Sessao, ler_letras, ler_potencia, letras_do_tipo, tipo_tem_potencia,
};
use modelo::{
    ApoioDoPonto, Comodo, Erro, Fase, Historico, Id, Nivel, Ponto, PontoPlanta, Projeto,
    TipoDePonto,
};

const MENSAGEM_POTENCIA: &str = "A potência é um número inteiro de watts, de 1 a 100000.";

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

/// Um térreo com um cômodo. Os pontos ficam no piso desse cômodo, com altura de 1200 mm.
struct Obra {
    projeto: Projeto,
    nivel: Id<Nivel>,
    comodo: Id<Comodo>,
}

fn obra() -> Obra {
    let mut projeto = Projeto::novo("Instalações");
    let ((nivel, comodo), _) = projeto
        .transacao("obra", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let comodo = tx.inserir(comodo_no(nivel));
            Ok::<_, Erro>((nivel, comodo))
        })
        .unwrap();
    Obra {
        projeto,
        nivel,
        comodo,
    }
}

fn ponto(
    o: &mut Obra,
    tipo: TipoDePonto,
    x: f64,
    potencia: Option<u32>,
    comandos: &[&str],
) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo: o.comodo,
            ponto: PontoPlanta { x, y: 0.0 },
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: potencia,
        comandos: comandos.iter().map(|c| (*c).to_owned()).collect(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let (id, _) = o
        .projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap();
    id
}

/// Um ponto no forro do cômodo (x e y zero). Só para o teste do interruptor: ele fica na parede, e criar
/// parede não é deste teste. O que se prova é a regra das letras, que não depende do apoio.
fn ponto_no_forro(o: &mut Obra, tipo: TipoDePonto, comandos: &[&str]) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio: ApoioDoPonto::Forro {
            comodo: o.comodo,
            ponto: PontoPlanta { x: 0.0, y: 0.0 },
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: None,
        comandos: comandos.iter().map(|c| (*c).to_owned()).collect(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let (id, _) = o
        .projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap();
    id
}

/// Os valores do painel de um ponto no piso (x dado, y zero), como o painel os manda.
fn painel(
    tipo: TipoDePonto,
    x: f64,
    potencia: Option<u32>,
    comandos: &[&str],
) -> PropriedadesDoPonto {
    PropriedadesDoPonto {
        tipo,
        lugar: LugarDoPonto::NoPiso { x, y: 0.0 },
        altura: Some(1200.0),
        circuito: String::new(),
        observacao: String::new(),
        potencia_w: potencia,
        comandos: comandos.iter().map(|c| (*c).to_owned()).collect(),
    }
}

/// Quantas primitivas o fundo (a vista gerada da planta) tem com a opção `i`.
fn fundo_com(o: &mut Obra, planta: &mut Planta, i: InstalacoesNaPlanta) -> usize {
    let mut historico = Historico::default();
    let mut mundo = Mundo::novo(&mut o.projeto, &mut historico);
    planta.mostrar_instalacoes(&mut mundo, i);
    planta
        .quadro(&mundo)
        .fundo
        .map_or(0, |f| f.primitivas.len())
}

fn planta_do_nivel(o: &Obra) -> (Planta, Escopo) {
    let escopo = Escopo::Nivel(Some(o.nivel));
    let mut planta = Planta::nova();
    planta.mostrar(QueMostrar::Planta(escopo));
    (planta, escopo)
}

// --- Parte 1: o que a planta mostra ---

#[test]
fn so_simbolos_gera_a_mesma_vista_de_antes() {
    let mut o = obra();
    ponto(&mut o, TipoDePonto::LuzDeTeto, 0.0, None, &[]);
    ponto(&mut o, TipoDePonto::TomadaBaixa, 1000.0, None, &[]);
    let (mut planta, escopo) = planta_do_nivel(&o);
    let antes = gerar_planta_com_caixas_p99(
        &o.projeto,
        escopo,
        &ParametrosVista::default(),
        &BTreeMap::new(),
    );
    let esperado = Exibicao::montar(&antes.documento, &OpcoesExibicao::default());
    let mut historico = Historico::default();
    let mundo = Mundo::novo(&mut o.projeto, &mut historico);
    let fundo = planta.quadro(&mundo).fundo.expect("a planta gera o fundo");
    assert_eq!(fundo.primitivas.len(), esperado.primitivas.len());
}

#[test]
fn luz_mostra_menos_que_so_simbolos_e_nao_e_forca() {
    let mut o = obra();
    ponto(&mut o, TipoDePonto::LuzDeTeto, 0.0, None, &[]);
    ponto(&mut o, TipoDePonto::TomadaBaixa, 1000.0, None, &[]);
    ponto(&mut o, TipoDePonto::AguaFria, 2000.0, None, &[]);
    let (mut planta, _) = planta_do_nivel(&o);
    let so_simbolos = fundo_com(&mut o, &mut planta, InstalacoesNaPlanta::SoSimbolos);
    let luz = fundo_com(&mut o, &mut planta, InstalacoesNaPlanta::Luz);
    let forca = fundo_com(&mut o, &mut planta, InstalacoesNaPlanta::Forca);
    assert!(
        luz < so_simbolos,
        "luz {luz} devia ser menos que {so_simbolos}"
    );
    assert_ne!(luz, forca, "luz e força mostram pontos diferentes");
}

#[test]
fn trocar_para_luz_tira_a_tomada_da_selecao_e_fica_a_luz() {
    let mut o = obra();
    let tomada = ponto(&mut o, TipoDePonto::TomadaBaixa, 0.0, None, &[]);
    let luz = ponto(&mut o, TipoDePonto::LuzDeTeto, 1000.0, None, &["a"]);
    let (mut planta, _) = planta_do_nivel(&o);
    let mut selecao = Selecao::default();
    selecao.clicar_objeto_do_modelo(Item::Ponto(tomada), ModoSelecao::Somar);
    selecao.clicar_objeto_do_modelo(Item::Ponto(luz), ModoSelecao::Somar);
    {
        let mut historico = Historico::default();
        let mut mundo =
            Mundo::novo(&mut o.projeto, &mut historico).com_selecao_do_modelo(&mut selecao);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    }
    let itens: Vec<Item> = selecao.itens().collect();
    assert_eq!(itens, vec![Item::Ponto(luz)]);
}

#[test]
fn dados_e_tv_so_existe_com_a_opcao_ligada_e_sem_ela_vale_forca() {
    let mut s = Sessao::com_projeto(Projeto::novo("Casa"));
    let sem = InstalacoesNaPlanta::opcoes(s.projeto());
    assert_eq!(
        sem.len(),
        4,
        "sem a opção: só símbolos, luz, força e hidráulica"
    );
    s.definir_dados_e_tv_em_folha_propria(true).unwrap();
    assert_eq!(InstalacoesNaPlanta::opcoes(s.projeto()).len(), 5);
    assert_eq!(
        InstalacoesNaPlanta::DadosETv.em_vigor(s.projeto()),
        InstalacoesNaPlanta::DadosETv
    );
    s.definir_dados_e_tv_em_folha_propria(false).unwrap();
    assert_eq!(
        InstalacoesNaPlanta::DadosETv.em_vigor(s.projeto()),
        InstalacoesNaPlanta::Forca
    );
    let em_vigor_pela_planta = s.planta_com(|p, m| {
        p.mostrar_instalacoes(m, InstalacoesNaPlanta::DadosETv);
        p.instalacoes(&*m.projeto)
    });
    assert_eq!(em_vigor_pela_planta, InstalacoesNaPlanta::Forca);
}

#[test]
fn trocar_a_opcao_refaz_a_vista_e_a_mesma_nao() {
    let mut o = obra();
    ponto(&mut o, TipoDePonto::LuzDeTeto, 0.0, None, &[]);
    let (mut planta, _) = planta_do_nivel(&o);
    fundo_com(&mut o, &mut planta, InstalacoesNaPlanta::Luz);
    let depois_da_primeira = planta.reconstrucoes_da_vista_gerada();
    fundo_com(&mut o, &mut planta, InstalacoesNaPlanta::Luz);
    assert_eq!(planta.reconstrucoes_da_vista_gerada(), depois_da_primeira);
    fundo_com(&mut o, &mut planta, InstalacoesNaPlanta::Forca);
    assert_eq!(
        planta.reconstrucoes_da_vista_gerada(),
        depois_da_primeira + 1
    );
}

// --- Parte 2: potência e letras ---

#[test]
fn ler_potencia_aceita_so_inteiro_de_watts() {
    assert_eq!(ler_potencia(""), Ok(None));
    assert_eq!(ler_potencia("   "), Ok(None));
    assert_eq!(ler_potencia("100"), Ok(Some(100)));
    assert_eq!(ler_potencia(" 100 "), Ok(Some(100)));
    assert_eq!(ler_potencia("100 W"), Ok(Some(100)));
    assert_eq!(ler_potencia("100w"), Ok(Some(100)));
    assert_eq!(ler_potencia("1"), Ok(Some(1)));
    assert_eq!(ler_potencia("100000"), Ok(Some(100_000)));
    for ruim in ["0", "100001", "-5", "1,5", "1.500", "abc"] {
        assert_eq!(
            ler_potencia(ruim),
            Err(MENSAGEM_POTENCIA.to_owned()),
            "{ruim}"
        );
    }
}

#[test]
fn ler_letras_separa_confere_e_passa_a_minusculas() {
    assert_eq!(
        ler_letras("A, b", 3),
        Ok(vec!["a".to_owned(), "b".to_owned()])
    );
    assert_eq!(ler_letras("", 3), Ok(vec![]));
    assert_eq!(ler_letras("a", 1), Ok(vec!["a".to_owned()]));
    assert_eq!(
        ler_letras("a b c d", 3),
        Err("O interruptor tem no máximo 3 teclas.".to_owned())
    );
    assert_eq!(
        ler_letras("a;b", 1),
        Err("Uma luz tem uma letra só.".to_owned())
    );
    assert_eq!(
        ler_letras("ab1", 3),
        Err("Cada letra tem de uma a duas letras, de a a z.".to_owned())
    );
    assert_eq!(
        ler_letras("abc", 3),
        Err("Cada letra tem de uma a duas letras, de a a z.".to_owned())
    );
    assert_eq!(
        ler_letras("a, A", 3),
        Err("A letra «a» está repetida.".to_owned())
    );
}

#[test]
fn tipos_com_potencia_e_com_letras() {
    assert!(tipo_tem_potencia(TipoDePonto::TomadaBaixa));
    assert!(tipo_tem_potencia(TipoDePonto::ArCondicionado));
    assert!(!tipo_tem_potencia(TipoDePonto::Dados));
    assert!(!tipo_tem_potencia(TipoDePonto::AguaFria));
    assert_eq!(letras_do_tipo(TipoDePonto::LuzDeParede), 1);
    assert_eq!(letras_do_tipo(TipoDePonto::InterruptorParalelo), 3);
    assert_eq!(letras_do_tipo(TipoDePonto::TomadaBaixa), 0);
}

// Aplicar pelo painel: cada caso é uma sessão com a obra e um ponto.
fn sessao_com(
    o: Obra,
    tipo: TipoDePonto,
    x: f64,
    potencia: Option<u32>,
    comandos: &[&str],
) -> (Sessao, Id<Ponto>) {
    let mut o = o;
    let id = ponto(&mut o, tipo, x, potencia, comandos);
    (Sessao::com_projeto(o.projeto), id)
}

#[test]
fn potencia_e_letras_gravam_num_desfazer_so() {
    let (mut s, id) = sessao_com(obra(), TipoDePonto::LuzDeTeto, 0.0, None, &[]);
    s.aplicar_propriedades_do_ponto(id, painel(TipoDePonto::LuzDeTeto, 0.0, Some(60), &["a"]))
        .unwrap();
    let p = s.projeto().pontos().obter(id).unwrap();
    assert_eq!(
        (p.potencia_w, p.comandos.clone()),
        (Some(60), vec!["a".to_owned()])
    );
    assert!(s.desfazer().is_some());
    let p = s.projeto().pontos().obter(id).unwrap();
    assert_eq!(
        (p.potencia_w, p.comandos.clone()),
        (None, vec![]),
        "um desfazer volta os dois"
    );
}

#[test]
fn sem_mudanca_nao_cria_passo() {
    let (mut s, id) = sessao_com(obra(), TipoDePonto::TomadaBaixa, 0.0, Some(600), &[]);
    s.aplicar_propriedades_do_ponto(id, painel(TipoDePonto::TomadaBaixa, 0.0, Some(600), &[]))
        .unwrap();
    assert!(s.desfazer().is_none());
}

#[test]
fn interruptor_com_tres_letras_trocado_para_luz_fica_com_a() {
    let mut o = obra();
    let id = ponto_no_forro(&mut o, TipoDePonto::Interruptor, &["a", "b", "c"]);
    let mut s = Sessao::com_projeto(o.projeto);
    let valores = PropriedadesDoPonto {
        lugar: LugarDoPonto::NoForro { x: 0.0, y: 0.0 },
        ..painel(TipoDePonto::LuzDeTeto, 0.0, None, &["a", "b", "c"])
    };
    s.aplicar_propriedades_do_ponto(id, valores).unwrap();
    assert_eq!(
        s.projeto().pontos().obter(id).unwrap().comandos,
        vec!["a".to_owned()]
    );
}

#[test]
fn tomada_com_potencia_trocada_para_hidraulica_fica_sem_potencia() {
    // Ralo: hidráulico que fica no piso (a água fria só fica na parede, e parede não entra aqui).
    let (mut s, id) = sessao_com(obra(), TipoDePonto::TomadaBaixa, 0.0, Some(600), &[]);
    s.aplicar_propriedades_do_ponto(id, painel(TipoDePonto::Ralo, 0.0, None, &[]))
        .unwrap();
    assert_eq!(s.projeto().pontos().obter(id).unwrap().potencia_w, None);
}

#[test]
fn tomada_com_potencia_trocada_para_dados_mantem_a_potencia() {
    let (mut s, id) = sessao_com(obra(), TipoDePonto::TomadaBaixa, 0.0, Some(600), &[]);
    s.aplicar_propriedades_do_ponto(id, painel(TipoDePonto::Dados, 0.0, None, &[]))
        .unwrap();
    assert_eq!(
        s.projeto().pontos().obter(id).unwrap().potencia_w,
        Some(600)
    );
}

#[test]
fn luz_com_duas_letras_e_recusada() {
    let (mut s, id) = sessao_com(obra(), TipoDePonto::LuzDeTeto, 0.0, None, &[]);
    let erro = s
        .aplicar_propriedades_do_ponto(id, painel(TipoDePonto::LuzDeTeto, 0.0, None, &["a", "b"]))
        .unwrap_err();
    assert_eq!(erro, "Uma luz tem uma letra só.");
}

#[test]
fn potencia_zero_e_recusada() {
    let (mut s, id) = sessao_com(obra(), TipoDePonto::TomadaBaixa, 0.0, None, &[]);
    let erro = s
        .aplicar_propriedades_do_ponto(id, painel(TipoDePonto::TomadaBaixa, 0.0, Some(0), &[]))
        .unwrap_err();
    assert_eq!(erro, MENSAGEM_POTENCIA);
}

// --- Parte 3: a opção "Dados e TV em folha própria" ---

#[test]
fn dados_e_tv_em_folha_propria_liga_desfaz_e_recusa_so_leitura() {
    let mut s = Sessao::com_projeto(Projeto::novo("Casa"));
    s.definir_dados_e_tv_em_folha_propria(true).unwrap();
    assert!(s.projeto().meta().dados_e_tv_em_folha_propria);
    assert!(s.desfazer().is_some());
    assert!(!s.projeto().meta().dados_e_tv_em_folha_propria);
    s.definir_dados_e_tv_em_folha_propria(false).unwrap();
    assert!(s.desfazer().is_none(), "valor igual não cria passo");
    s.definir_somente_leitura(true);
    assert!(s.definir_dados_e_tv_em_folha_propria(true).is_err());
}

// --- Cena com parede de verdade (testes 3, 4, 7 e 9 com interruptor e água fria na parede) ---

use editor::Modificadores;
use editor::planta::TeclaDeComando;
use modelo::{
    Ambiente, Eletroduto, EstadoDoEletroduto, LadoReferencia, Parede, PercursoDoEletroduto, Ponto2D,
};

struct Cena {
    projeto: Projeto,
    nivel: Id<Nivel>,
    comodo: Id<Comodo>,
    parede: Id<Parede>,
}

/// Uma parede sul (0,0)-(4000,0) num cômodo de 4000 x 3000, no "Térreo", como em `planta_ponto_tecnico`.
fn cena_com_parede() -> Cena {
    let mut projeto = Projeto::novo("Instalações");
    let ((nivel, comodo, parede), _) = projeto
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
                inicio: PontoPlanta { x: 0.0, y: 0.0 },
                fim: PontoPlanta { x: 4000.0, y: 0.0 },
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
                    PontoPlanta { x: 0.0, y: 0.0 },
                    PontoPlanta { x: 4000.0, y: 0.0 },
                    PontoPlanta {
                        x: 4000.0,
                        y: 3000.0,
                    },
                    PontoPlanta { x: 0.0, y: 3000.0 },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            });
            Ok::<_, Erro>((nivel, comodo, parede))
        })
        .unwrap();
    Cena {
        projeto,
        nivel,
        comodo,
        parede,
    }
}

/// Um ponto apoiado na parede da cena, na posição `posicao` (mm ao longo dela).
fn ponto_na_parede(
    c: &mut Cena,
    tipo: TipoDePonto,
    posicao: f64,
    potencia: Option<u32>,
    comandos: &[&str],
) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede: c.parede,
            posicao,
            lado_referencia: false,
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: potencia,
        comandos: comandos.iter().map(|x| (*x).to_owned()).collect(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let (id, _) = c
        .projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap();
    id
}

/// Um ponto no piso do cômodo da cena, longe da parede (o clique não cai na parede).
fn ponto_no_piso(c: &mut Cena, tipo: TipoDePonto, x: f64, y: f64) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio: ApoioDoPonto::Piso {
            comodo: c.comodo,
            ponto: PontoPlanta { x, y },
        },
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: None,
        comandos: vec![],
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let (id, _) = c
        .projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap();
    id
}

/// A planta do nível da cena, mostrando a planta (sem `Sessao`).
fn planta_da(c: &Cena) -> Planta {
    let mut planta = Planta::nova();
    planta.definir_tamanho(1000.0, 700.0);
    planta.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(c.nivel))));
    planta
}

#[test]
fn clique_no_lugar_da_tomada_em_luz_nao_seleciona_e_em_forca_seleciona() {
    for (opcao, selecionada) in [
        (InstalacoesNaPlanta::Luz, false),
        (InstalacoesNaPlanta::Forca, true),
    ] {
        let mut c = cena_com_parede();
        let tomada = ponto_no_piso(&mut c, TipoDePonto::TomadaBaixa, 2000.0, 1500.0);
        let mut planta = planta_da(&c);
        let mut sel = Selecao::default();
        let mut historico = Historico::default();
        {
            let mut mundo =
                Mundo::novo(&mut c.projeto, &mut historico).com_selecao_do_modelo(&mut sel);
            planta.mostrar_instalacoes(&mut mundo, opcao);
            planta.clicar_em(
                &mut mundo,
                Ponto2D::novo(2000.0, 1500.0),
                Modificadores::NENHUM,
            );
        }
        assert_eq!(sel.contem(Item::Ponto(tomada)), selecionada, "{opcao:?}");
    }
}

#[test]
fn parede_selecionada_continua_selecionada_ao_mostrar_luz() {
    let mut c = cena_com_parede();
    let tomada = ponto_na_parede(&mut c, TipoDePonto::TomadaBaixa, 1000.0, None, &[]);
    let mut planta = planta_da(&c);
    let mut sel = Selecao::default();
    sel.clicar_objeto_do_modelo(Item::Parede(c.parede), ModoSelecao::Somar);
    sel.clicar_objeto_do_modelo(Item::Ponto(tomada), ModoSelecao::Somar);
    let mut historico = Historico::default();
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut historico).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
    }
    assert!(sel.contem(Item::Parede(c.parede)));
    assert!(!sel.contem(Item::Ponto(tomada)));
}

/// Cria um ponto pela linha de comando: `PTO`, `T`, a sigla e um clique. Devolve a última mensagem.
fn criar_pela_linha(
    planta: &mut Planta,
    mundo: &mut Mundo<'_>,
    sigla: &str,
    clique: Ponto2D,
) -> String {
    planta.linha_enter(mundo, "PTO");
    planta.linha_enter(mundo, "T");
    planta.linha_enter(mundo, sigla);
    planta.clicar_em(mundo, clique, Modificadores::NENHUM);
    let msg = planta
        .linha_de_comando()
        .linhas()
        .iter()
        .rev()
        .map(|l| l.texto.clone())
        .find(|t| t.contains("ponto criado"))
        .unwrap_or_default();
    planta.tecla(mundo, TeclaDeComando::Esc);
    msg
}

#[test]
fn pto_em_luz_cria_tomada_fora_da_luz_sem_selecao_e_luz_no_forro_selecionada() {
    let mut c = cena_com_parede();
    let mut planta = planta_da(&c);
    let mut sel = Selecao::default();
    let mut historico = Historico::default();
    let (msg_tomada, msg_luz) = {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut historico).com_selecao_do_modelo(&mut sel);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        let a = criar_pela_linha(&mut planta, &mut mundo, "TB", Ponto2D::novo(1000.0, 0.0));
        let b = criar_pela_linha(&mut planta, &mut mundo, "LT", Ponto2D::novo(2000.0, 1500.0));
        (a, b)
    };
    let id_de = |t: TipoDePonto| {
        c.projeto
            .pontos()
            .iter()
            .find(|(_, p)| p.tipo == t)
            .map(|(id, _)| id)
            .unwrap()
    };
    let (tomada, luz) = (
        id_de(TipoDePonto::TomadaBaixa),
        id_de(TipoDePonto::LuzDeTeto),
    );
    assert_eq!(
        msg_tomada,
        format!(
            "{}: ponto criado na parede. Não aparece em Luz: volte a \"Só símbolos\" para ver.",
            TipoDePonto::TomadaBaixa.nome()
        )
    );
    assert_eq!(
        msg_luz,
        format!(
            "{}: ponto criado no forro de Sala.",
            TipoDePonto::LuzDeTeto.nome()
        )
    );
    assert!(
        !sel.contem(Item::Ponto(tomada)),
        "a tomada fora da luz não fica selecionada"
    );
    assert!(
        sel.contem(Item::Ponto(luz)),
        "a luz criada fica selecionada"
    );
}

#[test]
fn interruptor_na_parede_trocado_para_luz_de_parede_fica_com_a() {
    let mut c = cena_com_parede();
    let id = ponto_na_parede(
        &mut c,
        TipoDePonto::Interruptor,
        1000.0,
        None,
        &["a", "b", "c"],
    );
    let mut s = Sessao::com_projeto(c.projeto);
    let valores = PropriedadesDoPonto {
        lugar: LugarDoPonto::NaParede { posicao: 1000.0 },
        ..painel(TipoDePonto::LuzDeParede, 0.0, None, &["a", "b", "c"])
    };
    s.aplicar_propriedades_do_ponto(id, valores).unwrap();
    assert_eq!(
        s.projeto().pontos().obter(id).unwrap().comandos,
        vec!["a".to_owned()]
    );
}

#[test]
fn tomada_na_parede_com_potencia_trocada_para_agua_fria_fica_sem_potencia() {
    let mut c = cena_com_parede();
    let id = ponto_na_parede(&mut c, TipoDePonto::TomadaBaixa, 1000.0, Some(600), &[]);
    let mut s = Sessao::com_projeto(c.projeto);
    let valores = PropriedadesDoPonto {
        lugar: LugarDoPonto::NaParede { posicao: 1000.0 },
        ..painel(TipoDePonto::AguaFria, 0.0, None, &[])
    };
    s.aplicar_propriedades_do_ponto(id, valores).unwrap();
    assert_eq!(s.projeto().pontos().obter(id).unwrap().potencia_w, None);
}

#[test]
fn ler_letras_sem_letras_no_tipo() {
    assert_eq!(ler_letras("", 0), Ok(vec![]));
    assert_eq!(
        ler_letras("a", 0),
        Err("Este tipo não tem letras.".to_owned())
    );
}

#[test]
fn dados_e_tv_guardada_com_opcao_desligada_vale_forca_e_so_luz_muda_a_tela() {
    let mut c = cena_com_parede();
    let mut planta = planta_da(&c);
    let mut historico = Historico::default();
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut historico);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::DadosETv);
        planta.quadro(&mundo);
    }
    let primeira = planta.reconstrucoes_da_vista_gerada();
    assert_eq!(planta.instalacoes(&c.projeto), InstalacoesNaPlanta::Forca);
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut historico);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Forca);
        planta.quadro(&mundo);
    }
    assert_eq!(
        planta.reconstrucoes_da_vista_gerada(),
        primeira,
        "força com dados e TV em vigor força: a tela não muda"
    );
    {
        let mut mundo = Mundo::novo(&mut c.projeto, &mut historico);
        planta.mostrar_instalacoes(&mut mundo, InstalacoesNaPlanta::Luz);
        planta.quadro(&mundo);
    }
    assert_eq!(
        planta.reconstrucoes_da_vista_gerada(),
        primeira + 1,
        "luz muda a tela"
    );
    assert_eq!(planta.instalacoes(&c.projeto), InstalacoesNaPlanta::Luz);
}

// --- Correções da revisão da E5a: testes que falham antes das correções ---

#[test]
fn aplicar_igual_com_duas_letras_na_luz_nao_cria_passo_e_mantem_as_duas() {
    let (mut s, id) = sessao_com(obra(), TipoDePonto::LuzDeTeto, 0.0, None, &["a", "b"]);
    s.aplicar_propriedades_do_ponto(id, painel(TipoDePonto::LuzDeTeto, 0.0, None, &["a", "b"]))
        .unwrap();
    assert!(
        s.desfazer().is_none(),
        "lista e tipo iguais não criam passo"
    );
    let p = s.projeto().pontos().obter(id).unwrap();
    assert_eq!(p.comandos, vec!["a".to_owned(), "b".to_owned()]);
}

#[test]
fn mudar_so_a_altura_na_luz_mantem_as_duas_letras() {
    let (mut s, id) = sessao_com(obra(), TipoDePonto::LuzDeTeto, 0.0, None, &["a", "b"]);
    let mut valores = painel(TipoDePonto::LuzDeTeto, 0.0, None, &["a", "b"]);
    valores.altura = Some(1300.0);
    s.aplicar_propriedades_do_ponto(id, valores).unwrap();
    let p = s.projeto().pontos().obter(id).unwrap();
    assert_eq!(p.comandos, vec!["a".to_owned(), "b".to_owned()]);
    assert_eq!(p.altura, Some(1300.0), "a altura mudou");
    assert!(s.desfazer().is_some(), "a altura mudou: um passo");
}

#[test]
fn sincronizar_tira_da_selecao_o_ponto_que_a_folha_propria_tirou() {
    let mut o = obra();
    let dd = ponto(&mut o, TipoDePonto::Dados, 0.0, None, &[]);
    let mut s = Sessao::com_projeto(o.projeto);
    s.planta_com(|p, m| {
        p.mostrar_instalacoes(m, InstalacoesNaPlanta::Forca);
        m.selecao_do_modelo
            .as_deref_mut()
            .unwrap()
            .clicar_objeto_do_modelo(Item::Ponto(dd), ModoSelecao::Somar);
    });
    assert!(s.selecao().contem(Item::Ponto(dd)));
    s.definir_dados_e_tv_em_folha_propria(true).unwrap();
    s.sincronizar_planta();
    assert!(!s.selecao().contem(Item::Ponto(dd)));
}

#[test]
fn dados_e_tv_em_folha_propria_avisa_o_que_mudou() {
    let mut s = Sessao::com_projeto(Projeto::novo("Casa"));
    s.definir_dados_e_tv_em_folha_propria(true).unwrap();
    assert_eq!(s.mensagem(), "Dados e TV em folha própria.");
    s.definir_dados_e_tv_em_folha_propria(false).unwrap();
    assert_eq!(s.mensagem(), "Dados e TV junto com a Força.");
}

fn fundo_do_nivel_sem_nivel(projeto: &mut Projeto, i: InstalacoesNaPlanta) -> usize {
    let mut planta = Planta::nova();
    planta.definir_tamanho(1000.0, 700.0);
    planta.mostrar(QueMostrar::Planta(Escopo::Nivel(None)));
    let mut historico = Historico::default();
    let mut mundo = Mundo::novo(projeto, &mut historico);
    planta.mostrar_instalacoes(&mut mundo, i);
    planta
        .quadro(&mundo)
        .fundo
        .map_or(0, |f| f.primitivas.len())
}

#[test]
fn projeto_sem_nivel_com_luz_mostra_a_lp_da_parede_sem_nivel() {
    let mut projeto = Projeto::novo("Sem nível");
    projeto
        .transacao("parede", |tx| {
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
                inicio: PontoPlanta { x: 0.0, y: 0.0 },
                fim: PontoPlanta { x: 4000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            tx.inserir(Ponto {
                tipo: TipoDePonto::LuzDeParede,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao: 1000.0,
                    lado_referencia: false,
                },
                altura: Some(1200.0),
                cano: vec![],
                potencia_w: None,
                comandos: vec![],
                circuito: None,
                observacao: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok::<_, Erro>(())
        })
        .unwrap();
    let com_luz = fundo_do_nivel_sem_nivel(&mut projeto, InstalacoesNaPlanta::Luz);
    let sem_luz = fundo_do_nivel_sem_nivel(&mut projeto, InstalacoesNaPlanta::Hidraulica);
    assert!(sem_luz > 0, "a parede sem nível tem de sair na planta");
    assert!(com_luz > sem_luz, "a LP tem de sair com Luz ligada");
}

fn fundo_de(projeto: &mut Projeto, planta: &mut Planta, i: InstalacoesNaPlanta) -> String {
    let mut historico = Historico::default();
    let mut mundo = Mundo::novo(projeto, &mut historico);
    planta.mostrar_instalacoes(&mut mundo, i);
    planta
        .quadro(&mundo)
        .fundo
        .map(|f| format!("{:?}", f.primitivas))
        .unwrap_or_default()
}

#[test]
fn elevacao_e_forro_nao_mudam_com_a_opcao_da_planta() {
    let mut c = cena_com_parede();
    let nivel = c.nivel;
    let parede = c.parede;
    let vistas = [
        QueMostrar::Elevacao {
            parede,
            olhando_para: editor::planta::Cardinal::Norte,
        },
        QueMostrar::PlantaDeForro(Escopo::Nivel(Some(nivel))),
    ];
    for que in vistas {
        let mut planta = planta_da(&c);
        planta.mostrar(que);
        let so_simbolos = fundo_de(&mut c.projeto, &mut planta, InstalacoesNaPlanta::SoSimbolos);
        assert!(!so_simbolos.is_empty(), "{que:?} tem de desenhar algo");
        let antes = planta.reconstrucoes_da_vista_gerada();
        assert_eq!(
            fundo_de(&mut c.projeto, &mut planta, InstalacoesNaPlanta::Luz),
            so_simbolos,
            "{que:?}"
        );
        assert_eq!(
            planta.reconstrucoes_da_vista_gerada(),
            antes,
            "{que:?} não refaz a vista"
        );
        assert_eq!(
            fundo_de(&mut c.projeto, &mut planta, InstalacoesNaPlanta::Forca),
            so_simbolos,
            "{que:?}"
        );
        assert_eq!(
            planta.reconstrucoes_da_vista_gerada(),
            antes,
            "{que:?} não refaz a vista"
        );
    }
}

// --- Correções (2): seleção por janela e M em Luz com eletroduto ---

fn parede_de_teste(projeto: &mut Projeto) -> (Id<Nivel>, Id<Parede>) {
    let ((nivel, parede), _) = projeto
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
                inicio: PontoPlanta { x: 0.0, y: 0.0 },
                fim: PontoPlanta { x: 4000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            tx.inserir(Comodo {
                nome: "Sala".to_owned(),
                nivel,
                ambiente: Some(ambiente),
                contorno: vec![
                    PontoPlanta { x: 0.0, y: 0.0 },
                    PontoPlanta { x: 4000.0, y: 0.0 },
                    PontoPlanta {
                        x: 4000.0,
                        y: 3000.0,
                    },
                    PontoPlanta { x: 0.0, y: 3000.0 },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            });
            Ok::<_, Erro>((nivel, parede))
        })
        .unwrap();
    (nivel, parede)
}

fn ponto_na_parede_de_teste(
    projeto: &mut Projeto,
    parede: Id<Parede>,
    tipo: TipoDePonto,
    posicao: f64,
) -> Id<Ponto> {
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
        comandos: vec![],
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let (id, _) = projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap();
    id
}

fn mostrar_planta_luz(s: &mut Sessao, nivel: Id<Nivel>) {
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, editor::planta::OpcaoDeVista::Planta, None)
            .unwrap();
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
        p.mostrar_instalacoes(m, InstalacoesNaPlanta::Luz);
    });
}

fn arrastar_sem_modificador(s: &mut Sessao, a: (f64, f64), b: (f64, f64)) {
    s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            Ponto2D::novo(a.0, a.1),
            Ponto2D::novo(b.0, b.1),
            Modificadores::NENHUM,
        );
    });
}

fn posicao_na_parede(s: &Sessao, id: Id<Ponto>) -> f64 {
    match s.projeto().pontos().obter(id).unwrap().apoio {
        ApoioDoPonto::Parede { posicao, .. } => posicao,
        _ => panic!("o ponto saiu da parede"),
    }
}

/// S e LP com um eletroduto entre eles, em Luz; o cruzamento pega os dois e o tubo.
fn sessao_luz_com_s_lp_e_eletroduto() -> (Sessao, Id<Ponto>, Id<Ponto>) {
    let mut projeto = Projeto::novo("Luz");
    let (nivel, parede) = parede_de_teste(&mut projeto);
    let s_id = ponto_na_parede_de_teste(&mut projeto, parede, TipoDePonto::Interruptor, 1000.0);
    let lp_id = ponto_na_parede_de_teste(&mut projeto, parede, TipoDePonto::LuzDeParede, 2000.0);
    projeto
        .transacao("eletroduto", |tx| {
            tx.inserir(Eletroduto {
                a: s_id,
                b: lp_id,
                percurso: PercursoDoEletroduto::Teto,
                flecha: -300.0,
                estado: EstadoDoEletroduto::Manual,
            });
            Ok::<_, Erro>(())
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    mostrar_planta_luz(&mut s, nivel);
    (s, s_id, lp_id)
}

#[test]
fn m_por_cruzamento_em_luz_anda_s_e_lp_com_o_eletroduto_entre_eles() {
    let (mut s, s_id, lp_id) = sessao_luz_com_s_lp_e_eletroduto();
    // Sem nada selecionado, o M pede a seleção; o cruzamento (da direita para a esquerda), por
    // baixo da face da parede (y = -75), pega os dois símbolos e o tubo entre eles.
    s.planta_com(|p, m| {
        p.linha_enter(m, "M");
    });
    arrastar_sem_modificador(&mut s, (2150.0, -88.0), (850.0, -110.0));
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
    s.planta_com(|p, m| {
        for t in ["0,0", "500,0"] {
            p.linha_enter(m, t);
        }
    });
    assert_eq!(posicao_na_parede(&s, s_id), 1500.0);
    assert_eq!(posicao_na_parede(&s, lp_id), 2500.0);
    assert!(s.desfazer().is_some(), "um passo só");
    assert_eq!(posicao_na_parede(&s, s_id), 1000.0);
    assert_eq!(posicao_na_parede(&s, lp_id), 2000.0);
}

#[test]
fn janela_em_luz_nao_pega_a_tomada_escondida() {
    let mut projeto = Projeto::novo("Luz");
    let (nivel, parede) = parede_de_teste(&mut projeto);
    let tb = ponto_na_parede_de_teste(&mut projeto, parede, TipoDePonto::TomadaBaixa, 1000.0);
    let lp = ponto_na_parede_de_teste(&mut projeto, parede, TipoDePonto::LuzDeParede, 2000.0);
    let mut s = Sessao::com_projeto(projeto);
    mostrar_planta_luz(&mut s, nivel);
    // Janela: da esquerda para a direita, pega o objeto inteiro dentro.
    arrastar_sem_modificador(&mut s, (800.0, -500.0), (2400.0, 500.0));
    assert!(
        !s.selecao().contem(Item::Ponto(tb)),
        "a tomada não aparece em Luz"
    );
    assert!(s.selecao().contem(Item::Ponto(lp)));
}

#[test]
fn com_alvo_vista_luz_nao_muda_o_fundo_nem_refaz_a_vista() {
    let mut c = cena_com_parede();
    let vista = c
        .projeto
        .transacao("vista", |tx| {
            Ok::<_, Erro>(tx.inserir(modelo::DefinicaoDeVista::nova(
                "Planta",
                modelo::EscalaDaVista::nova(50).expect("escala"),
                modelo::TipoDaVista::Planta {
                    escopo: modelo::EscopoDaVista::Nivel { nivel: None },
                },
            )))
        })
        .expect("vista")
        .0;
    let mut planta = planta_da(&c);
    planta.definir_alvo(editor::planta::AlvoDaEdicao::Vista {
        vista,
        denominador: 50,
    });
    let so_simbolos = fundo_de(&mut c.projeto, &mut planta, InstalacoesNaPlanta::SoSimbolos);
    assert!(!so_simbolos.is_empty(), "a vista tem de desenhar algo");
    let antes = planta.reconstrucoes_da_vista_gerada();
    let com_luz = fundo_de(&mut c.projeto, &mut planta, InstalacoesNaPlanta::Luz);
    assert_eq!(com_luz, so_simbolos);
    assert_eq!(planta.reconstrucoes_da_vista_gerada(), antes);
}

/// Sessão com a planta gerada do nível `nivel`, na vista de planta.
fn sessao_na_planta(projeto: Projeto, nivel: Id<Nivel>) -> Sessao {
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, editor::planta::OpcaoDeVista::Planta, None)
            .unwrap();
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
    });
    s
}

fn familia_na_tela(
    s: &mut Sessao,
    i: InstalacoesNaPlanta,
) -> Option<(Option<Id<Nivel>>, modelo::FamiliaDoPonto)> {
    s.planta_com(|p, m| {
        p.mostrar_instalacoes(m, i);
        p.nivel_e_familia_dos_eletrodutos(&*m.projeto)
    })
}

#[test]
fn familia_dos_eletrodutos_na_planta_gerada_de_luz_forca_e_dados() {
    let o = obra();
    let nivel = o.nivel;
    let mut s = sessao_na_planta(o.projeto, nivel);
    assert_eq!(
        familia_na_tela(&mut s, InstalacoesNaPlanta::Luz),
        Some((Some(nivel), modelo::FamiliaDoPonto::Luz))
    );
    assert_eq!(
        familia_na_tela(&mut s, InstalacoesNaPlanta::Forca),
        Some((Some(nivel), modelo::FamiliaDoPonto::Forca))
    );
    s.definir_dados_e_tv_em_folha_propria(true).unwrap();
    assert_eq!(
        familia_na_tela(&mut s, InstalacoesNaPlanta::DadosETv),
        Some((Some(nivel), modelo::FamiliaDoPonto::Dados))
    );
}

#[test]
fn familia_dos_eletrodutos_e_none_em_so_simbolos_e_hidraulica() {
    let o = obra();
    let nivel = o.nivel;
    let mut s = sessao_na_planta(o.projeto, nivel);
    assert_eq!(
        familia_na_tela(&mut s, InstalacoesNaPlanta::SoSimbolos),
        None
    );
    assert_eq!(
        familia_na_tela(&mut s, InstalacoesNaPlanta::Hidraulica),
        None
    );
}

#[test]
fn familia_dos_eletrodutos_e_none_fora_da_planta_gerada() {
    let o = obra();
    let nivel = o.nivel;
    let mut s = sessao_na_planta(o.projeto, nivel);
    s.planta_com(|p, m| p.mostrar_instalacoes(m, InstalacoesNaPlanta::Luz));
    s.planta_com(|p, _| p.mostrar(QueMostrar::Desenho));
    let fora = s.planta_com(|p, m| p.nivel_e_familia_dos_eletrodutos(&*m.projeto));
    assert_eq!(fora, None, "o desenho livre não é a planta gerada");
}

fn planta_em(s: &mut Sessao, escopo: QueMostrar) {
    s.planta_com(|p, _| p.mostrar(escopo));
}

#[test]
fn familia_com_nivel_none_cai_no_nivel_mais_baixo() {
    let o = obra();
    let nivel = o.nivel;
    let mut s = sessao_na_planta(o.projeto, nivel);
    planta_em(&mut s, QueMostrar::Planta(Escopo::Nivel(None)));
    assert_eq!(
        familia_na_tela(&mut s, InstalacoesNaPlanta::Luz),
        Some((Some(nivel), modelo::FamiliaDoPonto::Luz))
    );
}

#[test]
fn familia_sem_nivel_nenhum_da_nivel_none() {
    let mut s = Sessao::com_projeto(Projeto::novo("Casa"));
    planta_em(&mut s, QueMostrar::Planta(Escopo::Nivel(None)));
    assert_eq!(
        familia_na_tela(&mut s, InstalacoesNaPlanta::Luz),
        Some((None, modelo::FamiliaDoPonto::Luz))
    );
}

#[test]
fn familia_e_none_em_elevacao_e_em_planta_de_forro() {
    let o = obra();
    let nivel = o.nivel;
    let mut s = sessao_na_planta(o.projeto, nivel);
    planta_em(
        &mut s,
        QueMostrar::PlantaDeForro(Escopo::Nivel(Some(nivel))),
    );
    assert_eq!(familia_na_tela(&mut s, InstalacoesNaPlanta::Luz), None);
    let parede = s.projeto().paredes().iter().next().map(|(id, _)| id);
    if let Some(parede) = parede {
        planta_em(
            &mut s,
            QueMostrar::Elevacao {
                parede,
                olhando_para: editor::planta::Cardinal::Norte,
            },
        );
        assert_eq!(familia_na_tela(&mut s, InstalacoesNaPlanta::Luz), None);
    }
}

#[test]
fn sugerir_no_nivel_mais_baixo_faz_nascer_o_eletroduto() {
    let mut o = obra();
    let _ = ponto(&mut o, TipoDePonto::LuzDeTeto, 1000.0, None, &[]);
    let _ = ponto(&mut o, TipoDePonto::LuzDeTeto, 3000.0, None, &[]);
    let mut s = Sessao::com_projeto(o.projeto);
    planta_em(&mut s, QueMostrar::Planta(Escopo::Nivel(None)));
    let (nivel, familia) = familia_na_tela(&mut s, InstalacoesNaPlanta::Luz).unwrap();
    let r = s.sugerir_eletrodutos(nivel, familia).unwrap();
    assert_eq!(r.sugeridos, 1);
}

#[test]
fn dizer_nao_troca_o_pedido_do_comando_ativo() {
    let o = obra();
    let nivel = o.nivel;
    let mut s = sessao_na_planta(o.projeto, nivel);
    s.planta_com(|p, m| p.linha_enter(m, "L"));
    assert!(s.planta_com(|p, _| p.comando_ativo().is_some()));
    let pedido_antes = s.planta_com(|p, _| p.prompt().to_owned());
    s.planta_com(|p, _| p.dizer("Mensagem de teste."));
    s.planta_com(|p, _| p.dizer_erro("Erro de teste."));
    assert!(s.planta_com(|p, _| p.comando_ativo().is_some()));
    assert_eq!(s.planta_com(|p, _| p.prompt().to_owned()), pedido_antes);
}
