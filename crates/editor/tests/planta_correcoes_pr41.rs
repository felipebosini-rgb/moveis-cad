//! Correções da revisão independente do PR 41 (etapa 5, PR 2). Cada teste nasceu de uma sonda
//! da revisão (`sondas-pr41/tests/s0N_*.rs`) que falhava antes da correção.

use editor::Sessao;
use editor::exemplo::projeto_de_exemplo_com_obra;
use editor::planta::{Cardinal, OpcaoDeVista, TeclaDeComando};
use modelo::{
    Ambiente, Fase, Forma2D, Id, LadoReferencia, Nivel, Parede, Ponto2D, PontoPlanta, Projeto,
};

fn linhas(s: &Sessao) -> usize {
    s.projeto()
        .desenhos()
        .iter()
        .flat_map(|(_, d)| d.documento.modelo.iter())
        .filter(|e| matches!(e.forma, Forma2D::Linha(_)))
        .count()
}

// ------------------------------------------------------------------------------ achado 1

/// Roteiro: linha A, linha B, OFFSET (um deslocamento), desfazer DE FORA (barra ou 3D), opção
/// `U` do comando. Devolve (linhas depois do U, linhas no fim, o que o refazer refez).
fn roteiro_desfazer_por_fora(pela_barra: bool) -> (usize, usize, Option<String>) {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, editor::planta::OpcaoDeVista::DesenhoLivre, None)
            .ok();
    });
    s.planta_com(|p, m| {
        for t in ["L", "0,0", "1000,0", ""] {
            p.linha_enter(m, t);
        }
    });
    s.planta_com(|p, m| {
        for t in ["L", "0,500", "1000,500", ""] {
            p.linha_enter(m, t);
        }
        p.enquadrar_tudo(m);
    });
    assert_eq!(linhas(&s), 2);
    s.planta_com(|p, m| {
        p.linha_enter(m, "O");
        p.linha_enter(m, "100");
        p.clicar_em(m, Ponto2D::novo(500.0, 500.0), Default::default());
        p.clicar_em(m, Ponto2D::novo(500.0, 900.0), Default::default());
    });
    assert_eq!(
        linhas(&s),
        3,
        "{:?}",
        s.planta().linha_de_comando().linhas()
    );
    assert!(s.planta().comando_ativo().is_some(), "o OFFSET continua");
    if pela_barra {
        s.planta_com(|p, m| p.desfazer_do_projeto(m));
    } else {
        s.desfazer();
    }
    assert_eq!(linhas(&s), 2, "o deslocamento saiu");
    s.planta_com(|p, m| p.linha_enter(m, "U"));
    let depois_do_u = linhas(&s);
    s.planta_com(|p, m| {
        p.clicar_em(m, Ponto2D::novo(500.0, 0.0), Default::default());
        p.clicar_em(m, Ponto2D::novo(500.0, -300.0), Default::default());
        p.tecla(m, TeclaDeComando::Esc);
    });
    let refeito = s.refazer();
    (depois_do_u, linhas(&s), refeito)
}

#[test]
fn desfazer_de_fora_no_meio_do_comando_nao_deixa_o_u_desfazer_o_que_veio_antes() {
    for pela_barra in [true, false] {
        let (depois_do_u, fim, refeito) = roteiro_desfazer_por_fora(pela_barra);
        let via = if pela_barra { "barra" } else { "vista 3D" };
        assert_eq!(
            depois_do_u, 2,
            "pela {via}: o U desfez a linha B (antes do comando)"
        );
        assert_eq!(fim, 3, "pela {via}: o deslocamento seguinte grava um passo");
        assert_eq!(refeito, None, "pela {via}: nada a refazer depois de gravar");
    }
}

fn livre() -> Sessao {
    let mut s = Sessao::com_projeto(Projeto::novo("t"));
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, editor::planta::OpcaoDeVista::DesenhoLivre, None)
            .ok();
    });
    s
}

fn digitar(s: &mut Sessao, textos: &[&str]) {
    s.planta_com(|p, m| {
        for t in textos {
            p.linha_enter(m, t);
        }
    });
}

fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Default::default()));
}

