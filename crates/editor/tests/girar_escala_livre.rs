//! Girar e Escala no modo de edição (2D, parte E). Os arranjos são os do aceite: a origem sem giro, e girado 37° e 30°
//! em (1234,5; −678,9) mm, na cota 2800 mm; cada um em perspectiva e paralela. A caixa é de 600 x 560 x 720 mm, com canto
//! em (0, 0, 0) no sistema do objeto.

use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{DVec3, ModeloLivre, caixa_em_mm, de_geometria, para_geometria};
use vista3d::ReferenciaObjeto;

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

/// Escolhe tudo o que há na caixa de prova (18 alvos: 6 faces e 12 arestas) com o Selecionar.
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

/// Põe o cursor no ponto `p` (metros, no objeto) e devolve o pixel.
fn ir(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) -> (f64, f64) {
    let q = pixel_do_ponto(s, id, p);
    s.fita_mover(q.0, q.1);
    q
}

/// Um clique em `p` (metros, no objeto) com a ferramenta ativa.
fn clicar(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let q = ir(s, id, p);
    s.clicar_em(0, q.0, q.1, Modificadores::default());
}

fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

#[test]
fn o_primeiro_clique_do_girar_pega_o_escolhido_e_pede_a_direcao() {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        s.definir_ferramenta(Ferramenta::Girar);
        clicar(&mut s, id, v(0.0, 0.0, 0.0));
        assert!(s.mover_tem_pegada(), "{nome}: o centro não foi pego");
        assert_eq!(
            s.status(),
            "Clique na direção de onde o giro começa. Setas escolhem o eixo. Esc cancela. Ctrl: copiar.",
            "{nome}: o rodapé depois do centro"
        );
        ir(&mut s, id, v(0.6, 0.0, 0.0));
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            1,
            "{nome}: a linha do centro ao cursor"
        );
    }
}

#[test]
fn esc_no_arrasto_com_o_centro_ja_marcado_nao_marca_outro_ponto() {
    // F3: o aperto com a partida já marcada guarda que um arrasto está em curso. O Esc o cancela, e o soltar não começa
    // outra partida. Vale para o Mover e para o Girar.
    for f in [Ferramenta::Mover, Ferramenta::Girar] {
        for (nome, posicao, cota, par) in arranjos() {
            let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
            escolher_tudo(&mut s, id);
            s.definir_ferramenta(f);
            clicar(&mut s, id, v(0.0, 0.0, 0.0));
            assert!(
                s.mover_tem_pegada(),
                "{f:?} {nome}: a partida não foi marcada"
            );
            let (a, b) = (
                pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.0)),
                pixel_do_ponto(&mut s, id, v(0.6, 0.0, 0.72)),
            );
            s.fita_mover(a.0, a.1);
            s.desenho_apertar(a);
            s.arrastar_puxar(b, 4.0);
            s.esc_na_edicao_livre();
            let cid = id_na_cena(&mut s, id);
            s.soltar_com_desenho(cid, a, b, Modificadores::default(), 4.0);
            assert!(
                !s.mover_tem_pegada(),
                "{f:?} {nome}: o soltar marcou outra partida depois do Esc"
            );
        }
    }
}
