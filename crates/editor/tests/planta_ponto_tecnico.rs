//! Ponto de instalação (`PTO`) na planta, pelo comando de verdade (`Sessao`, linha de comando e
//! cliques). Cenário: uma parede sul (0,0)-(4000,0), espessura 150, altura 2700, num cômodo de
//! (0,0) a (4000,3000), no nível "Térreo".

use cad2d::vistas::Escopo;
use editor::planta::verbos::{Analise, analisar};
use editor::planta::{Cardinal, OpcaoDeVista, QueMostrar, TeclaDeComando, Verbo};
use editor::{Item, Modificadores, Sessao};
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, Fase, Id, LadoReferencia, Nivel, Parede, Ponto, Ponto2D,
    PontoPlanta, Projeto, TipoDePonto,
};

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta { x, y }
}

fn sessao_com_parede() -> (Sessao, Id<Nivel>, Id<Parede>) {
    let mut projeto = Projeto::novo("teste");
    let ((nivel, parede), _) = projeto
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
            let parede = tx.inserir(Parede {
                ambiente,
                nivel: Some(nivel),
                inicio: pt(0.0, 0.0),
                fim: pt(4000.0, 0.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
                material_face_esquerda: None,
                material_face_direita: None,
            });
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
            Ok((nivel, parede))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
    });
    (s, nivel, parede)
}

fn linhas(s: &mut Sessao, textos: &[&str]) {
    s.planta_com(|p, m| {
        for t in textos {
            p.linha_enter(m, t);
        }
    });
}

fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Modificadores::NENHUM));
}

fn desfazer(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlZ);
    });
}