#[test]
fn ctrl_z_do_comando_depois_do_desfazer_de_fora_nao_passa_do_que_o_comando_gravou() {
    let mut s = livre();
    digitar(&mut s, &["L", "0,0", "1000,0", ""]);
    digitar(&mut s, &["L", "0,500", "1000,500", ""]);
    s.planta_com(|p, m| p.enquadrar_tudo(m));
    digitar(&mut s, &["O", "100"]);
    clicar(&mut s, 500.0, 500.0);
    clicar(&mut s, 500.0, 900.0);
    assert_eq!(linhas(&s), 3);
    s.planta_com(|p, m| p.desfazer_do_projeto(m));
    assert_eq!(linhas(&s), 2);
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::CtrlZ));
    assert_eq!(
        linhas(&s),
        2,
        "o Ctrl+Z do OFFSET desfez a linha de antes do comando"
    );
    assert!(s.planta().comando_ativo().is_some(), "o comando continua");
}

#[test]
fn desfazer_do_comando_continua_valendo_para_os_passos_dele_e_refazer_de_fora_o_reabilita() {
    let mut s = livre();
    digitar(&mut s, &["L", "0,0", "1000,0", ""]);
    digitar(&mut s, &["L", "0,500", "1000,500", ""]);
    s.planta_com(|p, m| p.enquadrar_tudo(m));
    digitar(&mut s, &["O", "100"]);
    clicar(&mut s, 500.0, 500.0);
    clicar(&mut s, 500.0, 900.0); // 1o deslocamento: 3 linhas
    clicar(&mut s, 500.0, 600.0);
    clicar(&mut s, 500.0, 300.0); // 2o deslocamento: 4 linhas
    assert_eq!(linhas(&s), 4);
    digitar(&mut s, &["U"]);
    assert_eq!(linhas(&s), 3, "U desfaz o último deslocamento");
    // Desfazer de fora do primeiro deslocamento; o refazer de fora o traz de volta.
    s.planta_com(|p, m| p.desfazer_do_projeto(m));
    assert_eq!(linhas(&s), 2);
    s.planta_com(|p, m| p.refazer_do_projeto(m));
    assert_eq!(linhas(&s), 3);
    digitar(&mut s, &["U"]);
    assert_eq!(
        linhas(&s),
        2,
        "o passo do comando refeito por fora volta a valer"
    );
    digitar(&mut s, &["U"]);
    assert_eq!(
        linhas(&s),
        2,
        "o passo seguinte é de antes do comando: não é tocado"
    );
}

fn ultimas_mensagens(s: &Sessao, n: usize) -> Vec<String> {
    s.planta()
        .linha_de_comando()
        .ultimas(n)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

// ------------------------------------------------------------------------------ achado 2

#[test]
fn parede_e_abertura_so_valem_na_planta_ou_no_desenho_livre() {
    let vistas = [
        OpcaoDeVista::Elevacao(Cardinal::Sul),
        OpcaoDeVista::DetalheDoMovel,
        OpcaoDeVista::Corte,
    ];
    for vista in vistas {
        let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
        if s.planta_com(|p, m| p.escolher_vista(m, vista, None))
            .is_err()
        {
            continue; // o exemplo não tem essa vista
        }
        let (paredes, aberturas) = (s.projeto().paredes().len(), s.projeto().aberturas().len());
        let versao = s.versao_do_projeto();
        s.planta_com(|p, m| p.linha_enter(m, "PAR"));
        let msgs = ultimas_mensagens(&s, 4).join(" | ");
        assert!(
            msgs.contains("somente leitura"),
            "{vista:?}: sem a recusa clara: {msgs}"
        );
        assert!(
            s.planta().comando_ativo().is_none(),
            "{vista:?}: PAR ficou ativo"
        );
        s.planta_com(|p, m| {
            for t in ["500,2000", "@1000,0", ""] {
                p.linha_enter(m, t);
            }
        });
        assert_eq!(
            s.projeto().paredes().len(),
            paredes,
            "{vista:?}: PAR criou parede"
        );
        for (x, y) in [(1000.0, 1000.0), (1000.0, 50.0)] {
            s.planta_com(|p, m| {
                for t in ["ABR", "T", "Janela"] {
                    p.linha_enter(m, t);
                }
                p.linha_enter(m, &format!("{x},{y}"));
            });
        }
        assert_eq!(
            s.projeto().aberturas().len(),
            aberturas,
            "{vista:?}: ABR criou abertura"
        );
        assert_eq!(s.versao_do_projeto(), versao, "{vista:?}: o projeto mudou");
    }
}

#[test]
fn parede_iniciada_na_planta_nao_e_gravada_se_a_vista_muda_no_meio() {
    let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
    });
    let paredes = s.projeto().paredes().len();
    s.planta_com(|p, m| {
        p.linha_enter(m, "PAR");
        p.linha_enter(m, "500,2000");
    });
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Elevacao(Cardinal::Sul), None)
            .unwrap();
        for t in ["@1000,0", ""] {
            p.linha_enter(m, t);
        }
    });
    assert_eq!(s.projeto().paredes().len(), paredes);
}

