//! Eletroduto e ponto pela sessão (E1b): apagar o ponto ligado pela planta e pelo painel, apagar a
//! parede com um ponto ligado a outro de outra parede, trocar o tipo e editar os outros campos pelo
//! painel. Cada passo se desfaz com um Ctrl+Z e o projeto volta igual ao de antes.

use editor::planta::TeclaDeComando;
use editor::sessao::{LugarDoPonto, PropriedadesDoPonto};
use editor::{Modificadores, Sessao};
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, Eletroduto, Erro, EstadoDoEletroduto, Fase, Id, LadoReferencia,
    Nivel, Parede, PercursoDoEletroduto, Ponto, Ponto2D, PontoPlanta, Projeto, TipoDePonto,
};

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta { x, y }
}

/// Projeto com um nível, um ambiente, um cômodo de (0,0) a (4000,3000) e as paredes dadas.
fn sessao_com_paredes(
    paredes: &[(PontoPlanta, PontoPlanta)],
) -> (Sessao, Vec<Id<Parede>>, Id<Nivel>) {
    let mut projeto = Projeto::novo("eletroduto");
    let ((ids, nivel), _) = projeto
        .transacao("cena", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 1,
            });
            let mut ids = Vec::new();
            for (a, b) in paredes {
                ids.push(tx.inserir(Parede {
                    ambiente,
                    nivel: Some(nivel),
                    inicio: *a,
                    fim: *b,
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                }));
            }
            tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(ambiente),
                contorno: vec![
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    pt(4000.0, 3000.0),
                    pt(0.0, 3000.0),
                ],
                pe_direito: None,
                etiquetas: Vec::new(),
                medidas_travadas: Vec::new(),
            });
            Ok((ids, nivel))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s.planta_com(|p, m| {
        p.escolher_vista(m, editor::planta::OpcaoDeVista::Planta, None)
            .unwrap();
        p.mostrar(editor::planta::QueMostrar::Planta(
            cad2d::vistas::Escopo::Nivel(Some(nivel)),
        ));
    });
    (s, ids, nivel)
}

/// Grava um ponto de parede, altura 1200 mm, com a potência e as letras dadas.
fn ponto_na_parede(
    s: &mut Sessao,
    tipo: TipoDePonto,
    parede: Id<Parede>,
    posicao: f64,
    potencia_w: Option<u32>,
    comandos: &[&str],
) -> Id<Ponto> {
    let comandos: Vec<String> = comandos.iter().map(|c| (*c).to_owned()).collect();
    s.aplicar_no_projeto(|pr| {
        pr.transacao("ponto", |tx| {
            Ok::<_, Erro>(tx.inserir(Ponto {
                tipo,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao,
                    lado_referencia: true,
                },
                altura: Some(1200.0),
                cano: Vec::new(),
                potencia_w,
                comandos: comandos.clone(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }))
        })
    })
    .unwrap()
}

fn ligar(s: &mut Sessao, a: Id<Ponto>, b: Id<Ponto>) {
    s.aplicar_no_projeto(|pr| {
        pr.transacao("eletroduto", |tx| {
            Ok::<_, Erro>(tx.inserir(Eletroduto {
                a,
                b,
                percurso: PercursoDoEletroduto::Teto,
                flecha: 0.0,
                estado: EstadoDoEletroduto::Sugerido,
            }))
        })
    })
    .unwrap();
}

fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Modificadores::NENHUM));
}

fn tecla_delete(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::Delete);
    });
}

fn projeto_de(s: &Sessao) -> Projeto {
    s.projeto().clone()
}

/// Os valores do painel de um ponto de parede, com o tipo, a altura e o circuito dados.
fn painel(
    s: &Sessao,
    id: Id<Ponto>,
    tipo: TipoDePonto,
    altura: Option<f64>,
    circuito: &str,
) -> PropriedadesDoPonto {
    let gravado = s.projeto().pontos().obter(id).unwrap();
    let posicao = match gravado.apoio {
        ApoioDoPonto::Parede { posicao, .. } => posicao,
        _ => panic!("o ponto devia estar na parede"),
    };
    PropriedadesDoPonto {
        tipo,
        lugar: LugarDoPonto::NaParede { posicao },
        altura,
        circuito: circuito.to_owned(),
        observacao: String::new(),
        potencia_w: gravado.potencia_w,
        comandos: gravado.comandos.clone(),
    }
}

