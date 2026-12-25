//! Girar e Escala no modo de edição (2D, parte E). Os arranjos são os do aceite: a origem sem giro, e girado 37° e 30°
//! em (1234,5; −678,9) mm, na cota 2800 mm; cada um em perspectiva e paralela. A caixa é de 600 x 560 x 720 mm, com canto
//! em (0, 0, 0) no sistema do objeto.

use std::time::Instant;

use editor::fita::EixoMundo;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, GeometriaLivre, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::guias::criar_ponto_guia;
use modelo_livre::{
    DVec3, ModeloLivre, caixa_em_mm, contar_entidades, de_geometria, desenho, para_geometria, puxar,
};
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
    // outra partida. Vale para o Mover, o Girar e a Escala.
    for f in [Ferramenta::Mover, Ferramenta::Girar, Ferramenta::Escala] {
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

/// Os 8 desvios de 1e-9 px no cursor, em volta do pixel: o clique tem de dar o mesmo resultado em todos.
const DESVIOS: [(f64, f64); 8] = [
    (1e-9, 0.0),
    (-1e-9, 0.0),
    (0.0, 1e-9),
    (0.0, -1e-9),
    (1e-9, 1e-9),
    (-1e-9, 1e-9),
    (1e-9, -1e-9),
    (-1e-9, -1e-9),
];

/// Clica em `p` (metros, no objeto) com um desvio de pixel.
fn clicar_desviado(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3, (dx, dy): (f64, f64)) {
    let q = pixel_do_ponto(s, id, p);
    let q = (q.0 + dx, q.1 + dy);
    s.fita_mover(q.0, q.1);
    s.clicar_em(0, q.0, q.1, Modificadores::default());
}

/// Põe o cursor em `p` (metros, no objeto), sem clicar.
fn cursor_em(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    ir(s, id, p);
}

fn digitar(s: &mut Sessao, texto: &str) {
    for c in texto.chars() {
        s.fita_digitar(c);
    }
}

fn geometria(s: &Sessao, id: Id<ObjetoLivre>) -> GeometriaLivre {
    s.projeto()
        .modelos_livres()
        .obter(id)
        .unwrap()
        .geometria
        .clone()
}

/// Vértices, arestas e faces do objeto.
fn contagem(s: &Sessao, id: Id<ObjetoLivre>) -> (usize, usize, usize) {
    let m = de_geometria(&geometria(s, id)).unwrap().0;
    let md = m.modelo();
    (md.vertices.len(), md.edges.len(), md.faces.len())
}

fn pontos(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<DVec3> {
    de_geometria(&geometria(s, id))
        .unwrap()
        .0
        .modelo()
        .vertices
        .values()
        .map(|v| v.p)
        .collect()
}

/// Há um vértice em `p`, a menos de `tol` metros.
fn tem_vertice(s: &Sessao, id: Id<ObjetoLivre>, p: DVec3, tol: f64) -> bool {
    pontos(s, id).iter().any(|q| (*q - p).length() <= tol)
}

/// O volume do objeto (metros cúbicos), pela soma dos tetraedros das faces.
fn volume(s: &Sessao, id: Id<ObjetoLivre>) -> f64 {
    let m = de_geometria(&geometria(s, id)).unwrap().0;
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

/// O que um giro ou uma escala gravada deixa: versão +1, nada pego, trava e caixa vazias, prévia vazia, a contagem e o
/// volume dados, e o `desfazer` devolve a geometria de antes.
fn confere_gravado(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    versao: u64,
    antes: &GeometriaLivre,
    (vertices, arestas, faces): (usize, usize, usize),
    vol: Option<f64>,
    nome: &str,
) {
    assert_eq!(
        s.versao_do_projeto(),
        versao + 1,
        "{nome}: a versão não subiu 1"
    );
    assert!(!s.mover_tem_pegada(), "{nome}: a pegada ficou");
    assert!(s.trava_livre().is_none(), "{nome}: a trava ficou");
    assert!(
        s.caixa_de_medidas_livre().is_none_or(str::is_empty),
        "{nome}: a caixa ficou"
    );
    assert!(
        s.previa_do_desenho_livre().is_empty(),
        "{nome}: a prévia ficou"
    );
    assert_eq!(
        contagem(s, id),
        (vertices, arestas, faces),
        "{nome}: a contagem"
    );
    if let Some(vol) = vol {
        assert!(
            (volume(s, id) - vol).abs() < 1e-9,
            "{nome}: o volume {}",
            volume(s, id)
        );
    }
    s.desfazer();
    assert!(
        geometria(s, id) == *antes,
        "{nome}: o desfazer não devolveu a geometria"
    );
}

/// A recusa: a frase no rodapé, a versão e a geometria iguais, a pegada de pé.
fn confere_recusa(
    s: &Sessao,
    id: Id<ObjetoLivre>,
    versao: u64,
    antes: &GeometriaLivre,
    frase: &str,
    nome: &str,
) {
    assert!(
        s.status().contains(frase),
        "{nome}: o rodapé é {:?}",
        s.status()
    );
    assert_eq!(s.versao_do_projeto(), versao, "{nome}: a versão mudou");
    assert!(geometria(s, id) == *antes, "{nome}: a geometria mudou");
    assert!(s.mover_tem_pegada(), "{nome}: a pegada caiu");
}

/// Roda `f` nos seis arranjos, cada um numa sessão nova sobre `m`.
fn nos_arranjos(m: &ModeloLivre, f: impl Fn(&mut Sessao, Id<ObjetoLivre>, &str)) {
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, m);
        f(&mut s, id, &nome);
    }
}

/// O cursor em `p` e o clique com a ferramenta `f`, com a escolha que já houver.
fn tudo_com_o_girar(s: &mut Sessao, id: Id<ObjetoLivre>) {
    escolher_tudo(s, id);
    s.definir_ferramenta(Ferramenta::Girar);
}

/// Centro e direção do giro nas duas pontas do cubo de prova, com a trava dada (se houver).
fn centro_e_direcao(s: &mut Sessao, id: Id<ObjetoLivre>, trava: Option<EixoMundo>) {
    clicar(s, id, v(0.0, 0.0, 0.0));
    if let Some(eixo) = trava {
        s.alternar_trava_na_edicao(eixo);
    }
    clicar(s, id, v(0.6, 0.0, 0.0));
}

#[test]
fn g1_girar_90_com_as_oito_pontas_exatas() {
    // Com e sem trava, e com os 8 desvios de 1e-9 px no cursor. Antes de digitar: 14 linhas e "Girar: 0°". Depois de
    // 90: os 8 vértices são exatos.
    for trava in [Some(EixoMundo::Z), None] {
        for desvio in std::iter::once((0.0, 0.0)).chain(DESVIOS) {
            nos_arranjos(&caixa_de_prova(), |s, id, nome| {
                let nome = format!("{nome} trava={trava:?} desvio={desvio:?}");
                tudo_com_o_girar(s, id);
                let versao = s.versao_do_projeto();
                let antes = geometria(s, id);
                clicar_desviado(s, id, v(0.0, 0.0, 0.0), desvio);
                if let Some(eixo) = trava {
                    s.alternar_trava_na_edicao(eixo);
                }
                clicar_desviado(s, id, v(0.6, 0.0, 0.0), desvio);
                assert!(s.status().contains("Girar: 0°"), "{nome}: {}", s.status());
                assert_eq!(s.previa_do_desenho_livre().len(), 14, "{nome}: a prévia");
                cursor_em(s, id, v(0.5, -0.3, 0.0));
                digitar(s, "90");
                s.enter_do_rodape();
                assert!(s.status().contains("Girado 90°."), "{nome}: {}", s.status());
                for x in [-0.56, 0.0] {
                    for y in [0.0, 0.6] {
                        for z in [0.0, 0.72] {
                            assert!(
                                tem_vertice(s, id, v(x, y, z), 0.0),
                                "{nome}: falta o vértice ({x}; {y}; {z})"
                            );
                        }
                    }
                }
                confere_gravado(s, id, versao, &antes, (8, 12, 6), Some(0.241920), &nome);
            });
        }
    }
}

#[test]
fn g1b_girar_menos_90_leva_o_canto_para_o_outro_lado() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        centro_e_direcao(s, id, Some(EixoMundo::Z));
        cursor_em(s, id, v(0.5, -0.3, 0.0));
        digitar(s, "-90");
        s.enter_do_rodape();
        assert!(
            s.status().contains("Girado -90°."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            tem_vertice(s, id, v(0.56, -0.6, 0.0), 0.0),
            "{nome}: sem (0,56; -0,6; 0)"
        );
    });
}

#[test]
fn g2_girar_30_e_22_5_com_a_ponta_no_lugar() {
    for (graus, texto) in [(30.0f64, "30"), (22.5, "22,5")] {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            tudo_com_o_girar(s, id);
            centro_e_direcao(s, id, Some(EixoMundo::Z));
            digitar(s, texto);
            s.enter_do_rodape();
            let a = graus.to_radians();
            let esperado = v(0.6 * a.cos(), 0.6 * a.sin(), 0.0);
            assert!(
                tem_vertice(s, id, esperado, 1e-9),
                "{nome}: a ponta não foi a ({esperado:?})"
            );
            assert!(s.status().contains("Girado"), "{nome}: {}", s.status());
        });
    }
}

