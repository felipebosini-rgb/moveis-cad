//! Parede sem ambiente (AMB-B do plano `ambientes`, versão 2, decisão 6 e emendas A e B do
//! gerente): a primeira parede cria o ambiente na mesma transação dela, e a planta que mostra um
//! nível desfeito volta ao escopo padrão.

mod planta_comum;

use cad2d::vistas::{Escopo, ParametrosVista, Vista, camadas, gerar_planta};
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
    assert_eq!(
        w.nivel, None,
        "a parede segue o nível mais baixo, não grava o Térreo"
    );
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

/// Entidades da planta geradas pela parede (sem cota e texto).
fn entidades_da_parede(vista: &Vista, uuid: modelo::Uuid) -> usize {
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| vista.origens.get(&e.id) == Some(&uuid))
        .filter(|e| !matches!(e.comuns.camada.as_str(), camadas::COTA | camadas::TEXTO))
        .count()
}

#[test]
fn parede_de_ambiente_sem_nivel_segue_o_nivel_mais_baixo_e_nao_fica_presa_ao_terreo() {
    let mut s = sessao();
    let terreo = s
        .criar_nivel(DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2700.0,
        })
        .unwrap();
    s.criar_ambiente(None).unwrap();
    mostrar_planta_do_nivel(&mut s, terreo);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    let msgs = mensagens_da_linha(&s);
    let (_, w) = s.projeto().paredes().iter().next().unwrap();
    assert_eq!(w.nivel, None, "{msgs}");

    // Um Subsolo abaixo do Térreo vira o nível mais baixo: a parede do ambiente sem nível vai com ele.
    let subsolo = s
        .criar_nivel(DadosDeNivel {
            nome: "Subsolo".into(),
            elevacao: -2700.0,
            pe_direito: 2700.0,
        })
        .unwrap();
    let projeto = s.projeto();
    let no_subsolo = paredes_do_escopo(projeto, Escopo::Nivel(Some(subsolo)));
    assert_eq!(no_subsolo.len(), 1, "a parede está no Subsolo");
    assert!(
        paredes_do_escopo(projeto, Escopo::Nivel(Some(terreo))).is_empty(),
        "o Térreo sai sem essa parede"
    );
    let uuid = no_subsolo[0].0.uuid();
    let vista_subsolo = gerar_planta(
        projeto,
        Escopo::Nivel(Some(subsolo)),
        &ParametrosVista::default(),
    );
    assert!(
        entidades_da_parede(&vista_subsolo, uuid) > 0,
        "a planta do Subsolo desenha a parede"
    );
    let vista_terreo = gerar_planta(
        projeto,
        Escopo::Nivel(Some(terreo)),
        &ParametrosVista::default(),
    );
    assert_eq!(
        entidades_da_parede(&vista_terreo, uuid),
        0,
        "a planta do Térreo não desenha a parede"
    );
}

#[test]
fn ctrl_z_na_planta_com_o_nivel_mostrado_sumido_volta_ao_escopo_padrao() {
    let mut s = sessao();
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    assert_eq!(
        s.projeto().ambientes().len(),
        1,
        "{}",
        mensagens_da_linha(&s)
    );
    let sotao = s
        .criar_nivel(DadosDeNivel {
            nome: "Sótão".into(),
            elevacao: 6000.0,
            pe_direito: 2400.0,
        })
        .unwrap();
    mostrar_planta_do_nivel(&mut s, sotao);
    s.criar_ambiente(Some(sotao)).unwrap();
    // Dois Ctrl+Z pela planta, sem desenhar nada: o ambiente do Sótão e depois o nível.
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlZ);
    });
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlZ);
    });
    assert!(
        s.projeto().niveis().obter(sotao).is_none(),
        "{}",
        mensagens_da_linha(&s)
    );
    assert_eq!(
        escopo_mostrado(&s),
        escopo_padrao(s.projeto()),
        "{}",
        mensagens_da_linha(&s)
    );
}

#[test]
fn parede_em_ambiente_existente_diz_em_qual_ambiente_entrou_quando_ha_mais_de_um() {
    let (mut b, _) = banca_com_um_ambiente();
    b.projeto
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: Vec::new(),
                codigo: 0,
            }))
        })
        .unwrap();
    b.digitar_tudo(&["PAR", "0,0", "1000,0", ""]);
    assert_eq!(b.projeto.paredes().len(), 1, "{}", b.mensagens());
    assert!(
        b.mensagens().contains("criada(s) em Sala."),
        "{}",
        b.mensagens()
    );
}

