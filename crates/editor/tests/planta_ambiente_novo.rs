//! Parede sem ambiente (AMB-B do plano `ambientes`, versão 2, decisão 6 e emendas A e B do
//! gerente): a primeira parede cria o ambiente na mesma transação dela, e a planta que mostra um
//! nível desfeito volta ao escopo padrão.

mod planta_comum;

use cad2d::vistas::Escopo;
use editor::planta::seletor::{escopo_padrao, paredes_do_escopo};
use editor::planta::{OpcaoDeVista, QueMostrar, TeclaDeComando};
use editor::{DadosDeNivel, Sessao};
use modelo::{Ambiente, Id, Nivel, Projeto};
use planta_comum::*;

fn banca_com_um_ambiente() -> (Banca, Id<Ambiente>) {
    let mut b = Banca::nova();
    let (a, _) = b
        .projeto
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: Vec::new(),
                codigo: 0,
            }))
        })
        .unwrap();
    (b, a)
}

fn sessao() -> Sessao {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s
}

fn digitar(s: &mut Sessao, textos: &[&str]) {
    s.planta_com(|p, m| {
        for t in textos {
            p.linha_enter(m, t);
        }
    });
}

fn mostrar_planta_do_nivel(s: &mut Sessao, nivel: Id<Nivel>) {
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
    });
}

fn mensagens_da_linha(s: &Sessao) -> String {
    s.planta()
        .linha_de_comando()
        .linhas()
        .iter()
        .map(|l| l.texto.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn escopo_mostrado(s: &Sessao) -> Escopo {
    match s.planta().que_mostrar() {
        QueMostrar::Planta(escopo) => escopo,
        outro => panic!("a planta deveria mostrar uma planta, mostra {outro:?}"),
    }
}

#[test]
fn parede_de_medida_recusada_em_projeto_vazio_nao_cria_ambiente() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["PAR", "0,0", "1,0", ""]);
    assert_eq!(b.projeto.paredes().len(), 0, "{}", b.mensagens());
    assert_eq!(b.projeto.ambientes().len(), 0, "{}", b.mensagens());
    assert_eq!(b.passos_de_desfazer(), 0);
    assert!(
        b.mensagens().contains("precisa ter pelo menos"),
        "{}",
        b.mensagens()
    );
}

#[test]
fn desenho_livre_com_um_ambiente_dois_tracos_continuam_num_so() {
    let (mut b, a) = banca_com_um_ambiente();
    b.digitar_tudo(&["PAR", "0,0", "1000,0", ""]);
    b.digitar_tudo(&["PAR", "0,1000", "1000,1000", ""]);
    assert_eq!(b.projeto.ambientes().len(), 1, "{}", b.mensagens());
    assert_eq!(b.projeto.paredes().len(), 2, "{}", b.mensagens());
    assert!(b.projeto.paredes().iter().all(|(_, w)| w.ambiente == a));
}

#[test]
fn dois_tracos_criam_um_ambiente_e_dois_desfazer_tiram_os_dois() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["PAR", "0,0", "1000,0", ""]);
    b.digitar_tudo(&["PAR", "0,1000", "1000,1000", ""]);
    assert_eq!(b.projeto.paredes().len(), 2, "{}", b.mensagens());
    assert_eq!(b.projeto.ambientes().len(), 1, "{}", b.mensagens());
    assert_eq!(b.passos_de_desfazer(), 2);
    b.tecla(TeclaDeComando::CtrlZ);
    assert_eq!(b.projeto.paredes().len(), 1);
    assert_eq!(
        b.projeto.ambientes().len(),
        1,
        "o segundo desfazer tira o ambiente"
    );
    b.tecla(TeclaDeComando::CtrlZ);
    assert_eq!(b.projeto.paredes().len(), 0);
    assert_eq!(b.projeto.ambientes().len(), 0);
    b.tecla(TeclaDeComando::CtrlY);
    b.tecla(TeclaDeComando::CtrlY);
    assert_eq!(b.projeto.paredes().len(), 2);
    assert_eq!(b.projeto.ambientes().len(), 1);
}

#[test]
fn nivel_sem_ambiente_na_tela_cria_o_ambiente_nele_com_o_pe_direito_dele() {
    let mut s = sessao();
    let superior = s
        .criar_nivel(DadosDeNivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2400.0,
        })
        .unwrap();
    mostrar_planta_do_nivel(&mut s, superior);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    assert_eq!(
        s.projeto().ambientes().len(),
        1,
        "{}",
        mensagens_da_linha(&s)
    );
    let (id, a) = s.projeto().ambientes().iter().next().unwrap();
    assert_eq!(a.nome, "Ambiente 1");
    assert_eq!(a.nivel, Some(superior));
    assert_eq!(a.pe_direito, 2400.0);
    let (_, w) = s.projeto().paredes().iter().next().unwrap();
    assert_eq!(w.ambiente, id);
    assert_eq!(w.nivel, None, "a parede segue o nível do ambiente");
}

#[test]
fn ambiente_sem_nivel_continua_o_da_parede_no_nivel_mais_baixo() {
    let mut s = sessao();
    let terreo = s
        .criar_nivel(DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
        })
        .unwrap();
    let ambiente = s.criar_ambiente(None).unwrap();
    mostrar_planta_do_nivel(&mut s, terreo);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    assert_eq!(
        s.projeto().ambientes().len(),
        1,
        "{}",
        mensagens_da_linha(&s)
    );
    let (_, w) = s.projeto().paredes().iter().next().unwrap();
    assert_eq!(w.ambiente, ambiente);
}

#[test]
fn nivel_criado_e_desfeito_nao_prende_a_planta_e_a_parede_vai_para_o_escopo_padrao() {
    // Com e sem a sincronização explícita: o caminho de `criar_paredes` também conta.
    for com_sincronizar in [false, true] {
        let mut s = sessao();
        let sotao = s
            .criar_nivel(DadosDeNivel {
                nome: "Sótão".into(),
                elevacao: 6000.0,
                pe_direito: 2400.0,
            })
            .unwrap();
        mostrar_planta_do_nivel(&mut s, sotao);
        s.criar_ambiente(Some(sotao)).unwrap();
        // Dois desfazer: o ambiente e depois o nível.
        assert!(s.desfazer().is_some());
        assert!(s.desfazer().is_some());
        assert!(s.projeto().niveis().obter(sotao).is_none());
        if com_sincronizar {
            s.sincronizar_planta();
        }
        digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
        let msgs = mensagens_da_linha(&s);
        assert_eq!(s.projeto().paredes().len(), 1, "{msgs}");
        assert_eq!(s.projeto().ambientes().len(), 1, "{msgs}");
        let escopo = escopo_mostrado(&s);
        assert_eq!(escopo, escopo_padrao(s.projeto()), "{msgs}");
        assert_eq!(paredes_do_escopo(s.projeto(), escopo).len(), 1, "{msgs}");
        let (_, a) = s.projeto().ambientes().iter().next().unwrap();
        assert!(
            a.nivel
                .is_none_or(|n| s.projeto().niveis().obter(n).is_some()),
            "o ambiente novo não pode apontar para um nível desfeito"
        );
    }
}
