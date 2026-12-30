//! Provas do desenho no modo de edição do modelo livre (PR 2B, parte B, B10) com câmera fixa: perspectiva e paralela,
//! objeto parado, girado 30 graus e em nível elevado. Também o arrasto (B6), a escolha de círculo inteiro (B5), o Esc
//! em camadas (B9) e a prévia com trava (B4). A caixa de teste tem 600 mm; as coordenadas do topo são frações da face
//! (fx, fy), levadas pela posição do objeto, para que o mesmo teste valha nas três poses.

use editor::camera::TipoProjecao;
use editor::fita::EixoMundo;
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Id, ObjetoLivre};
use modelo_livre::de_geometria;
use vista3d::ReferenciaObjeto;
use vista3d::matematica::V3;

/// Lado da caixa de teste, em mm (a caixa que `inserir_modelo_livre` põe).
const LADO_MM: f64 = 600.0;

#[derive(Clone, Copy, Debug)]
enum Vista {
    Perspectiva,
    Paralela,
}

#[derive(Clone, Copy, Debug)]
enum Pose {
    Parado,
    Girado30,
    Elevado,
}

const VISTAS: [Vista; 2] = [Vista::Perspectiva, Vista::Paralela];
const POSES: [Pose; 3] = [Pose::Parado, Pose::Girado30, Pose::Elevado];

/// A cena com a vista e a pose pedidas: câmera fixa (sem o enquadrar pela caixa da inserção), objeto posto e tudo
/// enquadrado. O girado gira 30 graus em torno de Z; o elevado fica com a base a 900 mm do piso.
fn cena(vista: Vista, pose: Pose) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    s.definir_projecao(match vista {
        Vista::Perspectiva => TipoProjecao::Perspectiva,
        Vista::Paralela => TipoProjecao::Paralela,
    });
    let id = s.inserir_modelo_livre().expect("inserir");
    let (rotacao, base) = match pose {
        Pose::Parado => (0.0, 0.0),
        Pose::Girado30 => (30.0, 0.0),
        Pose::Elevado => (0.0, 900.0),
    };
    s.posicionar_modelo_livre(id, 0.0, 0.0, base, rotacao)
        .expect("posicionar");
    s.enquadrar_tudo();
    (s, id)
}

fn entrar(s: &mut Sessao, id: Id<ObjetoLivre>) {
    s.entrar_na_edicao_livre(id).expect("entrar");
}

fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

/// Um ponto do objeto (coordenadas locais, mm) no mundo (mm).
fn no_mundo(s: &Sessao, id: Id<ObjetoLivre>, local_mm: [f64; 3]) -> V3 {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    vista3d::cena::posicao_do_modelo_livre(s.projeto(), o).aplicar(local_mm)
}

/// Um ponto do topo da caixa (z = lado), na fração (fx, fy) da face.
fn topo(s: &Sessao, id: Id<ObjetoLivre>, fx: f64, fy: f64) -> V3 {
    no_mundo(s, id, [fx * LADO_MM, fy * LADO_MM, LADO_MM])
}

/// Pixel de um ponto do mundo (mm) na vista atual.
fn pixel(s: &mut Sessao, p: V3) -> (f64, f64) {
    let (w, h) = s.viewport();
    let m = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
    (x, y)
}

/// Move o cursor até `p` e clica (o movimento vem antes, como na tela).
fn clicar(s: &mut Sessao, id: Id<ObjetoLivre>, p: V3) {
    let (x, y) = pixel(s, p);
    s.fita_mover(x, y);
    let cid = id_na_cena(s, id);
    s.clicar_em(cid, x, y, Modificadores::default());
}

/// O pixel de um ponto do topo (fração fx, fy), com a vista atual.
fn pix_topo(s: &mut Sessao, id: Id<ObjetoLivre>, fx: f64, fy: f64) -> (f64, f64) {
    let p = topo(s, id, fx, fy);
    pixel(s, p)
}

/// Só move o cursor até um ponto do topo (sem clicar).
fn clicar_topo_so_mover(s: &mut Sessao, id: Id<ObjetoLivre>, fx: f64, fy: f64) {
    let (x, y) = pix_topo(s, id, fx, fy);
    s.fita_mover(x, y);
}

/// Move o cursor até um ponto do topo e clica.
fn clicar_topo(s: &mut Sessao, id: Id<ObjetoLivre>, fx: f64, fy: f64) {
    let p = topo(s, id, fx, fy);
    clicar(s, id, p);
}

/// (faces, arestas) do modelo livre do projeto.
fn contagem(s: &Sessao, id: Id<ObjetoLivre>) -> (usize, usize) {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    (m.modelo().faces.len(), m.modelo().edges.len())
}

/// Os vértices do modelo livre (metros, no sistema do objeto).
fn vertices(s: &Sessao, id: Id<ObjetoLivre>) -> Vec<[f64; 3]> {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    let (m, _) = de_geometria(&o.geometria).expect("abre");
    m.modelo()
        .vertices
        .values()
        .map(|v| v.p.to_array())
        .collect()
}

fn tem_vertice_em(vs: &[[f64; 3]], p: [f64; 3], tol: f64) -> bool {
    vs.iter().any(|v| (0..3).all(|i| (v[i] - p[i]).abs() < tol))
}

/// O ponto do meio da aresta do topo que vai de (0, 0) a (1, 0), no mundo.
fn meio_da_aresta_do_topo(s: &mut Sessao, id: Id<ObjetoLivre>) -> (f64, f64) {
    let p = topo(s, id, 0.5, 0.0);
    pixel(s, p)
}

// --- B3 e A6 em cada vista e pose --------------------------------------------------------------------------------

#[test]
fn linha_de_borda_a_borda_no_topo_parte_o_topo_em_todas_as_vistas_e_poses() {
    for vista in VISTAS {
        for pose in POSES {
            let (mut s, id) = cena(vista, pose);
            entrar(&mut s, id);
            s.definir_ferramenta(Ferramenta::Linha);
            let antes = contagem(&s, id);
            let a = topo(&s, id, 0.0, 0.3);
            let b = topo(&s, id, 1.0, 0.6);
            clicar(&mut s, id, a);
            clicar(&mut s, id, b);
            let depois = contagem(&s, id);
            assert_eq!(
                depois.0,
                antes.0 + 1,
                "{vista:?} {pose:?}: a linha de borda a borda divide o topo em duas faces"
            );
            assert!(
                s.desenho_esperando_inicio(),
                "{vista:?} {pose:?}: a sequência acaba quando nasce face"
            );
            assert!(s.editando_livre().is_some(), "o modo continua");
        }
    }
}

#[test]
fn retangulo_no_topo_faz_um_passo_em_todas_as_vistas_e_poses() {
    for vista in VISTAS {
        for pose in POSES {
            let (mut s, id) = cena(vista, pose);
            entrar(&mut s, id);
            s.definir_ferramenta(Ferramenta::Retangulo);
            let antes = contagem(&s, id);
            let p = topo(&s, id, 0.2, 0.2);
            let q = topo(&s, id, 0.6, 0.7);
            clicar(&mut s, id, p);
            clicar(&mut s, id, q);
            let depois = contagem(&s, id);
            assert_eq!(
                depois,
                (antes.0 + 1, antes.1 + 4),
                "{vista:?} {pose:?}: o retângulo dentro do topo é um furo com face nova e quatro arestas"
            );
            assert!(s.status().contains("Retângulo desenhado"), "{}", s.status());
            s.desfazer();
            assert_eq!(
                contagem(&s, id),
                antes,
                "{vista:?} {pose:?}: desfazer tira o retângulo"
            );
        }
    }
}

