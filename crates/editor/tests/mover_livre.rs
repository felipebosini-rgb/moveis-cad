//! O Mover no modo de edição (2D, parte C): o que ele pega, a partida, o movimento, o rodapé e o Esc. Os arranjos são os
//! do aceite: a origem sem giro, e girado 37° e 30° em (1234,5; −678,9) mm, na cota 2800 mm; cada um em perspectiva e
//! paralela. A caixa é de 600 x 560 x 720 mm, com canto em (0, 0, 0) no sistema do objeto.

use std::collections::BTreeSet;
use std::time::Instant;

use editor::fita::EixoMundo;
use editor::inferencia::TipoCaptura;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{
    AlvoRef, DVec3, ModeloLivre, caixa_em_mm, contar_entidades, de_geometria, desenho,
    para_geometria, puxar,
};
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
fn enter_com_zero_nao_grava() {
    // 7b do contrato: a caixa inteira escolhida, a partida na ponta (0; 0; 0,72), trava X: "0" não grava.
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
        assert_eq!(
            geometria_de(&s, id),
            antes,
            "{nome}: o zero mudou a geometria"
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: o zero gravou");
    }
}

#[test]
fn enter_com_medida_ilegivel_avisa_e_nao_grava() {
    // 7e do contrato: tudo, partida (0; 0; 0,72), trava X, cursor (0,35; 0; 0,72), "5x": rodapé "Medida não
    // entendida.", e o Enter não grava.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        let versao = s.versao_do_projeto();
        let antes = geometria_de(&s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::X);
        let frente = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
        s.fita_mover(frente.0, frente.1);
        for c in "5x".chars() {
            s.fita_digitar(c);
        }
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

// ---- Provas do movimento (passo 8 do contrato 2D-4) ----

/// Os vértices do objeto, em metros, como estão na geometria.
fn vertices_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<DVec3> {
    let m = de_geometria(&geometria_de(s, id)).unwrap().0;
    m.modelo().vertices.values().map(|x| x.p).collect()
}

/// Cada vértice de `antes` tem um igual a ele mais `delta` em `depois` (1e-9 m), e os dois têm a mesma contagem.
fn deslocados(antes: &[DVec3], depois: &[DVec3], delta: DVec3) -> bool {
    antes.len() == depois.len()
        && antes
            .iter()
            .all(|a| depois.iter().any(|d| (*d - (*a + delta)).length() < 1e-9))
}

/// Os vértices da segunda caixa de `duas_caixas` (x acima de 0,65 m) de `antes` existem em `depois` deslocados por
/// `delta`: só ela anda, e a primeira não pode ser comparada com o deslocamento.
fn segunda_andou(antes: &[DVec3], depois: &[DVec3], delta: DVec3) -> bool {
    antes
        .iter()
        .filter(|a| a.x > 0.65)
        .all(|a| depois.iter().any(|d| (*d - (*a + delta)).length() < 1e-9))
}

/// O grupo de cada face, como texto (`-` quando não há grupo).
fn grupos_de_faces(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<String> {
    let m = de_geometria(&geometria_de(s, id)).unwrap().0;
    m.modelo()
        .faces
        .values()
        .map(|f| match f.group {
            Some(g) => format!("{g:?}"),
            None => "-".to_owned(),
        })
        .collect()
}

/// Pega o ponto `p` (metros) com o Mover, sem trava: confere que a captura é a Ponta pedida. Devolve o pixel.
fn pegar_em(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) -> (f64, f64) {
    let q = pixel_do_ponto(s, id, p);
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a partida em {p:?} não foi marcada");
    q
}

/// Uma caixa solta de `w x d x h` metros em `o`, feita como o desenho do usuário: o retângulo e o puxar.
fn caixa_solta(m: &mut ModeloLivre, o: DVec3, w: f64, d: f64, h: f64) {
    let r = [o, o + v(w, 0.0, 0.0), o + v(w, d, 0.0), o + v(0.0, d, 0.0)];
    let f = desenho::desenhar_retangulo(m, None, r, None).unwrap().faces[0];
    let sinal = m.modelo().normal(f).z.signum();
    puxar::puxar(m, f, h * sinal, None).unwrap();
}

/// Duas caixas soltas de 600 mm: a primeira de x 0 a 0,6 e a segunda de x 0,7 a 1,3 (encostam se a segunda andar 0,1).
fn duas_caixas() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0), 0.6, 0.6, 0.6);
    caixa_solta(&mut m, v(0.7, 0.0, 0.0), 0.6, 0.6, 0.6);
    m
}

/// Escolhe a segunda caixa de `duas_caixas` inteira: três cliques no topo dela (18 alvos).
fn escolher_a_segunda(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let topo = pixel_do_ponto(s, id, v(1.0, 0.3, 0.6));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(topo.0, topo.1);
    for k in 1..=3 {
        s.clicar_na_edicao_livre(topo, Modificadores::default(), k);
    }
    assert_eq!(
        s.escolhidos_livres().len(),
        18,
        "a segunda caixa não ficou toda escolhida"
    );
    s.definir_ferramenta(Ferramenta::Mover);
}

/// O id da cena do objeto (o que o arrasto recebe como imagem sob o cursor).
fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

#[test]
fn prova_1_caixa_inteira_com_a_trava_x_e_500_com_um_passo() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        let versao = s.versao_do_projeto();
        let geometria_antes = geometria_de(&s, id);
        let antes = vertices_do_objeto(&s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::X);
        let frente = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
        s.fita_mover(frente.0, frente.1);
        for c in "500".chars() {
            s.fita_digitar(c);
        }
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            12,
            "{nome}: a prévia da caixa inteira não tem 12 linhas"
        );
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 500 mm."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: não foi um passo"
        );
        let depois = vertices_do_objeto(&s, id);
        assert!(
            deslocados(&antes, &depois, v(0.5, 0.0, 0.0)),
            "{nome}: nem toda ponta andou +0,5 em X"
        );
        assert!(
            (volume_do_objeto(&s, id) - 0.241920).abs() < 1e-6,
            "{nome}: o volume mudou"
        );
        assert_eq!(s.escolhidos_livres().len(), 18, "{nome}: a escolha mudou");
        assert!(
            s.previa_do_desenho_livre().is_empty(),
            "{nome}: a prévia ficou depois de gravar"
        );
        let geometria_depois = geometria_de(&s, id);
        s.desfazer();
        assert_eq!(geometria_de(&s, id), geometria_antes, "{nome}: o desfazer");
        s.refazer();
        assert_eq!(geometria_de(&s, id), geometria_depois, "{nome}: o refazer");
    }
}