#[test]
fn parede_em_ambiente_unico_mantem_a_mensagem_de_hoje() {
    let (mut b, _) = banca_com_um_ambiente();
    b.digitar_tudo(&["PAR", "0,0", "1000,0", ""]);
    assert!(
        b.mensagens().contains("1 parede(s) criada(s)."),
        "{}",
        b.mensagens()
    );
    assert!(!b.mensagens().contains(" em Sala"), "{}", b.mensagens());
}

fn teclas_da_planta(s: &mut Sessao, vezes: usize, tecla: TeclaDeComando) {
    for _ in 0..vezes {
        s.planta_com(|p, m| {
            p.tecla(m, tecla);
        });
    }
}

#[test]
fn ctrl_y_devolve_a_planta_ao_nivel_que_ela_mostrava_um_nivel_so() {
    let mut s = sessao();
    let terreo = s
        .criar_nivel(DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2700.0,
        })
        .unwrap();
    s.criar_ambiente(Some(terreo)).unwrap();
    mostrar_planta_do_nivel(&mut s, terreo);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    teclas_da_planta(&mut s, 3, TeclaDeComando::CtrlZ);
    assert!(s.projeto().niveis().obter(terreo).is_none());
    teclas_da_planta(&mut s, 3, TeclaDeComando::CtrlY);
    assert!(
        s.projeto().niveis().obter(terreo).is_some(),
        "{}",
        mensagens_da_linha(&s)
    );
    assert_eq!(escopo_mostrado(&s), Escopo::Nivel(Some(terreo)));
    digitar(&mut s, &["PAR", "0,1000", "1000,1000", ""]);
    assert_eq!(
        s.projeto().ambientes().len(),
        1,
        "{}",
        mensagens_da_linha(&s)
    );
    assert_eq!(s.projeto().paredes().len(), 2, "{}", mensagens_da_linha(&s));
}

#[test]
fn ctrl_y_com_dois_niveis_devolve_a_planta_ao_superior() {
    let mut s = sessao();
    let terreo = s
        .criar_nivel(DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2700.0,
        })
        .unwrap();
    s.criar_ambiente(Some(terreo)).unwrap();
    let superior = s
        .criar_nivel(DadosDeNivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2400.0,
        })
        .unwrap();
    let ambiente_superior = s.criar_ambiente(Some(superior)).unwrap();
    mostrar_planta_do_nivel(&mut s, superior);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    teclas_da_planta(&mut s, 3, TeclaDeComando::CtrlZ);
    teclas_da_planta(&mut s, 3, TeclaDeComando::CtrlY);
    assert_eq!(
        escopo_mostrado(&s),
        Escopo::Nivel(Some(superior)),
        "{}",
        mensagens_da_linha(&s)
    );
    digitar(&mut s, &["PAR", "0,1000", "1000,1000", ""]);
    assert_eq!(
        s.projeto().ambientes().len(),
        2,
        "{}",
        mensagens_da_linha(&s)
    );
    assert_eq!(s.projeto().paredes().len(), 2, "{}", mensagens_da_linha(&s));
    assert!(
        s.projeto()
            .paredes()
            .iter()
            .all(|(_, w)| w.ambiente == ambiente_superior),
        "a parede nova tem de entrar no ambiente do Superior"
    );
}

#[test]
fn ctrl_y_depois_de_trocar_de_vista_nao_volta_ao_nivel_desfeito() {
    let mut s = sessao();
    let terreo = s
        .criar_nivel(DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2700.0,
        })
        .unwrap();
    s.criar_ambiente(Some(terreo)).unwrap();
    let superior = s
        .criar_nivel(DadosDeNivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2400.0,
        })
        .unwrap();
    s.criar_ambiente(Some(superior)).unwrap();
    mostrar_planta_do_nivel(&mut s, superior);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    teclas_da_planta(&mut s, 3, TeclaDeComando::CtrlZ);
    assert!(s.projeto().niveis().obter(superior).is_none());
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::DesenhoLivre, None)
            .unwrap();
    });
    teclas_da_planta(&mut s, 3, TeclaDeComando::CtrlY);
    assert!(s.projeto().niveis().obter(superior).is_some());
    assert_eq!(
        s.planta().que_mostrar(),
        QueMostrar::Desenho,
        "{}",
        mensagens_da_linha(&s)
    );
}