#[test]
fn g4b_topo_com_desenho_dentro_girado_e_g4c_so_o_topo_dobram_os_quatro_lados() {
    // G4b: o topo da caixa dentro de uma cena com um retângulo. G4c: só o topo da caixa.
    let com_retangulo = com_retangulo();
    nos_arranjos(&com_retangulo, |s, id, nome| {
        escolher_a_face_em(s, id, v(0.4, 0.25, 0.72));
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        s.definir_ferramenta(Ferramenta::Girar);
        clicar(s, id, v(0.4, 0.25, 0.72));
        clicar(s, id, v(0.5, 0.25, 0.72));
        digitar(s, "20");
        assert_eq!(s.previa_do_desenho_livre().len(), 14, "{nome}: a prévia");
        s.enter_do_rodape();
        confere_dobras(s, "Girado 20° (4 faces dobradas).", nome);
        confere_gravado(s, id, versao, &antes, (12, 20, 11), None, nome);
    });
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        escolher_o_topo(s, id);
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        s.definir_ferramenta(Ferramenta::Girar);
        clicar(s, id, v(0.0, 0.0, 0.72));
        clicar(s, id, v(0.6, 0.0, 0.72));
        digitar(s, "20");
        assert_eq!(s.previa_do_desenho_livre().len(), 10, "{nome}: a prévia");
        s.enter_do_rodape();
        confere_dobras(s, "Girado 20° (4 faces dobradas).", nome);
        confere_gravado(s, id, versao, &antes, (8, 16, 10), Some(0.251832083), nome);
    });
}

/// A frase do que foi feito, com as faces dobradas.
fn confere_dobras(s: &Sessao, frase: &str, nome: &str) {
    assert!(s.status().contains(frase), "{nome}: {}", s.status());
}

const GIRO_ENTORTA: &str =
    "Uma face deixaria de ser plana. Gire a peça inteira. Nada foi alterado.";

/// Escolhe o topo da caixa de prova com o Selecionar (uma face).
fn escolher_o_topo(s: &mut Sessao, id: Id<ObjetoLivre>) {
    escolher_a_face_em(s, id, v(0.3, 0.28, 0.72));
}

/// Escolhe a face sob `p` (metros, no objeto) com um clique do Selecionar, e deixa o Girar pronto.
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
    s.definir_ferramenta(Ferramenta::Girar);
}

/// A caixa de prova com um retângulo de 0,1 x 0,1 m no topo, canto em (0,05; 0,2; 0,72).
fn com_retangulo() -> ModeloLivre {
    let mut m = caixa_de_prova();
    let g = *m.modelo().groups.keys().next().unwrap();
    desenho::desenhar_retangulo(
        &mut m,
        Some(g),
        [
            v(0.05, 0.2, 0.72),
            v(0.15, 0.2, 0.72),
            v(0.15, 0.3, 0.72),
            v(0.05, 0.3, 0.72),
        ],
        None,
    )
    .unwrap();
    m
}

/// Um retângulo solto de 0,4 x 0,3 m no piso (z 0), sem ser caixa.
fn retangulo_solto() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            v(0.0, 0.0, 0.0),
            v(0.4, 0.0, 0.0),
            v(0.4, 0.3, 0.0),
            v(0.0, 0.3, 0.0),
        ],
        None,
    )
    .unwrap();
    m
}

#[test]
fn g3_retangulo_solto_gira_por_cima_e_por_baixo() {
    // A normal vira para quem olha: de cima, o giro de 30° é anti-horário; de baixo, o outro sentido.
    let m = retangulo_solto();
    for elevacao in [80.0, -80.0] {
        nos_arranjos(&m, |s, id, nome| {
            s.definir_elevacao_da_camera(elevacao);
            s.definir_ferramenta(Ferramenta::Girar);
            // O retângulo é escolhido com um clique, como o Selecionar faz.
            let q = pixel_do_ponto(s, id, v(0.2, 0.1, 0.0));
            s.definir_ferramenta(Ferramenta::Selecionar);
            s.fita_mover(q.0, q.1);
            s.clicar_na_edicao_livre(q, Modificadores::default(), 1);
            s.definir_ferramenta(Ferramenta::Girar);
            clicar(s, id, v(0.0, 0.0, 0.0));
            clicar(s, id, v(0.4, 0.0, 0.0));
            digitar(s, "30");
            s.enter_do_rodape();
            let nome = format!("{nome} elevacao={elevacao}");
            let mut ys: Vec<f64> = pontos(s, id).iter().map(|p| p.y).collect();
            ys.sort_by(f64::total_cmp);
            let esperado: &[f64] = if elevacao > 0.0 {
                &[0.0, 0.2, 0.259808, 0.459808]
            } else {
                &[-0.2, 0.0, 0.059808, 0.259808]
            };
            assert_eq!(ys.len(), esperado.len(), "{nome}: os vértices {ys:?}");
            for (y, e) in ys.iter().zip(esperado) {
                assert!((y - e).abs() < 1e-6, "{nome}: y {y} em vez de {e}");
            }
        });
    }
}

#[test]
fn g4_face_do_retangulo_gira_30_com_o_cursor_e_grava() {
    let m = com_retangulo();
    nos_arranjos(&m, |s, id, nome| {
        escolher_a_face_em(s, id, v(0.1, 0.25, 0.72));
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        clicar(s, id, v(0.1, 0.25, 0.72));
        clicar(s, id, v(0.3, 0.25, 0.72));
        cursor_em(s, id, v(0.3, 0.4, 0.72));
        assert!(s.status().contains("Girar: 37°"), "{nome}: {}", s.status());
        assert_eq!(s.previa_do_desenho_livre().len(), 6, "{nome}: a prévia");
        digitar(s, "30");
        s.enter_do_rodape();
        assert!(s.status().contains("Girado 30°."), "{nome}: {}", s.status());
        confere_gravado(s, id, versao, &antes, (12, 16, 7), None, nome);
    });
}

#[test]
fn g5_clique_sem_captura_arredonda_o_angulo_ao_grau() {
    // Clique no piso a 29,6° e raio 0,9: "Girado 30°." Outro giro, a -50,3°: "Girado -50°.". Com os desvios de pixel.
    for desvio in std::iter::once((0.0, 0.0)).chain(DESVIOS) {
        for (angulo, esperado) in [(29.6f64, "Girado 30°."), (-50.3, "Girado -50°.")] {
            nos_arranjos(&caixa_de_prova(), |s, id, nome| {
                let nome = format!("{nome} a {angulo} desvio={desvio:?}");
                tudo_com_o_girar(s, id);
                let a = angulo.to_radians();
                clicar_desviado(s, id, v(0.0, 0.0, 0.0), desvio);
                s.alternar_trava_na_edicao(EixoMundo::Z);
                clicar_desviado(s, id, v(0.6, 0.0, 0.0), desvio);
                clicar_desviado(s, id, v(0.9 * a.cos(), 0.9 * a.sin(), 0.0), desvio);
                assert!(s.status().contains(esperado), "{nome}: {}", s.status());
            });
        }
    }
}

#[test]
fn g5b_ponto_guia_a_29_6_grava_a_ponta_no_angulo() {
    let mut m = retangulo_solto();
    let a = 29.6f64.to_radians();
    criar_ponto_guia(&mut m, v(0.6 * a.cos(), 0.6 * a.sin(), 0.0)).unwrap();
    for desvio in std::iter::once((0.0, 0.0)).chain(DESVIOS) {
        nos_arranjos(&m, |s, id, nome| {
            escolher_tudo_do_retangulo(s, id);
            let versao = s.versao_do_projeto();
            clicar_desviado(s, id, v(0.0, 0.0, 0.0), desvio);
            clicar_desviado(s, id, v(0.4, 0.0, 0.0), desvio);
            clicar_desviado(s, id, v(0.6 * a.cos(), 0.6 * a.sin(), 0.0), desvio);
            assert!(
                s.status().contains("Girado 29,6°."),
                "{nome}: {}",
                s.status()
            );
            assert_eq!(s.versao_do_projeto(), versao + 1, "{nome}: não gravou");
            let ponta = v(0.4 * a.cos(), 0.4 * a.sin(), 0.0);
            assert!(
                tem_vertice(s, id, ponta, 1e-9),
                "{nome}: a ponta não foi a {ponta:?}"
            );
        });
    }
}

/// Escolhe o retângulo solto (um clique do Selecionar no meio dele) e deixa o Girar pronto.
fn escolher_tudo_do_retangulo(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let q = pixel_do_ponto(s, id, v(0.2, 0.1, 0.0));
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(q.0, q.1);
    s.clicar_na_edicao_livre(q, Modificadores::default(), 1);
    s.definir_ferramenta(Ferramenta::Girar);
}

#[test]
fn g5c_trava_z_com_a_referencia_fora_do_centro_mede_no_plano_do_segundo_ponto() {
    // O raio mede no plano que passa pelo segundo ponto (z 0,72), e não no plano do centro.
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::Z);
        clicar(s, id, v(0.6, 0.0, 0.72));
        assert!(s.status().contains("Girar: 0°"), "{nome}: {}", s.status());
        let a = 29.6f64.to_radians();
        cursor_em(s, id, v(0.9 * a.cos(), 0.9 * a.sin(), 0.72));
        clicar(s, id, v(0.9 * a.cos(), 0.9 * a.sin(), 0.72));
        assert!(s.status().contains("Girado 30°."), "{nome}: {}", s.status());
    });
}

#[test]
fn g5d_o_rodape_nao_mostra_o_zero_quando_o_cursor_esta_na_borda() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::Z);
        clicar(s, id, v(0.6, 0.0, 0.0));
        cursor_em(s, id, v(0.3, 0.0, 0.72));
        assert!(!s.status().contains("Girar: 0°"), "{nome}: {}", s.status());
    });
}