#[test]
fn prova_1_os_destinos_sem_digitar_seguem_a_trava_e_o_cursor() {
    for (nome, posicao, cota, par) in arranjos() {
        // 1b: com a trava X, o cursor (0,6; 0,56; 0,72) projeta no eixo: Δ (0,6; 0; 0), não (0,6; 0,56; 0).
        {
            let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
            escolher_tudo(&mut s, id);
            let antes = vertices_do_objeto(&s, id);
            pegar_a_ponta_do_topo(&mut s, id);
            s.alternar_trava_na_edicao(EixoMundo::X);
            let q = pixel_do_ponto(&mut s, id, v(0.6, 0.56, 0.72));
            s.fita_mover(q.0, q.1);
            assert!(
                s.captura_livre().is_some_and(|c| c.projetada),
                "{nome} 1b: a captura não foi projetada no eixo"
            );
            s.clicar_em(0, q.0, q.1, Modificadores::default());
            assert!(
                s.status().contains("Movido 600 mm."),
                "{nome} 1b: {}",
                s.status()
            );
            assert!(
                deslocados(&antes, &vertices_do_objeto(&s, id), v(0.6, 0.0, 0.0)),
                "{nome} 1b: o Δ não foi (0,6; 0; 0)"
            );
        }
        // 1c: trava X, cursor do lado negativo (−0,3; 0; 0,72), digita 500: Δ (−0,5; 0; 0).
        {
            let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
            escolher_tudo(&mut s, id);
            let antes = vertices_do_objeto(&s, id);
            pegar_a_ponta_do_topo(&mut s, id);
            s.alternar_trava_na_edicao(EixoMundo::X);
            let q = pixel_do_ponto(&mut s, id, v(-0.3, 0.0, 0.72));
            s.fita_mover(q.0, q.1);
            for c in "500".chars() {
                s.fita_digitar(c);
            }
            s.enter_do_rodape();
            assert!(
                s.status().contains("Movido 500 mm."),
                "{nome} 1c: {}",
                s.status()
            );
            assert!(
                deslocados(&antes, &vertices_do_objeto(&s, id), v(-0.5, 0.0, 0.0)),
                "{nome} 1c: o sentido não foi o contrário"
            );
        }
        // 1d: sem trava, cursor (0,6; 0,56; 0,72) na ponta: Δ (0,6; 0,56; 0).
        {
            let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
            escolher_tudo(&mut s, id);
            let antes = vertices_do_objeto(&s, id);
            pegar_a_ponta_do_topo(&mut s, id);
            let q = pixel_do_ponto(&mut s, id, v(0.6, 0.56, 0.72));
            s.fita_mover(q.0, q.1);
            assert_eq!(
                s.captura_livre().map(|c| c.tipo),
                Some(TipoCaptura::Ponta),
                "{nome} 1d: a captura não é Ponta"
            );
            s.clicar_em(0, q.0, q.1, Modificadores::default());
            assert!(
                s.status().contains("Movido 820,7 mm."),
                "{nome} 1d: {}",
                s.status()
            );
            assert!(
                deslocados(&antes, &vertices_do_objeto(&s, id), v(0.6, 0.56, 0.0)),
                "{nome} 1d: o Δ não foi (0,6; 0,56; 0)"
            );
        }
    }
}

#[test]
fn prova_2_topo_com_trava_z_e_100_e_depois_230_pelo_clique() {
    for (nome, posicao, cota, par) in arranjos() {
        // Digita 100: o volume passa a 0,275520 m³.
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let alto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.95));
        s.fita_mover(alto.0, alto.1);
        for c in "100".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            (volume_do_objeto(&s, id) - 0.275520).abs() < 1e-6,
            "{nome}: volume {}",
            volume_do_objeto(&s, id)
        );
        // Pelo clique: o topo vai a 230 mm, e o volume a 0,319200 m³.
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let alto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.95));
        s.fita_mover(alto.0, alto.1);
        s.clicar_em(0, alto.0, alto.1, Modificadores::default());
        assert!(
            s.status().contains("Movido 230 mm."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            (volume_do_objeto(&s, id) - 0.319200).abs() < 1e-6,
            "{nome}: volume do clique {}",
            volume_do_objeto(&s, id)
        );
    }
}

#[test]
fn prova_3_aresta_sem_escolha_com_trava_y_e_200_some_a_escolha_temporaria() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        let meio = pixel_do_ponto(&mut s, id, v(0.3, 0.0, 0.72));
        s.definir_ferramenta(Ferramenta::Mover);
        s.fita_mover(meio.0, meio.1);
        assert!(
            !s.pegos_para_mover().is_empty(),
            "{nome}: nada sob o cursor na aresta do meio"
        );
        s.clicar_em(0, meio.0, meio.1, Modificadores::default());
        assert!(s.mover_tem_pegada(), "{nome}: a aresta não foi pega");
        assert_eq!(
            s.captura_livre().map(|c| c.tipo),
            Some(TipoCaptura::Meio),
            "{nome}: a partida não é Meio"
        );
        s.alternar_trava_na_edicao(EixoMundo::Y);
        let alto = pixel_do_ponto(&mut s, id, v(0.3, 0.2, 0.72));
        s.fita_mover(alto.0, alto.1);
        for c in "200".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 200 mm."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            (volume_do_objeto(&s, id) - 0.198720).abs() < 1e-6,
            "{nome}: volume {}",
            volume_do_objeto(&s, id)
        );
        assert!(
            s.escolhidos_livres().is_empty(),
            "{nome}: a temporária virou escolha"
        );
        assert!(s.pegos_para_mover().is_empty(), "{nome}: sobrou pegada");
    }
}

#[test]
fn prova_7c_e_7d_sentido_contrario_e_mesmo_ponto() {
    for (nome, posicao, cota, par) in arranjos() {
        // 7c: tudo, sem trava, cursor (−0,3; 0; 0,72) e "−200": Δ (+0,2; 0; 0).
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        let antes = vertices_do_objeto(&s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        let q = pixel_do_ponto(&mut s, id, v(-0.3, 0.0, 0.72));
        s.fita_mover(q.0, q.1);
        for c in "-200".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 200 mm."),
            "{nome} 7c: {}",
            s.status()
        );
        assert!(
            deslocados(&antes, &vertices_do_objeto(&s, id), v(0.2, 0.0, 0.0)),
            "{nome} 7c: o sinal negativo não foi o contrário"
        );
        // 7d: topo, o clique no mesmo pixel da partida: distância zero, a pegada fica e nada grava.
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        let versao = s.versao_do_projeto();
        let q = pegar_a_ponta_do_topo(&mut s, id);
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(
            s.status().contains("A distância é zero: nada foi movido."),
            "{nome} 7d: {}",
            s.status()
        );
        assert!(s.mover_tem_pegada(), "{nome} 7d: a pegada saiu");
        assert_eq!(s.versao_do_projeto(), versao, "{nome} 7d: gravou");
    }
}