#[test]
fn circulo_no_topo_faz_um_passo_com_os_lados_em_todas_as_vistas_e_poses() {
    for vista in VISTAS {
        for pose in POSES {
            let (mut s, id) = cena(vista, pose);
            entrar(&mut s, id);
            s.definir_ferramenta(Ferramenta::Circulo);
            let antes = contagem(&s, id);
            let centro = topo(&s, id, 0.5, 0.5);
            let raio = topo(&s, id, 0.8, 0.5);
            clicar(&mut s, id, centro);
            clicar(&mut s, id, raio);
            let depois = contagem(&s, id);
            assert_eq!(
                depois,
                (antes.0 + 1, antes.1 + 24),
                "{vista:?} {pose:?}: o círculo de 24 lados é um furo com face nova"
            );
        }
    }
}

#[test]
fn borracha_por_clique_e_delete_tiram_duas_faces_em_todas_as_vistas_e_poses() {
    for vista in VISTAS {
        for pose in POSES {
            let (mut s, id) = cena(vista, pose);
            entrar(&mut s, id);
            let antes = contagem(&s, id);
            assert_eq!(antes.0, 6, "a caixa começa com 6 faces");
            // Borracha: um clique na aresta de baixo da frente (entre o topo e a frente, no topo) apaga a aresta.
            s.definir_ferramenta(Ferramenta::Borracha);
            let px = meio_da_aresta_do_topo(&mut s, id);
            s.borracha_apertar(px);
            s.borracha_soltar();
            assert_eq!(
                contagem(&s, id).0,
                4,
                "{vista:?} {pose:?}: a borracha apaga a aresta e as duas faces que ela sustenta"
            );
            s.desfazer();
            assert_eq!(
                contagem(&s, id),
                antes,
                "{vista:?} {pose:?}: desfazer volta"
            );
            // Delete com Selecionar: a mesma aresta escolhida, num passo.
            s.definir_ferramenta(Ferramenta::Selecionar);
            let px = meio_da_aresta_do_topo(&mut s, id);
            let cid = id_na_cena(&mut s, id);
            s.clicar_em(cid, px.0, px.1, Modificadores::default());
            assert!(
                s.escolhidos_livres()
                    .iter()
                    .any(|a| matches!(a, modelo_livre::AlvoRef::Aresta(_))),
                "{vista:?} {pose:?}: o clique escolhe a aresta"
            );
            s.apagar_escolhidos_livres();
            assert_eq!(
                contagem(&s, id).0,
                4,
                "{vista:?} {pose:?}: o Delete apaga a aresta escolhida"
            );
        }
    }
}

#[test]
fn trocar_linha_por_retangulo_e_circulo_mantem_o_modo_em_todas_as_vistas_e_poses() {
    for vista in VISTAS {
        for pose in POSES {
            let (mut s, id) = cena(vista, pose);
            entrar(&mut s, id);
            for ferramenta in [
                Ferramenta::Linha,
                Ferramenta::Retangulo,
                Ferramenta::Circulo,
            ] {
                s.definir_ferramenta(ferramenta);
                assert_eq!(s.ferramenta(), ferramenta, "{vista:?} {pose:?}");
                assert!(s.editando_livre().is_some(), "{vista:?} {pose:?}");
            }
            s.fechar_modo();
            assert_eq!(
                s.ferramenta(),
                Ferramenta::Selecionar,
                "fechar o modo volta a Selecionar"
            );
        }
    }
}

// --- B6: arrasto ----------------------------------------------------------------------------------------------

#[test]
fn arrasto_com_linha_comeca_no_aperto_e_nao_na_soltura() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Girado30);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let cid = id_na_cena(&mut s, id);
    let antes = contagem(&s, id);
    let (pa, pb) = (
        pix_topo(&mut s, id, 0.0, 0.3),
        pix_topo(&mut s, id, 1.0, 0.6),
    );
    // Aperto em A, o cursor anda até B e solta: a linha vai de A a B, e A é a captura do aperto.
    s.fita_mover(pa.0, pa.1);
    s.desenho_apertar(pa);
    s.fita_mover(pb.0, pb.1);
    s.soltar_com_desenho(cid, pa, pb, Modificadores::default(), 4.0);
    assert_eq!(
        contagem(&s, id).0,
        antes.0 + 1,
        "o arrasto de A a B é uma linha de borda a borda"
    );
    let vs = vertices(&s, id);
    assert!(
        tem_vertice_em(&vs, [0.0, 0.18, 0.6], 1e-6),
        "o início é o aperto (A)"
    );
    assert!(
        tem_vertice_em(&vs, [0.6, 0.36, 0.6], 1e-6),
        "o fim é a soltura (B)"
    );
}

#[test]
fn arrasto_com_retangulo_usa_o_aperto_como_primeiro_canto() {
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let cid = id_na_cena(&mut s, id);
    let antes = contagem(&s, id);
    let (pa, pb) = (
        pix_topo(&mut s, id, 0.2, 0.2),
        pix_topo(&mut s, id, 0.5, 0.6),
    );
    s.fita_mover(pa.0, pa.1);
    s.desenho_apertar(pa);
    s.fita_mover(pb.0, pb.1);
    s.soltar_com_desenho(cid, pa, pb, Modificadores::default(), 4.0);
    assert_eq!(
        contagem(&s, id),
        (antes.0 + 1, antes.1 + 4),
        "o retângulo sai do aperto à soltura"
    );
    assert!(tem_vertice_em(&vertices(&s, id), [0.12, 0.12, 0.6], 1e-6));
}

#[test]
fn aperto_e_soltura_no_mesmo_lugar_sao_um_clique_so() {
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let cid = id_na_cena(&mut s, id);
    let antes = contagem(&s, id);
    let pa = pix_topo(&mut s, id, 0.0, 0.3);
    s.fita_mover(pa.0, pa.1);
    s.desenho_apertar(pa);
    // Um pixel de tremida: abaixo do limiar, é um clique só, na soltura.
    let pb = (pa.0 + 1.0, pa.1);
    s.soltar_com_desenho(cid, pa, pb, Modificadores::default(), 4.0);
    assert!(
        !s.desenho_esperando_inicio(),
        "o clique da soltura é o início"
    );
    assert_eq!(contagem(&s, id), antes, "nenhuma linha ainda");
    let fim = topo(&s, id, 1.0, 0.6);
    clicar(&mut s, id, fim);
    assert!(
        contagem(&s, id).1 > antes.1,
        "o segundo clique grava a linha a partir do início da soltura"
    );
}

#[test]
fn ponteiro_perdido_no_meio_da_borracha_nao_apaga_na_soltura() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Elevado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let antes = contagem(&s, id);
    let px = meio_da_aresta_do_topo(&mut s, id);
    s.borracha_apertar(px);
    // O ponteiro se perde (o cancelamento que a tela manda): nada marca e a soltura seguinte não apaga.
    s.cancelar_borracha();
    s.borracha_soltar();
    assert_eq!(contagem(&s, id), antes, "cancelada, nada sai");
}

#[test]
fn desfazer_no_meio_da_borracha_cancela_o_arrasto() {
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Girado30);
    entrar(&mut s, id);
    // Um passo gravado antes (uma linha), para ter o que desfazer.
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_topo(&mut s, id, 0.0, 0.3);
    clicar_topo(&mut s, id, 1.0, 0.6);
    let antes_da_linha = (6usize, 12usize);
    assert_ne!(
        contagem(&s, id),
        antes_da_linha,
        "a linha de teste foi gravada"
    );
    s.definir_ferramenta(Ferramenta::Borracha);
    let px = meio_da_aresta_do_topo(&mut s, id);
    s.borracha_apertar(px);
    s.desfazer();
    s.borracha_soltar();
    assert!(s.editando_livre().is_some(), "o modo continua");
    assert_eq!(
        contagem(&s, id),
        antes_da_linha,
        "o desfazer tirou a linha, e a soltura não apagou mais nada"
    );
}

