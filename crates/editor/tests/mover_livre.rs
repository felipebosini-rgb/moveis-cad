//! O Mover no modo de edição (2D, parte C): o que ele pega, a partida, o movimento, o rodapé e o Esc. Os arranjos são os
//! do aceite: a origem sem giro, e girado 37° e 30° em (1234,5; −678,9) mm, na cota 2800 mm; cada um em perspectiva e
//! paralela. A caixa é de 600 x 560 x 720 mm, com canto em (0, 0, 0) no sistema do objeto.

use std::collections::BTreeSet;

use editor::fita::EixoMundo;
use editor::inferencia::TipoCaptura;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{AlvoRef, DVec3, ModeloLivre, caixa_em_mm, de_geometria, para_geometria};
use vista3d::ReferenciaObjeto;

/// Um tipo de alvo de prova: o nome, os pontos (metros, no objeto) e como reconhecer o alvo pego.
type Caso = (&'static str, Vec<DVec3>, fn(&AlvoRef) -> bool);

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn caixa_de_prova() -> ModeloLivre {
    de_geometria(&caixa_em_mm([600.0, 560.0, 720.0]).unwrap())
        .unwrap()
        .0
}

/// Os seis arranjos: parado, girado 37° e girado 30°, cada um em perspectiva e paralela.
fn arranjos() -> Vec<(String, Transformacao, f64, bool)> {
    let girado = |angulo: f64| {
        let mut t = Transformacao::rotacao_z(angulo);
        t.translacao = [1234.5, -678.9, 0.0];
        t
    };
    let mut todos = Vec::new();
    for (nome, t, cota) in [
        ("parado", Transformacao::identidade(), 0.0),
        ("girado 37", girado(37.0), 2800.0),
        ("girado 30", girado(30.0), 2800.0),
    ] {
        for par in [false, true] {
            todos.push((format!("{nome} paralela={par}"), t, cota, par));
        }
    }
    todos
}

/// Uma sessão com o modelo livre `m` posto na posição dada, no nível de `cota` (mm), em perspectiva ou paralela,
/// já em edição.
fn sessao(
    posicao: Transformacao,
    cota: f64,
    par: bool,
    m: &ModeloLivre,
) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().unwrap();
    let geometria = para_geometria(m).unwrap();
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).unwrap().ambiente;
    projeto
        .transacao("t", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "P".into(),
                elevacao: cota,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.alterar(ambiente, |a: &mut Ambiente| a.nivel = Some(nivel))?;
            tx.alterar(id, |o: &mut ObjetoLivre| {
                o.geometria = geometria.clone();
                o.posicao = posicao;
            })?;
            Ok(())
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.definir_viewport(1000.0, 800.0);
    s.atualizar_modelos_livres();
    let cena = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap();
    s.duplo_clique(cena);
    assert_eq!(s.editando_livre(), Some(id));
    if par {
        s.alternar_projecao();
    }
    s.enquadrar_selecao();
    (s, id)
}

/// O pixel (lógico) onde o ponto `p` (metros, no objeto) aparece na vista.
fn pixel_do_ponto(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) -> (f64, f64) {
    let t = vista3d::cena::posicao_do_modelo_livre(
        s.projeto(),
        s.projeto().modelos_livres().obter(id).unwrap(),
    );
    let (w, h) = s.viewport();
    let matriz = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) =
        vista3d::projetar_com(&matriz, editor::inferencia::mundo_de_metros(&t, p), w, h).unwrap();
    (x, y)
}

/// O que o Selecionar escolhe com um clique no pixel `q` (sem deixar nada escolhido depois: ver `escolher_e_limpar`).
fn o_que_o_selecionar_pega(s: &mut Sessao, q: (f64, f64)) -> Vec<AlvoRef> {
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(q.0, q.1);
    s.clicar_na_edicao_livre(q, Modificadores::default(), 1);
    let escolhidos = s.escolhidos_livres();
    s.esc_na_edicao_livre();
    escolhidos
}

/// O que o Mover pega no pixel `q`, sem nada escolhido: o que `pegos_para_mover` mostra depois do movimento.
fn o_que_o_mover_pega(s: &mut Sessao, q: (f64, f64)) -> BTreeSet<AlvoRef> {
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(q.0, q.1);
    s.pegos_para_mover()
}

/// Os oito desvios de 1e-9 px em volta de `q`: o clique tem de pegar o mesmo nas oito direções.
fn oito_desvios(q: (f64, f64)) -> Vec<(f64, f64)> {
    (0..8)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / 8.0;
            (q.0 + 1e-9 * a.cos(), q.1 + 1e-9 * a.sin())
        })
        .collect()
}

