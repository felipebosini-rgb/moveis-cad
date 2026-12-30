//! A vista 2D do corte 3D na sessão (PR 2 das linhas ocultas): o pedido, o cálculo sem GPU e a gravação como
//! desenho 2D do projeto. A vista não toma o lugar do desenho livre da Planta: ela fica no seletor da Planta, e o
//! desenho livre continua o mesmo depois de gerar e de reabrir o arquivo.

use std::collections::BTreeMap;

use arquivo::{DataHora, Limites, Manifesto, NOME_FORMATO, Pacote, montar_entradas};
use cad2d::vistas::{Escopo, Vista};
use editor::exemplo::{projeto_de_exemplo, projeto_de_exemplo_com_obra};
use editor::planta::{Cardinal, OpcaoDeVista, Planta, QueMostrar};
use editor::{Aba, Modificadores, Sessao};
use modelo::{
    Desenho2D, Documento2D, DonoDesenho, Entidade2D, Forma2D, Id, Linha, OrigemDesenho, Ponto2D,
    Projeto, Uuid, VERSAO_FORMATO, Vetor3D,
};
use vista_corte::VistaDeCorte;

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

#[test]
fn pedido_recusa_sem_corte_ligado_e_escala_fora_da_faixa() {
    let mut s = sessao();
    let erro = s
        .preparar_vista_de_corte(50, false, "16/12/2026 10:00")
        .expect_err("sem o corte 3D não há vista");
    assert!(erro.contains("Ligue o corte 3D"), "{erro}");

    s.alternar_corte_3d();
    assert!(s.preparar_vista_de_corte(50, false, "x").is_ok());
    for ruim in [0, 1001] {
        let erro = s
            .preparar_vista_de_corte(ruim, false, "x")
            .expect_err("escala fora de 1 a 1000");
        assert!(erro.contains("não existe"), "{erro}");
    }
}

#[test]
fn pedido_leva_a_cena_do_projeto_e_a_escala_escolhida() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let pedido = s
        .preparar_vista_de_corte(20, true, "16/12/2026 10:00")
        .expect("pedido com o corte ligado");
    assert_eq!(pedido.opcoes.escala, 20);
    assert!(pedido.opcoes.beyond);
    assert!(!pedido.malhas.is_empty(), "o exemplo tem chapas");
    // A cena de cada objeto entra como malha em mm: o número de malhas é o de objetos da cena.
    assert_eq!(pedido.malhas.len(), s.cena().objetos.len());
}

#[test]
fn vista_calculada_vira_desenho_proprio_e_fica_no_seletor_da_planta() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let desenhos_antes = s.projeto().desenhos().iter().count();
    let pedido = s
        .preparar_vista_de_corte(50, false, "16/12/2026 10:00")
        .expect("pedido");
    let vista = pedido.calcular().expect("o exemplo sai sem erro");
    assert_eq!(vista.nome, "Corte 3D (16/12/2026 10:00)");

    let (id, avisos) = s
        .guardar_vista_de_corte(vista, 50)
        .expect("gravação do desenho");
    assert!(
        avisos.is_empty(),
        "o exemplo fica longe do teto: {avisos:?}"
    );

    // Um desenho novo, dono do projeto, de origem vista de corte, com o nome da vista.
    assert_eq!(s.projeto().desenhos().iter().count(), desenhos_antes + 1);
    let desenho = s.projeto().obter(id).expect("o desenho gravado");
    assert_eq!(desenho.dono, DonoDesenho::Projeto);
    assert_eq!(desenho.origem, OrigemDesenho::VistaDeCorte);
    assert_eq!(desenho.nome, "Corte 3D (16/12/2026 10:00)");
    // A escala foi posta no desenho (unidade em mm e tipos de linha na escala 1:50).
    assert_eq!(desenho.documento.unidade, 4);
    assert_eq!(desenho.documento.escala_tipos_linha, 50.0);

    // A Planta continua no desenho livre (nenhum escolhido) e a vista está na lista do seletor.
    assert_eq!(s.abas().ativa(), Aba::Planta);
    assert_eq!(s.planta().desenho_escolhido(), None);
    assert!(
        Planta::vistas_de_corte(s.projeto())
            .iter()
            .any(|(v, _)| *v == id)
    );
}