#[test]
fn g6_vista_de_lado_recusa_o_clique_e_o_numero_grava() {
    let m = retangulo_solto();
    nos_arranjos(&m, |s, id, nome| {
        s.definir_elevacao_da_camera(5.0);
        escolher_tudo_do_retangulo(s, id);
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::Z);
        clicar(s, id, v(0.4, 0.0, 0.0));
        cursor_em(s, id, v(0.15, -0.1, 0.0));
        clicar(s, id, v(0.15, -0.1, 0.0));
        assert!(
            s.status().contains("Vista de lado:"),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(s.versao_do_projeto(), versao, "{nome}: o clique gravou");
        digitar(s, "30");
        s.enter_do_rodape();
        assert!(s.status().contains("Girado 30°."), "{nome}: {}", s.status());
        assert!(geometria(s, id) != antes, "{nome}: o número não girou");
    });
}

#[test]
fn g7_angulos_fora_da_faixa_e_com_unidade_sao_recusados() {
    let cx = caixa_de_prova();
    for (texto, frase) in [
        ("0", "Esse ângulo não muda nada."),
        ("360", "Esse ângulo não muda nada."),
        ("361", "Digite um ângulo entre -360 e 360."),
        ("30mm", "Digite o ângulo em graus."),
    ] {
        nos_arranjos(&cx, |s, id, nome| {
            tudo_com_o_girar(s, id);
            let versao = s.versao_do_projeto();
            let antes = geometria(s, id);
            centro_e_direcao(s, id, Some(EixoMundo::Z));
            digitar(s, texto);
            s.enter_do_rodape();
            confere_recusa(s, id, versao, &antes, frase, &format!("{nome} {texto}"));
        });
    }
}

#[test]
fn g8_o_proprio_centro_e_recusado_e_a_previa_segue() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        clicar(s, id, v(0.0, 0.0, 0.0));
        assert!(
            s.status()
                .contains("Esse ponto é o próprio centro: escolha outro."),
            "{nome}: {}",
            s.status()
        );
        assert!(s.mover_tem_pegada(), "{nome}: a pegada caiu");
        assert_eq!(s.previa_do_desenho_livre().len(), 1, "{nome}: a prévia");
    });
}

#[test]
fn g9_aresta_sem_escolha_dobra_tres_faces() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        s.definir_ferramenta(Ferramenta::Girar);
        clicar(s, id, v(0.2, 0.0, 0.72));
        clicar(s, id, v(0.6, 0.0, 0.72));
        digitar(s, "90");
        assert_eq!(s.previa_do_desenho_livre().len(), 7, "{nome}: a prévia");
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        s.enter_do_rodape();
        confere_dobras(s, "Girado 90° (3 faces dobradas).", nome);
        confere_gravado(s, id, versao, &antes, (8, 15, 9), Some(0.161280), nome);
        assert!(s.escolhidos_livres().is_empty(), "{nome}: ficou escolha");
    });
}

#[test]
fn g10_clique_no_vazio_nao_pega_nada() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        s.definir_ferramenta(Ferramenta::Girar);
        clicar(s, id, v(-0.3, 0.0, 0.0));
        assert!(
            s.status()
                .contains("Clique em cima do que quer girar, ou escolha antes com Selecionar."),
            "{nome}: {}",
            s.status()
        );
        assert!(!s.mover_tem_pegada(), "{nome}: pegou");
    });
}

#[test]
fn g11_centro_no_meio_de_uma_aresta_gira_no_plano_da_vista() {
    // [P4]: o centro numa aresta não usa a face sob o cursor; o plano é o da vista.
    for desvio in std::iter::once((0.0, 0.0)).chain(DESVIOS) {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            tudo_com_o_girar(s, id);
            clicar_desviado(s, id, v(0.3, 0.0, 0.72), desvio);
            clicar_desviado(s, id, v(0.6, 0.0, 0.72), desvio);
            digitar(s, "90");
            s.enter_do_rodape();
            assert!(s.status().contains("Girado 90°."), "{nome}: {}", s.status());
            let ps = pontos(s, id);
            let minimo = |f: fn(&DVec3) -> f64| ps.iter().map(f).fold(f64::MAX, f64::min);
            let maximo = |f: fn(&DVec3) -> f64| ps.iter().map(f).fold(f64::MIN, f64::max);
            assert!((minimo(|p| p.x) + 0.26).abs() < 1e-6, "{nome}: x mínimo");
            assert!((minimo(|p| p.y) + 0.3).abs() < 1e-6, "{nome}: y mínimo");
            assert!((maximo(|p| p.x) - 0.3).abs() < 1e-6, "{nome}: x máximo");
            assert!((maximo(|p| p.y) - 0.3).abs() < 1e-6, "{nome}: y máximo");
            assert!((maximo(|p| p.z) - 0.72).abs() < 1e-6, "{nome}: z máximo");
        });
    }
}

#[test]
fn g11b_centro_numa_ponta_com_a_aresta_vertical_passa_ao_plano_da_frente() {
    for desvio in std::iter::once((0.0, 0.0)).chain(DESVIOS) {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            tudo_com_o_girar(s, id);
            clicar_desviado(s, id, v(0.0, 0.0, 0.0), desvio);
            clicar_desviado(s, id, v(0.0, 0.0, 0.72), desvio);
            digitar(s, "90");
            s.enter_do_rodape();
            assert!(s.status().contains("Girado 90°."), "{nome}: {}", s.status());
            let ps = pontos(s, id);
            let minimo = |f: fn(&DVec3) -> f64| ps.iter().map(f).fold(f64::MAX, f64::min);
            let maximo = |f: fn(&DVec3) -> f64| ps.iter().map(f).fold(f64::MIN, f64::max);
            assert!((minimo(|p| p.x) + 0.72).abs() < 1e-6, "{nome}: x mínimo");
            assert!(maximo(|p| p.x).abs() < 1e-6, "{nome}: x máximo");
            assert!(minimo(|p| p.y).abs() < 1e-6, "{nome}: y mínimo");
            assert!((maximo(|p| p.y) - 0.56).abs() < 1e-6, "{nome}: y máximo");
            assert!(minimo(|p| p.z).abs() < 1e-6, "{nome}: z mínimo");
            assert!((maximo(|p| p.z) - 0.6).abs() < 1e-6, "{nome}: z máximo");
        });
    }
}

// ------------------------------------------------------------------------------------------------ Escala (2D-6b)

/// Escolhe tudo o que há na caixa de prova e deixa a Escala pronta.
fn tudo_com_a_escala(s: &mut Sessao, id: Id<ObjetoLivre>) {
    escolher_tudo(s, id);
    s.definir_ferramenta(Ferramenta::Escala);
}

/// Ponto fixo `f` e referência `r` (metros, no objeto); a trava, se há, entra depois do primeiro clique.
fn fixo_e_referencia(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    f: DVec3,
    r: DVec3,
    trava: Option<EixoMundo>,
) {
    clicar(s, id, f);
    if let Some(eixo) = trava {
        s.alternar_trava_na_edicao(eixo);
    }
    clicar(s, id, r);
}

/// Escolhe a face (ou o que há) sob `p` e deixa a Escala pronta.
fn escolher_a_face_para_escalar(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    escolher_a_face_em(s, id, p);
    s.definir_ferramenta(Ferramenta::Escala);
}

const ESCALA_ENTORTA: &str =
    "Uma face deixaria de ser plana. Escolha a peça inteira. Nada foi alterado.";
const ESCALA_NAO_MEDE: &str =
    "Nesta vista o cursor não mede: digite o fator ou a medida, ou gire a vista.";

#[test]
fn e7_escala_uniforme_com_fatores_e_medidas() {
    // F (0;0;0) e R (0,6;0;0), as duas pontas. Cada número dá o volume da tabela (a caixa tem 0,24192 m³).
    let casos: [(&str, f64, &str); 6] = [
        ("2", 1.935360, "Escala de 2 aplicada."),
        ("0,5", 0.030240, "Escala de 0,5 aplicada."),
        ("300mm", 0.030240, "Escala de 0,5 aplicada."),
        ("30cm", 0.030240, "Escala de 0,5 aplicada."),
        ("-1", 0.241920, "Escala de -1 aplicada."),
        (
            "1,2345",
            0.24192 * 1.2345f64.powi(3),
            "Escala de 1,235 aplicada.",
        ),
    ];
    for (digitado, vol, feito) in casos {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            tudo_com_a_escala(s, id);
            fixo_e_referencia(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
            let versao = s.versao_do_projeto();
            let antes = geometria(s, id);
            digitar(s, digitado);
            assert_eq!(
                s.previa_do_desenho_livre().len(),
                13,
                "{nome} {digitado}: a prévia"
            );
            s.enter_do_rodape();
            assert!(
                s.status().contains(feito),
                "{nome} {digitado}: {}",
                s.status()
            );
            confere_gravado(
                s,
                id,
                versao,
                &antes,
                (8, 12, 6),
                Some(vol),
                &format!("{nome} {digitado}"),
            );
        });
    }
}

#[test]
fn e7b_recusas_do_fator_e_da_medida() {
    let casos = [
        ("1", "O tamanho não mudou."),
        ("600mm", "O tamanho não mudou."),
        ("0", "Esse fator não serve."),
        ("10000000", "Esse fator não serve."),
        ("-300mm", "A medida precisa ser maior que zero."),
        ("2x", "Medida não entendida."),
        ("1.200", "Medida ambígua"),
    ];
    for (digitado, frase) in casos {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            tudo_com_a_escala(s, id);
            fixo_e_referencia(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
            let versao = s.versao_do_projeto();
            let antes = geometria(s, id);
            digitar(s, digitado);
            s.enter_do_rodape();
            confere_recusa(s, id, versao, &antes, frase, &format!("{nome} {digitado}"));
        });
    }
}