#[test]
fn o_mover_pega_o_mesmo_que_o_selecionar_nos_seis_arranjos() {
    // Ponta, face e aresta da caixa de prova (ver a tabela do passo 4 do contrato 2D-4).
    let casos: [Caso; 3] = [
        (
            "vértice",
            vec![
                v(0.0, 0.0, 0.72),
                v(0.6, 0.0, 0.72),
                v(0.6, 0.56, 0.72),
                v(0.0, 0.56, 0.72),
                v(0.0, 0.0, 0.0),
                v(0.6, 0.0, 0.0),
            ],
            |a| matches!(a, AlvoRef::Vertice(_)),
        ),
        ("face", vec![v(0.3, 0.28, 0.72), v(0.3, 0.0, 0.36)], |a| {
            matches!(a, AlvoRef::Face(_))
        }),
        (
            "aresta",
            vec![v(0.3, 0.0, 0.72), v(0.2, 0.0, 0.72), v(0.45, 0.0, 0.72)],
            |a| matches!(a, AlvoRef::Aresta(_)),
        ),
    ];
    for (nome, t, cota, par) in arranjos() {
        let (mut s, id) = sessao(t, cota, par, &caixa_de_prova());
        for (tipo, pontos, e_do_tipo) in &casos {
            for p in pontos {
                let q = pixel_do_ponto(&mut s, id, *p);
                let selecionar = o_que_o_selecionar_pega(&mut s, q);
                let mover = o_que_o_mover_pega(&mut s, q);
                assert_eq!(selecionar.len(), 1, "{nome}: {tipo} em {p:?} pega um só");
                assert!(
                    e_do_tipo(&selecionar[0]),
                    "{nome}: {tipo} em {p:?} pega {:?}",
                    selecionar[0]
                );
                assert_eq!(
                    mover,
                    selecionar.iter().copied().collect::<BTreeSet<_>>(),
                    "{nome}: o Mover pega o que o Selecionar pega, em {tipo} {p:?}"
                );
                for dq in oito_desvios(q) {
                    assert_eq!(
                        o_que_o_mover_pega(&mut s, dq),
                        mover,
                        "{nome}: {tipo} em {p:?} muda com 1e-9 px"
                    );
                }
                s.definir_ferramenta(Ferramenta::Mover);
                s.fita_mover(q.0, q.1);
                assert!(
                    !s.destaques_livres().is_empty(),
                    "{nome}: {tipo} em {p:?} sem destaque"
                );
                s.definir_ferramenta(Ferramenta::Selecionar);
            }
        }
    }
}

#[test]
fn sem_nada_sob_o_cursor_o_clique_do_mover_so_avisa_e_o_modo_segue() {
    for (nome, t, cota, par) in arranjos() {
        let (mut s, id) = sessao(t, cota, par, &caixa_de_prova());
        let q = pixel_do_ponto(&mut s, id, v(-0.3, 0.0, 0.0));
        s.definir_ferramenta(Ferramenta::Mover);
        s.fita_mover(q.0, q.1);
        assert!(
            o_que_o_mover_pega(&mut s, q).is_empty(),
            "{nome}: nada sob o cursor"
        );
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(
            s.status()
                .contains("Clique em cima do que quer mover, ou escolha antes com Selecionar."),
            "{nome}: o clique diz o que falta: {}",
            s.status()
        );
        assert_eq!(s.editando_livre(), Some(id), "{nome}: o modo segue aberto");
        assert!(s.pegos_para_mover().is_empty(), "{nome}: nada foi pego");
    }
}

/// A geometria do objeto em edição, para ver se algo mudou.
fn geometria_de(s: &Sessao, id: Id<ObjetoLivre>) -> modelo::GeometriaLivre {
    s.projeto()
        .modelos_livres()
        .obter(id)
        .unwrap()
        .geometria
        .clone()
}

/// Escolhe a face de cima da caixa (um clique no centro do topo) e deixa o Mover pronto para pegar.
fn escolher_o_topo(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let topo = pixel_do_ponto(s, id, v(0.3, 0.28, 0.72));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(topo.0, topo.1);
    s.clicar_na_edicao_livre(topo, Modificadores::default(), 1);
    assert_eq!(s.escolhidos_livres().len(), 1, "o topo não ficou escolhido");
}