/// Um projeto com um desenho livre (a planta que o usuário desenha) e o identificador dele.
fn com_desenho_livre() -> (Projeto, Id<Desenho2D>) {
    let mut p = projeto_de_exemplo();
    let (id, _) = p
        .transacao("desenho livre", |tx| {
            let mut doc = Documento2D::novo();
            doc.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(0.0, 0.0, 0.0),
                fim: Vetor3D::novo(100.0, 0.0, 0.0),
            })));
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Desenho livre".into(),
                documento: doc,
                origem: OrigemDesenho::Livre,
            }))
        })
        .expect("o desenho livre entra no projeto");
    (p, id)
}

/// O projeto gravado e lido de volta (o mesmo caminho do `.axarq`, sem tocar em disco).
fn ida_e_volta(projeto: &Projeto) -> Projeto {
    let manifesto = Manifesto {
        formato: NOME_FORMATO.into(),
        versao_formato: VERSAO_FORMATO,
        versao_programa: "0.1.0".into(),
        criado_em: DataHora::de_segundos(1_796_000_000),
        gravado_em: DataHora::de_segundos(1_796_391_910),
        id_projeto: Uuid::from_u128(0xA1),
        id_gravacao: Uuid::from_u128(0xB2),
    };
    let entradas = montar_entradas(
        &manifesto,
        projeto,
        None,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .expect("as entradas do projeto");
    Pacote::de_entradas(entradas, &Limites::default())
        .expect("o projeto reabre")
        .projeto
}

/// Gera a vista (escala 1:50, sem ocultas) e guarda; devolve o identificador do desenho da vista.
fn gerar_e_guardar(s: &mut Sessao, data_hora: &str) -> Id<Desenho2D> {
    let vista = s
        .preparar_vista_de_corte(50, false, data_hora)
        .expect("pedido")
        .calcular()
        .expect("vista");
    s.guardar_vista_de_corte(vista, 50).expect("gravação").0
}

#[test]
fn desenho_livre_continua_o_mesmo_depois_de_gerar_e_de_reabrir() {
    let (p, livre) = com_desenho_livre();
    let mut s = Sessao::com_projeto(p);
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
    s.alternar_corte_3d();
    let corte = gerar_e_guardar(&mut s, "16/12/2026 10:00");
    assert_eq!(s.planta().desenho_livre(s.projeto()), Some(livre));

    // Reabrir o projeto (sessão nova sobre o que foi gravado): o desenho livre é o mesmo, e a vista é alcançável.
    let reaberto = ida_e_volta(s.projeto());
    let mut s2 = Sessao::com_projeto(reaberto);
    s2.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
    assert_eq!(s2.planta().desenho_livre(s2.projeto()), Some(livre));
    assert_eq!(
        s2.projeto().obter(livre).map(|d| d.documento.modelo.len()),
        Some(1)
    );
    assert!(
        Planta::vistas_de_corte(s2.projeto())
            .iter()
            .any(|(v, _)| *v == corte)
    );

    // Abrir a vista pelo seletor, e voltar ao desenho livre.
    s2.planta_com(|pl, _| pl.escolher_desenho(Some(corte)));
    assert_eq!(s2.planta().desenho_livre(s2.projeto()), Some(corte));
    s2.planta_com(|pl, _| pl.escolher_desenho(None));
    assert_eq!(s2.planta().desenho_livre(s2.projeto()), Some(livre));
}

#[test]
fn vista_nao_toma_o_lugar_do_desenho_livre_qualquer_que_seja_o_identificador() {
    // Os identificadores são aleatórios: a ordem do desenho livre e da vista muda de uma vez para outra. Em todas, o
    // desenho livre (e não a vista) é o que a Planta edita, antes e depois de reabrir.
    for _ in 0..8 {
        let (p, livre) = com_desenho_livre();
        let mut s = Sessao::com_projeto(p);
        s.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
        s.alternar_corte_3d();
        let corte = gerar_e_guardar(&mut s, "h");
        assert_eq!(s.planta().desenho_livre(s.projeto()), Some(livre));
        let mut s2 = Sessao::com_projeto(ida_e_volta(s.projeto()));
        s2.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
        assert_eq!(s2.planta().desenho_livre(s2.projeto()), Some(livre));
        assert_ne!(corte, livre);
    }
}

#[test]
fn voltar_para_a_planta_tira_a_vista_de_corte_da_frente_e_o_desenho_mantem_a_escolha() {
    let (p, livre) = com_desenho_livre();
    let mut s = Sessao::com_projeto(p);
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
    s.alternar_corte_3d();
    let corte = gerar_e_guardar(&mut s, "16/12/2026 10:00");
    s.planta_com(|pl, _| pl.escolher_desenho(Some(corte)));
    assert_eq!(s.planta().desenho_livre(s.projeto()), Some(corte));

    // Pedir a Planta, mesmo com a vista escolhida: a vista de corte sai da frente e o desenho livre volta.
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Planta(Escopo::Nivel(None))));
    assert_eq!(s.planta().desenho_escolhido(), None);
    assert_eq!(s.planta().desenho_livre(s.projeto()), Some(livre));

    // Escolher a vista de novo e pedir o desenho: a escolha fica (qualquer vista gerada a tira).
    s.planta_com(|pl, _| pl.escolher_desenho(Some(corte)));
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
    assert_eq!(s.planta().desenho_escolhido(), Some(corte));
    assert_eq!(s.planta().desenho_livre(s.projeto()), Some(corte));
}