#[test]
fn trocar_de_ferramenta_com_arrasto_de_linha_no_meio_nao_grava_nada() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let antes = contagem(&s, id);
    let pa = pix_topo(&mut s, id, 0.0, 0.3);
    s.fita_mover(pa.0, pa.1);
    s.desenho_apertar(pa);
    s.definir_ferramenta(Ferramenta::Selecionar);
    assert_eq!(
        contagem(&s, id),
        antes,
        "trocar de ferramenta não grava o aperto"
    );
}

// --- B5: escolha e Delete -------------------------------------------------------------------------------------

#[test]
fn selecionar_uma_aresta_de_circulo_escolhe_o_circulo_inteiro() {
    for vista in VISTAS {
        for pose in POSES {
            let (mut s, id) = cena(vista, pose);
            entrar(&mut s, id);
            s.definir_ferramenta(Ferramenta::Circulo);
            let antes = contagem(&s, id);
            clicar_topo(&mut s, id, 0.5, 0.5);
            // Raio de 270 mm: a corda de cada lado fica longe o bastante dos vértices para a escolha não pegar um.
            clicar_topo(&mut s, id, 0.95, 0.5);
            assert_eq!(contagem(&s, id).1, antes.1 + 24, "{vista:?} {pose:?}");
            // Com Selecionar, um clique na aresta do círculo escolhe as 24 arestas dele.
            s.definir_ferramenta(Ferramenta::Selecionar);
            // O meio do primeiro trecho do polígono (entre os vértices 0 e 1, de 24 lados, raio de 270 mm), para
            // escolher uma aresta e não um vértice.
            let meio_do_trecho = std::f64::consts::PI / 24.0;
            let (ang, r) = (std::f64::consts::TAU / 48.0, 270.0 * meio_do_trecho.cos());
            let borda = no_mundo(
                &s,
                id,
                [300.0 + r * ang.cos(), 300.0 + r * ang.sin(), 600.0],
            );
            let px = pixel(&mut s, borda);
            let cid = id_na_cena(&mut s, id);
            s.clicar_em(cid, px.0, px.1, Modificadores::default());
            let escolhidas = s
                .escolhidos_livres()
                .iter()
                .filter(|a| matches!(a, modelo_livre::AlvoRef::Aresta(_)))
                .count();
            assert_eq!(
                escolhidas, 24,
                "{vista:?} {pose:?}: o círculo inteiro está escolhido"
            );
            s.apagar_escolhidos_livres();
            assert_eq!(
                contagem(&s, id),
                antes,
                "{vista:?} {pose:?}: o Delete apaga o círculo todo"
            );
        }
    }
}

#[test]
fn delete_com_selecionar_sem_escolha_avisa_e_o_objeto_fica() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    let antes = contagem(&s, id);
    s.apagar_escolhidos_livres();
    assert!(
        s.status().contains("Nada escolhido para apagar"),
        "{}",
        s.status()
    );
    assert_eq!(contagem(&s, id), antes, "nada saiu");
    assert!(
        s.projeto().modelos_livres().obter(id).is_some(),
        "o objeto continua no projeto"
    );
}

// --- B2: digitado sobre um eixo capturado ------------------------------------------------------------------------

#[test]
fn medida_digitada_com_trava_de_eixo_sai_exata_nas_tres_poses() {
    // Início numa aresta do topo (0, 0.3) e trava X: a medida de 600 mm vai até a outra aresta, (0.6, 0.3). A
    // coordenada que não anda sai igual à do início, bit a bit, e o trecho é uma aresta nova (divide o topo).
    for vista in VISTAS {
        for pose in POSES {
            let (mut s, id) = cena(vista, pose);
            entrar(&mut s, id);
            s.definir_ferramenta(Ferramenta::Linha);
            let antes = contagem(&s, id);
            clicar_topo(&mut s, id, 0.0, 0.3);
            s.alternar_trava_na_edicao(EixoMundo::X);
            // O sentido vem do cursor: ele vai para o lado de +X antes do Enter.
            clicar_topo_so_mover(&mut s, id, 0.9, 0.3);
            for c in "600".chars() {
                s.fita_digitar(c);
            }
            s.enter_de_desenho();
            assert_eq!(
                contagem(&s, id).0,
                antes.0 + 1,
                "{vista:?} {pose:?}: a medida de 600 mm divide o topo: {}",
                s.status()
            );
            let vs = vertices(&s, id);
            let inicio = vs
                .iter()
                .find(|v| {
                    v[0].abs() < 1e-9 && (v[1] - 0.18).abs() < 1e-6 && (v[2] - 0.6).abs() < 1e-9
                })
                .copied()
                .unwrap_or_else(|| panic!("{vista:?} {pose:?}: o início está na aresta"));
            let fim = vs
                .iter()
                .find(|v| (v[0] - 0.6).abs() < 1e-9 && v[1] == inicio[1] && v[2] == inicio[2])
                .copied();
            assert!(
                fim.is_some(),
                "{vista:?} {pose:?}: o fim tem y e z do início, bit a bit (com a trava X)"
            );
        }
    }
}

// --- B4: travas e prévia ------------------------------------------------------------------------------------------

#[test]
fn trava_de_eixo_vale_antes_e_durante_o_retangulo_e_soltar_volta_ao_plano_de_baixo() {
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    // Trava X antes do primeiro clique: o plano é o YZ, perpendicular a X. A prévia tem os quatro cantos com o mesmo x.
    s.alternar_trava_na_edicao(EixoMundo::X);
    clicar_topo(&mut s, id, 0.4, 0.4);
    let q = topo(&s, id, 0.7, 0.7);
    let (x, y) = pixel(&mut s, q);
    s.fita_mover(x, y);
    let previa = s.previa_do_desenho_livre();
    assert_eq!(previa.len(), 4, "a prévia é o contorno");
    let xs: Vec<f64> = previa.iter().flat_map(|l| [l.a[0], l.b[0]]).collect();
    let (min, max) = xs
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    assert!(
        max - min < 1e-6,
        "com a trava X, todos os cantos têm o mesmo x: {min} {max}"
    );
    // Soltar a trava: o plano volta ao de baixo (o topo, normal Z), e a prévia fica com o mesmo z.
    s.soltar_trava_na_edicao();
    let (x, y) = pixel(&mut s, q);
    s.fita_mover(x, y);
    let previa = s.previa_do_desenho_livre();
    let zs: Vec<f64> = previa.iter().flat_map(|l| [l.a[2], l.b[2]]).collect();
    let (zmin, zmax) = zs
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    assert!(
        zmax - zmin < 1e-6,
        "sem a trava, o plano é o do topo: {zmin} {zmax}"
    );
}

#[test]
fn digitar_retangulo_com_x_e_com_virgula_decimal() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let antes = contagem(&s, id);
    clicar_topo(&mut s, id, 0.2, 0.2);
    // O sentido da medida vem do cursor: ele vai para o lado de dentro do topo antes do Enter.
    clicar_topo_so_mover(&mut s, id, 0.6, 0.6);
    for c in "300x200".chars() {
        s.fita_digitar(c);
    }
    s.enter_de_desenho();
    assert_eq!(
        contagem(&s, id),
        (antes.0 + 1, antes.1 + 4),
        "300x200 com x também desenha: {}",
        s.status()
    );
    s.desfazer();
    // Vírgula decimal: "3,5;2" são 3,5 mm por 2 mm, e a forma tem de sair.
    clicar_topo(&mut s, id, 0.2, 0.2);
    clicar_topo_so_mover(&mut s, id, 0.6, 0.6);
    for c in "3,5;2".chars() {
        s.fita_digitar(c);
    }
    s.enter_de_desenho();
    assert_eq!(
        contagem(&s, id).0,
        antes.0 + 1,
        "a vírgula é decimal: {}",
        s.status()
    );
}