#[test]
fn a_marca_do_mover_na_ponta_e_a_captura_de_ponta() {
    let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
    let q = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.72));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(q.0, q.1);
    let captura = s.captura_livre().expect("sem captura");
    assert_eq!(captura.tipo, TipoCaptura::Ponta);
    assert!(s.marca_da_edicao_livre().is_some(), "sem marca no cursor");
}

#[test]
fn fora_do_modo_e_so_leitura_o_mover_nao_entra() {
    let mut s = Sessao::nova();
    s.definir_ferramenta(Ferramenta::Mover);
    assert!(
        s.status()
            .contains("Entre num modelo livre (duplo clique) para mover."),
        "fora do modo: {}",
        s.status()
    );
    let (mut s, _id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
    s.definir_somente_leitura(true);
    s.definir_ferramenta(Ferramenta::Mover);
    assert_ne!(
        s.ferramenta(),
        Ferramenta::Mover,
        "só leitura trocou a ferramenta"
    );
    assert!(
        s.status()
            .contains("O projeto está aberto só para leitura: não dá para mover."),
        "só leitura: {}",
        s.status()
    );
}

#[test]
fn esc_em_camadas_com_a_pegada_do_mover() {
    let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
    escolher_o_topo(&mut s, id);
    let versao = s.versao_do_projeto();
    let geometria = geometria_de(&s, id);
    let canto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.72));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(canto.0, canto.1);
    s.clicar_em(0, canto.0, canto.1, Modificadores::default());
    assert!(
        s.mover_tem_pegada(),
        "o clique na ponta não pegou o escolhido"
    );
    s.alternar_trava_na_edicao(EixoMundo::X);
    s.fita_digitar('5');
    // Esc 1: só a trava. Esc 2: só a caixa. Esc 3: só a pegada (a escolha fica).
    s.esc_na_edicao_livre();
    assert!(
        s.trava_livre().is_none() && s.mover_tem_pegada(),
        "Esc 1 saiu da trava e da pegada"
    );
    s.esc_na_edicao_livre();
    assert!(
        s.caixa_de_medidas_livre().is_none_or(|c| c.is_empty()) && s.mover_tem_pegada(),
        "Esc 2 não limpou só a caixa"
    );
    s.esc_na_edicao_livre();
    assert!(!s.mover_tem_pegada(), "Esc 3 não soltou a pegada");
    assert_eq!(s.escolhidos_livres().len(), 1, "Esc 3 tirou a escolha");
    // Esc 4: volta a Selecionar. Esc 5: limpa a escolha. Esc 6: sai do modo.
    s.esc_na_edicao_livre();
    assert_eq!(
        s.ferramenta(),
        Ferramenta::Selecionar,
        "Esc 4 não voltou a Selecionar"
    );
    s.esc_na_edicao_livre();
    assert!(
        s.escolhidos_livres().is_empty(),
        "Esc 5 não limpou a escolha"
    );
    s.esc_na_edicao_livre();
    assert_eq!(s.editando_livre(), None, "Esc 6 não saiu do modo");
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "o Esc mudou a versão do projeto"
    );
    assert_eq!(geometria_de(&s, id), geometria, "o Esc mudou a geometria");
}

#[test]
fn trocar_de_ferramenta_ou_sair_com_a_pegada_nao_grava_nada() {
    let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
    escolher_o_topo(&mut s, id);
    let versao = s.versao_do_projeto();
    let geometria = geometria_de(&s, id);
    let canto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.72));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(canto.0, canto.1);
    s.clicar_em(0, canto.0, canto.1, Modificadores::default());
    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(!s.mover_tem_pegada(), "a pegada sobreviveu à troca");
    assert_eq!(s.versao_do_projeto(), versao, "a troca gravou");
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(canto.0, canto.1);
    s.clicar_em(0, canto.0, canto.1, Modificadores::default());
    s.sair_da_edicao_livre();
    assert_eq!(s.editando_livre(), None, "não saiu do modo");
    assert_eq!(s.versao_do_projeto(), versao, "sair gravou");
    assert_eq!(geometria_de(&s, id), geometria, "sair mudou a geometria");
    let cena = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap();
    s.duplo_clique(cena);
    s.definir_ferramenta(Ferramenta::Mover);
    assert!(!s.mover_tem_pegada(), "voltou com pegada");
}

/// Pega a ponta (0; 0; 0,72) do objeto com o Mover (a escolha, se há, é a que anda) e devolve o pixel dela.
fn pegar_a_ponta_do_topo(s: &mut Sessao, id: Id<ObjetoLivre>) -> (f64, f64) {
    let q = pixel_do_ponto(s, id, v(0.0, 0.0, 0.72));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a partida não foi marcada");
    q
}