#[test]
fn parede_e_abertura_continuam_valendo_na_planta_e_no_desenho_livre() {
    for vista in [OpcaoDeVista::Planta, OpcaoDeVista::DesenhoLivre] {
        let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        s.planta_com(|p, m| {
            p.definir_tamanho(1000.0, 700.0);
            p.escolher_vista(m, vista, None).unwrap();
        });
        let paredes = s.projeto().paredes().len();
        s.planta_com(|p, m| {
            for t in ["PAR", "500,2000", "@1000,0", ""] {
                p.linha_enter(m, t);
            }
        });
        assert_eq!(s.projeto().paredes().len(), paredes + 1, "{vista:?}");
    }
}

#[test]
fn os_botoes_de_parede_e_abertura_ficam_desabilitados_fora_da_planta() {
    use editor::planta::Ferramenta2D;
    let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    s.planta_com(|p, m| p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap());
    assert!(s.planta().habilitada(Ferramenta2D::Parede, false));
    assert!(s.planta().habilitada(Ferramenta2D::Abertura, false));
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Elevacao(Cardinal::Sul), None)
            .unwrap();
    });
    assert!(!s.planta().habilitada(Ferramenta2D::Parede, false));
    assert!(!s.planta().habilitada(Ferramenta2D::Abertura, false));
    assert!(
        !s.planta().habilitada(Ferramenta2D::Linha, false),
        "vista somente leitura"
    );
    assert!(
        s.planta().habilitada(Ferramenta2D::Zoom, false),
        "olhar sempre pode"
    );
}

// ------------------------------------------------------------------------------ achado 3

fn desenhos_livres(s: &Sessao) -> usize {
    s.projeto().desenhos().iter().count()
}

#[test]
fn nada_se_desenha_na_elevacao_nem_vai_parar_na_planta() {
    for vista in [
        OpcaoDeVista::Elevacao(Cardinal::Sul),
        OpcaoDeVista::Corte,
        OpcaoDeVista::DetalheDoMovel,
    ] {
        let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
        s.planta_com(|p, m| p.escolher_vista(m, vista, None))
            .unwrap();
        let (versao, desenhos) = (s.versao_do_projeto(), desenhos_livres(&s));
        for comando in [
            ["L", "0,1000", "3000,1000", ""],
            ["C", "0,0", "500", ""],
            ["DIMLINEAR", "0,0", "1000,0", ""],
        ] {
            s.planta_com(|p, m| p.linha_enter(m, comando[0]));
            let msgs = ultimas_mensagens(&s, 4).join(" | ");
            assert!(
                msgs.contains("somente leitura"),
                "{vista:?} {}: {msgs}",
                comando[0]
            );
            assert!(s.planta().comando_ativo().is_none(), "{vista:?}");
            s.planta_com(|p, m| {
                for t in &comando[1..] {
                    p.linha_enter(m, t);
                }
            });
        }
        assert_eq!(s.versao_do_projeto(), versao, "{vista:?}: o projeto mudou");
        assert_eq!(desenhos_livres(&s), desenhos, "{vista:?}: criou desenho");
        // Voltando à planta, nada do que foi digitado aparece por cima dela.
        s.planta_com(|p, m| p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap());
        let q = s.planta_com(|p, m| p.quadro(m));
        assert_eq!(q.desenho.primitivas.len(), 0, "{vista:?}");
    }
}