#[test]
fn e7c_clique_no_piso_arredonda_o_fator_a_3_casas() {
    // [P1] O clique no piso não tem captura exata: 0,9 m dá 1,5; 0,91234 m dá 1,521 (3 casas) e a medida sai de 1,521.
    for (x, frase, k) in [
        (0.9f64, "Escala: 1,5 (900 mm)", 1.5f64),
        (0.91234f64, "Escala: 1,521 (912,6 mm)", 1.521f64),
    ] {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            tudo_com_a_escala(s, id);
            fixo_e_referencia(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
            let versao = s.versao_do_projeto();
            let antes = geometria(s, id);
            cursor_em(s, id, v(x, 0.0, 0.0));
            assert!(s.status().contains(frase), "{nome} {x}: {}", s.status());
            clicar(s, id, v(x, 0.0, 0.0));
            confere_gravado(
                s,
                id,
                versao,
                &antes,
                (8, 12, 6),
                Some(0.24192 * k.powi(3)),
                &format!("{nome} {x}"),
            );
        });
    }
}

#[test]
fn e7d_ponto_guia_nao_arredonda_o_fator() {
    // O ponto-guia em (0,9123;0;0) é captura exata: a medida sai de 912,3 mm, e a ponta vai exatamente até ele.
    let mut m = caixa_de_prova();
    criar_ponto_guia(&mut m, v(0.9123, 0.0, 0.0)).unwrap();
    nos_arranjos(&m, |s, id, nome| {
        tudo_com_a_escala(s, id);
        fixo_e_referencia(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        cursor_em(s, id, v(0.9123, 0.0, 0.0));
        assert!(
            s.status().contains("Escala: 1,521 (912,3 mm)"),
            "{nome}: {}",
            s.status()
        );
        clicar(s, id, v(0.9123, 0.0, 0.0));
        assert!(
            tem_vertice(s, id, v(0.9123, 0.0, 0.0), 1e-9),
            "{nome}: a ponta não foi a 0,9123 m"
        );
        confere_gravado(
            s,
            id,
            versao,
            &antes,
            (8, 12, 6),
            Some(0.24192 * 1.5205f64.powi(3)),
            nome,
        );
    });
}

#[test]
fn e8_trava_z_mede_a_altura_da_referencia() {
    // F na base (0;0;0) e R no topo (0;0;0,72), com a trava Z: 900mm dá 1,25 em z; 2 dobra a altura; -1 espelha em z.
    for (digitado, vol) in [("900mm", 0.302400), ("2", 0.483840), ("-1", 0.241920)] {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            tudo_com_a_escala(s, id);
            fixo_e_referencia(
                s,
                id,
                v(0.0, 0.0, 0.0),
                v(0.0, 0.0, 0.72),
                Some(EixoMundo::Z),
            );
            let versao = s.versao_do_projeto();
            let antes = geometria(s, id);
            digitar(s, digitado);
            assert_eq!(
                s.previa_do_desenho_livre().len(),
                13,
                "{nome} {digitado}: a prévia"
            );
            s.enter_do_rodape();
            confere_gravado(
                s,
                id,
                versao,
                &antes,
                (8, 12, 6),
                Some(vol),
                &format!("{nome} {digitado}"),
            );
        });
    }
    // E8: o clique em (0;0;0,9) mede 1,25 e grava 0,302400.
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        fixo_e_referencia(
            s,
            id,
            v(0.0, 0.0, 0.0),
            v(0.0, 0.0, 0.72),
            Some(EixoMundo::Z),
        );
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        cursor_em(s, id, v(0.0, 0.0, 0.9));
        assert!(
            s.status().contains("Escala: 1,25 (900 mm)"),
            "{nome}: {}",
            s.status()
        );
        clicar(s, id, v(0.0, 0.0, 0.9));
        confere_gravado(s, id, versao, &antes, (8, 12, 6), Some(0.302400), nome);
    });
}

#[test]
fn e8b_referencia_fora_do_eixo_mede_no_eixo_com_a_trava() {
    // [P5] R em (0,6;0;0,72), com a trava Z: a medida é a de z (720 mm), e não a distância até F.
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        fixo_e_referencia(
            s,
            id,
            v(0.0, 0.0, 0.0),
            v(0.6, 0.0, 0.72),
            Some(EixoMundo::Z),
        );
        assert!(
            s.status().contains("Escala: 1 (720 mm)"),
            "{nome}: {}",
            s.status()
        );
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        digitar(s, "900mm");
        cursor_em(s, id, v(0.6, 0.0, 0.9));
        s.enter_do_rodape();
        confere_gravado(s, id, versao, &antes, (8, 12, 6), Some(0.302400), nome);
    });
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        fixo_e_referencia(
            s,
            id,
            v(0.0, 0.0, 0.0),
            v(0.6, 0.0, 0.72),
            Some(EixoMundo::Z),
        );
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        clicar(s, id, v(0.6, 0.0, 0.9));
        confere_gravado(s, id, versao, &antes, (8, 12, 6), Some(0.302400), nome);
    });
}

#[test]
fn e8f_o_cursor_na_borda_da_propria_peca_nao_prende_o_fator() {
    // Com a trava Z, a borda de cima (z 0,72) daria fator 1, e a de baixo (z 0) daria 0, com o cursor longe da
    // referência e do ponto fixo: a captura não diz aonde ir, e vale o raio do cursor.
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        for (cursor, preso) in [
            (v(0.3, 0.0, 0.72), "Escala: 1 ("),
            (v(0.3, 0.0, 0.0), "Escala: 0 ("),
        ] {
            tudo_com_a_escala(s, id);
            fixo_e_referencia(
                s,
                id,
                v(0.0, 0.0, 0.0),
                v(0.0, 0.0, 0.72),
                Some(EixoMundo::Z),
            );
            cursor_em(s, id, cursor);
            assert!(s.status().contains("Escala: "), "{nome}: {}", s.status());
            assert!(!s.status().contains(preso), "{nome}: {}", s.status());
        }
    });
}

#[test]
fn e8c_fixo_no_topo_e_referencia_embaixo_grava_por_baixo() {
    // Medida final não espelha: F no topo (0;0;0,72), R na base; 900mm leva a base a z −0,18.
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        fixo_e_referencia(
            s,
            id,
            v(0.0, 0.0, 0.72),
            v(0.0, 0.0, 0.0),
            Some(EixoMundo::Z),
        );
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        digitar(s, "900mm");
        s.enter_do_rodape();
        assert!(
            s.status().contains("Escala de 1,25 aplicada."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            tem_vertice(s, id, v(0.0, 0.0, -0.18), 1e-9),
            "{nome}: não há vértice em z −0,18"
        );
        confere_gravado(s, id, versao, &antes, (8, 12, 6), Some(0.302400), nome);
    });
}

#[test]
fn e8d_espelhar_so_o_topo_e_recusado() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        escolher_a_face_para_escalar(s, id, v(0.3, 0.28, 0.72));
        fixo_e_referencia(
            s,
            id,
            v(0.0, 0.0, 0.72),
            v(0.6, 0.0, 0.72),
            Some(EixoMundo::X),
        );
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        digitar(s, "-1");
        assert_eq!(s.previa_do_desenho_livre().len(), 9, "{nome}: a prévia");
        s.enter_do_rodape();
        confere_recusa(
            s,
            id,
            versao,
            &antes,
            "Não dá para espelhar só uma parte: escolha a peça inteira.",
            nome,
        );
    });
}

#[test]
fn e8e_topo_escalado_pelo_ponto_guia_vira_tronco_plano() {
    // O topo (clicado em 0,2; 0,2; 0,72), F no ponto-guia do centro, R numa ponta. 0,5 dá o tronco de volume 0,14112.
    let mut m = caixa_de_prova();
    criar_ponto_guia(&mut m, v(0.3, 0.28, 0.72)).unwrap();
    nos_arranjos(&m, |s, id, nome| {
        escolher_a_face_para_escalar(s, id, v(0.2, 0.2, 0.72));
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        clicar(s, id, v(0.3, 0.28, 0.72));
        clicar(s, id, v(0.6, 0.0, 0.72));
        digitar(s, "0,5");
        assert!(
            s.status().contains("Escala: 0,5 (205,2 mm)"),
            "{nome}: {}",
            s.status()
        );
        s.enter_do_rodape();
        confere_gravado(s, id, versao, &antes, (8, 12, 6), Some(0.141120), nome);
    });
}

#[test]
fn e9_aresta_sem_escolha_dobra_duas_faces() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        s.definir_ferramenta(Ferramenta::Escala);
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        fixo_e_referencia(
            s,
            id,
            v(0.2, 0.0, 0.72),
            v(0.6, 0.0, 0.72),
            Some(EixoMundo::X),
        );
        digitar(s, "2");
        assert_eq!(s.previa_do_desenho_livre().len(), 6, "{nome}: a prévia");
        s.enter_do_rodape();
        confere_dobras(s, "Escala de 2 aplicada (2 faces dobradas).", nome);
        confere_gravado(s, id, versao, &antes, (8, 14, 8), Some(0.322560), nome);
    });
}

#[test]
fn e10_referencia_no_eixo_da_trava_e_recusada_e_a_previa_segue() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::X);
        clicar(s, id, v(0.0, 0.0, 0.72));
        assert!(
            s.status().contains(
                "Nesse eixo a referência está na mesma posição do ponto fixo: escolha outra ou solte a trava."
            ),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.previa_do_desenho_livre().len(),
            1,
            "{nome}: a prévia segue com 1 linha"
        );
    });
}

#[test]
fn e11_referencia_no_proprio_fixo_e_recusada() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        clicar(s, id, v(0.0, 0.0, 0.0));
        assert!(
            s.status()
                .contains("A referência é o próprio ponto fixo: escolha outro."),
            "{nome}: {}",
            s.status()
        );
    });
}