#[test]
fn apagar_ponto_ligado_pela_planta_e_um_ctrl_z_devolve_tudo() {
    let (mut s, paredes, _) = sessao_com_paredes(&[(pt(0.0, 0.0), pt(4000.0, 0.0))]);
    let a = ponto_na_parede(
        &mut s,
        TipoDePonto::LuzDeParede,
        paredes[0],
        1000.0,
        Some(100),
        &["a"],
    );
    let b = ponto_na_parede(
        &mut s,
        TipoDePonto::Interruptor,
        paredes[0],
        2000.0,
        None,
        &["a", "b"],
    );
    ligar(&mut s, a, b);
    let antes = projeto_de(&s);
    clicar(&mut s, 1000.0, 75.0);
    assert!(
        s.selecao().contem(editor::Item::Ponto(a)),
        "o ponto a está selecionado"
    );
    tecla_delete(&mut s);
    assert!(!s.projeto().pontos().contem(a));
    assert!(s.projeto().eletrodutos().is_empty());
    assert!(s.projeto().pontos().contem(b), "o outro ponto fica");
    assert!(s.desfazer().is_some());
    assert!(projeto_de(&s) == antes, "um Ctrl+Z devolve o projeto igual");
}

#[test]
fn apagar_ponto_ligado_pelo_painel_e_desfazer_devolve_tudo() {
    let (mut s, paredes, _) = sessao_com_paredes(&[(pt(0.0, 0.0), pt(4000.0, 0.0))]);
    let a = ponto_na_parede(
        &mut s,
        TipoDePonto::LuzDeParede,
        paredes[0],
        1000.0,
        Some(100),
        &["a"],
    );
    let b = ponto_na_parede(
        &mut s,
        TipoDePonto::Interruptor,
        paredes[0],
        2000.0,
        None,
        &["a", "b"],
    );
    ligar(&mut s, a, b);
    let antes = projeto_de(&s);
    s.remover_ponto(a).unwrap();
    assert!(!s.projeto().pontos().contem(a));
    assert!(s.projeto().eletrodutos().is_empty());
    assert!(s.desfazer().is_some());
    assert!(projeto_de(&s) == antes, "um Ctrl+Z devolve o projeto igual");
}

#[test]
fn apagar_parede_com_ponto_ligado_a_ponto_de_outra_parede_e_um_ctrl_z_devolve_tudo() {
    let (mut s, paredes, _) = sessao_com_paredes(&[
        (pt(0.0, 0.0), pt(4000.0, 0.0)),
        (pt(0.0, 1000.0), pt(4000.0, 1000.0)),
    ]);
    let a = ponto_na_parede(
        &mut s,
        TipoDePonto::LuzDeParede,
        paredes[0],
        1000.0,
        Some(100),
        &["a"],
    );
    let c = ponto_na_parede(
        &mut s,
        TipoDePonto::Interruptor,
        paredes[1],
        1000.0,
        None,
        &["a"],
    );
    ligar(&mut s, a, c);
    let antes = projeto_de(&s);
    // Seleciona a parede de baixo pelo meio do corpo, longe dos pontos.
    clicar(&mut s, 3000.0, 0.0);
    assert!(
        s.selecao().contem(editor::Item::Parede(paredes[0])),
        "a parede está selecionada"
    );
    tecla_delete(&mut s);
    assert!(!s.projeto().paredes().contem(paredes[0]));
    assert!(
        !s.projeto().pontos().contem(a),
        "o ponto da parede apagada sai"
    );
    assert!(
        s.projeto().pontos().contem(c),
        "o ponto da outra parede fica"
    );
    assert!(s.projeto().eletrodutos().is_empty());
    assert!(s.desfazer().is_some());
    assert!(projeto_de(&s) == antes, "um Ctrl+Z devolve o projeto igual");
}