#[test]
fn prova_5_a_segunda_caixa_encosta_na_primeira_e_ganha_grupo_proprio() {
    for (nome, posicao, cota, par) in arranjos() {
        // Partida (0,7; 0; 0,6) e clique em (0,6; 0; 0,6): Δ (−0,1; 0; 0).
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        let versao = s.versao_do_projeto();
        let antes = vertices_do_objeto(&s, id);
        let grupos_antes = grupos_de_faces(&s, id);
        assert_eq!(
            grupos_antes.iter().filter(|g| *g == "-").count(),
            12,
            "{nome}: grupos de antes"
        );
        pegar_em(&mut s, id, v(0.7, 0.0, 0.6));
        assert_eq!(
            s.captura_livre().map(|c| c.tipo),
            Some(TipoCaptura::Ponta),
            "{nome}: partida não é Ponta"
        );
        let destino = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.6));
        s.fita_mover(destino.0, destino.1);
        s.clicar_em(0, destino.0, destino.1, Modificadores::default());
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: não foi um passo"
        );
        let depois = vertices_do_objeto(&s, id);
        // A primeira caixa (x até 0,6) não muda: todos os vértices dela continuam lá.
        let primeira: Vec<DVec3> = antes
            .iter()
            .copied()
            .filter(|p| p.x <= 0.6 + 1e-9)
            .collect();
        assert!(
            primeira
                .iter()
                .all(|a| depois.iter().any(|d| (*d - *a).length() < 1e-9)),
            "{nome}: a primeira caixa mudou"
        );
        // A segunda andou −0,1 em X, encosta na primeira e fica num grupo próprio (6 faces, todas com o mesmo grupo).
        let grupos = grupos_de_faces(&s, id);
        assert_eq!(
            grupos.iter().filter(|g| *g == "-").count(),
            6,
            "{nome}: a primeira caixa mudou de grupo"
        );
        let com_grupo: Vec<&String> = grupos.iter().filter(|g| *g != "-").collect();
        assert_eq!(
            com_grupo.len(),
            6,
            "{nome}: a segunda caixa não tem 6 faces com grupo"
        );
        assert!(
            com_grupo.iter().all(|g| *g == com_grupo[0]),
            "{nome}: grupos diferentes na segunda"
        );
        assert!(
            (volume_do_objeto(&s, id) - 0.432).abs() < 1e-6,
            "{nome}: volume {}",
            volume_do_objeto(&s, id)
        );
        assert_eq!(s.escolhidos_livres().len(), 18, "{nome}: a escolha mudou");
        // Desfazer devolve a posição e o grupo.
        s.desfazer();
        assert!(
            grupos_de_faces(&s, id).iter().all(|g| g == "-"),
            "{nome}: o desfazer não voltou o grupo"
        );
        assert!(
            antes.len() == vertices_do_objeto(&s, id).len()
                && deslocados(&antes, &vertices_do_objeto(&s, id), v(0.0, 0.0, 0.0)),
            "{nome}: o desfazer não voltou a posição"
        );
        // O mesmo com a trava X, cursor (0,6; 0; 0,6) e 100: igual.
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        pegar_em(&mut s, id, v(0.7, 0.0, 0.6));
        s.alternar_trava_na_edicao(EixoMundo::X);
        let destino = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.6));
        s.fita_mover(destino.0, destino.1);
        for c in "100".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome} trava: {}",
            s.status()
        );
        assert!(
            (volume_do_objeto(&s, id) - 0.432).abs() < 1e-6,
            "{nome} trava: volume {}",
            volume_do_objeto(&s, id)
        );
    }
}

#[test]
fn prova_6_arrasto_move_do_aperto_a_soltura() {
    for (nome, posicao, cota, par) in arranjos() {
        // Aperto em (0,7; 0; 0,6) e soltura em (1,3; 0; 0,6): Δ (+0,6; 0; 0).
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        let cid = id_na_cena(&mut s, id);
        let antes = vertices_do_objeto(&s, id);
        let aperto = pixel_do_ponto(&mut s, id, v(0.7, 0.0, 0.6));
        let solto = pixel_do_ponto(&mut s, id, v(1.3, 0.0, 0.6));
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.fita_mover(solto.0, solto.1);
        s.soltar_com_desenho(cid, aperto, solto, Modificadores::default(), 4.0);
        assert!(
            s.status().contains("Movido 600 mm."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            segunda_andou(&antes, &vertices_do_objeto(&s, id), v(0.6, 0.0, 0.0)),
            "{nome}: o arrasto não moveu +0,6"
        );
    }
}

#[test]
fn prova_6_arrasto_curto_nao_pega_e_o_clique_seguinte_grava() {
    for (nome, posicao, cota, par) in arranjos() {
        // Apertar em (0,7; 0; 0,6) e soltar 3 px ao lado: não é arrasto, então o soltar pega a ponta e não grava.
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        let cid = id_na_cena(&mut s, id);
        let versao = s.versao_do_projeto();
        let aperto = pixel_do_ponto(&mut s, id, v(0.7, 0.0, 0.6));
        let solto = (aperto.0 + 3.0, aperto.1);
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.fita_mover(solto.0, solto.1);
        s.soltar_com_desenho(cid, aperto, solto, Modificadores::default(), 4.0);
        assert_eq!(
            s.versao_do_projeto(),
            versao,
            "{nome}: o soltar curto gravou"
        );
        assert!(
            !s.desenho_esperando_inicio(),
            "{nome}: o soltar curto não marcou a partida"
        );
        let destino = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.6));
        s.fita_mover(destino.0, destino.1);
        s.clicar_em(0, destino.0, destino.1, Modificadores::default());
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: o clique seguinte não gravou uma vez"
        );
    }
}

#[test]
fn prova_6_arrasto_com_partida_vale_so_o_soltar() {
    for (nome, posicao, cota, par) in arranjos() {
        // Partida por clique em (0,7; 0; 0,6); depois, aperto em (1,3; 0; 0,6) e soltura em (0,6; 0; 0,6): Δ (−0,1; 0; 0),
        // e não +0,6.
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        let cid = id_na_cena(&mut s, id);
        let antes = vertices_do_objeto(&s, id);
        pegar_em(&mut s, id, v(0.7, 0.0, 0.6));
        let aperto = pixel_do_ponto(&mut s, id, v(1.3, 0.0, 0.6));
        let solto = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.6));
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.fita_mover(solto.0, solto.1);
        s.soltar_com_desenho(cid, aperto, solto, Modificadores::default(), 4.0);
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            segunda_andou(&antes, &vertices_do_objeto(&s, id), v(-0.1, 0.0, 0.0)),
            "{nome}: o arrasto não usou o soltar como chegada"
        );
    }
}

#[test]
fn prova_6_arrasto_no_vazio_pega_o_que_esta_no_soltar() {
    // Sem nada escolhido, apertar no vazio não pega nada; soltar sobre a face de cima da primeira caixa pega essa face.
    // É o que a Linha faz: não é para corrigir.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        let cid = id_na_cena(&mut s, id);
        let versao = s.versao_do_projeto();
        let geometria = geometria_de(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        let aperto = (5.0, 5.0);
        let solto = pixel_do_ponto(&mut s, id, v(0.3, 0.3, 0.6));
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.fita_mover(solto.0, solto.1);
        s.soltar_com_desenho(cid, aperto, solto, Modificadores::default(), 4.0);
        assert!(
            s.mover_tem_pegada(),
            "{nome}: o soltar sobre a face não pegou"
        );
        assert!(
            s.pegos_para_mover()
                .iter()
                .any(|a| matches!(a, AlvoRef::Face(_))),
            "{nome}: o que foi pego não é a face"
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: gravou");
        assert_eq!(geometria_de(&s, id), geometria, "{nome}: a geometria mudou");
    }
}

#[test]
fn prova_6_arrasto_curto_em_mm_de_verdade_move_os_dez_centimetros() {
    // 6b do contrato: aperto em (0,7; 0; 0,6) e soltura em (0,6; 0; 0,6), mais de 4 px um do outro: Δ (−0,1; 0; 0).
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        let cid = id_na_cena(&mut s, id);
        let antes = vertices_do_objeto(&s, id);
        let aperto = pixel_do_ponto(&mut s, id, v(0.7, 0.0, 0.6));
        let solto = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.6));
        let distancia = (aperto.0 - solto.0).hypot(aperto.1 - solto.1);
        // Acima do limiar do arrasto (4 px): é arrasto. Medido nos seis arranjos: 33,8 a 39,5 px.
        assert!(
            distancia > 4.0,
            "{nome}: o aperto e a soltura estão a {distancia:.1} px, abaixo do limiar do arrasto"
        );
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.fita_mover(solto.0, solto.1);
        s.soltar_com_desenho(cid, aperto, solto, Modificadores::default(), 4.0);
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            segunda_andou(&antes, &vertices_do_objeto(&s, id), v(-0.1, 0.0, 0.0)),
            "{nome}: o Δ não foi (−0,1; 0; 0)"
        );
    }
}