#[test]
fn e12_vista_de_quase_cima_recusa_o_clique_e_o_numero_grava() {
    // Só nos arranjos paralelos: com a câmera quase de cima, o raio não mede a altura, e o número grava.
    for (nome, posicao, cota, par) in arranjos() {
        if !par {
            continue;
        }
        let (mut s, id) = sessao(posicao, cota, par, &caixa_de_prova());
        tudo_com_a_escala(&mut s, id);
        fixo_e_referencia(
            &mut s,
            id,
            v(0.0, 0.0, 0.0),
            v(0.0, 0.0, 0.72),
            Some(EixoMundo::Z),
        );
        s.definir_elevacao_da_camera(89.0);
        let versao = s.versao_do_projeto();
        let antes = geometria(&s, id);
        cursor_em(&mut s, id, v(0.3, -0.2, 0.72));
        clicar(&mut s, id, v(0.3, -0.2, 0.72));
        assert!(
            s.status().contains(ESCALA_NAO_MEDE),
            "{nome}: {}",
            s.status()
        );
        confere_recusa(&s, id, versao, &antes, ESCALA_NAO_MEDE, &nome);
        digitar(&mut s, "2");
        s.enter_do_rodape();
        confere_gravado(
            &mut s,
            id,
            versao,
            &antes,
            (8, 12, 6),
            Some(0.483840),
            &nome,
        );
    }
}

#[test]
fn e13_circulo_escalado_fica_com_as_vinte_e_quatro_arestas_em_curva() {
    // Um círculo de 24 lados, raio 0,15 m. O meio de um lado (a 7,5°) pega o círculo inteiro; R na ponta de −X.
    let mut m = ModeloLivre::novo();
    desenho::desenhar_circulo(
        &mut m,
        None,
        v(0.0, 0.0, 0.0),
        DVec3::Z,
        DVec3::X,
        0.15,
        24,
        None,
    )
    .unwrap();
    for (nome, posicao, cota, par) in arranjos() {
        let (mut s, id) = sessao(posicao, cota, par, &m);
        s.definir_ferramenta(Ferramenta::Escala);
        let a = 7.5f64.to_radians();
        let meio = v(0.15 * a.cos() * a.cos(), 0.15 * a.cos() * a.sin(), 0.0);
        clicar(&mut s, id, meio);
        clicar(&mut s, id, v(-0.15, 0.0, 0.0));
        digitar(&mut s, "2");
        assert_eq!(s.previa_do_desenho_livre().len(), 25, "{nome}: a prévia");
        s.enter_do_rodape();
        assert_eq!(contagem(&s, id), (24, 24, 1), "{nome}: a contagem");
        let mesh = de_geometria(&geometria(&s, id)).unwrap().0;
        let mut por_curva = std::collections::BTreeMap::new();
        for e in mesh.modelo().edges.values() {
            *por_curva.entry(e.curve).or_insert(0usize) += 1;
        }
        assert_eq!(
            por_curva.values().copied().collect::<Vec<_>>(),
            vec![24],
            "{nome}: as arestas não são uma curva de 24"
        );
    }
}

// ------------------------------------------------------------------------ Provas comuns (passo 8, 2D-6b)

/// As pontas da prévia, em metros do objeto.
fn pontas_da_previa(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<DVec3> {
    let t = vista3d::cena::posicao_do_modelo_livre(
        s.projeto(),
        s.projeto().modelos_livres().obter(id).unwrap(),
    );
    s.previa_do_desenho_livre()
        .iter()
        .flat_map(|l| [l.a, l.b])
        .map(|p| editor::inferencia::ponto_objeto_de_mundo(&t, p))
        .collect()
}

/// Há uma ponta da prévia a menos de 1e-6 m de `p` (metros, no objeto).
fn ponta_na_previa(s: &Sessao, id: Id<ObjetoLivre>, p: DVec3) -> bool {
    pontas_da_previa(s, id)
        .iter()
        .any(|q| (*q - p).length() < 1e-6)
}

/// Os dois arrastos: aperta em `a` (metros), arrasta até `b` e devolve os pixels.
fn apertar_e_arrastar(
    s: &mut Sessao,
    id: Id<ObjetoLivre>,
    a: DVec3,
    b: DVec3,
) -> ((f64, f64), (f64, f64)) {
    let (pa, pb) = (pixel_do_ponto(s, id, a), pixel_do_ponto(s, id, b));
    s.fita_mover(pa.0, pa.1);
    s.desenho_apertar(pa);
    s.arrastar_puxar(pb, 4.0);
    (pa, pb)
}

#[test]
fn f1_arrasto_marca_o_segundo_ponto_e_nao_grava() {
    // Antes de soltar: a partida marcada e 1 linha. Soltar marca o segundo ponto e não grava.
    for f in [Ferramenta::Girar, Ferramenta::Escala] {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            escolher_tudo(s, id);
            s.definir_ferramenta(f);
            let versao = s.versao_do_projeto();
            let (pa, pb) = apertar_e_arrastar(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0));
            assert!(
                s.mover_tem_pegada(),
                "{f:?} {nome}: sem partida antes de soltar"
            );
            assert_eq!(
                s.previa_do_desenho_livre().len(),
                1,
                "{f:?} {nome}: 1 linha antes de soltar"
            );
            let cid = id_na_cena(s, id);
            s.soltar_com_desenho(cid, pa, pb, Modificadores::default(), 4.0);
            assert_eq!(
                s.versao_do_projeto(),
                versao,
                "{f:?} {nome}: o soltar gravou"
            );
            assert!(
                s.mover_tem_pegada(),
                "{f:?} {nome}: o soltar não marcou o segundo ponto"
            );
            if f == Ferramenta::Girar {
                assert_eq!(
                    s.previa_do_desenho_livre().len(),
                    14,
                    "{nome}: a prévia do Girar"
                );
                assert!(s.status().contains("Girar: 0°"), "{nome}: {}", s.status());
            } else {
                assert_eq!(
                    s.previa_do_desenho_livre().len(),
                    13,
                    "{nome}: a prévia da Escala"
                );
                assert!(
                    s.status().contains("Escala: 1 (600 mm)"),
                    "{nome}: {}",
                    s.status()
                );
            }
        });
    }
}

#[test]
fn f2_esc_ou_desfazer_no_arrasto_antes_de_soltar_nao_marca_nada() {
    for f in [Ferramenta::Girar, Ferramenta::Escala] {
        for cancelar_com_esc in [true, false] {
            nos_arranjos(&caixa_de_prova(), |s, id, nome| {
                escolher_tudo(s, id);
                s.definir_ferramenta(f);
                let versao = s.versao_do_projeto();
                let (pa, pb) = apertar_e_arrastar(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0));
                if cancelar_com_esc {
                    s.esc_na_edicao_livre();
                } else {
                    s.desfazer();
                }
                let cid = id_na_cena(s, id);
                s.soltar_com_desenho(cid, pa, pb, Modificadores::default(), 4.0);
                assert!(
                    !s.mover_tem_pegada(),
                    "{f:?} {nome} esc={cancelar_com_esc}: o soltar marcou"
                );
                assert_eq!(
                    s.versao_do_projeto(),
                    versao,
                    "{f:?} {nome} esc={cancelar_com_esc}: a versão mudou"
                );
            });
        }
    }
}

#[test]
fn f4_esc_em_camadas_do_girar() {
    // Girar com os dois pontos, a trava Z e "5" na caixa: seis Esc tiram, nesta ordem, a trava, a caixa, a pegada,
    // a ferramenta (que volta a Selecionar), a escolha e, por fim, o modo.
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        clicar(s, id, v(0.6, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::Z);
        digitar(s, "5");
        s.esc_na_edicao_livre();
        assert!(s.trava_livre().is_none(), "{nome}: a trava ficou no 1º Esc");
        assert!(
            s.caixa_de_medidas_livre().is_some_and(|t| !t.is_empty()),
            "{nome}: a caixa saiu cedo"
        );
        s.esc_na_edicao_livre();
        assert!(
            s.caixa_de_medidas_livre().is_none_or(str::is_empty),
            "{nome}: a caixa ficou no 2º Esc"
        );
        assert!(s.mover_tem_pegada(), "{nome}: a pegada saiu cedo");
        s.esc_na_edicao_livre();
        assert!(!s.mover_tem_pegada(), "{nome}: a pegada ficou no 3º Esc");
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Girar,
            "{nome}: a ferramenta saiu cedo"
        );
        s.esc_na_edicao_livre();
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Selecionar,
            "{nome}: a ferramenta ficou no 4º Esc"
        );
        assert!(
            !s.escolhidos_livres().is_empty(),
            "{nome}: a escolha saiu cedo"
        );
        s.esc_na_edicao_livre();
        assert!(
            s.escolhidos_livres().is_empty(),
            "{nome}: a escolha ficou no 5º Esc"
        );
        assert!(s.editando_livre().is_some(), "{nome}: o modo saiu cedo");
        s.esc_na_edicao_livre();
        assert!(
            s.editando_livre().is_none(),
            "{nome}: o modo ficou no 6º Esc"
        );
    });
}

#[test]
fn f5_trocar_a_trava_depois_da_direcao_e_o_numero_grava_mesmo_assim() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        clicar(s, id, v(0.6, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::X);
        assert!(
            s.status()
                .contains("Esse ponto é o próprio centro: escolha outro."),
            "{nome}: {}",
            s.status()
        );
        let versao = s.versao_do_projeto();
        digitar(s, "90");
        s.enter_do_rodape();
        assert!(s.status().contains("Girado 90°."), "{nome}: {}", s.status());
        assert_eq!(s.versao_do_projeto(), versao + 1, "{nome}: não gravou");
    });
}