#[test]
fn o_desenho_livre_da_planta_nao_aparece_na_elevacao_e_volta_na_planta() {
    let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s.planta_com(|p, m| p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap());
    digitar(&mut s, &["L", "0,0", "3000,3000", ""]);
    let na_planta = s.planta_com(|p, m| p.quadro(m)).desenho.primitivas.len();
    assert_eq!(na_planta, 1);
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Elevacao(Cardinal::Sul), None)
            .unwrap();
    });
    let q = s.planta_com(|p, m| p.quadro(m));
    assert_eq!(
        q.desenho.primitivas.len(),
        0,
        "o desenho da planta apareceu na elevação"
    );
    // Selecionar tudo (Ctrl+A / SELECT ALL) na elevação não pega o desenho da planta.
    digitar(&mut s, &["SELECT", "ALL"]);
    assert!(!s.planta().tem_selecao());
    s.planta_com(|p, m| p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap());
    assert_eq!(
        s.planta_com(|p, m| p.quadro(m)).desenho.primitivas.len(),
        na_planta
    );
}

#[test]
fn comando_em_andamento_com_a_vista_trocada_para_a_elevacao_nao_grava() {
    let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s.planta_com(|p, m| p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap());
    digitar(&mut s, &["L", "0,0"]);
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Elevacao(Cardinal::Sul), None)
            .unwrap();
    });
    let (versao, desenhos) = (s.versao_do_projeto(), desenhos_livres(&s));
    digitar(&mut s, &["3000,3000", ""]);
    assert_eq!(s.versao_do_projeto(), versao);
    assert_eq!(desenhos_livres(&s), desenhos);
}

#[test]
fn desfazer_refazer_e_zoom_seguem_valendo_nas_vistas_somente_leitura() {
    let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s.planta_com(|p, m| p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap());
    digitar(&mut s, &["L", "0,0", "3000,3000", ""]);
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Elevacao(Cardinal::Sul), None)
            .unwrap();
    });
    digitar(&mut s, &["ZOOM", "E"]);
    digitar(&mut s, &["U"]);
    assert_eq!(linhas(&s), 0, "U desfaz a linha feita na planta");
    digitar(&mut s, &["REDO"]);
    assert_eq!(linhas(&s), 1);
}

// ------------------------------------------------------------------------------ achados 4 e 6

fn obra_de_dois_niveis(ordem_terreo: u32, ordem_superior: u32) -> (Projeto, Id<Nivel>, Id<Nivel>) {
    let mut p = Projeto::novo("dois níveis");
    let ((n1, n2), _) = p
        .transacao("obra", |tx| {
            let nivel = |nome: &str, elevacao, ordem| Nivel {
                nome: nome.into(),
                elevacao,
                pe_direito: 2800.0,
                ordem,
                etiquetas: vec![],
            };
            let n1 = tx.inserir(nivel("Térreo", 0.0, 0));
            let n2 = tx.inserir(nivel("Superior", 3000.0, 1));
            let ambiente = |nome: &str, ordem, nivel| Ambiente {
                nome: nome.into(),
                pe_direito: 2700.0,
                ordem,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 0,
            };
            let a1 = tx.inserir(ambiente("Sala", ordem_terreo, n1));
            let a2 = tx.inserir(ambiente("Quarto", ordem_superior, n2));
            let parede = |ambiente| Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(4000.0, 0.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            };
            // A do andar de cima foi lançada primeiro (ordem da tabela), no mesmo eixo.
            tx.inserir(parede(a2));
            tx.inserir(parede(a1));
            Ok((n1, n2))
        })
        .unwrap();
    (p, n1, n2)
}

fn mostrar_nivel(s: &mut Sessao, nivel: Id<Nivel>) {
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
        p.mostrar(editor::planta::QueMostrar::Planta(
            cad2d::vistas::Escopo::Nivel(Some(nivel)),
        ));
        p.enquadrar_tudo(m);
    });
}

