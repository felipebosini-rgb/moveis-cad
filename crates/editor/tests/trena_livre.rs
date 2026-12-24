//! A Trena no modo de edição do modelo livre cria linhas-guia e pontos-guia (2D, PR 2). Aqui ficam as provas pela sessão:
//! o clique, a medida, a guia gravada, a Borracha e o "Apagar guias". As guias se leem do projeto, não da tela.
//!
//! A caixa é de 600 x 560 x 720 mm, com canto em (0, 0, 0) no sistema do objeto. Cada prova roda em dois arranjos: o
//! objeto na origem, e girado 37° em (1234,5; −678,9) mm, na cota 2800 mm.

use editor::inferencia::{TipoCaptura, mundo_de_metros};
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::guias::criar_linha_guia;
use modelo_livre::{DVec3, ModeloLivre, caixa_em_mm, de_geometria, para_geometria};
use vista3d::ReferenciaObjeto;

const L: f64 = 1000.0;
const A: f64 = 800.0;
const LADOS: [f64; 3] = [600.0, 560.0, 720.0];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn identidade() -> Transformacao {
    Transformacao::identidade()
}

/// Os dois arranjos de cada prova: o objeto na origem, sem giro; e girado 37° em (1234,5; −678,9) mm, na cota 2800 mm.
fn arranjos() -> [(&'static str, Transformacao, f64); 2] {
    let mut girado = Transformacao::rotacao_z(37.0);
    girado.translacao = [1234.5, -678.9, 0.0];
    [("origem", identidade(), 0.0), ("girado", girado, 2800.0)]
}

/// Uma sessão com a caixa de `LADOS` (com as guias de `guias_de`), posta com `posicao` e com um nível de cota
/// `cota_mm` no ambiente dela. O objeto é o único da sessão; o modo de edição começa por duplo clique.
fn sessao_com_guias(
    posicao: Transformacao,
    cota_mm: f64,
    guias_de: impl FnOnce(&mut ModeloLivre),
) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(L, A);
    let id = s.inserir_modelo_livre().expect("inserir");
    let mut m = de_geometria(&caixa_em_mm(LADOS).expect("caixa"))
        .expect("abre")
        .0;
    guias_de(&mut m);
    let geometria = para_geometria(&m).expect("geometria");
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).expect("objeto").ambiente;
    projeto
        .transacao("guias de teste", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Piso".into(),
                elevacao: cota_mm,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            tx.alterar(ambiente, |a: &mut Ambiente| a.nivel = Some(nivel))?;
            tx.alterar(id, |o: &mut ObjetoLivre| {
                o.geometria = geometria.clone();
                o.posicao = posicao;
            })?;
            Ok(())
        })
        .expect("transação");
    let mut s = Sessao::com_projeto(projeto);
    s.definir_viewport(L, A);
    s.atualizar_modelos_livres();
    (s, id)
}

fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

fn entrar(s: &mut Sessao, id: Id<ObjetoLivre>) {
    let cid = id_na_cena(s, id);
    s.duplo_clique(cid);
    assert_eq!(s.editando_livre(), Some(id), "o duplo clique entra no modo");
    s.enquadrar_selecao();
}

/// Pixel de um ponto do mundo na vista da sessão.
fn pixel_da_sessao(s: &mut Sessao, p: vista3d::matematica::V3) -> (f64, f64) {
    let (w, h) = s.viewport();
    let m = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
    (x, y)
}

/// A transformação do objeto no mundo, como a sessão a vê (com a cota do nível).
fn t_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> Transformacao {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    vista3d::cena::posicao_do_modelo_livre(s.projeto(), o)
}

/// Move o cursor até o ponto (metros do objeto) e confere que a captura é o tipo `esperado`: a prova de que o clique
/// pegou a guia, e não a face que está embaixo dela. Depois clica.
fn clicar_capturando(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3, esperado: TipoCaptura) {
    let t = t_do_objeto(s, id);
    let mm = mundo_de_metros(&t, p_m);
    let (x, y) = pixel_da_sessao(s, mm);
    s.fita_mover(x, y);
    let cap = s.captura_livre().copied().expect("há captura");
    assert_eq!(
        cap.tipo, esperado,
        "o clique em {p_m:?} pega {:?}",
        cap.tipo
    );
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// Move o cursor até o ponto (metros do objeto) e clica nele, como a tela: movimento, depois o clique.
fn clicar_em_metros(s: &mut Sessao, id: Id<ObjetoLivre>, p_m: DVec3) {
    let t = t_do_objeto(s, id);
    let mm = mundo_de_metros(&t, p_m);
    let (x, y) = pixel_da_sessao(s, mm);
    s.fita_mover(x, y);
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// A altura (metros, no sistema do objeto) do ponto mais alto da geometria gravada.
fn topo_em_metros(s: &Sessao, id: Id<ObjetoLivre>) -> f64 {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    m.modelo()
        .vertices
        .values()
        .map(|v| v.p.z)
        .fold(f64::MIN, f64::max)
}

/// Puxar até uma linha-guia em pé (direção Z) não é encosto exato: a face cai no milímetro, perto do cursor.
#[test]
fn puxar_ate_linha_em_pe_cai_no_milimetro() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |m| {
            criar_linha_guia(m, v(0.7, 0.0, 0.72), v(0.0, 0.0, 1.0)).expect("em pé");
        });
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Puxar);
        clicar_em_metros(&mut s, id, v(0.3, 0.28, 0.72));
        clicar_capturando(&mut s, id, v(0.7, 0.0, 0.97037), TipoCaptura::Guia);
        let topo = topo_em_metros(&s, id);
        let mm = topo * 1000.0;
        assert!(
            (mm - mm.round()).abs() < 1e-6,
            "{nome}: o topo {topo} não é múltiplo de 1 mm"
        );
        assert!(
            (0.969..=0.972).contains(&topo),
            "{nome}: o topo {topo} longe do cursor"
        );
    }
}

/// Puxar até uma linha-guia deitada, no plano da puxada (direção X, perpendicular à normal Z), é encosto exato: o topo
/// sai na altura da reta, a 1e-9 m.
#[test]
fn puxar_ate_linha_deitada_no_plano_e_exato() {
    for (nome, t, cota) in arranjos() {
        let (mut s, id) = sessao_com_guias(t, cota, |m| {
            criar_linha_guia(m, v(0.0, 0.28, 0.97025), v(1.0, 0.0, 0.0)).expect("deitada");
        });
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Puxar);
        clicar_em_metros(&mut s, id, v(0.3, 0.28, 0.72));
        clicar_capturando(&mut s, id, v(0.3, 0.28, 0.97025), TipoCaptura::Guia);
        let topo = topo_em_metros(&s, id);
        assert!(
            (topo - 0.97025).abs() < 1e-9,
            "{nome}: altura do topo {topo}"
        );
    }
}