#[test]
fn f6_enter_com_a_caixa_vazia_vale_como_clique() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        s.enter_do_rodape();
        assert!(
            s.status()
                .contains("Clique no centro e na direção antes de digitar o ângulo."),
            "{nome}: {}",
            s.status()
        );
        clicar(s, id, v(0.0, 0.0, 0.0));
        cursor_em(s, id, v(0.6, 0.0, 0.0));
        s.enter_do_rodape();
        assert!(s.status().contains("Girar: 0°"), "{nome}: {}", s.status());
        let r = std::f64::consts::FRAC_1_SQRT_2;
        cursor_em(s, id, v(r, r, 0.0));
        s.enter_do_rodape();
        assert!(s.status().contains("Girado 45°."), "{nome}: {}", s.status());
    });
}

#[test]
fn f7_copia_girada_com_o_ctrl() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        escolher_tudo(s, id);
        s.definir_ferramenta(Ferramenta::Girar);
        s.alternar_copia_livre();
        clicar(s, id, v(-0.4, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::Z);
        clicar(s, id, v(0.0, 0.0, 0.0));
        digitar(s, "90");
        assert!(s.status().contains("Copiar: 90°"), "{nome}: {}", s.status());
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        s.enter_do_rodape();
        assert!(
            s.status().contains("Copiado com giro de 90°."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.escolhidos_livres().len(),
            6,
            "{nome}: a escolha não são as 6 faces da cópia"
        );
        assert!(!s.copia_ligada(), "{nome}: a cópia ficou ligada");
        let grupos = de_geometria(&geometria(s, id))
            .unwrap()
            .0
            .modelo()
            .groups
            .len();
        assert_eq!(grupos, 2, "{nome}: os grupos");
        confere_gravado(s, id, versao, &antes, (16, 24, 12), Some(0.483840), nome);
    });
}

#[test]
fn f8_copia_escalada_com_o_ctrl() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        escolher_tudo(s, id);
        s.definir_ferramenta(Ferramenta::Escala);
        s.alternar_copia_livre();
        clicar(s, id, v(-0.4, 0.0, 0.0));
        clicar(s, id, v(0.0, 0.0, 0.0));
        digitar(s, "3");
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        s.enter_do_rodape();
        assert!(
            s.status().contains("Copiado com escala de 3."),
            "{nome}: {}",
            s.status()
        );
        assert!(!s.copia_ligada(), "{nome}: a cópia ficou ligada");
        confere_gravado(s, id, versao, &antes, (16, 24, 12), Some(6.773760), nome);
    });
}

#[test]
fn f9_copia_do_retangulo_no_topo_nasce_no_grupo_da_caixa() {
    nos_arranjos(&com_retangulo(), |s, id, nome| {
        escolher_a_face_em(s, id, v(0.1, 0.25, 0.72));
        s.alternar_copia_livre();
        clicar(s, id, v(0.31, 0.27, 0.72));
        clicar(s, id, v(0.5, 0.27, 0.72));
        digitar(s, "90");
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        s.enter_do_rodape();
        assert!(
            s.status().contains("Copiado com giro de 90°."),
            "{nome}: {}",
            s.status()
        );
        assert_eq!(
            s.escolhidos_livres().len(),
            1,
            "{nome}: a escolha não é 1 face"
        );
        let grupos = de_geometria(&geometria(s, id))
            .unwrap()
            .0
            .modelo()
            .groups
            .len();
        assert_eq!(grupos, 1, "{nome}: a cópia saiu de grupo");
        confere_gravado(s, id, versao, &antes, (16, 20, 8), None, nome);
    });
}

#[test]
fn f10_ctrl_no_meio_do_girar_liga_a_copia_e_a_previa_muda() {
    nos_arranjos(&com_retangulo(), |s, id, nome| {
        escolher_a_face_em(s, id, v(0.4, 0.25, 0.72));
        clicar(s, id, v(0.4, 0.25, 0.72));
        clicar(s, id, v(0.5, 0.25, 0.72));
        digitar(s, "90");
        assert_eq!(s.previa_do_desenho_livre().len(), 14, "{nome}: desligada");
        s.alternar_copia_livre();
        assert_eq!(s.previa_do_desenho_livre().len(), 10, "{nome}: ligada");
        assert!(s.status().contains("Copiar: 90°"), "{nome}: {}", s.status());
    });
}

#[test]
fn f11_copia_sem_mudanca_e_recusada_com_a_frase_propria() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        s.alternar_copia_livre();
        clicar(s, id, v(0.0, 0.0, 0.0));
        clicar(s, id, v(0.6, 0.0, 0.0));
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        digitar(s, "0");
        s.enter_do_rodape();
        confere_recusa(
            s,
            id,
            versao,
            &antes,
            "A cópia ficaria em cima do original.",
            nome,
        );
    });
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        s.alternar_copia_livre();
        fixo_e_referencia(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        digitar(s, "1");
        s.enter_do_rodape();
        confere_recusa(
            s,
            id,
            versao,
            &antes,
            "A cópia ficaria em cima do original.",
            nome,
        );
    });
}

#[test]
fn f12_fora_do_modo_e_so_leitura() {
    let mut s = Sessao::nova();
    s.definir_ferramenta(Ferramenta::Girar);
    assert!(
        s.status()
            .contains("Entre num modelo livre (duplo clique) para girar."),
        "{}",
        s.status()
    );
    s.definir_ferramenta(Ferramenta::Escala);
    assert!(
        s.status()
            .contains("Entre num modelo livre (duplo clique) para escalar."),
        "{}",
        s.status()
    );
    for (ferramenta, verbo) in [
        (Ferramenta::Girar, "girar"),
        (Ferramenta::Escala, "escalar"),
    ] {
        let (mut s, _id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
        s.definir_somente_leitura(true);
        s.definir_ferramenta(ferramenta);
        assert_ne!(s.ferramenta(), ferramenta, "só leitura trocou a ferramenta");
        assert!(
            s.status().contains(&format!(
                "O projeto está aberto só para leitura: não dá para {verbo}."
            )),
            "só leitura: {}",
            s.status()
        );
    }
    // Só leitura ligada no meio do giro e da escala: o número não grava.
    let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
    tudo_com_o_girar(&mut s, id);
    clicar(&mut s, id, v(0.0, 0.0, 0.0));
    clicar(&mut s, id, v(0.6, 0.0, 0.0));
    s.definir_somente_leitura(true);
    digitar(&mut s, "90");
    s.enter_do_rodape();
    assert!(
        s.status()
            .contains("O projeto está aberto só para leitura: nada foi alterado."),
        "girar: {}",
        s.status()
    );
    let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
    tudo_com_a_escala(&mut s, id);
    fixo_e_referencia(&mut s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
    s.definir_somente_leitura(true);
    digitar(&mut s, "2");
    s.enter_do_rodape();
    assert!(
        s.status()
            .contains("O projeto está aberto só para leitura: nada foi alterado."),
        "escala: {}",
        s.status()
    );
}

#[test]
fn f13_o_modulo_nao_abre_o_modelo() {
    // Regra de `alternar_copia_livre`: nenhuma função do módulo abre o modelo por movimento.
    let fonte = include_str!("../src/sessao/girar_escala_livre.rs");
    for proibido in [
        "copiar(",
        "transformar(",
        "de_geometria",
        "modelo_da_edicao",
        "modelo_livre_do_projeto",
    ] {
        assert!(!fonte.contains(proibido), "o módulo contém {proibido}");
    }
}

#[test]
fn f14_a_previa_segue_o_numero_e_volta_ao_cursor() {
    // Girar, como a G1: com 90, a prévia tem as pontas do giro; ao apagar e digitar 361, a peça volta a seguir o cursor.
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        s.alternar_trava_na_edicao(EixoMundo::Z);
        clicar(s, id, v(0.6, 0.0, 0.0));
        digitar(s, "90");
        assert!(
            ponta_na_previa(s, id, v(-0.56, 0.6, 0.0)),
            "{nome}: sem a ponta de 90°"
        );
        assert!(
            ponta_na_previa(s, id, v(0.0, 0.6, 0.0)),
            "{nome}: sem a ponta (0; 0,6)"
        );
        s.fita_apagar();
        s.fita_apagar();
        digitar(s, "361");
        assert!(
            s.status().contains("Digite um ângulo entre -360 e 360."),
            "{nome}: {}",
            s.status()
        );
        assert!(
            !ponta_na_previa(s, id, v(-0.56, 0.6, 0.0)),
            "{nome}: a prévia não voltou ao cursor"
        );
    });
    // Escala da E7: com 2, há uma ponta em (1,2; 1,12; 1,44).
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        fixo_e_referencia(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
        digitar(s, "2");
        assert!(
            ponta_na_previa(s, id, v(1.2, 1.12, 1.44)),
            "{nome}: sem a ponta do 2"
        );
    });
}

#[test]
fn f15_a_caixa_limpa_nos_cliques() {
    for f in [Ferramenta::Girar, Ferramenta::Escala] {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            escolher_tudo(s, id);
            s.definir_ferramenta(f);
            digitar(s, "7");
            clicar(s, id, v(0.0, 0.0, 0.0));
            assert!(
                s.caixa_de_medidas_livre().is_none_or(str::is_empty),
                "{f:?} {nome}: a caixa ficou no 1º clique"
            );
            digitar(s, "5");
            clicar(s, id, v(0.6, 0.0, 0.0));
            assert!(
                s.caixa_de_medidas_livre().is_none_or(str::is_empty),
                "{f:?} {nome}: a caixa ficou no 2º clique"
            );
        });
    }
}