// ---- Recusas e o círculo (passos 9 e 10 do contrato 2D-4) ----

const FRASE_ENCOSTA: &str =
    "Encostaria em outra parte do desenho, ou a atravessaria. Nada foi alterado.";
const FRASE_COLAPSA: &str = "Uma aresta ou uma face ficaria sem tamanho. Nada foi alterado.";
const FRASE_AVESSO: &str = "A peça ficaria do avesso. Nada foi alterado.";
const FRASE_ENTORTA: &str = "Uma face deixaria de ser plana. Mova noutra direção, ou escolha a peça inteira. Nada foi alterado.";
const FRASE_DO_FURO: &str = "Uma face com furo ou com desenho dentro deixaria de ser plana. Escolha a peça inteira ou, para afundar ou levantar um desenho, use Empurrar/Puxar. Nada foi alterado.";
const FRASE_DO_LIMITE: &str = "fora do limite de ±1000 m";

/// A caixa de `caixa_de_prova` e uma caixa solta de 600 x 300 x 300 mm em (0,3; 0,3; 0,7): a de cima encosta na de baixo
/// se a face de cima da primeira subir 100 mm (passo 9, primeira linha).
fn caixa_e_caixa_encostando() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0), 0.6, 0.6, 0.6);
    caixa_solta(&mut m, v(0.3, 0.3, 0.7), 0.6, 0.3, 0.3);
    m
}

/// Escolhe a face sob o ponto `p` (metros, no objeto) com um clique do Selecionar, e deixa o Mover pronto.
fn escolher_a_face_em(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let q = pixel_do_ponto(s, id, p);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(q.0, q.1);
    s.clicar_na_edicao_livre(q, Modificadores::default(), 1);
    assert_eq!(
        s.escolhidos_livres().len(),
        1,
        "a face em {p:?} não ficou escolhida"
    );
    s.definir_ferramenta(Ferramenta::Mover);
}

/// Digita `texto` na caixa e tecla Enter. A recusa tem de sair inteira no `status()`, sem mudar versão nem geometria, e a
/// pegada e a caixa ficam.
fn recusar(s: &mut Sessao, id: Id<ObjetoLivre>, texto: &str, frase: &str, nome: &str) {
    let versao = s.versao_do_projeto();
    let antes = geometria_de(s, id);
    for c in texto.chars() {
        s.fita_digitar(c);
    }
    s.enter_do_rodape();
    assert!(
        s.status().contains(frase),
        "{nome}: a frase não saiu inteira: {}",
        s.status()
    );
    assert_eq!(s.versao_do_projeto(), versao, "{nome}: a recusa gravou");
    assert_eq!(
        geometria_de(s, id),
        antes,
        "{nome}: a recusa mudou a geometria"
    );
    assert!(s.mover_tem_pegada(), "{nome}: a recusa soltou a pegada");
    assert_eq!(
        s.caixa_de_medidas_livre(),
        Some(texto),
        "{nome}: a recusa limpou a caixa"
    );
}

#[test]
fn passo_9_encostar_recusa_e_depois_50_grava() {
    // Topo da caixa de baixo escolhido; partida na ponta (0;0;0,6); trava Z; "100" encosta na caixa de cima. Depois,
    // a caixa vai a "50" (o cursor segue acima da partida): grava, e o volume é 0,288.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_e_caixa_encostando());
        escolher_a_face_em(&mut s, id, v(0.15, 0.15, 0.6));
        pegar_em(&mut s, id, v(0.0, 0.0, 0.6));
        assert_eq!(
            s.captura_livre().map(|c| c.tipo),
            Some(TipoCaptura::Ponta),
            "{nome}: a partida não é Ponta"
        );
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let cima = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.75));
        s.fita_mover(cima.0, cima.1);
        recusar(&mut s, id, "100", FRASE_ENCOSTA, &nome);
        s.fita_definir_texto("");
        for c in "50".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 50 mm."),
            "{nome}: 50 não gravou: {}",
            s.status()
        );
        let volume = volume_do_objeto(&s, id);
        assert!(
            (volume - 0.288).abs() < 1e-6,
            "{nome}: volume {volume} em vez de 0,288"
        );
    }
}

#[test]
fn passo_9_colapsar_e_inverter_a_peca_sao_recusados_e_o_destino_seguinte_grava() {
    // Caixa 600 x 560 x 720 com o topo escolhido; partida na ponta (0;0;0,72); trava Z; cursor acima. "-720" colapsa a
    // caixa; "-800" a deixa do avesso. Depois, "-100" (0,62 m) grava: volume 0,208320.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_o_topo(&mut s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let alto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.95));
        s.fita_mover(alto.0, alto.1);
        recusar(&mut s, id, "-720", FRASE_COLAPSA, &nome);
        s.fita_definir_texto("");
        recusar(&mut s, id, "-800", FRASE_AVESSO, &nome);
        s.fita_definir_texto("");
        for c in "-100".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: -100 não gravou: {}",
            s.status()
        );
        let volume = volume_do_objeto(&s, id);
        assert!(
            (volume - 0.208320).abs() < 1e-6,
            "{nome}: volume {volume} em vez de 0,208320"
        );
    }
}

/// Vértices, arestas, faces e arestas macias do objeto, reaberto da geometria gravada (sem reparo).
fn contagem_e_macias(s: &Sessao, id: Id<ObjetoLivre>) -> (usize, usize, usize, usize) {
    let (m, reparos) = de_geometria(&geometria_de(s, id)).unwrap();
    assert!(reparos.is_empty(), "{reparos:?}");
    let md = m.modelo();
    let macias = md.edges.values().filter(|e| e.soft).count();
    (md.vertices.len(), md.edges.len(), md.faces.len(), macias)
}