#[test]
fn ctrl_y_depois_de_escolher_outra_vista_e_voltar_a_planta_fica_no_terreo() {
    // C2: depois dos três Ctrl+Z, a pessoa escolhe o desenho livre e volta para a planta. Escolher
    // vista encerra a volta ao nível desfeito, então os três Ctrl+Y não trazem o Superior de volta.
    let mut s = sessao();
    let terreo = s
        .criar_nivel(DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2700.0,
        })
        .unwrap();
    s.criar_ambiente(Some(terreo)).unwrap();
    let superior = s
        .criar_nivel(DadosDeNivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2400.0,
        })
        .unwrap();
    s.criar_ambiente(Some(superior)).unwrap();
    mostrar_planta_do_nivel(&mut s, superior);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    teclas_da_planta(&mut s, 3, TeclaDeComando::CtrlZ);
    assert!(s.projeto().niveis().obter(superior).is_none());
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::DesenhoLivre, None)
            .unwrap();
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
    });
    teclas_da_planta(&mut s, 3, TeclaDeComando::CtrlY);
    assert!(
        s.projeto().niveis().obter(superior).is_some(),
        "{}",
        mensagens_da_linha(&s)
    );
    assert_eq!(
        escopo_mostrado(&s),
        Escopo::Nivel(Some(terreo)),
        "{}",
        mensagens_da_linha(&s)
    );
}

#[test]
fn desfazer_tudo_fora_da_planta_e_refazer_ate_o_terreo_mostra_o_terreo() {
    // D: a sessão desfaz tudo (fora da planta) e só então a planta é posta em dia. Refazer só até o
    // Térreo voltar tem de pôr a planta nele, e não num escopo vazio; refazer o resto mostra o Superior.
    let mut s = sessao();
    let terreo = s
        .criar_nivel(DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2700.0,
        })
        .unwrap();
    s.criar_ambiente(Some(terreo)).unwrap();
    let superior = s
        .criar_nivel(DadosDeNivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2400.0,
        })
        .unwrap();
    s.criar_ambiente(Some(superior)).unwrap();
    mostrar_planta_do_nivel(&mut s, superior);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    while s.desfazer().is_some() {}
    assert!(s.projeto().niveis().obter(terreo).is_none());
    assert!(s.projeto().niveis().obter(superior).is_none());
    s.sincronizar_planta();
    while s.projeto().niveis().obter(terreo).is_none() {
        assert!(s.refazer().is_some(), "o refazer tinha de trazer o Térreo");
    }
    s.sincronizar_planta();
    assert_eq!(
        s.planta().que_mostrar(),
        QueMostrar::Planta(Escopo::Nivel(Some(terreo))),
        "{}",
        mensagens_da_linha(&s)
    );
    while s.refazer().is_some() {}
    s.sincronizar_planta();
    assert_eq!(
        escopo_mostrado(&s),
        Escopo::Nivel(Some(superior)),
        "{}",
        mensagens_da_linha(&s)
    );
}

#[test]
fn ctrl_y_com_dois_niveis_volta_ao_superior_depois_de_desfazer_tudo_pela_planta() {
    // B2: o teste B com todos os Ctrl+Z até o projeto vazio e todos os Ctrl+Y. Tem de voltar ao Superior.
    let mut s = sessao();
    let terreo = s
        .criar_nivel(DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2700.0,
        })
        .unwrap();
    s.criar_ambiente(Some(terreo)).unwrap();
    let superior = s
        .criar_nivel(DadosDeNivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2400.0,
        })
        .unwrap();
    s.criar_ambiente(Some(superior)).unwrap();
    mostrar_planta_do_nivel(&mut s, superior);
    digitar(&mut s, &["PAR", "0,0", "1000,0", ""]);
    // Cinco passos: a parede, o ambiente do Superior, o Superior, o ambiente do Térreo e o Térreo.
    teclas_da_planta(&mut s, 5, TeclaDeComando::CtrlZ);
    assert_eq!(s.projeto().paredes().len(), 0, "{}", mensagens_da_linha(&s));
    assert_eq!(
        s.projeto().ambientes().len(),
        0,
        "{}",
        mensagens_da_linha(&s)
    );
    assert!(s.projeto().niveis().obter(terreo).is_none());
    assert!(s.projeto().niveis().obter(superior).is_none());
    teclas_da_planta(&mut s, 5, TeclaDeComando::CtrlY);
    assert_eq!(
        escopo_mostrado(&s),
        Escopo::Nivel(Some(superior)),
        "{}",
        mensagens_da_linha(&s)
    );
    assert_eq!(s.projeto().paredes().len(), 1, "{}", mensagens_da_linha(&s));
    assert_eq!(
        s.projeto().ambientes().len(),
        2,
        "{}",
        mensagens_da_linha(&s)
    );
}