#[test]
fn enter_sem_medida_no_retangulo_avisa_e_nao_desenha() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_topo(&mut s, id, 0.2, 0.2);
    let antes = contagem(&s, id);
    s.fita_digitar('3');
    s.enter_de_desenho();
    assert!(
        s.status().contains("Digite as duas medidas"),
        "{}",
        s.status()
    );
    assert_eq!(contagem(&s, id), antes, "um número só não desenha");
}

// --- B9: Esc por camadas ---------------------------------------------------------------------------------------

#[test]
fn esc_sai_em_camadas_trava_inicio_ferramenta_escolha_e_modo() {
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_topo(&mut s, id, 0.0, 0.0);
    s.alternar_trava_na_edicao(EixoMundo::X);
    assert!(s.trava_livre().is_some());
    s.esc_na_edicao_livre();
    assert!(s.trava_livre().is_none(), "1: a trava sai");
    assert!(!s.desenho_esperando_inicio(), "o início continua");
    s.esc_na_edicao_livre();
    assert!(s.desenho_esperando_inicio(), "2: o início sai");
    assert_eq!(
        s.ferramenta(),
        Ferramenta::Linha,
        "a ferramenta ainda é a de linha"
    );
    s.esc_na_edicao_livre();
    assert_eq!(
        s.ferramenta(),
        Ferramenta::Selecionar,
        "3: a ferramenta volta a Selecionar"
    );
    assert!(s.editando_livre().is_some(), "o modo ainda está aberto");
    let cid = id_na_cena(&mut s, id);
    let px = meio_da_aresta_do_topo(&mut s, id);
    s.clicar_em(cid, px.0, px.1, Modificadores::default());
    assert!(!s.escolhidos_livres().is_empty(), "há uma escolha");
    s.esc_na_edicao_livre();
    assert!(s.escolhidos_livres().is_empty(), "4: a escolha sai");
    assert!(s.editando_livre().is_some(), "o modo ainda está aberto");
    s.esc_na_edicao_livre();
    assert!(s.editando_livre().is_none(), "5: o modo sai");
    assert!(
        s.projeto().modelos_livres().obter(id).is_some(),
        "com geometria, o objeto fica"
    );
}

#[test]
fn borracha_em_aresta_de_circulo_leva_o_circulo_todo() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Girado30);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Circulo);
    let antes = contagem(&s, id);
    clicar_topo(&mut s, id, 0.5, 0.5);
    clicar_topo(&mut s, id, 0.95, 0.5);
    s.definir_ferramenta(Ferramenta::Borracha);
    // Um clique na aresta do círculo (o meio do primeiro trecho): as 24 arestas saem num passo.
    let meio_do_trecho = std::f64::consts::PI / 24.0;
    let (ang, r) = (std::f64::consts::TAU / 48.0, 270.0 * meio_do_trecho.cos());
    let borda = no_mundo(
        &s,
        id,
        [300.0 + r * ang.cos(), 300.0 + r * ang.sin(), 600.0],
    );
    let px = pixel(&mut s, borda);
    s.borracha_apertar(px);
    s.borracha_soltar();
    assert_eq!(contagem(&s, id), antes, "a borracha leva o círculo inteiro");
}

#[test]
fn rodape_com_retangulo_diz_as_medidas_correntes() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_topo(&mut s, id, 0.2, 0.2);
    clicar_topo_so_mover(&mut s, id, 0.7, 0.6);
    assert!(
        s.status().contains("Medidas:"),
        "o rodapé diz as medidas: {}",
        s.status()
    );
    assert!(s.status().contains("mm x"), "{}", s.status());
}

#[test]
fn linha_elastica_na_cor_do_eixo_quando_a_trava_esta_ativa() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_topo(&mut s, id, 0.0, 0.3);
    s.alternar_trava_na_edicao(EixoMundo::X);
    clicar_topo_so_mover(&mut s, id, 0.9, 0.3);
    let elastica = s.linha_da_medida_livre().expect("há uma linha elástica");
    // X é vermelho (o eixo X do objeto), e a linha vai do início ao cursor.
    assert_eq!(elastica.cor, EixoMundo::X.cor(), "a cor do eixo X");
}

#[test]
fn enter_do_rodape_despacha_pela_ferramenta_de_desenho() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_topo(&mut s, id, 0.0, 0.3);
    let antes = contagem(&s, id);
    // O campo do rodapé: a medida digitada, e o Enter. Com a linha, é a linha que a recebe (e não a fita).
    clicar_topo_so_mover(&mut s, id, 0.9, 0.3);
    s.alternar_trava_na_edicao(EixoMundo::X);
    s.fita_definir_texto("600");
    s.enter_do_rodape();
    assert_eq!(
        contagem(&s, id).0,
        antes.0 + 1,
        "a linha de 600 mm divide o topo: {}",
        s.status()
    );
    assert!(s.guias().is_empty(), "nenhuma linha-guia da fita");
}

// --- Provas da rodada 2 (B1 a B9 sem teste dedicado) ---------------------------------------------------------------

#[test]
fn circulo_32l_e_32s_mudam_os_lados_e_o_proximo_circulo_os_tem() {
    // `32l` (e `32s`), digitado com o centro já clicado, põe 32 lados no círculo: o raio digitado depois faz um círculo
    // de 32 vértices novos dentro do topo.
    for tecla in ["32l", "32s"] {
        for vista in VISTAS {
            let (mut s, id) = cena(vista, Pose::Parado);
            entrar(&mut s, id);
            s.definir_ferramenta(Ferramenta::Circulo);
            clicar_topo(&mut s, id, 0.5, 0.5);
            for c in tecla.chars() {
                s.fita_digitar(c);
            }
            s.enter_de_desenho();
            assert!(
                s.status().contains("32 lados"),
                "{vista:?} {tecla}: {}",
                s.status()
            );
            let antes = vertices(&s, id).len();
            for c in "100".chars() {
                s.fita_digitar(c);
            }
            s.enter_de_desenho();
            assert_eq!(
                vertices(&s, id).len() - antes,
                32,
                "{vista:?} {tecla}: o círculo tem 32 vértices novos: {}",
                s.status()
            );
        }
    }
}

#[test]
fn clique_no_mesmo_ponto_avisa_e_o_inicio_segue() {
    // O segundo clique no mesmo pixel: aviso, nenhuma aresta nova, e o início continua no lugar.
    for vista in VISTAS {
        let (mut s, id) = cena(vista, Pose::Parado);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Linha);
        let antes = contagem(&s, id);
        clicar_topo(&mut s, id, 0.3, 0.3);
        clicar_topo(&mut s, id, 0.3, 0.3);
        assert!(
            s.status().contains("mesmo do primeiro"),
            "{vista:?}: {}",
            s.status()
        );
        assert_eq!(contagem(&s, id), antes, "{vista:?}: nada foi desenhado");
        assert!(!s.desenho_esperando_inicio(), "{vista:?}: o início segue");
    }
}

#[test]
fn linha_digitada_sem_trava_sai_exata_no_sentido_do_cursor() {
    // Início em (0,1; 0,1) do topo; o cursor vai para o lado de (0,9; 0,5). Digito 300 mm: o fim fica a 0,3 m do
    // início, no sentido do cursor, com erro menor que 1e-9 m.
    for vista in VISTAS {
        let (mut s, id) = cena(vista, Pose::Parado);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_topo(&mut s, id, 0.1, 0.1);
        clicar_topo_so_mover(&mut s, id, 0.9, 0.5);
        for c in "300".chars() {
            s.fita_digitar(c);
        }
        s.enter_de_desenho();
        let vs = vertices(&s, id);
        let inicio = vs
            .iter()
            .find(|v| {
                (v[0] - 0.06).abs() < 1e-3
                    && (v[1] - 0.06).abs() < 1e-3
                    && (v[2] - 0.6).abs() < 1e-9
            })
            .copied()
            .unwrap_or_else(|| panic!("{vista:?}: o início está no topo"));
        let fim = vs
            .iter()
            .filter(|v| (v[2] - 0.6).abs() < 1e-9)
            .map(|v| ((v[0] - inicio[0]).powi(2) + (v[1] - inicio[1]).powi(2)).sqrt())
            .find(|d| (d - 0.3).abs() < 1e-9);
        assert!(
            fim.is_some(),
            "{vista:?}: um vértice a 0,3 m exatos do início"
        );
    }
}