#[test]
fn passo_9_uma_ponta_so_dobra_a_face_e_a_frase_diz_quantas() {
    // Nada escolhido: a ponta (0;0;0,72) sob o cursor é a pegada. "100" com a trava Z entorta só o topo, que dobra.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        let (versao, antes) = (s.versao_do_projeto(), geometria_de(&s, id));
        pegar_em(&mut s, id, v(0.0, 0.0, 0.72));
        assert!(
            !s.pegos_para_mover().is_empty(),
            "{nome}: a ponta não foi pega"
        );
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let alto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.95));
        s.fita_mover(alto.0, alto.1);
        for c in "100".chars() {
            s.fita_digitar(c);
        }
        assert_eq!(previa_no_objeto(&s, id).len(), 3, "{nome}: a prévia");
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm (1 face dobrada)."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(s.versao_do_projeto(), versao + 1, "{nome}: a versão");
        assert_eq!(contagem_e_macias(&s, id), (8, 13, 7, 1), "{nome}");
        let volume = volume_do_objeto(&s, id);
        assert!((volume - 0.253120).abs() < 1e-6, "{nome}: volume {volume}");
        assert!(
            !s.mover_tem_pegada() && s.escolhidos_livres().is_empty(),
            "{nome}"
        );
        let depois = geometria_de(&s, id);
        s.desfazer();
        assert_eq!(geometria_de(&s, id), antes, "{nome}: o desfazer");
        s.refazer();
        assert_eq!(geometria_de(&s, id), depois, "{nome}: o refazer");
    }
}

#[test]
fn passo_9_a_aresta_da_frente_100_em_x_dobra_duas_faces() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        pegar_em(&mut s, id, v(0.2, 0.0, 0.72));
        s.alternar_trava_na_edicao(EixoMundo::X);
        let ao_lado = pixel_do_ponto(&mut s, id, v(0.4, 0.0, 0.72));
        s.fita_mover(ao_lado.0, ao_lado.1);
        for c in "100".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm (2 faces dobradas)."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(contagem_e_macias(&s, id), (8, 14, 8, 2), "{nome}");
    }
}

/// A caixa de prova com uma aleta: um triângulo em pé sobre a diagonal do topo, de (0; 0) a (0,6; 0,56), feito à mão (o
/// desenho partiria o topo). A diagonal do topo já é aresta, e por isso ele não dobra pelos cantos (0,6; 0) e (0; 0,56).
fn caixa_com_aleta() -> ModeloLivre {
    let mut m = caixa_de_prova();
    let ponta = |m: &ModeloLivre, q: DVec3| {
        let vs = &m.modelo().vertices;
        *vs.iter().find(|(_, x)| x.p.distance(q) < 1e-9).unwrap().0
    };
    let a = ponta(&m, v(0.0, 0.0, 0.72));
    let b = ponta(&m, v(0.6, 0.56, 0.72));
    m.operar(None, |r| {
        let c = r.next_id + 1;
        r.next_id += 5;
        let mut alto = r.vertices[&a].clone();
        alto.p = v(0.3, 0.28, 1.0);
        r.vertices.insert(c, alto);
        let lado = r.edges.values().next().unwrap().clone();
        for (id, a, b) in [(c + 1, a, b), (c + 2, b, c), (c + 3, c, a)] {
            let mut e = lado.clone();
            (e.a, e.b) = (a, b);
            r.edges.insert(id, e);
        }
        let mut aleta = r.faces.values().next().unwrap().clone();
        aleta.outer = vec![a, b, c];
        r.faces.insert(c + 4, aleta);
        Ok(())
    })
    .unwrap();
    m
}

#[test]
fn passo_9_a_face_que_nao_pode_dobrar_e_recusada_com_a_frase_inteira() {
    // A aleta: `Entorta`. O retângulo no topo: `EntortaComFuro`. As duas pela ponta (0,6; 0; 0,72), "100", trava Z.
    let mut com_furo = caixa_de_prova();
    let g = *com_furo.modelo().groups.keys().next().unwrap();
    let r = [
        v(0.2, 0.2, 0.72),
        v(0.4, 0.2, 0.72),
        v(0.4, 0.4, 0.72),
        v(0.2, 0.4, 0.72),
    ];
    desenho::desenhar_retangulo(&mut com_furo, Some(g), r, None).unwrap();
    for (m, frase) in [
        (caixa_com_aleta(), FRASE_ENTORTA),
        (com_furo, FRASE_DO_FURO),
    ] {
        for (nome, posicao, cota, par) in arranjos() {
            let (mut s, id) = sessao(posicao, cota, par, &m);
            pegar_em(&mut s, id, v(0.6, 0.0, 0.72));
            s.alternar_trava_na_edicao(EixoMundo::Z);
            let alto = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.95));
            s.fita_mover(alto.0, alto.1);
            recusar(&mut s, id, "100", frase, &nome);
        }
    }
}

#[test]
fn passo_9_tudo_com_distancia_fora_do_limite_e_recusada() {
    // Caixa inteira escolhida, partida na ponta (0;0;0,72), trava X, "1000000" (1000 m): a frase do limite, e nada muda.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::X);
        let frente = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
        s.fita_mover(frente.0, frente.1);
        recusar(&mut s, id, "1000000", FRASE_DO_LIMITE, &nome);
    }
}

#[test]
fn passo_10_o_meio_de_um_lado_de_circulo_pega_as_24_arestas_e_andam_100_em_x() {
    // Círculo de raio 0,15 m na origem, 24 lados. Sem escolha, o meio de um lado (no ângulo de 7,5°) pega as 24 arestas.
    // Clique, trava X, cursor 0,2 m adiante em X, "100": os 24 vértices andam +0,1 m em X.
    let mut circulo = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut circulo,
        None,
        v(0.0, 0.0, 0.0),
        DVec3::Z,
        DVec3::X,
        0.15,
        24,
        None,
    )
    .expect("círculo");
    let a = 7.5f64.to_radians();
    let meio = v(0.15 * a.cos() * a.cos(), 0.15 * a.cos() * a.sin(), 0.0);
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &circulo);
        let q = pixel_do_ponto(&mut s, id, meio);
        s.definir_ferramenta(Ferramenta::Mover);
        s.fita_mover(q.0, q.1);
        assert_eq!(
            s.pegos_para_mover().len(),
            24,
            "{nome}: o meio do lado não pegou o círculo inteiro"
        );
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(
            s.mover_tem_pegada(),
            "{nome}: o meio do lado não marcou a partida"
        );
        let antes = vertices_do_objeto(&s, id);
        s.alternar_trava_na_edicao(EixoMundo::X);
        let adiante = pixel_do_ponto(&mut s, id, meio + v(0.2, 0.0, 0.0));
        s.fita_mover(adiante.0, adiante.1);
        for c in "100".chars() {
            s.fita_digitar(c);
        }
        s.enter_do_rodape();
        assert!(
            s.status().contains("Movido 100 mm."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            deslocados(&antes, &vertices_do_objeto(&s, id), v(0.1, 0.0, 0.0)),
            "{nome}: os 24 vértices não andaram +0,1 m em X"
        );
    }
}