#[test]
fn trocar_o_tipo_pelo_painel_mantem_o_que_cabe_e_um_ctrl_z_devolve_tudo() {
    let (mut s, paredes, _) = sessao_com_paredes(&[
        (pt(0.0, 0.0), pt(4000.0, 0.0)),
        (pt(0.0, 1000.0), pt(4000.0, 1000.0)),
    ]);
    let s_pt = ponto_na_parede(
        &mut s,
        TipoDePonto::Interruptor,
        paredes[0],
        1000.0,
        None,
        &["a", "b"],
    );
    let lt = ponto_na_parede(
        &mut s,
        TipoDePonto::LuzDeParede,
        paredes[1],
        1000.0,
        Some(60),
        &["a"],
    );
    ligar(&mut s, s_pt, lt);
    let antes = projeto_de(&s);
    let p = painel(&s, s_pt, TipoDePonto::LuzDeParede, Some(1200.0), "");
    s.aplicar_propriedades_do_ponto(s_pt, p).unwrap();
    let mudado = s.projeto().pontos().obter(s_pt).unwrap();
    assert_eq!(mudado.tipo, TipoDePonto::LuzDeParede);
    assert_eq!(
        mudado.comandos,
        vec!["a".to_owned()],
        "fica só a primeira letra"
    );
    assert_eq!(
        s.projeto().eletrodutos().len(),
        1,
        "luz liga com luz: o eletroduto fica"
    );
    assert!(s.desfazer().is_some());
    assert!(projeto_de(&s) == antes, "um Ctrl+Z devolve o projeto igual");
}

#[test]
fn editar_altura_e_circuito_nao_perde_potencia_letras_nem_eletroduto() {
    let (mut s, paredes, _) = sessao_com_paredes(&[(pt(0.0, 0.0), pt(4000.0, 0.0))]);
    let lt = ponto_na_parede(
        &mut s,
        TipoDePonto::LuzDeParede,
        paredes[0],
        1000.0,
        Some(100),
        &["a"],
    );
    let b = ponto_na_parede(
        &mut s,
        TipoDePonto::Interruptor,
        paredes[0],
        2000.0,
        None,
        &["a"],
    );
    ligar(&mut s, lt, b);
    let p = painel(&s, lt, TipoDePonto::LuzDeParede, Some(1500.0), "C2");
    s.aplicar_propriedades_do_ponto(lt, p).unwrap();
    let mudado = s.projeto().pontos().obter(lt).unwrap();
    assert_eq!(mudado.altura, Some(1500.0));
    assert_eq!(mudado.circuito.as_deref(), Some("C2"));
    assert_eq!(mudado.potencia_w, Some(100), "a potência fica");
    assert_eq!(mudado.comandos, vec!["a".to_owned()], "as letras ficam");
    assert_eq!(s.projeto().eletrodutos().len(), 1, "o eletroduto fica");
}

/// O painel troca a luz ligada a um interruptor por uma tomada baixa (TB, a "tomada de uso geral"):
/// o eletroduto sai, as letras somem, e um Ctrl+Z devolve tudo igual.
#[test]
fn trocar_luz_ligada_a_interruptor_por_tomada_pelo_painel_tira_eletroduto_e_letras() {
    let (mut s, paredes, _) = sessao_com_paredes(&[(pt(0.0, 0.0), pt(4000.0, 0.0))]);
    let lt = ponto_na_parede(
        &mut s,
        TipoDePonto::LuzDeParede,
        paredes[0],
        1000.0,
        Some(100),
        &["a"],
    );
    let sw = ponto_na_parede(
        &mut s,
        TipoDePonto::Interruptor,
        paredes[0],
        2000.0,
        None,
        &["a"],
    );
    ligar(&mut s, lt, sw);
    let antes = projeto_de(&s);
    let p = painel(&s, lt, TipoDePonto::TomadaBaixa, Some(1200.0), "");
    s.aplicar_propriedades_do_ponto(lt, p).unwrap();
    let mudado = s.projeto().pontos().obter(lt).unwrap();
    assert_eq!(mudado.tipo, TipoDePonto::TomadaBaixa);
    assert!(mudado.comandos.is_empty(), "a tomada não tem letra");
    assert!(
        s.projeto().eletrodutos().is_empty(),
        "o eletroduto de luz sai"
    );
    assert!(s.desfazer().is_some());
    assert!(projeto_de(&s) == antes, "um Ctrl+Z devolve o projeto igual");
}
