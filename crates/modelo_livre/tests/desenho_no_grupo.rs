//! Onde nasce o desenho com o filtro de grupo (G5a, passo 1): casos N1 a N4 pela porta pública. Medidas em metros,
//! inventadas. A caixa A é 0,6 × 0,5 × 0,7 no canto (0, 0, 0) e está dentro do grupo do usuário P; a caixa B, igual, no
//! canto (0,6, 0, 0) é comum e encosta em A. Cada teste roda com a ordem de criação de A e B trocada.

use glam::DVec3;
use modelo_livre::AlvoRef;
use modelo_livre::alvos::AlvosLivres;
use modelo_livre::desenho::{
    ErroDesenho, LugarDoDesenho, PontoDeGrupo, criar_peca_em, lugar_do_desenho,
};
use modelo_livre::grupos::FiltroDeGrupo;
use modelo_livre::seguro::ModeloLivre;
use sketchcraft::csg::{self, Poly};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn rect(x: f64, y: f64, w: f64, d: f64, z: f64) -> [DVec3; 4] {
    [
        v(x, y, z),
        v(x + w, y, z),
        v(x + w, y + d, z),
        v(x, y + d, z),
    ]
}

fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&rect(x, y, w, d, z), v(0.0, 0.0, h), None)
}

/// Caixa de 0,6 × 0,5 × 0,7 no canto (x, 0, 0), solta na raiz. Devolve o id do grupo.
fn caixa_solta(m: &mut ModeloLivre, x: f64) -> u32 {
    m.operar(None, |r| {
        csg::to_group(r, &caixa(x, 0.0, 0.0, 0.6, 0.5, 0.7), "Peça")
    })
    .expect("caixa de teste")
}

/// Põe `ids` dentro de um grupo novo e devolve o id dele.
fn grupo(m: &mut ModeloLivre, ids: &[u32], nome: &str) -> u32 {
    m.operar(None, |x| x.group(ids, nome.to_string()))
        .expect("grupo de teste")
}

/// Cena: A dentro de P, B comum. `primeiro_a`: A é criada antes de B (o contrário troca a ordem dos ids).
fn cena(primeiro_a: bool) -> (ModeloLivre, u32, u32, u32) {
    let mut m = ModeloLivre::novo();
    let (a, b) = if primeiro_a {
        let a = caixa_solta(&mut m, 0.0);
        let b = caixa_solta(&mut m, 0.6);
        (a, b)
    } else {
        let b = caixa_solta(&mut m, 0.6);
        let a = caixa_solta(&mut m, 0.0);
        (a, b)
    };
    let p = grupo(&mut m, &[a], "P");
    (m, p, a, b)
}

/// A aresta do grupo `g` entre os pontos `x` e `y` (nas duas ordens).
fn aresta_do_grupo(alvos: &AlvosLivres, g: u32, x: DVec3, y: DVec3) -> AlvoRef {
    let e = alvos
        .arestas_escolheveis()
        .find(|e| {
            e.grupo == Some(g)
                && ((e.a.distance(x) < 1e-9 && e.b.distance(y) < 1e-9)
                    || (e.a.distance(y) < 1e-9 && e.b.distance(x) < 1e-9))
        })
        .expect("aresta do grupo");
    AlvoRef::Aresta(e.id)
}

/// A face de cima do grupo `g` (todo o triângulo em z 0,7, com x de 0 a 0,6). Devolve um alvo de face dela.
fn face_de_cima_do_grupo(alvos: &AlvosLivres, g: u32) -> AlvoRef {
    (0..)
        .map_while(|i| alvos.triangulo(i))
        .find(|(alvo, t)| {
            let AlvoRef::Face(id) = alvo else {
                return false;
            };
            alvos.face(*id).is_some_and(|f| f.grupo == Some(g))
                && t.iter()
                    .all(|p| (p.z - 0.7).abs() < 1e-9 && p.x >= -1e-9 && p.x <= 0.6 + 1e-9)
        })
        .map(|(alvo, _)| alvo)
        .expect("face de cima do grupo")
}

fn com(alvo: Option<AlvoRef>, ponto: DVec3) -> PontoDeGrupo {
    PontoDeGrupo { alvo, ponto }
}

#[test]
fn n1_aresta_comum_segue_o_filtro() {
    for primeiro_a in [true, false] {
        let (m, p, a, b) = cena(primeiro_a);
        let alvos = AlvosLivres::de_modelo(&m);
        let ponto = v(0.6, 0.0, 0.3);
        let ea = aresta_do_grupo(&alvos, a, v(0.6, 0.0, 0.0), v(0.6, 0.0, 0.7));
        let eb = aresta_do_grupo(&alvos, b, v(0.6, 0.0, 0.0), v(0.6, 0.0, 0.7));
        for alvo in [Some(ea), Some(eb), None] {
            let (p1, p2) = (com(alvo, ponto), com(None, ponto));
            let tudo = lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::Tudo);
            // Valores fixos: alvo A dá A; alvo B dá B; sem alvo, o grupo da aresta de menor id (ea ou eb).
            let esperado = match alvo {
                Some(x) if x == ea => Some(a),
                Some(_) => Some(b),
                None => {
                    let id = |x: AlvoRef| match x {
                        AlvoRef::Aresta(i) => i,
                        _ => unreachable!("ea e eb são arestas"),
                    };
                    Some(if id(ea) < id(eb) { a } else { b })
                }
            };
            assert_eq!(
                tudo,
                LugarDoDesenho::Grupo(esperado),
                "Tudo (ordem {primeiro_a})"
            );
            assert_eq!(
                lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::NenhumAberto),
                LugarDoDesenho::Grupo(Some(b)),
                "NenhumAberto dá o grupo de B (ordem {primeiro_a})"
            );
            assert_eq!(
                lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::Aberto(p)),
                LugarDoDesenho::Grupo(Some(a)),
                "Aberto(P) dá o grupo de A (ordem {primeiro_a})"
            );
        }
    }
}