#[test]
fn passo_12b_o_arrasto_do_mover_mostra_a_previa_e_grava_uma_vez() {
    // Cena da prova 6: aperto em (0,7; 0; 0,6), arrasto até (1,3; 0; 0,6) passando do limiar. Antes de soltar, a prévia
    // não está vazia e o rodapé diz "Mover: 600 mm"; soltar grava uma vez, com Δ +0,6. Um arrasto de 3 px não pega nada.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        let cid = id_na_cena(&mut s, id);
        let versao = s.versao_do_projeto();
        let antes = vertices_do_objeto(&s, id);
        let aperto = pixel_do_ponto(&mut s, id, v(0.7, 0.0, 0.6));
        let ate = pixel_do_ponto(&mut s, id, v(1.3, 0.0, 0.6));
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.fita_mover(ate.0, ate.1);
        s.arrastar_puxar(ate, 4.0 * s.escala());
        assert!(
            s.mover_tem_pegada(),
            "{nome}: o arrasto não marcou a partida"
        );
        assert!(
            !s.previa_do_desenho_livre().is_empty(),
            "{nome}: a prévia do arrasto está vazia"
        );
        assert!(
            s.status().contains("Mover: 600 mm"),
            "{nome}: o rodapé do arrasto: {}",
            s.status()
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao,
            "{nome}: gravou antes de soltar"
        );
        s.soltar_com_desenho(cid, aperto, ate, Modificadores::default(), 4.0);
        assert!(
            s.status().contains("Movido 600 mm."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.versao_do_projeto(),
            versao + 1,
            "{nome}: não foi um passo"
        );
        assert!(
            segunda_andou(&antes, &vertices_do_objeto(&s, id), v(0.6, 0.0, 0.0)),
            "{nome}: o arrasto não moveu +0,6"
        );
    }
}

#[test]
fn passo_12b_arrasto_curto_de_3_px_nao_pega_nada() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
        escolher_a_segunda(&mut s, id);
        let aperto = pixel_do_ponto(&mut s, id, v(0.7, 0.0, 0.6));
        let curto = (aperto.0 + 3.0, aperto.1);
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.fita_mover(curto.0, curto.1);
        s.arrastar_puxar(curto, 4.0 * s.escala());
        assert!(
            !s.mover_tem_pegada(),
            "{nome}: o arrasto de 3 px pegou a partida"
        );
        assert!(
            s.desenho_esperando_inicio(),
            "{nome}: o arrasto de 3 px não deixou o início pendente"
        );
    }
}

/// A meta de tempo do Mover, em ms (contrato 2D-4, passo 13): o p95 de cada movimento tem de ficar abaixo.
const META_MS: f64 = 8.0;

/// 770 caixas de 300 mm em grade de 35 colunas, com passo de 600 mm: 20 020 entidades, como no passo 13.
fn caixas_de_tempo() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    for i in 0..770i64 {
        caixa_solta(
            &mut m,
            v((i % 35) as f64 * 0.6, (i / 35) as f64 * 0.6, 0.0),
            0.3,
            0.3,
            0.3,
        );
    }
    m
}

/// Escolhe as caixas de tempo da grade de `colunas` por `linhas` (a partir da caixa 0), uma janela por caixa: a janela
/// da esquerda para a direita pega o que está inteiro dentro. Com uma janela só para o retângulo, a vista em perspectiva
/// pega as caixas vizinhas (o retângulo projetado é maior que o da grade). Na escala da cena, três cliques no topo pegam
/// um vértice. Da segunda caixa em diante, Ctrl soma à escolha.
fn escolher_caixas_de_tempo(s: &mut Sessao, id: Id<ObjetoLivre>, colunas: i64, linhas: i64) {
    s.definir_ferramenta(Ferramenta::Selecionar);
    for linha in 0..linhas {
        for coluna in 0..colunas {
            let (x0, y0) = (coluna as f64 * 0.6, linha as f64 * 0.6);
            let mut minimo = (f64::MAX, f64::MAX);
            let mut maximo = (f64::MIN, f64::MIN);
            for dx in [0.0, 0.3] {
                for dy in [0.0, 0.3] {
                    for z in [0.0, 0.3] {
                        let (x, y) = pixel_do_ponto(s, id, v(x0 + dx, y0 + dy, z));
                        minimo = (minimo.0.min(x), minimo.1.min(y));
                        maximo = (maximo.0.max(x), maximo.1.max(y));
                    }
                }
            }
            let mods = Modificadores {
                ctrl: linha + coluna > 0,
                ..Modificadores::default()
            };
            s.selecionar_caixa_na_edicao(
                (minimo.0 - 1.0, minimo.1 - 1.0),
                (maximo.0 + 1.0, maximo.1 + 1.0),
                mods,
            );
        }
    }
}

/// Os 300 cursores da medida: pontos no topo das caixas de tempo, espalhados pela cena.
fn cursores_de_tempo(s: &mut Sessao, id: Id<ObjetoLivre>) -> Vec<(f64, f64)> {
    (0..300)
        .map(|i| {
            let p = v(
                ((i * 7) % 35) as f64 * 0.6 + 0.01 * (i % 30) as f64,
                ((i * 5) % 22) as f64 * 0.6 + 0.013 * (i % 20) as f64,
                0.3,
            );
            pixel_do_ponto(s, id, p)
        })
        .collect()
}