/// As arestas da prévia do Mover, no sistema do objeto (metros), como a tela as desenha.
fn previa_no_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<(DVec3, DVec3)> {
    let t = vista3d::cena::posicao_do_modelo_livre(
        s.projeto(),
        s.projeto().modelos_livres().obter(id).unwrap(),
    );
    s.previa_do_desenho_livre()
        .iter()
        .map(|l| {
            (
                editor::inferencia::ponto_objeto_de_mundo(&t, l.a),
                editor::inferencia::ponto_objeto_de_mundo(&t, l.b),
            )
        })
        .collect()
}

#[test]
fn a_previa_do_mover_segue_o_cursor_e_a_caixa_nos_seis_arranjos() {
    // Prova 2 do contrato: topo escolhido, partida numa ponta, trava Z, cursor 0,23 m acima. Sem caixa, o rodapé é a
    // distância do cursor; com "100", a distância digitada, e a prévia mostra o topo 0,10 m acima (8 linhas).
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let alto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.95));
        s.fita_mover(alto.0, alto.1);
        assert!(
            s.status().contains("Mover: 230 mm"),
            "{nome}: caixa vazia não mostra a distância do cursor: {}",
            s.status()
        );
        let previa = previa_no_objeto(&s, id);
        assert_eq!(previa.len(), 8, "{nome}: a prévia não tem 8 linhas");
        for (a, b) in &previa {
            let ok = |p: &DVec3| (p.z - 0.95).abs() < 1e-9 || p.z.abs() < 1e-9;
            assert!(
                ok(a) && ok(b),
                "{nome}: ponta fora de 0 e 0,95: {a:?} {b:?}"
            );
        }
        for c in "100".chars() {
            s.fita_digitar(c);
        }
        assert!(
            s.status().contains("Mover: 100 mm"),
            "{nome}: a caixa não manda na prévia: {}",
            s.status()
        );
        let previa = previa_no_objeto(&s, id);
        assert_eq!(
            previa.len(),
            8,
            "{nome}: com a caixa, a prévia não tem 8 linhas"
        );
        let (mut de_cima, mut de_um_lado) = (0, 0);
        for (a, b) in &previa {
            let no_topo = |p: &DVec3| (p.z - 0.82).abs() < 1e-9;
            let no_piso = |p: &DVec3| p.z.abs() < 1e-9;
            if no_topo(a) && no_topo(b) {
                de_cima += 1;
            } else if (no_topo(a) && no_piso(b)) || (no_piso(a) && no_topo(b)) {
                de_um_lado += 1;
            } else {
                panic!("{nome}: ponta fora de 0 e 0,82: {a:?} {b:?}");
            }
        }
        assert_eq!(
            (de_cima, de_um_lado),
            (4, 4),
            "{nome}: a prévia não anda como o contrato"
        );
    }
}

/// O volume do objeto (m³), pela soma dos tetraedros das faces: só para ver que a caixa mudou de tamanho.
fn volume_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> f64 {
    let m = de_geometria(&geometria_de(s, id)).unwrap().0;
    let md = m.modelo();
    let mut total = 0.0;
    for f in md.faces.values() {
        let p: Vec<DVec3> = f.outer.iter().map(|i| md.vertices[i].p).collect();
        for k in 1..p.len() - 1 {
            total += p[0].dot(p[k].cross(p[k + 1])) / 6.0;
        }
    }
    total
}

#[test]
fn gravar_o_mover_pelo_clique_e_um_passo_de_desfazer_nos_seis_arranjos() {
    // Prova 2 do contrato (o destino por clique, com Δ de 100 mm): topo escolhido, partida numa ponta, trava Z. Um passo; desfazer volta à
    // geometria de antes; refazer volta à movida. O volume da caixa passa de 0,241920 para 0,275520 m³ (0,82 m de alto).
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        let versao = s.versao_do_projeto();
        let antes = geometria_de(&s, id);
        let volume_antes = volume_do_objeto(&s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        // O destino é o clique em z = 0,82 (0,10 m acima da partida), com a trava Z; a caixa fica vazia.
        let destino = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.82));
        s.fita_mover(destino.0, destino.1);
        s.clicar_em(0, destino.0, destino.1, Modificadores::default());
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: sem a frase de gravado: {}",
            s.status()
        );
        assert!(
            !s.mover_tem_pegada(),
            "{nome}: a partida sobreviveu ao gravar"
        );
        assert_eq!(s.escolhidos_livres().len(), 1, "{nome}: a escolha mudou");
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: não foi um passo só"
        );
        let depois = geometria_de(&s, id);
        assert_ne!(depois, antes, "{nome}: a geometria não mudou");
        let volume_depois = volume_do_objeto(&s, id);
        assert!(
            (volume_depois - 0.275520).abs() < 1e-6,
            "{nome}: volume {volume_depois} em vez de 0,275520 (antes {volume_antes})"
        );
        s.desfazer();
        assert_eq!(geometria_de(&s, id), antes, "{nome}: o desfazer não voltou");
        s.refazer();
        assert_eq!(geometria_de(&s, id), depois, "{nome}: o refazer não voltou");
    }
}