#[test]
fn n2_meio_da_face_de_cima_de_a_segue_o_filtro() {
    for primeiro_a in [true, false] {
        let (m, p, a, _) = cena(primeiro_a);
        let alvos = AlvosLivres::de_modelo(&m);
        let ponto = v(0.3, 0.25, 0.7);
        let fa = face_de_cima_do_grupo(&alvos, a);
        for alvo in [Some(fa), None] {
            let (p1, p2) = (com(alvo, ponto), com(alvo, ponto));
            assert_eq!(
                lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::NenhumAberto),
                LugarDoDesenho::Grupo(None),
                "NenhumAberto: A está dentro de P, então a geometria solta (ordem {primeiro_a})"
            );
            assert_eq!(
                lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::Aberto(p)),
                LugarDoDesenho::Grupo(Some(a)),
                "Aberto(P) dá o grupo de A (ordem {primeiro_a})"
            );
        }
    }
}

#[test]
fn n3_no_ar_vira_peca_nova_so_com_aberto() {
    for primeiro_a in [true, false] {
        let (m, p, _, b) = cena(primeiro_a);
        let alvos = AlvosLivres::de_modelo(&m);
        let no_ar = v(5.0, 5.0, 5.0);
        let no_ar_2 = v(5.5, 5.0, 5.0);
        let (p1, p2) = (com(None, no_ar), com(None, no_ar_2));
        assert_eq!(
            lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::NenhumAberto),
            LugarDoDesenho::Grupo(None),
            "no ar, sem aberto: solto (ordem {primeiro_a})"
        );
        assert_eq!(
            lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::Aberto(p)),
            LugarDoDesenho::PecaNovaEm(p),
            "no ar, com P aberto: peça nova em P (ordem {primeiro_a})"
        );
        // primeiro ponto no ar e segundo sobre a face de cima de B
        let sobre_b = v(0.9, 0.25, 0.7);
        let (p1, p2) = (com(None, no_ar), com(None, sobre_b));
        assert_eq!(
            lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::Aberto(p)),
            LugarDoDesenho::PecaNovaEm(p),
            "B não está em P: com P aberto, peça nova (ordem {primeiro_a})"
        );
        assert_eq!(
            lugar_do_desenho(&m, &alvos, p1, p2, FiltroDeGrupo::NenhumAberto),
            LugarDoDesenho::Grupo(Some(b)),
            "sem aberto, o segundo ponto dá o grupo de B (ordem {primeiro_a})"
        );
    }
}

#[test]
fn n4_criar_peca_em_nasce_filha_de_p() {
    for primeiro_a in [true, false] {
        let (mut m, p, _, _) = cena(primeiro_a);
        let id = criar_peca_em(&mut m, p, None).expect("cria a peça");
        let novo = m.modelo().groups.get(&id).expect("o grupo novo existe");
        assert_eq!(novo.name, "Peça");
        assert_eq!(novo.parent, Some(p), "a peça nova é filha de P");
    }
}

#[test]
fn n4_p_bloqueado_recusa_e_o_modelo_fica() {
    let (mut m, p, _, _) = cena(true);
    m.operar(None, |x| {
        x.groups.get_mut(&p).expect("P").locked = true;
        Ok(())
    })
    .expect("bloqueia P");
    let antes = AlvosLivres::de_modelo(&m);
    let erro = criar_peca_em(&mut m, p, None).expect_err("recusa");
    assert!(matches!(erro, ErroDesenho::Nucleo(_)), "{erro:?}");
    assert!(
        erro.to_string().starts_with("o grupo está bloqueado"),
        "{erro}"
    );
    assert_eq!(
        AlvosLivres::de_modelo(&m),
        antes,
        "o modelo fica como estava"
    );
}

#[test]
fn n4_p_que_nao_existe_recusa_e_o_modelo_fica() {
    let (mut m, _, _, _) = cena(true);
    let antes = AlvosLivres::de_modelo(&m);
    let erro = criar_peca_em(&mut m, 999_999, None).expect_err("recusa");
    assert!(matches!(erro, ErroDesenho::Nucleo(_)), "{erro:?}");
    assert_eq!(
        AlvosLivres::de_modelo(&m),
        antes,
        "o modelo fica como estava"
    );
}