/// Mediana, p95 e máximo, em ms, de um movimento do cursor por ponto de `cursores` (com 300 pontos: índices 150, 285, 299).
fn medir_movimentos(s: &mut Sessao, cursores: &[(f64, f64)]) -> (f64, f64, f64) {
    let mut tempos: Vec<f64> = cursores
        .iter()
        .map(|q| {
            let inicio = Instant::now();
            s.fita_mover(q.0, q.1);
            inicio.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    tempos.sort_by(f64::total_cmp);
    let n = tempos.len();
    (tempos[n / 2], tempos[n * 95 / 100], tempos[n - 1])
}

fn relatar_tempo(nome: &str, medida: &str, (med, p95, max): (f64, f64, f64)) {
    println!("{nome} {medida}: mediana {med:.2} ms, p95 {p95:.2} ms, máximo {max:.2} ms");
}

/// O primeiro clique, que marca a partida e calcula a prévia (só relatado: o contrato não dá meta).
fn primeiro_clique_medido(s: &mut Sessao, id: Id<ObjetoLivre>, nome: &str, medida: &str) {
    let q = pixel_do_ponto(s, id, v(0.0, 0.0, 0.3));
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(q.0, q.1);
    let inicio = Instant::now();
    s.clicar_em(0, q.0, q.1, Modificadores::default());
    let ms = inicio.elapsed().as_secs_f64() * 1e3;
    assert!(s.mover_tem_pegada(), "{nome}: a partida não foi marcada");
    println!(
        "{nome} {medida}: {ms:.2} ms; {} linhas na prévia",
        s.previa_do_desenho_livre().len()
    );
}

#[test]
#[ignore = "medição de tempo: rode em release, com --ignored --nocapture"]
fn tempos_do_mover_com_770_caixas_desenhadas() {
    let m = caixas_de_tempo();
    println!("entidades {}", contar_entidades(m.modelo()));
    for par in [false, true] {
        let nome = if par { "paralela" } else { "perspectiva" };

        // Sem escolha e sem pegada: o movimento faz as duas consultas do que está sob o cursor.
        let (mut s, id) = sessao(Transformacao::identidade(), 0.0, par, &m);
        s.definir_ferramenta(Ferramenta::Mover);
        let cursores = cursores_de_tempo(&mut s, id);
        let t = medir_movimentos(&mut s, &cursores);
        relatar_tempo(nome, "sem escolha e sem pegada", t);
        assert!(
            t.1 <= META_MS,
            "{nome}: p95 {:.2} ms passa da meta de {META_MS} ms",
            t.1
        );

        // Pegada de uma caixa: a caixa 0 escolhida pela janela, e a partida numa ponta dela.
        let (mut s, id) = sessao(Transformacao::identidade(), 0.0, par, &m);
        escolher_caixas_de_tempo(&mut s, id, 1, 1);
        let por_caixa = s.escolhidos_livres().len();
        println!("{nome}: uma caixa escolhida pela janela = {por_caixa} alvos");
        assert!(por_caixa > 0, "{nome}: a janela não escolheu a caixa");
        s.definir_ferramenta(Ferramenta::Mover);
        pegar_em(&mut s, id, v(0.0, 0.0, 0.3));
        let cursores = cursores_de_tempo(&mut s, id);
        let t = medir_movimentos(&mut s, &cursores);
        relatar_tempo(nome, "pegada de uma caixa", t);
        assert!(
            t.1 <= META_MS,
            "{nome}: p95 {:.2} ms passa da meta de {META_MS} ms",
            t.1
        );

        // Segundo clique com pegada de uma caixa, só relatado. Na cena de 770 caixas a janela pega 29 itens que não fecham
        // uma caixa (a recusa "face sem plano" sairia), e na escala da cena 50 mm cai no raio do vértice. Por isso, a caixa
        // de prova de 600 mm, com as 18 alvos de `escolher_tudo`, e o destino de 50 mm com a trava X.
        let (mut s, id) = sessao(Transformacao::identidade(), 0.0, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        pegar_a_ponta_do_topo(&mut s, id);
        s.alternar_trava_na_edicao(EixoMundo::X);
        let destino = pixel_do_ponto(&mut s, id, v(0.05, 0.0, 0.72));
        s.fita_mover(destino.0, destino.1);
        let inicio = Instant::now();
        s.clicar_em(0, destino.0, destino.1, Modificadores::default());
        let ms = inicio.elapsed().as_secs_f64() * 1e3;
        assert!(
            s.status().contains("Movido"),
            "{nome}: o segundo clique não gravou: {}",
            s.status()
        );
        println!(
            "{nome} segundo clique, caixa de 600 mm +50 mm em X (grava): {ms:.2} ms; rodapé: {}",
            s.status()
        );

        // Pegada de 150 caixas (30 por 5): a prévia tem 12 segmentos por caixa. O primeiro clique é relatado.
        let (mut s, id) = sessao(Transformacao::identidade(), 0.0, par, &m);
        escolher_caixas_de_tempo(&mut s, id, 30, 5);
        // A janela por caixa nem sempre pega as 29 alvos de cada caixa (medido: 3 938 de 4 350). Por isso, a medida
        // usa a contagem que pegou, e só se exige que seja a maior parte das caixas.
        let pegos_150 = s.escolhidos_livres().len();
        println!(
            "{nome}: 150 caixas pedidas, {pegos_150} alvos escolhidos ({por_caixa} por caixa)"
        );
        assert!(
            pegos_150 >= 100 * por_caixa,
            "{nome}: a escolha das 150 caixas pegou só {pegos_150} alvos"
        );
        primeiro_clique_medido(
            &mut s,
            id,
            nome,
            "primeiro clique com 150 caixas escolhidas",
        );
        let cursores = cursores_de_tempo(&mut s, id);
        let t = medir_movimentos(&mut s, &cursores);
        relatar_tempo(nome, "pegada de 150 caixas", t);
        assert!(
            t.1 <= META_MS,
            "{nome}: p95 {:.2} ms passa da meta de {META_MS} ms",
            t.1
        );

        // Tudo escolhido (770 caixas, 35 por 22): só o primeiro clique, relatado.
        let (mut s, id) = sessao(Transformacao::identidade(), 0.0, par, &m);
        escolher_caixas_de_tempo(&mut s, id, 35, 22);
        let pegos_770 = s.escolhidos_livres().len();
        println!(
            "{nome}: 770 caixas pedidas, {pegos_770} alvos escolhidos ({por_caixa} por caixa)"
        );
        assert!(
            pegos_770 >= 500 * por_caixa,
            "{nome}: a escolha das 770 caixas pegou só {pegos_770} alvos"
        );
        primeiro_clique_medido(&mut s, id, nome, "primeiro clique com tudo escolhido");
    }
}

/// Aperta em (0,7; 0; 0,6) com a segunda caixa escolhida, arrasta 60 px e devolve o aperto e o lugar do cursor.
fn arrastar_a_segunda(s: &mut Sessao, id: Id<ObjetoLivre>) -> ((f64, f64), (f64, f64)) {
    let aperto = pixel_do_ponto(s, id, v(0.7, 0.0, 0.6));
    let ate = (aperto.0 + 60.0, aperto.1 + 5.0);
    s.fita_mover(aperto.0, aperto.1);
    s.desenho_apertar(aperto);
    s.arrastar_puxar(ate, 4.0 * s.escala());
    assert!(s.mover_tem_pegada(), "o arrasto não marcou a partida");
    (aperto, ate)
}

#[test]
fn esc_ou_desfazer_no_meio_do_arrasto_cancela_e_o_soltar_nao_marca_outra_partida() {
    for (nome, posicao, cota, par) in arranjos() {
        for desfazer in [false, true] {
            let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
            escolher_a_segunda(&mut s, id);
            let cid = id_na_cena(&mut s, id);
            let versao = s.versao_do_projeto();
            let (aperto, ate) = arrastar_a_segunda(&mut s, id);
            if desfazer {
                s.desfazer();
            } else {
                s.esc_na_edicao_livre();
            }
            assert!(!s.mover_tem_pegada(), "{nome}: a pegada ficou");
            // O cursor ainda anda com o botão apertado, e só depois solta.
            let fim = (ate.0 + 8.0, ate.1);
            s.arrastar_puxar(fim, 4.0 * s.escala());
            s.soltar_com_desenho(cid, aperto, fim, Modificadores::default(), 4.0);
            assert!(
                !s.mover_tem_pegada(),
                "{nome} desfazer={desfazer}: o soltar marcou outra partida"
            );
            assert!(s.previa_do_desenho_livre().is_empty(), "{nome}: prévia");
            assert_eq!(s.versao_do_projeto(), versao, "{nome}: gravou");
            // O arrasto seguinte vale como antes.
            let (aperto, ate) = arrastar_a_segunda(&mut s, id);
            s.soltar_com_desenho(cid, aperto, ate, Modificadores::default(), 4.0);
            assert_eq!(s.versao_do_projeto(), versao + 1, "{nome}: o seguinte");
        }
    }
}

#[test]
fn desfazer_e_refazer_com_a_pegada_soltam_tudo_e_a_escolha_fica() {
    let (nome, posicao, cota, par) = arranjos().swap_remove(2);
    let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
    escolher_tudo(&mut s, id);
    let antes = geometria_de(&s, id);
    let q = pegar_a_ponta_do_topo(&mut s, id);
    s.alternar_trava_na_edicao(EixoMundo::X);
    let adiante = pixel_do_ponto(&mut s, id, v(0.35, 0.0, 0.72));
    s.fita_mover(adiante.0, adiante.1);
    s.fita_definir_texto("50");
    s.enter_do_rodape();
    let movida = geometria_de(&s, id);
    assert_ne!(antes, movida, "{nome}: não moveu");
    assert_eq!(s.trava_livre(), None, "a trava solta ao gravar");
    for refazer in [false, true] {
        s.fita_mover(q.0, q.1);
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert!(s.mover_tem_pegada(), "sem pegada (refazer={refazer})");
        s.alternar_trava_na_edicao(EixoMundo::Y);
        s.fita_definir_texto("12");
        if refazer {
            s.refazer();
        } else {
            s.desfazer();
        }
        let esperada = if refazer { &movida } else { &antes };
        assert_eq!(&geometria_de(&s, id), esperada, "refazer={refazer}");
        assert!(!s.mover_tem_pegada(), "a pegada ficou (refazer={refazer})");
        assert!(s.previa_do_desenho_livre().is_empty(), "a prévia ficou");
        assert_eq!(s.trava_livre(), None, "a trava ficou");
        assert_eq!(s.caixa_de_medidas_livre(), Some(""), "a caixa ficou");
        assert_eq!(s.escolhidos_livres().len(), 18, "a escolha saiu");
        assert_eq!(s.ferramenta(), Ferramenta::Mover);
    }
}

#[test]
fn trava_antes_da_partida_vale_depois_e_o_numero_de_antes_sai() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        let antes = vertices_do_objeto(&s, id);
        s.definir_ferramenta(Ferramenta::Mover);
        s.alternar_trava_na_edicao(EixoMundo::Y);
        s.fita_definir_texto("999");
        let q = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.72));
        s.fita_mover(q.0, q.1);
        s.clicar_em(0, q.0, q.1, Modificadores::default());
        assert_eq!(s.caixa_de_medidas_livre(), Some(""), "{nome}: a caixa");
        assert_eq!(s.trava_livre(), Some(EixoMundo::Y), "{nome}: a trava");
        let q = pixel_do_ponto(&mut s, id, v(0.6, 0.3, 0.72));
        s.fita_mover(q.0, q.1);
        s.fita_definir_texto("250");
        s.enter_do_rodape();
        assert!(
            deslocados(&antes, &vertices_do_objeto(&s, id), v(0.0, 0.25, 0.0)),
            "{nome}: não andou 250 mm em Y: {}",
            s.status()
        );
    }
}