#[test]
fn nome_repetido_ganha_sufixo_e_nao_some_um_desenho() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let a = gerar_e_guardar(&mut s, "16/12/2026 10:00");
    let b = gerar_e_guardar(&mut s, "16/12/2026 10:00");
    assert_eq!(
        s.projeto().obter(a).unwrap().nome,
        "Corte 3D (16/12/2026 10:00)"
    );
    assert_eq!(
        s.projeto().obter(b).unwrap().nome,
        "Corte 3D (16/12/2026 10:00) (2)"
    );
}

/// Uma vista com `n` linhas (o que o `vista_corte` faria), para testar o tamanho sem montar uma cena.
fn vista_com_linhas(n: usize) -> VistaDeCorte {
    let mut documento = Documento2D::novo();
    for i in 0..n {
        let x = i as f64;
        documento
            .modelo
            .push(Entidade2D::nova(Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(x, 0.0, 0.0),
                fim: Vetor3D::novo(x, 500.0, 0.0),
            })));
    }
    VistaDeCorte {
        nome: format!("Corte 3D ({n} linhas)"),
        vista: Vista {
            documento,
            avisos: Vec::new(),
            paredes: 0,
            aberturas: 0,
            moveis: 0,
            cotas: 0,
            origens: BTreeMap::new(),
        },
    }
}

#[test]
fn vista_acima_do_limite_do_desenho_recusa_sem_gravar_e_o_projeto_continua_salvando() {
    let mut s = sessao();
    let antes = s.projeto().desenhos().iter().count();
    let apertado = Limites {
        max_entrada_json: 1_000,
        ..Limites::default()
    };
    let erro = s
        .guardar_vista_de_corte_com_limites(vista_com_linhas(50), 50, &apertado)
        .expect_err("passa do limite de um desenho");
    assert!(erro.contains("Nada foi gravado"), "{erro}");
    assert!(erro.contains("MiB"), "{erro}");
    assert_eq!(s.projeto().desenhos().iter().count(), antes);
    // O projeto continua gravando (nada ficou pela metade).
    assert!(
        Pacote::de_entradas(
            montar_entradas(
                &Manifesto {
                    formato: NOME_FORMATO.into(),
                    versao_formato: VERSAO_FORMATO,
                    versao_programa: "0.1.0".into(),
                    criado_em: DataHora::de_segundos(0),
                    gravado_em: DataHora::de_segundos(0),
                    id_projeto: Uuid::nil(),
                    id_gravacao: Uuid::nil(),
                },
                s.projeto(),
                None,
                &BTreeMap::new(),
                &BTreeMap::new(),
            )
            .unwrap(),
            &Limites::default(),
        )
        .is_ok()
    );
}

#[test]
fn vista_que_estoura_o_total_do_arquivo_recusa_e_diz_a_conta() {
    let mut s = sessao();
    let antes = s.projeto().desenhos().iter().count();
    // O total de JSON do projeto de exemplo já passa de 1 KB; com 1 KB de total, a vista não cabe.
    let apertado = Limites {
        max_total_json: 1_000,
        ..Limites::default()
    };
    let erro = s
        .guardar_vista_de_corte_com_limites(vista_com_linhas(5), 50, &apertado)
        .expect_err("o projeto com a vista passa do total");
    assert!(erro.contains("Não há espaço no arquivo"), "{erro}");
    assert!(erro.contains("Nada foi gravado"), "{erro}");
    assert_eq!(s.projeto().desenhos().iter().count(), antes);
}