fn nome_do_ambiente_da_parede(s: &Sessao, parede: Id<Parede>) -> String {
    let pr = s.projeto();
    let w = pr.paredes().obter(parede).unwrap();
    pr.ambientes().obter(w.ambiente).unwrap().nome.clone()
}

#[test]
fn abertura_so_escolhe_parede_do_nivel_mostrado() {
    for (mostrar_terreo, esperado) in [(true, "Sala"), (false, "Quarto")] {
        let (p, n1, n2) = obra_de_dois_niveis(0, 1);
        let mut s = Sessao::com_projeto(p);
        mostrar_nivel(&mut s, if mostrar_terreo { n1 } else { n2 });
        digitar(&mut s, &["ABR", "2000,0"]);
        s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
        let pr = s.projeto();
        assert_eq!(
            pr.aberturas().len(),
            1,
            "{:?}",
            s.planta().linha_de_comando().ultimas(3)
        );
        let (_, ab) = pr.aberturas().iter().next().unwrap();
        assert_eq!(
            nome_do_ambiente_da_parede(&s, ab.parede),
            esperado,
            "a porta entrou na parede de outro nível"
        );
    }
}

#[test]
fn abertura_recusa_clique_em_parede_de_outro_nivel() {
    // O térreo só tem a parede da Sala; o clique cai onde só há parede do andar de cima.
    let (mut p, n1, _n2) = obra_de_dois_niveis(0, 1);
    p.transacao("sem a parede da sala", |tx| {
        let sala: Vec<_> = tx
            .projeto()
            .paredes()
            .iter()
            .filter(|(_, w)| tx.projeto().ambientes().obter(w.ambiente).unwrap().nome == "Sala")
            .map(|(i, _)| i)
            .collect();
        for i in sala {
            tx.remover(i)?;
        }
        Ok(())
    })
    .unwrap();
    let mut s = Sessao::com_projeto(p);
    mostrar_nivel(&mut s, n1);
    digitar(&mut s, &["ABR", "2000,0"]);
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
    assert_eq!(s.projeto().aberturas().len(), 0);
}

#[test]
fn parede_vai_para_o_primeiro_ambiente_do_nivel_mostrado() {
    // O Quarto (andar de cima) vem primeiro por ordem; a planta mostrada é a do térreo.
    let (p, n1, n2) = obra_de_dois_niveis(1, 0);
    for (nivel, esperado) in [(n1, "Sala"), (n2, "Quarto")] {
        let mut s = Sessao::com_projeto(p.clone());
        mostrar_nivel(&mut s, nivel);
        let antes: Vec<_> = s.projeto().paredes().iter().map(|(i, _)| i).collect();
        digitar(&mut s, &["PAR", "0,3000", "@4000,0", ""]);
        let nova = s
            .projeto()
            .paredes()
            .iter()
            .map(|(i, _)| i)
            .find(|i| !antes.contains(i))
            .expect("parede nova");
        assert_eq!(nome_do_ambiente_da_parede(&s, nova), esperado);
    }
}

#[test]
fn parede_num_nivel_sem_ambiente_cria_nele() {
    let (mut p, n1, _) = obra_de_dois_niveis(0, 1);
    let outro = p
        .transacao("nível vazio", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Sótão".into(),
                elevacao: 6000.0,
                pe_direito: 2400.0,
                ordem: 2,
                etiquetas: vec![],
            }))
        })
        .unwrap()
        .0;
    let _ = n1;
    let mut s = Sessao::com_projeto(p);
    mostrar_nivel(&mut s, outro);
    let paredes = s.projeto().paredes().len();
    let ambientes = s.projeto().ambientes().len();
    digitar(&mut s, &["PAR", "0,0", "@1000,0", ""]);
    assert_eq!(
        s.projeto().paredes().len(),
        paredes + 1,
        "{}",
        tudo_que_a_linha_disse(&s)
    );
    assert_eq!(s.projeto().ambientes().len(), ambientes + 1);
    let (_, novo) = s
        .projeto()
        .ambientes()
        .iter()
        .find(|(_, a)| a.nivel == Some(outro))
        .expect("ambiente novo no Sótão");
    assert_eq!(novo.pe_direito, 2400.0);
}

// ------------------------------------------------------------------------------ achado 5