#[test]
fn linha_igual_a_uma_que_ja_existe_nao_grava_passo_nem_versao() {
    // `mudou` falso: a linha sobre aresta que já existe não cria passo nem versão nova do projeto.
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let inicial = contagem(&s, id);
    clicar_topo(&mut s, id, 0.0, 0.5);
    clicar_topo(&mut s, id, 1.0, 0.5);
    let versao = s.versao_do_projeto();
    let antes = contagem(&s, id);
    clicar_topo(&mut s, id, 0.0, 0.5);
    clicar_topo(&mut s, id, 1.0, 0.5);
    assert_eq!(contagem(&s, id), antes, "a mesma linha não muda o modelo");
    assert_eq!(s.versao_do_projeto(), versao, "e não grava versão nova");
    assert_eq!(
        s.mensagem(),
        "Essa linha já existe: nada mudou.",
        "e avisa que nada mudou"
    );
    // Sem passo: o desfazer volta à primeira linha (e não a um passo vazio).
    s.desfazer();
    assert_eq!(
        contagem(&s, id),
        inicial,
        "o desfazer tira a primeira linha, não um passo vazio"
    );
}

#[test]
fn desfazer_no_meio_do_desenho_some_o_inicio_e_o_modo_continua() {
    // Ctrl+Z com um início em andamento: o início some, a ferramenta e o modo ficam.
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_topo(&mut s, id, 0.2, 0.2);
    assert!(
        !s.desenho_esperando_inicio(),
        "com o início, a próxima linha sai dele"
    );
    s.desfazer();
    assert!(s.desenho_esperando_inicio(), "o início sumiu");
    assert_eq!(s.editando_livre(), Some(id), "o modo continua");
}

#[test]
fn sair_com_a_borracha_apertada_nao_marca_nem_apaga() {
    // Esc (sair do modo) com o botão da borracha apertado: a borracha cancela; soltar depois não apaga nada.
    for vista in VISTAS {
        let (mut s, id) = cena(vista, Pose::Parado);
        entrar(&mut s, id);
        let antes = contagem(&s, id);
        s.definir_ferramenta(Ferramenta::Borracha);
        let px = meio_da_aresta_do_topo(&mut s, id);
        s.borracha_apertar(px);
        s.sair_da_edicao_livre();
        s.borracha_soltar();
        let (m, _) = de_geometria(
            &s.projeto()
                .modelos_livres()
                .obter(id)
                .expect("objeto")
                .geometria,
        )
        .expect("abre");
        assert_eq!(
            (m.modelo().faces.len(), m.modelo().edges.len()),
            antes,
            "{vista:?}: sair com a borracha apertada não apaga"
        );
    }
}

#[test]
fn camera_no_meio_do_desenho_nao_perde_o_inicio() {
    // Um início, a câmera gira (botão do meio), e o segundo clique ainda grava a linha do início.
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    let antes = contagem(&s, id);
    clicar_topo(&mut s, id, 0.1, 0.5);
    s.arrastar_camera(
        editor::mouse::Botoes::MEIO,
        Modificadores::NENHUM,
        30.0,
        0.0,
    );
    assert!(!s.desenho_esperando_inicio(), "a câmera não tira o início");
    clicar_topo(&mut s, id, 0.9, 0.5);
    assert_eq!(
        contagem(&s, id).1,
        antes.1 + 1,
        "a linha do início sai com a câmera girada"
    );
}

#[test]
fn borracha_com_passo_de_3_px_pega_a_aresta_em_movimento_rapido() {
    // Uma linha de borda a borda no meio do topo. O mouse vai de um lado ao outro numa só leva, bem mais que 3 px:
    // a aresta entra na marca (amostrada a cada 3 px) e soltar a apaga.
    for vista in VISTAS {
        let (mut s, id) = cena(vista, Pose::Parado);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_topo(&mut s, id, 0.5, 0.0);
        clicar_topo(&mut s, id, 0.5, 1.0);
        let com_linha = contagem(&s, id);
        s.definir_ferramenta(Ferramenta::Borracha);
        let de = pix_topo(&mut s, id, 0.2, 0.5);
        let ate = pix_topo(&mut s, id, 0.8, 0.5);
        assert!(
            (de.0 - ate.0).abs() > 30.0,
            "{vista:?}: o salto é grande ({} px)",
            (de.0 - ate.0).abs()
        );
        s.borracha_apertar(de);
        s.borracha_arrastar(de, ate);
        s.borracha_soltar();
        assert!(
            contagem(&s, id).1 < com_linha.1,
            "{vista:?}: o salto pegou a aresta"
        );
    }
}

#[test]
fn retangulo_no_plano_da_face_de_outro_objeto_parado() {
    // Uma parede (outro objeto, parado) na frente do modelo editado: o primeiro clique na face dela põe o plano nela,
    // e o retângulo sai nesse plano (x = 800 mm, no mundo; o editado está na origem, então x = 0,8 m no objeto).
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    s.definir_projecao(TipoProjecao::Perspectiva);
    let id = s.inserir_modelo_livre().expect("inserir");
    let parede = s.inserir_modelo_livre().expect("parede");
    s.posicionar_modelo_livre(id, 0.0, 0.0, 0.0, 0.0)
        .expect("posicionar");
    s.posicionar_modelo_livre(parede, 800.0, 0.0, 0.0, 0.0)
        .expect("posicionar");
    s.enquadrar_tudo();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    // O clique é na parede: o id sob o cursor é o da parede, e a face dela põe o plano.
    let cid_parede = id_na_cena(&mut s, parede);
    let p1 = no_mundo(&s, parede, [100.0, 0.0, 100.0]);
    let (x, y) = pixel(&mut s, p1);
    s.fita_mover(x, y);
    s.clicar_em(cid_parede, x, y, Modificadores::default());
    let p2 = no_mundo(&s, parede, [300.0, 0.0, 300.0]);
    let (x, y) = pixel(&mut s, p2);
    s.fita_mover(x, y);
    s.clicar_em(cid_parede, x, y, Modificadores::default());
    let (m, _) = de_geometria(
        &s.projeto()
            .modelos_livres()
            .obter(id)
            .expect("objeto")
            .geometria,
    )
    .expect("abre");
    let vs: Vec<[f64; 3]> = m
        .modelo()
        .vertices
        .values()
        .map(|v| v.p.to_array())
        .collect();
    // A face que o clique pegou é a da frente da parede: no objeto editado (centrado em -300 mm no mundo) ela cai em
    // y = 0, e o retângulo sai nela, com os quatro cantos em y = 0 e x do lado da parede (x > 0,8 m).
    let no_plano: Vec<&[f64; 3]> = vs
        .iter()
        .filter(|v| v[1].abs() < 1e-9 && v[0] > 0.8)
        .collect();
    assert!(
        no_plano.len() >= 4,
        "os quatro cantos estão no plano da face: {} (status: {})",
        no_plano.len(),
        s.status()
    );
}