#[test]
fn teto_de_80_mil_entidades_cabe_no_arquivo_e_reabre() {
    // O teto padrão do corte (80 mil linhas) tem de caber no `.axarq` com os limites de verdade e reabrir igual.
    let mut s = sessao();
    let (id, _) = s
        .guardar_vista_de_corte(vista_com_linhas(80_000), 50)
        .expect("80 mil linhas cabem no arquivo");
    let reaberto = ida_e_volta(s.projeto());
    assert_eq!(
        reaberto.obter(id).map(|d| d.documento.modelo.len()),
        Some(80_000)
    );
}

#[test]
fn com_a_edicao_de_um_movel_aberta_a_vista_recusa_e_nao_faz_nada() {
    let mut s = sessao();
    let movel = s
        .projeto()
        .moveis()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("o exemplo tem móveis");
    let chapa = s
        .projeto()
        .chapas_do_movel(movel)
        .next()
        .map(|c| c.0)
        .expect("o móvel tem chapas");
    s.selecionar_chapa(movel, chapa);
    assert!(s.entrar_na_edicao_do_movel(), "o móvel entra na edição");
    s.alternar_corte_3d();
    let erro = s
        .preparar_vista_de_corte(50, false, "h")
        .expect_err("com a edição aberta a vista recusa");
    assert!(erro.contains("Feche a edição do móvel"), "{erro}");
    s.sair_da_edicao_do_movel();
    assert!(s.preparar_vista_de_corte(50, false, "h").is_ok());
}

#[test]
fn guardar_a_vista_e_um_passo_de_desfazer() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let vista = s
        .preparar_vista_de_corte(50, false, "h")
        .expect("pedido")
        .calcular()
        .expect("vista");
    let antes = s.projeto().desenhos().iter().count();
    s.guardar_vista_de_corte(vista, 50).expect("gravação");
    assert_eq!(s.projeto().desenhos().iter().count(), antes + 1);
    assert!(s.desfazer().is_some());
    assert_eq!(s.projeto().desenhos().iter().count(), antes);
}

#[test]
fn projeto_so_para_leitura_nao_pede_nem_guarda() {
    let mut s = sessao();
    s.alternar_corte_3d();
    let vista = s
        .preparar_vista_de_corte(50, false, "h")
        .expect("pedido")
        .calcular()
        .expect("vista");
    s.definir_somente_leitura(true);
    assert!(s.preparar_vista_de_corte(50, false, "h").is_err());
    assert!(s.guardar_vista_de_corte(vista, 50).is_err());
}

/// Um desenho de uma linha de `a` a `b` (mm), dono do projeto, com a origem dada.
fn desenho_de_linha(nome: &str, origem: OrigemDesenho, a: (f64, f64), b: (f64, f64)) -> Desenho2D {
    let mut doc = Documento2D::novo();
    doc.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(a.0, a.1, 0.0),
        fim: Vetor3D::novo(b.0, b.1, 0.0),
    })));
    Desenho2D {
        dono: DonoDesenho::Projeto,
        nome: nome.into(),
        documento: doc,
        origem,
    }
}

/// O projeto com um desenho livre na origem (de (0, 0) a (1000, 0) mm) e uma vista de corte longe dela (de
/// (100000, 100000) a (102000, 100000) mm). Devolve o projeto, o desenho livre e a vista.
fn com_livre_e_vista_longe() -> (Projeto, Id<Desenho2D>, Id<Desenho2D>) {
    let mut p = projeto_de_exemplo();
    let ((livre, corte), _) = p
        .transacao("desenhos do teste", |tx| {
            let livre = tx.inserir(desenho_de_linha(
                "Desenho livre",
                OrigemDesenho::Livre,
                (0.0, 0.0),
                (1000.0, 0.0),
            ));
            let corte = tx.inserir(desenho_de_linha(
                "Corte longe",
                OrigemDesenho::VistaDeCorte,
                (100000.0, 100000.0),
                (102000.0, 100000.0),
            ));
            Ok((livre, corte))
        })
        .expect("os desenhos entram no projeto");
    (p, livre, corte)
}