fn mensagens(s: &Sessao) -> String {
    s.planta()
        .linha_de_comando()
        .linhas()
        .iter()
        .map(|l| l.texto.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn pontos(s: &Sessao) -> Vec<(Id<Ponto>, Ponto)> {
    s.projeto()
        .pontos()
        .iter()
        .map(|(id, p)| (id, p.clone()))
        .collect()
}

/// O que foi criado desde `antes` (a ordem de `pontos` é a dos identificadores, não a de criação).
fn criados_depois(s: &Sessao, antes: &[Id<Ponto>]) -> Vec<Ponto> {
    pontos(s)
        .into_iter()
        .filter(|(id, _)| !antes.contains(id))
        .map(|(_, p)| p)
        .collect()
}

fn ids_dos_pontos(s: &Sessao) -> Vec<Id<Ponto>> {
    pontos(s).into_iter().map(|(id, _)| id).collect()
}

fn comando_ativo_e_ponto(s: &Sessao) -> bool {
    s.planta().comando_ativo() == Some(Verbo::PontoDeInstalacao)
}

#[test]
fn pto_com_dois_cliques_cria_dois_pontos_e_o_comando_continua() {
    let (mut s, _, parede) = sessao_com_parede();
    linhas(&mut s, &["PTO"]);
    clicar(&mut s, 1000.0, 75.0);
    clicar(&mut s, 2000.0, 75.0);
    assert_eq!(pontos(&s).len(), 2, "{}", mensagens(&s));
    assert!(
        comando_ativo_e_ponto(&s),
        "o comando devia continuar pedindo"
    );
    desfazer(&mut s);
    assert_eq!(
        pontos(&s).len(),
        1,
        "o Ctrl+Z com o comando ativo tira só o último"
    );
    assert!(comando_ativo_e_ponto(&s));
    desfazer(&mut s);
    assert_eq!(pontos(&s).len(), 0, "o segundo Ctrl+Z tira o primeiro");
    desfazer(&mut s);
    assert_eq!(
        s.projeto().paredes().len(),
        1,
        "um terceiro Ctrl+Z não toca no que veio antes do comando"
    );
    assert!(s.projeto().paredes().contem(parede));
}

#[test]
fn altura_e_tipo_do_pedido_saem_da_construcao_e_o_tipo_novo_apaga_a_altura() {
    let (mut s, _, _) = sessao_com_parede();
    linhas(&mut s, &["PTO", "A", "300"]);
    assert_eq!(
        s.planta().construcao().ponto.altura,
        Some(300.0),
        "{}",
        mensagens(&s)
    );
    clicar(&mut s, 1000.0, 75.0);
    clicar(&mut s, 2000.0, 75.0);
    let alturas: Vec<_> = pontos(&s).iter().map(|(_, p)| p.altura).collect();
    assert_eq!(alturas.len(), 2);
    assert!(alturas.iter().all(|a| *a == Some(300.0)), "{alturas:?}");

    linhas(&mut s, &["S"]);
    assert_eq!(
        s.planta().construcao().ponto.altura,
        None,
        "Sem altura volta a None"
    );
    let antes = ids_dos_pontos(&s);
    clicar(&mut s, 3000.0, 75.0);
    let novos = criados_depois(&s, &antes);
    assert_eq!(novos.len(), 1, "{}", mensagens(&s));
    assert_eq!(novos[0].altura, None);

    linhas(&mut s, &["A", "300", "T", "S"]);
    assert_eq!(s.planta().construcao().ponto.tipo, TipoDePonto::Interruptor);
    assert_eq!(
        s.planta().construcao().ponto.altura,
        None,
        "trocar o tipo para S apaga a altura"
    );
    let antes = ids_dos_pontos(&s);
    clicar(&mut s, 1000.0, 75.0);
    let novos = criados_depois(&s, &antes);
    assert_eq!(novos.len(), 1, "{}", mensagens(&s));
    assert_eq!(novos[0].tipo, TipoDePonto::Interruptor);
    assert_eq!(novos[0].altura, None);
}

#[test]
fn clique_longe_de_parede_com_interruptor_nao_cria_e_o_comando_continua() {
    let (mut s, _, _) = sessao_com_parede();
    linhas(&mut s, &["PTO", "T", "S"]);
    clicar(&mut s, 1000.0, 900.0);
    assert!(pontos(&s).is_empty());
    assert!(
        mensagens(&s).contains("Clique numa parede."),
        "{}",
        mensagens(&s)
    );
    assert!(comando_ativo_e_ponto(&s));
}

#[test]
fn altura_maior_que_a_parede_nao_cria_e_diz_os_dois_numeros() {
    let (mut s, _, _) = sessao_com_parede();
    linhas(&mut s, &["PTO", "A", "3000"]);
    clicar(&mut s, 1000.0, 75.0);
    assert!(pontos(&s).is_empty());
    assert!(
        mensagens(&s).contains("A altura do ponto (3000 mm) passa do topo (2700 mm)."),
        "{}",
        mensagens(&s)
    );
}

#[test]
fn com_a_captura_ligada_o_clique_fica_onde_foi_dado_e_no_lado_clicado() {
    let (mut s, _, _) = sessao_com_parede();
    linhas(&mut s, &["PTO"]);
    clicar(&mut s, 3.0, 75.0);
    let (_, ponto) = pontos(&s).pop().expect("um ponto");
    match ponto.apoio {
        ApoioDoPonto::Parede {
            posicao,
            lado_referencia,
            ..
        } => {
            assert!(
                (posicao - 3.0).abs() < 1e-6,
                "a captura não pode puxar o clique para a ponta: {posicao}"
            );
            assert!(lado_referencia, "o lado de cima (y > 0) é o de referência");
        }
        outro => panic!("devia ser parede, veio {outro:?}"),
    }
}

#[test]
fn o_ponto_criado_fica_selecionado_sozinho() {
    let (mut s, _, _) = sessao_com_parede();
    linhas(&mut s, &["PTO"]);
    clicar(&mut s, 1000.0, 75.0);
    let (id, _) = pontos(&s).pop().expect("um ponto");
    assert!(s.selecao().contem(Item::Ponto(id)));
    assert_eq!(s.selecao().len(), 1);
}

#[test]
fn desenho_livre_e_projeto_somente_leitura_recusam_sem_criar() {
    let (mut s, _, _) = sessao_com_parede();
    s.planta_com(|p, _| p.mostrar(QueMostrar::Desenho));
    linhas(&mut s, &["PTO"]);
    assert!(pontos(&s).is_empty());
    assert!(
        mensagens(&s).contains("no desenho livre o ponto não aparece."),
        "{}",
        mensagens(&s)
    );
    assert!(!comando_ativo_e_ponto(&s));

    let (mut s, _, _) = sessao_com_parede();
    s.definir_somente_leitura(true);
    linhas(&mut s, &["PTO"]);
    assert!(pontos(&s).is_empty());
    assert!(!comando_ativo_e_ponto(&s));
}

#[test]
fn coordenada_digitada_cria_na_parede_e_sigla_hostil_avisa_sem_panico() {
    let (mut s, _, _) = sessao_com_parede();
    linhas(&mut s, &["PTO", "1000,75"]);
    let (_, ponto) = pontos(&s).pop().expect("um ponto da coordenada");
    assert!(matches!(
        ponto.apoio,
        ApoioDoPonto::Parede {
            posicao,
            lado_referencia: true,
            ..
        } if posicao == 1000.0
    ));

    linhas(&mut s, &["T", "💥"]);
    assert!(
        mensagens(&s).contains("Sigla desconhecida: «💥»."),
        "{}",
        mensagens(&s)
    );
    assert!(comando_ativo_e_ponto(&s));

    let longa = "x".repeat(2000);
    linhas(&mut s, &["T", &longa]);
    assert!(
        mensagens(&s).contains("Sigla desconhecida"),
        "{}",
        mensagens(&s)
    );
}

#[test]
fn definir_ponto_novo_no_meio_do_comando_troca_o_pedido() {
    let (mut s, _, _) = sessao_com_parede();
    linhas(&mut s, &["PTO"]);
    s.planta_com(|p, _| p.definir_ponto_novo(TipoDePonto::Interruptor, Some(250.0)));
    assert!(
        s.planta().prompt().contains("Interruptor"),
        "o pedido devia citar o tipo novo: {}",
        s.planta().prompt()
    );
    assert_eq!(s.planta().construcao().ponto.tipo, TipoDePonto::Interruptor);
    assert_eq!(s.planta().construcao().ponto.altura, Some(250.0));
}

#[test]
fn po_continua_sendo_o_ponto_do_cad() {
    assert!(matches!(
        analisar("PTO"),
        Analise::Comando {
            verbo: Verbo::PontoDeInstalacao,
            ..
        }
    ));
    assert!(!matches!(
        analisar("PO"),
        Analise::Comando {
            verbo: Verbo::PontoDeInstalacao,
            ..
        }
    ));
}

#[test]
fn pto_nao_cria_nada_na_elevacao_nem_no_desenho_livre() {
    // Na elevação, o PTO é recusado logo de início e nada é criado.
    let (mut s, _, parede) = sessao_com_parede();
    s.planta_com(|p, _| {
        p.mostrar(QueMostrar::Elevacao {
            parede,
            olhando_para: Cardinal::Norte,
        })
    });
    let antes = ids_dos_pontos(&s);
    linhas(&mut s, &["PTO"]);
    assert!(!comando_ativo_e_ponto(&s), "{}", mensagens(&s));
    clicar(&mut s, 1000.0, 75.0);
    assert!(criados_depois(&s, &antes).is_empty());

    // Com a ferramenta ligada na planta, a vista vai para a elevação e depois para o desenho livre:
    // um clique não cria nada em nenhuma das duas.
    let (mut s, _, parede) = sessao_com_parede();
    linhas(&mut s, &["PTO"]);
    assert!(comando_ativo_e_ponto(&s));
    let antes = ids_dos_pontos(&s);
    s.planta_com(|p, _| {
        p.mostrar(QueMostrar::Elevacao {
            parede,
            olhando_para: Cardinal::Norte,
        })
    });
    clicar(&mut s, 1000.0, 75.0);
    assert!(
        criados_depois(&s, &antes).is_empty(),
        "elevação: {}",
        mensagens(&s)
    );
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::DesenhoLivre, None)
            .unwrap()
    });
    clicar(&mut s, 1000.0, 75.0);
    assert!(
        criados_depois(&s, &antes).is_empty(),
        "desenho livre: {}",
        mensagens(&s)
    );
}