#[test]
fn retangulo_no_plano_da_face_de_outro_objeto_girado() {
    // A mesma parede, girada 30 graus em torno de Z. A face que o clique pega é uma das quatro laterais dela, todas
    // giradas: os quatro cantos do retângulo caem sobre uma delas.
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    s.definir_projecao(TipoProjecao::Perspectiva);
    let id = s.inserir_modelo_livre().expect("inserir");
    let parede = s.inserir_modelo_livre().expect("parede");
    s.posicionar_modelo_livre(id, 0.0, 0.0, 0.0, 0.0)
        .expect("posicionar");
    s.posicionar_modelo_livre(parede, 800.0, 0.0, 0.0, 30.0)
        .expect("posicionar");
    s.enquadrar_tudo();
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    let cid_parede = id_na_cena(&mut s, parede);
    let p1 = no_mundo(&s, parede, [100.0, 0.0, 100.0]);
    let (x, y) = pixel(&mut s, p1);
    s.fita_mover(x, y);
    s.clicar_em(cid_parede, x, y, Modificadores::default());
    let p2 = no_mundo(&s, parede, [300.0, 0.0, 300.0]);
    let (x, y) = pixel(&mut s, p2);
    s.fita_mover(x, y);
    s.clicar_em(cid_parede, x, y, Modificadores::default());
    let (m, _) = de_geometria(
        &s.projeto()
            .modelos_livres()
            .obter(id)
            .expect("objeto")
            .geometria,
    )
    .expect("abre");
    let vs: Vec<[f64; 3]> = m
        .modelo()
        .vertices
        .values()
        .map(|v| v.p.to_array())
        .collect();
    // Os vértices guardados são locais do objeto editado (em metros, centrado em -300 mm no mundo): leva-os ao mundo
    // (mm) para comparar com a parede, que também está em mm.
    let vs: Vec<V3> = vs
        .iter()
        .map(|v| no_mundo(&s, id, [v[0] * 1000.0, v[1] * 1000.0, v[2] * 1000.0]))
        .collect();
    // Os quatro planos laterais da parede, no mundo: um ponto e a normal unitária de cada um.
    let sub = |a: V3, b: V3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let unitario = |v: V3| {
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / n, v[1] / n, v[2] / n]
    };
    let origem = no_mundo(&s, parede, [0.0, 0.0, 0.0]);
    let eixo_x = unitario(sub(no_mundo(&s, parede, [1.0, 0.0, 0.0]), origem));
    let eixo_y = unitario(sub(no_mundo(&s, parede, [0.0, 1.0, 0.0]), origem));
    let no_x_do_lado = no_mundo(&s, parede, [LADO_MM, 0.0, 0.0]);
    let no_y_do_lado = no_mundo(&s, parede, [0.0, LADO_MM, 0.0]);
    let planos = [
        (origem, eixo_x),
        (no_x_do_lado, eixo_x),
        (origem, eixo_y),
        (no_y_do_lado, eixo_y),
    ];
    let sobre = |(ponto, normal): &(V3, V3)| {
        vs.iter()
            .filter(|v| {
                let d = sub(**v, *ponto);
                (d[0] * normal[0] + d[1] * normal[1] + d[2] * normal[2]).abs() < 1e-6
            })
            .count()
    };
    let contagens: Vec<usize> = planos.iter().map(sobre).collect();
    assert!(
        contagens.iter().any(|&c| c >= 4),
        "os cantos do retângulo caem numa lateral girada da parede: {contagens:?} (status: {})",
        s.status()
    );
}

#[test]
fn limiar_do_arrasto_vem_multiplicado_pela_escala_da_tela() {
    // B6: o limiar em pixels é multiplicado pela escala da tela. Com escala 2 e limiar de 4 px (= 8 px), uma soltura a
    // 5 px do aperto não é arrasto: é um clique, e o trecho começa ali (o aperto não começa nada).
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    s.definir_escala(2.0);
    let aperto = pix_topo(&mut s, id, 0.2, 0.5);
    let solto = (aperto.0 + 5.0, aperto.1);
    let cid = id_na_cena(&mut s, id);
    s.soltar_com_desenho(cid, aperto, solto, Modificadores::default(), 4.0);
    assert!(
        !s.desenho_esperando_inicio(),
        "um clique: o trecho começou na soltura"
    );
    // Sem a escala (escala 1), a mesma soltura a 5 px passa de 4 px: é arrasto, e o aperto começa o trecho.
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Linha);
    s.definir_escala(1.0);
    let aperto = pix_topo(&mut s, id, 0.2, 0.5);
    let solto = (aperto.0 + 5.0, aperto.1);
    let cid = id_na_cena(&mut s, id);
    s.soltar_com_desenho(cid, aperto, solto, Modificadores::default(), 4.0);
    assert!(
        !s.desenho_esperando_inicio(),
        "arrasto: o aperto começou o trecho"
    );
}

// --- Rodada 3, item 1: a borracha marcada aparece em vermelho enquanto o botão está apertado -----------------------

/// A cor dos destaques da borracha marcada (a mesma de `COR_DA_BORRACHA` no editor).
const VERMELHO_DA_BORRACHA: [u8; 4] = [200, 40, 40, 255];
/// A cor azul forte das arestas escolhidas (a faixa de 3 px).
const AZUL_DA_ARESTA: [u8; 4] = [30, 100, 255, 255];

/// Quantos triângulos de destaque saem na cor pedida.
fn triangulos_na_cor(s: &mut Sessao, cor: [u8; 4]) -> usize {
    s.destaques_livres().iter().filter(|d| d.cor == cor).count()
}

#[test]
fn borracha_apertada_sobre_duas_arestas_mostra_as_duas_em_vermelho_so_ate_soltar() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Elevado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let de = pix_topo(&mut s, id, 0.5, 0.0);
    let ate = pix_topo(&mut s, id, 0.5, 1.0);
    assert_eq!(
        triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA),
        0,
        "antes do aperto, nada"
    );
    s.borracha_apertar(de);
    s.borracha_arrastar(de, ate);
    // Duas arestas (a de fy = 0 e a de fy = 1), dois triângulos cada: vermelho antes de soltar.
    assert_eq!(
        triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA),
        4,
        "as duas arestas cruzadas aparecem em vermelho enquanto o botão está apertado"
    );
    s.borracha_soltar();
    assert_eq!(
        triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA),
        0,
        "soltar apaga e o vermelho some"
    );
}

#[test]
fn esc_com_o_botao_da_borracha_apertado_tira_o_vermelho() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Elevado);
    entrar(&mut s, id);
    let antes = contagem(&s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let de = pix_topo(&mut s, id, 0.5, 0.0);
    let ate = pix_topo(&mut s, id, 0.5, 1.0);
    s.borracha_apertar(de);
    s.borracha_arrastar(de, ate);
    assert_eq!(
        triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA),
        4,
        "com o arrasto, há vermelho"
    );
    s.esc_na_edicao_livre();
    assert_eq!(
        triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA),
        0,
        "o Esc cancela o arrasto e o vermelho some"
    );
    s.borracha_soltar();
    assert_eq!(
        contagem(&s, id),
        antes,
        "soltar depois do Esc não apaga nada"
    );
}

#[test]
fn circulo_inteiro_fica_vermelho_com_a_borracha_sobre_uma_aresta() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Girado30);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Circulo);
    clicar_topo(&mut s, id, 0.5, 0.5);
    clicar_topo(&mut s, id, 0.95, 0.5);
    s.definir_ferramenta(Ferramenta::Borracha);
    let meio_do_trecho = std::f64::consts::PI / 24.0;
    let (ang, r) = (std::f64::consts::TAU / 48.0, 270.0 * meio_do_trecho.cos());
    let borda = no_mundo(
        &s,
        id,
        [300.0 + r * ang.cos(), 300.0 + r * ang.sin(), 600.0],
    );
    let px = pixel(&mut s, borda);
    s.borracha_apertar(px);
    // As 24 arestas do círculo saem juntas: 24 x 2 triângulos vermelhos.
    assert_eq!(
        triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA),
        24 * 2,
        "o círculo inteiro fica vermelho"
    );
    s.borracha_soltar();
    assert_eq!(triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA), 0);
}