/// Uma sessão com a planta de 1000 x 800 pixels.
fn sessao_com_tela(p: Projeto) -> Sessao {
    let mut s = Sessao::com_projeto(p);
    s.planta_com(|pl, _| pl.visao_mut().definir_tamanho(1000.0, 800.0));
    s
}

/// Quantas linhas o desenho tem.
fn linhas_em(s: &Sessao, desenho: Id<Desenho2D>) -> usize {
    s.projeto()
        .obter(desenho)
        .map_or(0, |d| d.documento.modelo.len())
}

/// Começa LINE e põe o primeiro ponto no centro da tela.
fn comecar_linha_no_centro(s: &mut Sessao) {
    s.planta_com(|pl, m| pl.linha_enter(m, "LINE"));
    s.planta_com(|pl, m| {
        let ponto = pl.visao().para_desenho((500.0, 400.0));
        pl.clicar_em(m, ponto, Modificadores::NENHUM);
    });
}

/// Todos os pontos (em mm) caem dentro da área de `(largura, altura)` pixels, pela visão atual da planta.
fn na_tela(s: &Sessao, pontos: &[Ponto2D], area: (f64, f64)) -> bool {
    pontos.iter().all(|p| {
        let (x, y) = s.planta().visao().para_tela(*p);
        (0.0..=area.0).contains(&x) && (0.0..=area.1).contains(&y)
    })
}

#[test]
fn escolher_a_planta_com_a_vista_aberta_larga_o_comando_em_andamento() {
    let (p, livre, corte) = com_livre_e_vista_longe();
    let mut s = sessao_com_tela(p);
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
    s.planta_com(|pl, _| pl.escolher_desenho(Some(corte)));
    comecar_linha_no_centro(&mut s);
    assert!(
        s.planta().comando_ativo().is_some(),
        "o LINE espera o segundo ponto"
    );
    assert_eq!(linhas_em(&s, corte), 1, "o primeiro ponto não grava nada");

    s.planta_com(|pl, m| pl.escolher_vista(m, OpcaoDeVista::Planta, None))
        .expect("a planta");
    assert!(
        s.planta().comando_ativo().is_none(),
        "a Planta larga o comando que estava na vista de corte"
    );
    // Um clique agora, com a planta na tela, não grava linha em nenhum desenho.
    s.planta_com(|pl, m| {
        let ponto = pl.visao().para_desenho((600.0, 450.0));
        pl.clicar_em(m, ponto, Modificadores::NENHUM);
    });
    assert_eq!(linhas_em(&s, corte), 1, "a vista de corte não ganhou linha");
    assert_eq!(linhas_em(&s, livre), 1, "o desenho livre não ganhou linha");
}

#[test]
fn comando_no_desenho_livre_segue_ao_escolher_a_mesma_planta() {
    let (p, _livre, _corte) = com_livre_e_vista_longe();
    let mut s = sessao_com_tela(p);
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Planta(Escopo::Nivel(None))));
    comecar_linha_no_centro(&mut s);
    assert!(s.planta().comando_ativo().is_some(), "o LINE começou");

    s.planta_com(|pl, m| pl.escolher_vista(m, OpcaoDeVista::Planta, None))
        .expect("a planta");
    assert!(
        s.planta().comando_ativo().is_some(),
        "escolher a mesma Planta não derruba o comando"
    );
}

#[test]
fn trocar_para_o_desenho_livre_tira_a_selecao_da_vista() {
    let (p, _livre, corte) = com_livre_e_vista_longe();
    let mut s = sessao_com_tela(p);
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
    s.planta_com(|pl, _| pl.escolher_desenho(Some(corte)));
    s.planta_com(|pl, m| pl.enquadrar_tudo(m));
    // O meio da linha da vista (de 100000 a 102000 mm, em y = 100000): um clique sem comando seleciona a linha.
    s.planta_com(|pl, m| pl.clicar_em(m, Ponto2D::novo(101000.0, 100000.0), Modificadores::NENHUM));
    assert!(
        s.planta().tem_selecao(),
        "a linha da vista fica selecionada"
    );

    s.planta_com(|pl, m| pl.trocar_desenho(m, None));
    assert!(
        !s.planta().tem_selecao(),
        "a seleção da vista sai com a troca"
    );
}