fn com_um_ambiente() -> Sessao {
    let mut p = Projeto::novo("t");
    p.transacao("amb", |tx| {
        tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 0,
        });
        Ok(())
    })
    .unwrap();
    let mut s = Sessao::com_projeto(p);
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s
}

fn tudo_que_a_linha_disse(s: &Sessao) -> String {
    s.planta()
        .linha_de_comando()
        .linhas()
        .iter()
        .map(|l| l.texto.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

#[test]
fn porta_mais_alta_que_a_parede_e_recusada() {
    let mut s = com_um_ambiente();
    digitar(&mut s, &["PAR", "A", "900", "0,0", "@4000,0", ""]);
    assert_eq!(s.projeto().paredes().len(), 1);
    digitar(&mut s, &["ABR", "2000,0", ""]);
    assert_eq!(
        s.projeto().aberturas().len(),
        0,
        "{}",
        tudo_que_a_linha_disse(&s)
    );
    assert!(
        tudo_que_a_linha_disse(&s).contains("passa do topo da parede"),
        "{}",
        tudo_que_a_linha_disse(&s)
    );
}

#[test]
fn janela_que_passa_do_topo_da_parede_e_recusada_e_a_que_cabe_e_aceita() {
    let mut s = com_um_ambiente();
    digitar(&mut s, &["PAR", "0,0", "@4000,0", ""]);
    digitar(
        &mut s,
        &["ABR", "T", "Janela", "P", "2500", "A", "1200", "2000,0", ""],
    );
    assert_eq!(s.projeto().aberturas().len(), 0);
    assert!(tudo_que_a_linha_disse(&s).contains("passa do topo da parede"));
    // Peitoril 1000 + altura 1200 = 2200 cabe em 2700.
    digitar(
        &mut s,
        &["ABR", "T", "Janela", "P", "1000", "A", "1200", "2000,0", ""],
    );
    assert_eq!(
        s.projeto().aberturas().len(),
        1,
        "{}",
        tudo_que_a_linha_disse(&s)
    );
    s.projeto().validar().unwrap();
}

#[test]
fn espessura_e_altura_fora_dos_limites_sao_recusadas_na_digitacao() {
    for (opcao, valor) in [
        ("E", "1000000000"),
        ("E", "0.5"),
        ("E", "2500"),
        ("A", "50"),
        ("A", "30000"),
    ] {
        let mut s = com_um_ambiente();
        digitar(&mut s, &["PAR", opcao, valor]);
        let dito = tudo_que_a_linha_disse(&s);
        assert!(
            dito.contains("precisa estar entre"),
            "{opcao} {valor}: {dito}"
        );
        s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Esc));
        digitar(&mut s, &["PAR", "0,0", "@4000,0", ""]);
        let (_, w) = s.projeto().paredes().iter().next().expect("parede");
        assert!(
            (10.0..=2000.0).contains(&w.espessura) && (100.0..=20000.0).contains(&w.altura),
            "{opcao} {valor}: espessura {} altura {}",
            w.espessura,
            w.altura
        );
    }
}

#[test]
fn largura_altura_e_peitoril_fora_dos_limites_da_abertura_sao_recusados() {
    for (opcao, valor) in [
        ("L", "0.5"),
        ("L", "50000"),
        ("A", "20"),
        ("A", "50000"),
        ("P", "50000"),
    ] {
        let mut s = com_um_ambiente();
        digitar(&mut s, &["ABR", opcao, valor]);
        let dito = tudo_que_a_linha_disse(&s);
        assert!(
            dito.contains("precisa estar entre") || dito.contains("não pode"),
            "{opcao} {valor}: {dito}"
        );
    }
}

#[test]
fn parede_curta_demais_ou_comprida_demais_e_recusada_e_ponto_repetido_segue_ignorado() {
    let mut s = com_um_ambiente();
    digitar(&mut s, &["PAR", "10000,0", "@0.000001,0", ""]);
    assert_eq!(s.projeto().paredes().len(), 0);
    assert!(
        tudo_que_a_linha_disse(&s).contains("pelo menos"),
        "{}",
        tudo_que_a_linha_disse(&s)
    );
    digitar(&mut s, &["PAR", "0,0", "@500000,0", ""]);
    assert_eq!(s.projeto().paredes().len(), 0);
    assert!(
        tudo_que_a_linha_disse(&s).contains("no máximo"),
        "{}",
        tudo_que_a_linha_disse(&s)
    );
    // Ponto repetido (clique duplo) continua sendo só ignorado.
    digitar(&mut s, &["PAR", "0,0", "0,0", "@3000,0", ""]);
    assert_eq!(s.projeto().paredes().len(), 1);
    s.projeto().validar().unwrap();
}