#[test]
fn f16_clique_com_numero_na_caixa_grava_o_do_cursor() {
    // Como o Mover e o Puxar: o clique grava o que o cursor mede, e o número da caixa não entra.
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        fixo_e_referencia(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        digitar(s, "3");
        clicar(s, id, v(0.9, 0.0, 0.0));
        assert!(
            s.status().contains("Escala de 1,5 aplicada."),
            "{nome}: {}",
            s.status()
        );
        confere_gravado(
            s,
            id,
            versao,
            &antes,
            (8, 12, 6),
            Some(0.24192 * 1.5f64.powi(3)),
            nome,
        );
    });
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
fn a_face_que_nao_pode_dobrar_recusa_com_a_frase_de_cada_ferramenta() {
    // Só a ponta (0,6; 0; 0,72), que subiria: a diagonal do topo já é a aresta da aleta.
    let ponta = v(0.6, 0.0, 0.72);
    for (f, partida, trava, texto, frase) in [
        (
            Ferramenta::Girar,
            v(0.0, 0.0, 0.72),
            EixoMundo::Y,
            "-10",
            GIRO_ENTORTA,
        ),
        (
            Ferramenta::Escala,
            v(0.6, 0.0, 0.0),
            EixoMundo::Z,
            "1,2",
            ESCALA_ENTORTA,
        ),
    ] {
        nos_arranjos(&caixa_com_aleta(), |s, id, nome| {
            escolher_a_face_em(s, id, ponta);
            s.definir_ferramenta(f);
            let (versao, antes) = (s.versao_do_projeto(), geometria(s, id));
            clicar(s, id, partida);
            s.alternar_trava_na_edicao(trava);
            clicar(s, id, ponta);
            digitar(s, texto);
            s.enter_do_rodape();
            confere_recusa(s, id, versao, &antes, frase, nome);
        });
    }
}

/// A meta de tempo do Girar e da Escala, em ms (contrato 2D-6, passo 12): o p95 de cada movimento tem de ficar abaixo.
const META_MS: f64 = 8.0;

/// 770 caixas de 300 mm em grade de 35 colunas, com passo de 600 mm: 20 020 entidades, como no passo 13 do PR 4.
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

fn caixa_solta(m: &mut ModeloLivre, o: DVec3, w: f64, d: f64, h: f64) {
    let r = [o, o + v(w, 0.0, 0.0), o + v(w, d, 0.0), o + v(0.0, d, 0.0)];
    let f = desenho::desenhar_retangulo(m, None, r, None).unwrap().faces[0];
    let sinal = m.modelo().normal(f).z.signum();
    puxar::puxar(m, f, h * sinal, None).unwrap();
}

/// Escolhe as caixas de tempo da grade de `colunas` por `linhas` (a partir da caixa 0), uma janela por caixa, com o
/// Selecionar. Da segunda caixa em diante, Ctrl soma à escolha.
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

fn confere_meta(nome: &str, medida: &str, (_, p95, _): (f64, f64, f64)) {
    assert!(
        p95 <= META_MS,
        "{nome}, {medida}: p95 {p95:.2} ms passa da meta de {META_MS} ms"
    );
}

#[test]
#[ignore = "medição de tempo: rode em release, com --ignored --nocapture"]
fn tempos_do_girar_e_da_escala_com_770_caixas_desenhadas() {
    let m = caixas_de_tempo();
    println!("entidades {}", contar_entidades(m.modelo()));
    for par in [false, true] {
        let projecao = if par { "paralela" } else { "perspectiva" };
        for (ferramenta, verbo) in [(Ferramenta::Girar, "girar"), (Ferramenta::Escala, "escala")] {
            let nome = format!("{verbo} {projecao}");

            // Uma caixa escolhida, sem pegada: as consultas do que está sob o cursor.
            let (mut s, id) = sessao(Transformacao::identidade(), 0.0, par, &m);
            escolher_caixas_de_tempo(&mut s, id, 1, 1);
            let por_caixa = s.escolhidos_livres().len();
            assert!(por_caixa > 0, "{nome}: a janela não escolheu a caixa");
            s.definir_ferramenta(ferramenta);
            let cursores = cursores_de_tempo(&mut s, id);
            let t = medir_movimentos(&mut s, &cursores);
            relatar_tempo(
                &nome,
                &format!("uma caixa ({por_caixa} alvos), sem pegada"),
                t,
            );
            confere_meta(&nome, "uma caixa, sem pegada", t);

            // Uma caixa com os dois pontos marcados: a prévia do centro (ou da fixa) à referência.
            clicar(&mut s, id, v(0.0, 0.0, 0.3));
            clicar(&mut s, id, v(0.3, 0.0, 0.3));
            assert!(s.status().contains(": "), "{nome}: {}", s.status());
            let cursores = cursores_de_tempo(&mut s, id);
            let t = medir_movimentos(&mut s, &cursores);
            let linhas = s.previa_do_desenho_livre().len();
            relatar_tempo(
                &nome,
                &format!("uma caixa, com os dois pontos, {linhas} linhas"),
                t,
            );
            confere_meta(&nome, "uma caixa, com os dois pontos", t);

            // 150 caixas (30 por 5) escolhidas, sem pegada.
            let (mut s, id) = sessao(Transformacao::identidade(), 0.0, par, &m);
            escolher_caixas_de_tempo(&mut s, id, 30, 5);
            let pegos = s.escolhidos_livres().len();
            assert!(
                pegos >= 100 * por_caixa,
                "{nome}: a escolha das 150 caixas pegou só {pegos} alvos"
            );
            s.definir_ferramenta(ferramenta);
            let cursores = cursores_de_tempo(&mut s, id);
            let t = medir_movimentos(&mut s, &cursores);
            relatar_tempo(&nome, &format!("150 caixas ({pegos} alvos), sem pegada"), t);
            confere_meta(&nome, "150 caixas, sem pegada", t);

            // 150 caixas com os dois pontos marcados.
            clicar(&mut s, id, v(0.0, 0.0, 0.3));
            clicar(&mut s, id, v(0.3, 0.0, 0.3));
            assert!(s.status().contains(": "), "{nome}: {}", s.status());
            let cursores = cursores_de_tempo(&mut s, id);
            let t = medir_movimentos(&mut s, &cursores);
            let linhas = s.previa_do_desenho_livre().len();
            relatar_tempo(
                &nome,
                &format!("150 caixas, com os dois pontos, {linhas} linhas"),
                t,
            );
            confere_meta(&nome, "150 caixas, com os dois pontos", t);

            // Gravar a caixa de prova com um número: só relatado.
            let (mut s, id) = sessao(Transformacao::identidade(), 0.0, par, &caixa_de_prova());
            escolher_tudo(&mut s, id);
            s.definir_ferramenta(ferramenta);
            clicar(&mut s, id, v(0.0, 0.0, 0.0));
            clicar(&mut s, id, v(0.6, 0.0, 0.0));
            digitar(&mut s, "2");
            let inicio = Instant::now();
            s.enter_do_rodape();
            println!(
                "{nome} gravar a caixa de prova com 2: {:.2} ms; rodapé: {}",
                inicio.elapsed().as_secs_f64() * 1e3,
                s.status()
            );
        }
    }
}

// ------------------------------------------------------------------------ Provas da revisão independente

#[test]
fn esc_com_o_botao_apertado_cancela_tudo_mesmo_com_trava_ou_numero() {
    // O Esc por camadas tiraria só a trava (ou o número), e o soltar gravaria a operação que a pessoa cancelou: na Escala,
    // com a trava solta, até em outro eixo. Com o botão apertado, o Esc cancela tudo e o soltar não faz nada.
    let pontos_do_clique = [v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), v(0.9, 0.5, 0.0)];
    for f in [Ferramenta::Mover, Ferramenta::Girar, Ferramenta::Escala] {
        let cliques = if f == Ferramenta::Mover { 2 } else { 3 };
        for feitos in 0..cliques {
            for com_trava in [true, false] {
                nos_arranjos(&caixa_de_prova(), |s, id, nome| {
                    let nome = format!("{f:?} {nome} feitos={feitos} trava={com_trava}");
                    escolher_tudo(s, id);
                    s.definir_ferramenta(f);
                    for p in &pontos_do_clique[..feitos] {
                        clicar(s, id, *p);
                    }
                    let versao = s.versao_do_projeto();
                    let a = pontos_do_clique[feitos];
                    let (pa, pb) = apertar_e_arrastar(s, id, a, a + v(0.2, 0.1, 0.0));
                    if com_trava {
                        s.alternar_trava_na_edicao(EixoMundo::X);
                    } else {
                        digitar(s, "7");
                    }
                    s.alternar_copia_livre();
                    assert!(s.copia_ligada(), "{nome}: a cópia não ligou");
                    s.esc_na_edicao_livre();
                    assert!(!s.copia_ligada(), "{nome}: a cópia ficou ligada");
                    assert!(!s.mover_tem_pegada(), "{nome}: a pegada ficou");
                    assert!(s.previa_do_desenho_livre().is_empty(), "{nome}: a prévia");
                    assert!(s.trava_livre().is_none(), "{nome}: a trava ficou");
                    let cid = id_na_cena(s, id);
                    s.soltar_com_desenho(cid, pa, pb, Modificadores::default(), 4.0);
                    assert!(!s.mover_tem_pegada(), "{nome}: o soltar marcou um ponto");
                    assert_eq!(s.versao_do_projeto(), versao, "{nome}: o soltar gravou");
                    assert_eq!(s.ferramenta(), f, "{nome}: a ferramenta saiu");
                    // O Esc seguinte, já com o botão solto, volta às camadas de sempre.
                    clicar(s, id, v(0.0, 0.0, 0.0));
                    s.alternar_trava_na_edicao(EixoMundo::X);
                    s.esc_na_edicao_livre();
                    assert!(s.mover_tem_pegada(), "{nome}: o Esc solto pulou camadas");
                });
            }
        }
    }
}

/// Onde fica a ponta (0,4; 0; 0) do retângulo solto girada `graus` em volta de +Z pela origem.
fn ponta_girada(graus: f64) -> DVec3 {
    let a = graus.to_radians();
    v(0.4 * a.cos(), 0.4 * a.sin(), 0.0)
}