#[test]
fn gerar_outra_vista_com_a_anterior_aberta_e_com_zoom_traz_o_desenho_livre_para_a_tela() {
    let (p, livre, corte) = com_livre_e_vista_longe();
    let mut s = sessao_com_tela(p);
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Desenho));
    s.planta_com(|pl, _| pl.escolher_desenho(Some(corte)));
    s.planta_com(|pl, m| pl.enquadrar_tudo(m));
    s.planta_com(|pl, _| pl.visao_mut().aproximar(4.0));
    s.alternar_corte_3d();
    let nova = gerar_e_guardar(&mut s, "16/12/2026 10:00");
    assert_ne!(nova, corte);
    assert_eq!(
        s.planta().desenho_escolhido(),
        None,
        "a Planta volta ao desenho livre"
    );
    assert_eq!(s.planta().desenho_livre(s.projeto()), Some(livre));
    let cantos = [Ponto2D::novo(0.0, 0.0), Ponto2D::novo(1000.0, 0.0)];
    assert!(
        na_tela(&s, &cantos, (1000.0, 800.0)),
        "o desenho livre cabe na tela"
    );
}

/// O projeto de exemplo, sem desenho livre (ele não tem nenhum), com só uma vista de corte longe da origem (de
/// (100000, 100000) a (102000, 100000) mm). Devolve o projeto e a vista.
fn com_so_vista_longe() -> (Projeto, Id<Desenho2D>) {
    let mut p = projeto_de_exemplo();
    let (corte, _) = p
        .transacao("vista do teste", |tx| {
            Ok(tx.inserir(desenho_de_linha(
                "Corte longe",
                OrigemDesenho::VistaDeCorte,
                (100000.0, 100000.0),
                (102000.0, 100000.0),
            )))
        })
        .expect("a vista entra no projeto");
    (p, corte)
}

#[test]
fn trocar_para_a_vista_no_meio_de_uma_linha_larga_o_comando_e_nao_grava_nela() {
    let (p, corte) = com_so_vista_longe();
    let mut s = sessao_com_tela(p);
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Planta(Escopo::Nivel(None))));
    assert_eq!(
        s.planta().desenho_livre(s.projeto()),
        None,
        "o projeto não tem desenho livre"
    );
    comecar_linha_no_centro(&mut s);
    assert!(
        s.planta().comando_ativo().is_some(),
        "o LINE espera o segundo ponto"
    );

    s.planta_com(|pl, m| pl.trocar_desenho(m, Some(corte)));
    assert!(
        s.planta().comando_ativo().is_none(),
        "trocar para a vista de corte larga o comando"
    );

    // Segundo ponto e Enter: não há comando, então nenhuma linha entra na vista.
    s.planta_com(|pl, m| {
        let ponto = pl.visao().para_desenho((600.0, 450.0));
        pl.clicar_em(m, ponto, Modificadores::NENHUM);
    });
    s.planta_com(|pl, m| pl.linha_enter(m, ""));
    assert_eq!(linhas_em(&s, corte), 1, "a vista de corte não ganhou linha");
}

#[test]
fn linha_na_planta_segue_a_elevacao_e_a_volta_para_a_planta() {
    // Comportamento de hoje, fixado: ir da Planta para a elevação e voltar não derruba o LINE começado na Planta.
    let mut p = projeto_de_exemplo_com_obra();
    p.transacao("desenho livre do teste", |tx| {
        Ok(tx.inserir(desenho_de_linha(
            "Desenho livre",
            OrigemDesenho::Livre,
            (0.0, 0.0),
            (1000.0, 0.0),
        )))
    })
    .expect("o desenho livre entra no projeto");
    let mut s = sessao_com_tela(p);
    s.planta_com(|pl, _| pl.mostrar(QueMostrar::Planta(Escopo::Nivel(None))));
    comecar_linha_no_centro(&mut s);
    assert!(
        s.planta().comando_ativo().is_some(),
        "o LINE começou na Planta"
    );

    s.planta_com(|pl, m| pl.escolher_vista(m, OpcaoDeVista::Elevacao(Cardinal::Norte), None))
        .expect("a elevação existe no exemplo com obra");
    assert!(
        s.planta().comando_ativo().is_some(),
        "a elevação não derruba o comando"
    );

    s.planta_com(|pl, m| pl.escolher_vista(m, OpcaoDeVista::Planta, None))
        .expect("a planta");
    assert!(
        s.planta().comando_ativo().is_some(),
        "voltar para a planta não derruba o comando"
    );
}