// ------------------------------------------------------------------------------ achado 7

/// O que a tela da planta faz a cada quadro (`EstadoDaPlanta::preparar`), sem janela: põe a planta
/// em dia se o projeto mudou por fora dela e monta o quadro.
fn quadro_como_a_tela(s: &mut Sessao) {
    if !s.planta_em_dia() {
        s.sincronizar_planta();
    }
    let _ = s.planta_com(|p, m| p.quadro(m));
}

#[test]
fn mudanca_da_propria_planta_refaz_o_cache_uma_vez_so() {
    let mut s = livre();
    quadro_como_a_tela(&mut s);
    let antes = s.planta().reconstrucoes_do_cache();
    s.planta_com(|p, m| {
        for t in ["L", "0,0", "1000,0", ""] {
            p.linha_enter(m, t);
        }
    });
    assert!(
        s.planta_em_dia(),
        "a mudança da própria planta não é «de fora»"
    );
    s.planta_com(|p, m| p.mover_mouse(m, (400.0, 300.0), Default::default()));
    quadro_como_a_tela(&mut s);
    quadro_como_a_tela(&mut s);
    assert_eq!(
        s.planta().reconstrucoes_do_cache() - antes,
        1,
        "o cache foi refeito mais de uma vez por mudança"
    );
}

#[test]
fn desfazer_de_fora_ainda_sincroniza_a_planta_e_depois_ela_fica_em_dia() {
    let mut s = livre();
    digitar(&mut s, &["L", "0,0", "1000,0", ""]);
    digitar(&mut s, &["L", "0,500", "1000,500", ""]);
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::CtrlA));
    assert!(s.planta().tem_selecao());
    quadro_como_a_tela(&mut s);
    assert!(s.planta_em_dia());
    s.desfazer(); // a vista 3D (ou o menu)
    assert!(!s.planta_em_dia(), "mudança de fora não foi notada");
    let antes = s.planta().reconstrucoes_do_cache();
    quadro_como_a_tela(&mut s);
    assert!(s.planta_em_dia());
    assert_eq!(s.planta().reconstrucoes_do_cache() - antes, 1);
    // A linha desfeita saiu da seleção (sincronizar).
    assert_eq!(s.planta().selecao().quantidade(), 1);
    // Mudança de fora seguida de outra da planta antes de sincronizar: continua pendente.
    s.desfazer();
    digitar(&mut s, &["L", "0,100", "10,100", ""]);
    assert!(!s.planta_em_dia());
    quadro_como_a_tela(&mut s);
    assert!(s.planta_em_dia());
}

// ------------------------------------------------------------------------------ achado 8

#[test]
fn escala_repetida_pela_linha_de_comando_para_no_limite_do_desenho() {
    let mut s = livre();
    digitar(&mut s, &["L", "0,0", "1000,0", ""]);
    let mut maior: f64 = 0.0;
    for _ in 0..12 {
        digitar(&mut s, &["SC", "ALL", "", "0,0", "1000"]);
        s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Esc));
        for (_, d) in s.projeto().desenhos().iter() {
            for e in &d.documento.modelo {
                if let Forma2D::Linha(l) = &e.forma {
                    maior = maior.max(l.fim.x.abs()).max(l.fim.y.abs());
                }
            }
        }
    }
    assert!(maior <= 1e9, "a escala passou do limite: {maior:e}");
    assert!(maior > 1e6, "as primeiras escalas valem: {maior:e}");
    assert!(
        tudo_que_a_linha_disse(&s).contains("além do limite do desenho"),
        "{}",
        tudo_que_a_linha_disse(&s)
    );
    s.projeto().validar().unwrap();
}