#[test]
fn aresta_escolhida_que_a_borracha_cruza_sai_vermelha_uma_vez_so() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Elevado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Selecionar);
    clicar_topo(&mut s, id, 0.5, 0.0);
    assert_eq!(
        triangulos_na_cor(&mut s, AZUL_DA_ARESTA),
        2,
        "a aresta escolhida é azul"
    );
    s.definir_ferramenta(Ferramenta::Borracha);
    let de = pix_topo(&mut s, id, 0.5, 0.0);
    let ate = pix_topo(&mut s, id, 0.5, 1.0);
    s.borracha_apertar(de);
    s.borracha_arrastar(de, ate);
    assert_eq!(
        triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA),
        4,
        "a escolhida que a borracha pegou e a outra marcada saem vermelhas, cada uma uma vez"
    );
    assert_eq!(
        triangulos_na_cor(&mut s, AZUL_DA_ARESTA),
        0,
        "a aresta que estava azul virou vermelha, e não sobra azul por baixo"
    );
    s.borracha_soltar();
}

#[test]
fn arestas_escolhidas_fora_da_borracha_continuam_azuis() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Elevado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Selecionar);
    clicar_topo(&mut s, id, 0.0, 0.5);
    assert_eq!(
        triangulos_na_cor(&mut s, AZUL_DA_ARESTA),
        2,
        "a aresta escolhida é azul"
    );
    s.definir_ferramenta(Ferramenta::Borracha);
    let de = pix_topo(&mut s, id, 0.5, 0.0);
    let ate = pix_topo(&mut s, id, 0.5, 1.0);
    s.borracha_apertar(de);
    s.borracha_arrastar(de, ate);
    assert_eq!(
        triangulos_na_cor(&mut s, VERMELHO_DA_BORRACHA),
        4,
        "as marcadas saem vermelhas"
    );
    assert_eq!(
        triangulos_na_cor(&mut s, AZUL_DA_ARESTA),
        2,
        "a escolhida que a borracha não tocou continua azul"
    );
    s.borracha_soltar();
}

#[test]
fn cache_dos_destaques_refaz_quando_so_muda_a_marcada() {
    use std::sync::Arc;
    let (mut s, id) = cena(Vista::Paralela, Pose::Elevado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let de = pix_topo(&mut s, id, 0.5, 0.0);
    let ate = pix_topo(&mut s, id, 0.5, 1.0);
    // Sem escolha: só a borracha marca. O primeiro quadro guarda uma aresta vermelha.
    s.borracha_apertar(de);
    let d1 = s.destaques_livres();
    assert_eq!(
        d1.iter().filter(|d| d.cor == VERMELHO_DA_BORRACHA).count(),
        2
    );
    // Mais uma aresta marcada, sem mudar a escolha, a câmera nem a geometria: a lista tem de refazer.
    s.borracha_arrastar(de, ate);
    let d2 = s.destaques_livres();
    assert!(!Arc::ptr_eq(&d1, &d2), "a marcada mudou: a lista refaz");
    assert_eq!(
        d2.iter().filter(|d| d.cor == VERMELHO_DA_BORRACHA).count(),
        4,
        "a lista nova tem as duas arestas vermelhas"
    );
    s.borracha_soltar();
}

// --- Rodada 4, item 1: a linha solta some quando cai sobre uma diagonal da triangulação -----------------------------

/// Desenha o retângulo de (0,2; 0,2) a (0,4; 0,4) no topo e a linha do canto dele (fx0, fy0) ao ponto (fx1, fy1)
/// do topo. Devolve a sessão no modo Selecionar, fora da edição, e o id do objeto.
fn retangulo_e_linha_no_topo(
    vista: Vista,
    pose: Pose,
    de: (f64, f64),
    ate: (f64, f64),
) -> (Sessao, Id<ObjetoLivre>) {
    let (mut s, id) = cena(vista, pose);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_topo(&mut s, id, 0.2, 0.2);
    clicar_topo(&mut s, id, 0.4, 0.4);
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_topo(&mut s, id, de.0, de.1);
    clicar_topo(&mut s, id, ate.0, ate.1);
    s.sair_da_edicao_livre();
    s.esc_na_edicao_livre();
    s.definir_ferramenta(Ferramenta::Selecionar);
    (s, id)
}

/// Os seis casos da sonda do revisor (`editor_sonda_rev.rs`, p8): o canto do retângulo ao canto do topo, ao
/// meio de uma borda e a outro canto.
const SEIS_LINHAS_DO_TOPO: [((f64, f64), (f64, f64)); 6] = [
    ((0.2, 0.2), (0.0, 0.0)),
    ((0.4, 0.2), (0.6, 0.0)),
    ((0.4, 0.4), (0.6, 0.6)),
    ((0.2, 0.4), (0.0, 0.6)),
    ((0.2, 0.2), (0.2, 0.0)),
    ((0.2, 0.2), (0.6, 0.0)),
];

#[test]
fn linha_do_canto_do_retangulo_ao_canto_do_topo_e_clicavel_nos_seis_casos() {
    for vista in VISTAS {
        for pose in POSES {
            for (de, ate) in SEIS_LINHAS_DO_TOPO {
                let (mut s, id) = retangulo_e_linha_no_topo(vista, pose, de, ate);
                // A linha é a única aresta solta do modelo, e a vista a recebe (o Sombreado e o Realista a desenham).
                let cena = s.cena();
                let objeto = cena
                    .objetos
                    .iter()
                    .find(|o| {
                        matches!(o.referencia, ReferenciaObjeto::ModeloLivre { objeto } if objeto == id)
                    })
                    .expect("o modelo livre está na cena");
                assert_eq!(
                    objeto.soltas.len(),
                    1,
                    "{vista:?} {pose:?} {de:?}->{ate:?}: a linha solta tem de chegar à vista"
                );
                // O meio da linha, no mundo: o clique por ela a seleciona.
                let meio = {
                    let a = topo(&s, id, de.0, de.1);
                    let b = topo(&s, id, ate.0, ate.1);
                    vista3d::matematica::lerp(a, b, 0.5)
                };
                let (x, y) = pixel(&mut s, meio);
                let cid = id_na_cena(&mut s, id);
                s.clicar_em(0, 5.0, 5.0, Modificadores::default());
                s.clicar_em(cid, x, y, Modificadores::default());
                assert!(
                    s.selecao().contem(editor::Item::ModeloLivre(id)),
                    "{vista:?} {pose:?} {de:?}->{ate:?}: a linha solta, que a vista desenha, tem de ser clicável"
                );
            }
        }
    }
}

// --- Rodada 4, item 5: o rodapé só oferece o que o Enter aceita no passo ----------------------------------------------

#[test]
fn rodape_antes_do_primeiro_ponto_nao_oferece_a_medida() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    // Retângulo: antes do primeiro canto, só pede o canto (o 600;400 é do passo seguinte).
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_topo_so_mover(&mut s, id, 0.2, 0.2);
    assert!(
        s.status().contains("Clique no primeiro canto."),
        "{}",
        s.status()
    );
    assert!(!s.status().contains("600;400"), "{}", s.status());
    // Círculo: antes do centro, oferece 32l (muda os lados), e não a medida do raio.
    s.definir_ferramenta(Ferramenta::Circulo);
    clicar_topo_so_mover(&mut s, id, 0.2, 0.2);
    assert!(
        s.status()
            .contains("Clique no centro. Ou digite 32l e Enter para mudar os lados."),
        "{}",
        s.status()
    );
    assert!(!s.status().contains("digite o raio"), "{}", s.status());
    // Linha: antes do primeiro ponto, não oferece o comprimento.
    s.definir_ferramenta(Ferramenta::Linha);
    clicar_topo_so_mover(&mut s, id, 0.2, 0.2);
    assert!(
        s.status().contains("Clique no primeiro ponto da linha."),
        "{}",
        s.status()
    );
    assert!(!s.status().contains("comprimento"), "{}", s.status());
}