/// Escolhe a caixa inteira: três cliques no topo (1, 2 e 3 vezes), como no contrato (18 alvos).
fn escolher_tudo(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let topo = pixel_do_ponto(s, id, v(0.3, 0.28, 0.72));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(topo.0, topo.1);
    for k in 1..=3 {
        s.clicar_na_edicao_livre(topo, Modificadores::default(), k);
    }
    assert_eq!(
        s.escolhidos_livres().len(),
        18,
        "a caixa não ficou toda escolhida"
    );
}

const SEM_DIRECAO_DO_MOVER: &str = "Aponte a direção antes de digitar a distância.";

#[test]
fn enter_sem_partida_pede_o_clique_e_a_caixa_fica() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        for c in "500".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status()
                .contains("Clique no ponto de partida antes de digitar a distância."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.caixa_de_medidas_livre(),
            Some("500"),
            "{nome}: o Enter sem partida limpou a caixa"
        );
        assert!(!s.mover_tem_pegada(), "{nome}: o Enter marcou uma partida");
    }
}

#[test]
fn enter_sem_direcao_recusa_e_a_pegada_e_a_caixa_ficam() {
    // 7a do contrato: a partida é o próprio cursor (sem trava, sem direção): "500" não grava e a frase sai uma vez.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        let versao = s.versao_do_projeto();
        let antes = geometria_de(&s, id);
        let q = pegar_a_ponta_do_topo(&mut s, id);
        s.fita_mover(q.0, q.1);
        for c in "500".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert_eq!(
            s.status().matches(SEM_DIRECAO_DO_MOVER).count(),
            1,
            "{nome}: a frase de direção não aparece uma vez: {}",
            s.status()
        );
        assert_eq!(
            s.caixa_de_medidas_livre(),
            Some("500"),
            "{nome}: a caixa não ficou"
        );
        assert!(s.mover_tem_pegada(), "{nome}: a pegada saiu");
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: gravou");
        assert_eq!(geometria_de(&s, id), antes, "{nome}: a geometria mudou");
    }
}

#[test]
fn enter_com_zero_nao_grava_e_medida_ilegivel_avisa() {
    // 7b e 7e do contrato, com a caixa inteira escolhida e a partida na ponta (0; 0; 0,72), trava X.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        let versao = s.versao_do_projeto();
        let antes = geometria_de(&s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::X);
        let frente = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
        s.fita_mover(frente.0, frente.1);
        for c in "0".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("A distância é zero: nada foi movido."),
            "{nome}: zero não avisou: {}",
            s.status()
        );
        assert!(s.mover_tem_pegada(), "{nome}: a pegada saiu no zero");
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: o zero gravou");
        // A caixa com letra não se lê: rodapé "Medida não entendida.", e o Enter não grava.
        s.fita_digitar('x');
        assert!(
            s.status().contains("Medida não entendida."),
            "{nome}: a caixa ilegível não avisou: {}",
            s.status()
        );
        s.enter_do_rodape();
        assert_eq!(
            s.versao_do_projeto(),
            versao,
            "{nome}: a caixa ilegível gravou"
        );
        assert_eq!(geometria_de(&s, id), antes, "{nome}: a geometria mudou");
        assert!(
            s.mover_tem_pegada(),
            "{nome}: a pegada saiu na caixa ilegível"
        );
    }
}

#[test]
fn enter_com_a_caixa_vazia_vale_como_o_clique_no_cursor() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        let versao = s.versao_do_projeto();
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let destino = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.82));
        s.fita_mover(destino.0, destino.1);
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: o Enter com a caixa vazia não moveu: {}",
            s.status()
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: não foi um passo"
        );
    }
}