#[test]
fn so_leitura_no_meio_do_movimento_recusa_e_nao_grava() {
    let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
    escolher_tudo(&mut s, id);
    pegar_a_ponta_do_topo(&mut s, id);
    s.definir_somente_leitura(true);
    let (versao, antes) = (s.versao_do_projeto(), geometria_de(&s, id));
    let q = pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.72));
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, Modificadores::default());
    assert!(
        s.status().contains("só para leitura: nada foi alterado"),
        "{}",
        s.status()
    );
    assert_eq!(s.versao_do_projeto(), versao);
    assert_eq!(geometria_de(&s, id), antes);
}

#[test]
fn partida_e_destino_fora_do_que_esta_escolhido_movem_so_a_escolha() {
    // C3: com algo escolhido, a partida pode ser qualquer captura (o piso, outra peça): só a escolha anda.
    for (nome, posicao, cota, par) in arranjos() {
        for partida in [v(-0.4, -0.3, 0.0), v(1.0, 0.3, 0.6)] {
            let (mut s, id) = sessao(posicao, cota, par, &duas_caixas());
            escolher_a_face_em(&mut s, id, v(0.3, 0.3, 0.6));
            let escolhidos = s.escolhidos_livres();
            let q = pixel_do_ponto(&mut s, id, partida);
            s.fita_mover(q.0, q.1);
            assert!(s.pegos_para_mover().is_empty(), "{nome}: pegou do cursor");
            s.clicar_em(0, q.0, q.1, Modificadores::default());
            s.alternar_trava_na_edicao(EixoMundo::Z);
            let q = pixel_do_ponto(&mut s, id, partida + v(0.0, 0.0, 0.2));
            s.fita_mover(q.0, q.1);
            s.fita_definir_texto("100");
            s.enter_do_rodape();
            let volume = volume_do_objeto(&s, id);
            assert!(
                (volume - 0.468).abs() < 1e-6,
                "{nome} {partida:?}: {volume} {}",
                s.status()
            );
            assert_eq!(s.escolhidos_livres(), escolhidos, "{nome}: a escolha");
        }
    }
}

#[test]
fn com_a_trava_a_borda_do_que_anda_nao_prende_o_movimento_em_zero() {
    // Topo escolhido, trava Z, cursor subindo do canto de 5 em 5 mm: a borda do próprio topo, sob o cursor, projeta no
    // ponto da partida. Longe dele na tela (mais de 8 px), a distância é a do cursor no eixo, nunca zero.
    for (nome, posicao, cota, par) in arranjos() {
        for partida in [v(0.31, 0.27, 0.72), v(0.0, 0.0, 0.72), v(0.6, 0.0, 0.72)] {
            let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
            escolher_o_topo(&mut s, id);
            let q0 = pegar_em(&mut s, id, partida);
            s.alternar_trava_na_edicao(EixoMundo::Z);
            for k in 1..100 {
                let h = 0.005 * f64::from(k);
                let q = pixel_do_ponto(&mut s, id, partida + v(0.0, 0.0, h));
                if (q.0 - q0.0).hypot(q.1 - q0.1) <= 8.0 {
                    continue;
                }
                s.fita_mover(q.0, q.1);
                assert!(
                    !s.status().contains("Mover: 0 mm"),
                    "{nome}: preso em zero a {:.0} mm de {partida:?}",
                    h * 1000.0
                );
            }
        }
    }
}

#[test]
fn com_a_trava_a_linha_tambem_nao_prende_em_zero_na_borda() {
    // A mesma conta serve à Linha: da ponta do topo, trava Z, o cursor subindo. Longe da partida na tela, a captura anda
    // no eixo; a 1 px dela, continua valendo a própria ponta.
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        s.definir_ferramenta(Ferramenta::Linha);
        let partida = v(0.6, 0.0, 0.72);
        let q0 = pixel_do_ponto(&mut s, id, partida);
        s.fita_mover(q0.0, q0.1);
        s.clicar_em(0, q0.0, q0.1, Modificadores::default());
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let andou = |s: &Sessao| {
            let c = s.captura_livre().expect("captura");
            (c.ponto_objeto - partida).length()
        };
        s.fita_mover(q0.0 + 1.0, q0.1);
        assert!(andou(&s) < 1e-9, "{nome}: perto da partida, {}", andou(&s));
        for k in 1..100 {
            let h = 0.005 * f64::from(k);
            let q = pixel_do_ponto(&mut s, id, partida + v(0.0, 0.0, h));
            if (q.0 - q0.0).hypot(q.1 - q0.1) <= 8.0 {
                continue;
            }
            s.fita_mover(q.0, q.1);
            assert!(andou(&s) > 1e-3, "{nome}: preso em zero a {h} m");
        }
    }
}