#[test]
fn com_a_trava_e_a_camera_por_baixo_o_positivo_ainda_e_anti_horario_na_tela() {
    // A G3 prova sem trava. Com a trava Z a normal é a do eixo, e também vira para quem olha.
    for (elevacao, sentido) in [(60.0, 1.0), (-60.0, -1.0)] {
        nos_arranjos(&retangulo_solto(), |s, id, nome| {
            s.definir_elevacao_da_camera(elevacao);
            escolher_tudo_do_retangulo(s, id);
            centro_e_direcao_do_retangulo(s, id, Some(EixoMundo::Z));
            digitar(s, "30");
            s.enter_do_rodape();
            assert!(s.status().contains("Girado 30°."), "{nome}: {}", s.status());
            let p = ponta_girada(30.0 * sentido);
            assert!(
                tem_vertice(s, id, p, 1e-9),
                "{nome} elevacao={elevacao}: sem a ponta {p:?}"
            );
        });
    }
}

/// Centro e direção do giro em dois cantos do retângulo solto (que se veem por cima e por baixo), com a trava dada.
fn centro_e_direcao_do_retangulo(s: &mut Sessao, id: Id<ObjetoLivre>, trava: Option<EixoMundo>) {
    clicar(s, id, v(0.0, 0.0, 0.0));
    if let Some(eixo) = trava {
        s.alternar_trava_na_edicao(eixo);
    }
    clicar(s, id, v(0.4, 0.0, 0.0));
}

#[test]
fn a_orbita_entre_os_cliques_vira_o_sentido_na_hora() {
    // O centro e a direção marcados por cima; a câmera passa para baixo e só então vem o número. O sentido é o de quem
    // olha agora, e a prévia redesenhada (a marca do cursor refaz a captura) mostra o que se grava.
    nos_arranjos(&retangulo_solto(), |s, id, nome| {
        s.definir_elevacao_da_camera(60.0);
        escolher_tudo_do_retangulo(s, id);
        centro_e_direcao_do_retangulo(s, id, None);
        digitar(s, "30");
        s.definir_elevacao_da_camera(-60.0);
        let _ = s.marca_da_edicao_livre();
        let p = ponta_girada(-30.0);
        assert!(ponta_na_previa(s, id, p), "{nome}: a prévia não virou");
        s.enter_do_rodape();
        assert!(tem_vertice(s, id, p, 1e-9), "{nome}: sem a ponta {p:?}");
    });
}

#[test]
fn na_vista_paralela_com_zoom_o_sentido_vem_da_direcao_de_visao() {
    // Na paralela o olho sai da reta de visão quando o zoom anda até um canto: `olho - centro` daria o outro lado do
    // plano. Vale a direção de visão.
    for (nome, posicao, cota, par) in arranjos() {
        if !par {
            continue;
        }
        let (mut s, id) = sessao(posicao, cota, par, &retangulo_solto());
        s.definir_elevacao_da_camera(20.0);
        escolher_tudo_do_retangulo(&mut s, id);
        let perto = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.0));
        // Aproxima muito na beira de baixo da vista: o alvo, e o olho com ele, descem para longe do objeto.
        for _ in 0..12 {
            s.roda(1.0, (perto.0, 799.0));
        }
        for _ in 0..12 {
            s.roda(-1.0, (perto.0, 1.0));
        }
        let olho = s.camera_vista().olho;
        assert!(
            olho[2] < cota,
            "{nome}: a cena não prova nada, olho {olho:?}"
        );
        centro_e_direcao_do_retangulo(&mut s, id, None);
        digitar(&mut s, "30");
        s.enter_do_rodape();
        assert!(s.status().contains("Girado 30°."), "{nome}: {}", s.status());
        let p = ponta_girada(30.0);
        assert!(tem_vertice(&s, id, p, 1e-9), "{nome}: sem a ponta {p:?}");
    }
}

#[test]
fn numero_antes_da_direcao_ou_da_referencia_pede_o_clique() {
    for (f, frase) in [
        (
            Ferramenta::Girar,
            "Clique no centro e na direção antes de digitar o ângulo.",
        ),
        (
            Ferramenta::Escala,
            "Clique no ponto fixo e na referência antes de digitar.",
        ),
    ] {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            escolher_tudo(s, id);
            s.definir_ferramenta(f);
            let versao = s.versao_do_projeto();
            let antes = geometria(s, id);
            clicar(s, id, v(0.0, 0.0, 0.0));
            digitar(s, "30");
            s.enter_do_rodape();
            confere_recusa(s, id, versao, &antes, frase, nome);
            // A frase da recusa sai quando o segundo clique dá certo.
            clicar(s, id, v(0.6, 0.0, 0.0));
            assert!(!s.status().contains(frase), "{nome}: {}", s.status());
        });
    }
}

#[test]
fn g4d_topo_girado_150_atravessa_e_e_recusado() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        escolher_o_topo(s, id);
        let (versao, antes) = (s.versao_do_projeto(), geometria(s, id));
        s.definir_ferramenta(Ferramenta::Girar);
        clicar(s, id, v(0.0, 0.0, 0.72));
        clicar(s, id, v(0.6, 0.0, 0.72));
        digitar(s, "150");
        s.enter_do_rodape();
        let frase = "Encostaria em outra parte do desenho, ou a atravessaria. Nada foi alterado.";
        confere_recusa(s, id, versao, &antes, frase, nome);
    });
}

#[test]
fn o_passo_de_desfazer_tem_o_nome_da_ferramenta() {
    for (f, copia, passo) in [
        (Ferramenta::Girar, false, "Girar"),
        (Ferramenta::Escala, false, "Escala"),
        (Ferramenta::Girar, true, "Copiar"),
        (Ferramenta::Escala, true, "Copiar"),
    ] {
        let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
        escolher_tudo(&mut s, id);
        s.definir_ferramenta(f);
        if copia {
            s.alternar_copia_livre();
        }
        clicar(&mut s, id, v(0.0, 0.0, 0.0));
        clicar(&mut s, id, v(0.6, 0.0, 0.0));
        digitar(&mut s, "2");
        s.enter_do_rodape();
        assert_eq!(s.desfazer().as_deref(), Some(passo), "{f:?} copia={copia}");
    }
}

#[test]
fn o_rodape_diz_o_passo_e_o_que_o_ctrl_faz() {
    let casos = [
        (
            Ferramenta::Girar,
            [
                "Clique no que quer girar: o ponto do clique é o centro. Esc sai. Ctrl: copiar.",
                "Copiar: clique no que quer copiar. O ponto do clique é o centro do giro. Esc sai. Ctrl: girar.",
                "Clique no centro do giro. Esc sai. Ctrl: copiar.",
                "Copiar: clique no centro do giro. Esc sai. Ctrl: girar.",
            ],
            "Clique em cima do que quer girar, ou escolha antes com Selecionar.",
        ),
        (
            Ferramenta::Escala,
            [
                "Clique no que quer escalar: o ponto do clique é o ponto fixo. Esc sai. Ctrl: copiar.",
                "Copiar: clique no que quer copiar. O ponto do clique é o ponto fixo. Esc sai. Ctrl: escalar.",
                "Clique no ponto fixo da escala. Esc sai. Ctrl: copiar.",
                "Copiar: clique no ponto fixo da escala. Esc sai. Ctrl: escalar.",
            ],
            "Clique em cima do que quer escalar, ou escolha antes com Selecionar.",
        ),
    ];
    for (f, textos, sem_alvo) in casos {
        let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
        for (k, texto) in textos.iter().enumerate() {
            if k == 2 {
                escolher_tudo(&mut s, id);
            }
            s.definir_ferramenta(Ferramenta::Selecionar);
            s.definir_ferramenta(f);
            if k % 2 == 1 {
                s.alternar_copia_livre();
            }
            assert_eq!(s.status(), *texto, "{f:?} caso {k}");
        }
        let (mut s, id) = sessao(Transformacao::identidade(), 0.0, false, &caixa_de_prova());
        s.definir_ferramenta(f);
        clicar(&mut s, id, v(-0.3, 0.0, 0.0));
        assert!(s.status().contains(sem_alvo), "{f:?}: {}", s.status());
    }
}

#[test]
fn sem_escolha_o_que_esta_sob_o_cursor_aparece_destacado() {
    for f in [Ferramenta::Girar, Ferramenta::Escala] {
        nos_arranjos(&caixa_de_prova(), |s, id, nome| {
            s.definir_ferramenta(f);
            cursor_em(s, id, v(0.3, 0.28, 0.72));
            assert_eq!(s.pegos_para_mover().len(), 1, "{f:?} {nome}: sem destaque");
        });
    }
}

#[test]
fn a_direcao_final_no_proprio_centro_e_recusada() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_o_girar(s, id);
        centro_e_direcao(s, id, Some(EixoMundo::Z));
        let versao = s.versao_do_projeto();
        let antes = geometria(s, id);
        clicar(s, id, v(0.0, 0.0, 0.0));
        confere_recusa(
            s,
            id,
            versao,
            &antes,
            "Esse ponto é o próprio centro: escolha outro.",
            nome,
        );
    });
}

#[test]
fn fator_negativo_mostra_a_medida_sem_sinal() {
    nos_arranjos(&caixa_de_prova(), |s, id, nome| {
        tudo_com_a_escala(s, id);
        fixo_e_referencia(s, id, v(0.0, 0.0, 0.0), v(0.6, 0.0, 0.0), None);
        digitar(s, "-0,5");
        assert!(
            s.status().contains("Escala: -0,5 (300 mm)"),
            "{nome}: {}",
            s.status()
        );
    });
}