#[test]
fn rodape_depois_do_primeiro_canto_oferece_a_medida_do_retangulo() {
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_topo(&mut s, id, 0.2, 0.2);
    clicar_topo_so_mover(&mut s, id, 0.5, 0.5);
    assert!(s.status().contains("600;400"), "{}", s.status());
}

#[test]
fn enter_antes_do_primeiro_canto_recusa_a_medida_que_o_rodape_nao_oferece() {
    // O rodapé, antes do canto, não diz 600;400; e um 600;400 com Enter nesse passo não desenha nada.
    let (mut s, id) = cena(Vista::Paralela, Pose::Parado);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Retangulo);
    clicar_topo_so_mover(&mut s, id, 0.2, 0.2);
    let antes = contagem(&s, id);
    for c in "600;400".chars() {
        s.fita_digitar(c);
    }
    s.enter_de_desenho();
    assert_eq!(contagem(&s, id), antes, "nada desenhado");
    assert!(
        s.status().contains("Clique no ponto inicial"),
        "{}",
        s.status()
    );
}

#[test]
fn circulo_32l_antes_do_centro_muda_os_lados_como_o_rodape_diz() {
    for tecla in ["32l", "32s"] {
        for vista in VISTAS {
            let (mut s, id) = cena(vista, Pose::Parado);
            entrar(&mut s, id);
            s.definir_ferramenta(Ferramenta::Circulo);
            // Antes do centro: o 32l muda os lados (o rodapé oferece isso) e não é recusado.
            for c in tecla.chars() {
                s.fita_digitar(c);
            }
            s.enter_de_desenho();
            assert!(
                s.status().contains("32 lados"),
                "{vista:?} {tecla}: {}",
                s.status()
            );
            // Depois, o centro e o raio fazem um círculo de 32 vértices novos.
            clicar_topo(&mut s, id, 0.5, 0.5);
            let antes = vertices(&s, id).len();
            for c in "100".chars() {
                s.fita_digitar(c);
            }
            s.enter_de_desenho();
            assert_eq!(
                vertices(&s, id).len() - antes,
                32,
                "{vista:?} {tecla}: o círculo tem 32 vértices novos: {}",
                s.status()
            );
        }
    }
}

// --- Rodada 4, item 6: a linha escondida pelo plano de corte não se clica por fora -----------------------------------

#[test]
fn linha_acima_do_corte_nao_se_clica_e_a_de_baixo_sim() {
    // Linha vertical de z 600 a 900 mm, no canto do topo. Com o corte em 700 mm, o trecho de cima sumiu: clicar nele
    // por fora não seleciona o modelo; clicar no trecho que ficou (650 mm) seleciona. Sem o corte, 850 mm seleciona.
    for corte in [false, true] {
        let (mut s, id) = cena(Vista::Perspectiva, Pose::Parado);
        entrar(&mut s, id);
        s.definir_ferramenta(Ferramenta::Linha);
        clicar_topo(&mut s, id, 1.0, 1.0);
        s.alternar_trava_na_edicao(EixoMundo::Z);
        let q = no_mundo(&s, id, [600., 600., 900.]);
        let (x, y) = pixel(&mut s, q);
        s.fita_mover(x, y);
        s.fita_definir_texto("300");
        s.enter_de_desenho();
        s.sair_da_edicao_livre();
        s.esc_na_edicao_livre();
        if corte {
            s.alternar_corte_3d();
            s.definir_altura_corte_3d(700.0);
        }
        for (mm, pega) in [(850.0, !corte), (650.0, true)] {
            s.clicar_em(0, 5.0, 5.0, Modificadores::default());
            let p = no_mundo(&s, id, [600., 600., mm]);
            let (x, y) = pixel(&mut s, p);
            s.clicar_em(0, x, y, Modificadores::default());
            assert_eq!(
                s.selecao().contem(editor::Item::ModeloLivre(id)),
                pega,
                "corte={corte}, linha a {mm} mm: a linha que o corte tira não se pega por fora"
            );
        }
    }
}

// --- Rodada 4, item 7: a roda do mouse com a borracha apertada cancela a borracha (emenda B5) -----------------------

#[test]
fn roda_do_mouse_com_a_borracha_apertada_cancela_e_soltar_nao_apaga() {
    let (mut s, id) = cena(Vista::Perspectiva, Pose::Girado30);
    entrar(&mut s, id);
    s.definir_ferramenta(Ferramenta::Borracha);
    let antes = contagem(&s, id);
    let px = meio_da_aresta_do_topo(&mut s, id);
    s.borracha_apertar(px);
    // A roda mexe na câmera: a borracha cancela no meio do arrasto, como o arrasto da câmera faz.
    s.roda(-3.0, px);
    s.borracha_soltar();
    assert_eq!(
        contagem(&s, id),
        antes,
        "a roda cancelou a borracha: a soltura não apaga a aresta marcada"
    );
    assert!(s.editando_livre().is_some(), "o modo continua");
}

// --- Edição livre no vazio: a referência é o piso, sem o máximo com a distância antiga -------------------------

fn soma3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vezes3(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn produto3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Com o modelo livre em edição e nada sob o cursor nem no centro, o passo anda 15% da profundidade do centro do
/// objeto (500 mm, abaixo do piso de 1.000 mm), e não 15% da distância antiga da câmera (bem maior que 1.000 mm).
#[test]
fn edicao_livre_no_vazio_passo_anda_pela_profundidade_do_objeto_e_nao_pela_distancia_antiga() {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    s.definir_projecao(TipoProjecao::Perspectiva);
    let id = s.inserir_modelo_livre().expect("inserir");
    s.posicionar_modelo_livre(id, 0.0, 0.0, 0.0, 0.0)
        .expect("posicionar");
    s.enquadrar_tudo();
    // Afasta com a roda, no centro, até a distância passar de 1.000 mm.
    let centro = (500.0, 400.0);
    for _ in 0..40 {
        if s.camera().distancia > 1000.0 {
            break;
        }
        s.roda(-1.0, centro);
    }
    let distancia_antiga = s.camera().distancia;
    assert!(
        distancia_antiga > 1000.0,
        "a distância não passou de 1.000 mm: {distancia_antiga}"
    );
    // O objeto (cubo de 600 mm, canto no ponto dado) fica à frente do olho, com o centro a 500 mm, e 1.000 mm para a
    // direita: nem o centro da tela nem o cursor o acertam.
    let (frente, direita, _) = s.camera().direcoes();
    let olho_inicial = s.camera().posicao();
    let centro_do_objeto = soma3(
        soma3(olho_inicial, vezes3(frente, 500.0)),
        vezes3(direita, 1000.0),
    );
    let canto = sub3(centro_do_objeto, [300.0; 3]);
    s.posicionar_modelo_livre(id, canto[0], canto[1], canto[2], 0.0)
        .expect("posicionar ao lado");
    let alvo_antes = s.camera().alvo;
    entrar(&mut s, id);
    assert_eq!(s.editando_livre(), Some(id));
    assert_eq!(
        s.camera().alvo,
        alvo_antes,
        "entrar na edição não deveria mexer na câmera"
    );
    let antes = s.camera().posicao();
    s.roda(1.0, centro);
    let passo = produto3(sub3(s.camera().posicao(), antes), frente);
    let esperado = 0.15 * 500.0;
    assert!(
        (passo - esperado).abs() < 1e-3,
        "o passo foi de {passo} mm; o esperado é {esperado} mm (15% de 500 mm, não de {distancia_antiga} mm)"
    );
}
