//! Agrupar (contrato 2E-6a, passo 2): os casos A1 a A11 pela porta pública. Medidas em metros, inventadas. A caixa A é
//! 0,6 × 0,5 × 0,7 na origem; B é igual e encosta em A (x = 0,6); C fica solta em x = 2,0; D, em x = 5,0.
//! "Idêntico" quer dizer: o mesmo retrato (grupos, faces, arestas e pontas, com ids e posições) ou o mesmo JSON.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use glam::{DMat4, DVec3};
use modelo_livre::AlvoRef;
use modelo_livre::agrupar::{
    Desagrupado, ErroAgrupar, ErroDesagrupar, Tirado, agrupar, desagrupar, tirar_do_grupo,
};
use modelo_livre::desenho;
use modelo_livre::geometria::{de_geometria, para_geometria};
use modelo_livre::grupos::GruposDoUsuario;
use modelo_livre::puxar::{ErroPuxar, puxar};
use modelo_livre::seguro::{ErroLivre, ModeloLivre};
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::{Definition, Group, Instance};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn rect(x: f64, y: f64, w: f64, d: f64, z: f64) -> [DVec3; 4] {
    [
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + d, z),
        p(x, y + d, z),
    ]
}

fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None)
}

/// Caixa de 0,6 × 0,5 × 0,7 com o canto em (x, 0, 0), como grupo solto na raiz. Devolve o id do grupo.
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

/// Uma instância de componente (caixa de 0,2 m) solta na raiz. Devolve o id da instância.
fn instancia_solta(m: &mut ModeloLivre) -> u32 {
    let mut parafuso = ModeloLivre::novo();
    parafuso
        .operar(None, |x| {
            csg::to_group(x, &caixa(0.0, 0.0, 0.0, 0.2, 0.2, 0.2), "Parafuso")
        })
        .expect("peça da instância");
    let modelo_da_peca = parafuso.modelo().clone();
    m.operar(None, |r| {
        let d = r.next_id + 1;
        let i = d + 1;
        r.next_id = i;
        r.definitions.insert(
            d,
            Definition {
                name: "parafuso".into(),
                model: Arc::new(modelo_da_peca),
                ..Default::default()
            },
        );
        r.instances.insert(
            i,
            Instance {
                def: d,
                name: "parafuso1".into(),
                transform: DMat4::IDENTITY,
                tag: None,
                hidden: false,
                attrs: Default::default(),
                parent: None,
            },
        );
        Ok(i)
    })
    .expect("instância de teste")
}

/// As faces do grupo `g` (direto).
fn faces_de(m: &ModeloLivre, g: u32) -> Vec<u32> {
    m.modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group == Some(g))
        .map(|(k, _)| *k)
        .collect()
}

/// As arestas do grupo `g` (direto).
fn arestas_de(m: &ModeloLivre, g: u32) -> Vec<u32> {
    m.modelo()
        .edges
        .iter()
        .filter(|(_, e)| e.group == Some(g))
        .map(|(k, _)| *k)
        .collect()
}

/// Faces e arestas do grupo `g` (direto), como alvos.
fn alvos_de(m: &ModeloLivre, g: u32) -> Vec<AlvoRef> {
    faces_de(m, g)
        .into_iter()
        .map(AlvoRef::Face)
        .chain(arestas_de(m, g).into_iter().map(AlvoRef::Aresta))
        .collect()
}

/// Todas as posições dos vértices, ordenadas: para ver que nada se mexeu.
fn posicoes(m: &ModeloLivre) -> Vec<String> {
    let mut v: Vec<String> = m
        .modelo()
        .vertices
        .values()
        .map(|x| format!("{:?}", x.p))
        .collect();
    v.sort();
    v
}

/// A aresta entre dois pontos (qualquer ordem): (id, grupo).
fn aresta_entre(m: &ModeloLivre, a: DVec3, b: DVec3) -> Option<(u32, Option<u32>)> {
    let md = m.modelo();
    let perto = |v: u32, q: DVec3| {
        md.vertices
            .get(&v)
            .is_some_and(|x| (x.p - q).length() < 1e-9)
    };
    md.edges
        .iter()
        .find(|(_, e)| (perto(e.a, a) && perto(e.b, b)) || (perto(e.a, b) && perto(e.b, a)))
        .map(|(k, e)| (*k, e.group))
}

/// A face do grupo `g` com todos os cantos em x = `x`.
fn face_em_x(m: &ModeloLivre, g: u32, x: f64) -> u32 {
    let md = m.modelo();
    md.faces
        .iter()
        .filter(|(_, f)| f.group == Some(g))
        .find(|(_, f)| {
            f.outer
                .iter()
                .all(|v| md.vertices.get(v).is_some_and(|q| (q.p.x - x).abs() < 1e-9))
        })
        .map(|(k, _)| *k)
        .expect("uma face no plano")
}

/// O retrato de um grupo e do que há dentro dele: grupos, faces, arestas e pontas, com ids, grupos e posições.
fn retrato(m: &ModeloLivre, g: u32) -> String {
    let md = m.modelo();
    let dentro = md.subtree(g);
    let mut linhas: Vec<String> = Vec::new();
    let mut pontas: BTreeSet<u32> = BTreeSet::new();
    for (id, grp) in &md.groups {
        if dentro.contains(id) {
            linhas.push(format!(
                "G{id} {} {:?} {} {}",
                grp.name, grp.parent, grp.hidden, grp.locked
            ));
        }
    }
    for (id, f) in &md.faces {
        if f.group.is_some_and(|x| dentro.contains(&x)) {
            linhas.push(format!("F{id} {:?} {:?} {:?}", f.group, f.outer, f.holes));
            pontas.extend(f.outer.iter().copied());
            pontas.extend(f.holes.iter().flatten().copied());
        }
    }
    for (id, e) in &md.edges {
        if e.group.is_some_and(|x| dentro.contains(&x)) {
            linhas.push(format!("A{id} {:?} {} {}", e.group, e.a, e.b));
            pontas.extend([e.a, e.b]);
        }
    }
    for v in pontas {
        linhas.push(format!("V{v} {:?}", md.vertices[&v].p));
    }
    linhas.join("\n")
}

/// O modelo inteiro em JSON: para ver que um recusado deixou tudo como estava.
fn fotografia(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("modelo em JSON")
}

#[test]
fn a1_duas_pecas_soltas_viram_um_grupo_com_duas_pecas() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let antes = posicoes(&m);
    let fa = faces_de(&m, a)[0];
    let fc = faces_de(&m, c)[0];
    let r = agrupar(&mut m, &[AlvoRef::Face(fa), AlvoRef::Face(fc)], None).expect("agrupa A e C");
    assert_eq!(r.pecas, 2);
    assert_eq!(r.linhas, 0);
    assert_eq!(m.modelo().faces.len(), 12);
    let g = GruposDoUsuario::de_modelo(m.modelo());
    assert_eq!(g.iter().count(), 1, "um grupo do usuário");
    let pai = g.grupo(r.grupo).expect("o grupo novo é do usuário");
    assert_eq!(pai.pecas.len(), 2);
    assert_eq!(posicoes(&m), antes, "as posições não mudam");
}

#[test]
fn a2_uma_face_so_vira_grupo_com_uma_peca() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let fa = faces_de(&m, a)[0];
    let r = agrupar(&mut m, &[AlvoRef::Face(fa)], None).expect("agrupa");
    assert_eq!(r.pecas, 1);
    let g = GruposDoUsuario::de_modelo(m.modelo());
    let pai = g.grupo(r.grupo).expect("o grupo novo é do usuário");
    assert_eq!(pai.pecas, vec![a]);
}

#[test]
fn a3_aresta_de_a_agrupa_a_caixa_inteira() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let ea = arestas_de(&m, a)[0];
    let r = agrupar(&mut m, &[AlvoRef::Aresta(ea)], None).expect("agrupa a aresta");
    assert_eq!(r.pecas, 1);
    let g = GruposDoUsuario::de_modelo(m.modelo());
    assert_eq!(g.grupo(r.grupo).expect("grupo do usuário").pecas, vec![a]);
}

#[test]
fn a3_vertice_de_a_agrupa_a_caixa_inteira() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let va = m
        .modelo()
        .vertices
        .iter()
        .find(|(_, v)| v.group == Some(a))
        .map(|(k, _)| *k)
        .expect("vértice da caixa");
    let r = agrupar(&mut m, &[AlvoRef::Vertice(va)], None).expect("agrupa o vértice");
    assert_eq!(r.pecas, 1);
    let g = GruposDoUsuario::de_modelo(m.modelo());
    assert_eq!(g.grupo(r.grupo).expect("grupo do usuário").pecas, vec![a]);
}

#[test]
fn a4_linhas_presas_vao_junto_e_a_solta_longe_fica() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    // uma linha sai do canto do topo, a seguinte sai dela, e uma linha fica apoiada no meio do topo (z = 0,7)
    desenho::desenhar_linha(&mut m, Some(a), p(0.0, 0.0, 0.7), p(-0.3, -0.3, 0.7), None)
        .expect("linha 1");
    desenho::desenhar_linha(
        &mut m,
        Some(a),
        p(-0.3, -0.3, 0.7),
        p(-0.6, -0.3, 0.7),
        None,
    )
    .expect("linha 2");
    desenho::desenhar_linha(&mut m, Some(a), p(0.3, 0.1, 0.7), p(0.3, 0.4, 0.7), None)
        .expect("linha apoiada");
    desenho::desenhar_linha(&mut m, None, p(5.0, 5.0, 0.0), p(5.3, 5.0, 0.0), None)
        .expect("linha longe");
    let fa = faces_de(&m, a)[0];
    let r = agrupar(&mut m, &[AlvoRef::Face(fa)], None).expect("agrupa");
    assert_eq!(r.linhas, 3);
    let dentro = m.modelo().subtree(r.grupo);
    for (x, y) in [
        (p(0.0, 0.0, 0.7), p(-0.3, -0.3, 0.7)),
        (p(-0.3, -0.3, 0.7), p(-0.6, -0.3, 0.7)),
        (p(0.3, 0.1, 0.7), p(0.3, 0.4, 0.7)),
    ] {
        let (_, gr) = aresta_entre(&m, x, y).expect("a linha existe");
        assert!(gr.is_some_and(|g| dentro.contains(&g)), "a linha vai junto");
    }
    let (_, gr_longe) = aresta_entre(&m, p(5.0, 5.0, 0.0), p(5.3, 5.0, 0.0)).expect("linha longe");
    assert_eq!(gr_longe, None, "a linha longe fica solta");
}

#[test]
fn a5_so_linha_so_instancia_ou_nada_recusa_sem_mudar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    // linha solta longe da caixa: não toca nenhuma face, então é uma unidade só de linha
    let l1 = desenho::desenhar_linha(&mut m, None, p(5.0, 5.0, 0.0), p(5.3, 5.0, 0.0), None)
        .expect("linha")
        .arestas[0];
    let antes = fotografia(&m);
    assert_eq!(
        agrupar(&mut m, &[AlvoRef::Aresta(l1)], None),
        Err(ErroAgrupar::NadaEscolhido)
    );
    assert_eq!(fotografia(&m), antes, "só linha: nada muda");
    let i = instancia_solta(&mut m);
    let antes = fotografia(&m);
    assert_eq!(
        agrupar(&mut m, &[AlvoRef::Instancia(i)], None),
        Err(ErroAgrupar::NadaEscolhido)
    );
    assert_eq!(fotografia(&m), antes, "só instância: nada muda");
    assert_eq!(agrupar(&mut m, &[], None), Err(ErroAgrupar::NadaEscolhido));
    assert_eq!(fotografia(&m), antes, "vazio: nada muda");
    let fa = faces_de(&m, a)[0];
    let r = agrupar(&mut m, &[AlvoRef::Face(fa), AlvoRef::Instancia(i)], None)
        .expect("a face e a instância entram");
    assert_eq!(r.pecas, 2);
}

#[test]
fn a6_grupo_inteiro_ou_as_pecas_de_p_ja_sao_um_grupo() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let pai = grupo(&mut m, &[a, c], "P");
    let antes = fotografia(&m);
    assert_eq!(
        agrupar(&mut m, &[AlvoRef::Grupo(pai)], None),
        Err(ErroAgrupar::JaEGrupo)
    );
    assert_eq!(fotografia(&m), antes);
    let mut todos = alvos_de(&m, a);
    todos.extend(alvos_de(&m, c));
    assert_eq!(agrupar(&mut m, &todos, None), Err(ErroAgrupar::JaEGrupo));
    assert_eq!(fotografia(&m), antes);
    let uma_de_cada = [
        AlvoRef::Face(faces_de(&m, a)[0]),
        AlvoRef::Face(faces_de(&m, c)[0]),
    ];
    assert_eq!(
        agrupar(&mut m, &uma_de_cada, None),
        Err(ErroAgrupar::JaEGrupo)
    );
    assert_eq!(fotografia(&m), antes);
}

#[test]
fn a7_face_de_a_e_solta_d_viram_grupo_e_p_segue_com_c() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let d = caixa_solta(&mut m, 5.0);
    let pai = grupo(&mut m, &[a, c], "P");
    let fa = faces_de(&m, a)[0];
    let fd = faces_de(&m, d)[0];
    let r = agrupar(&mut m, &[AlvoRef::Face(fa), AlvoRef::Face(fd)], None).expect("agrupa");
    assert_eq!(r.pecas, 2);
    let md = m.modelo();
    assert!(md.groups.contains_key(&pai), "P segue com o mesmo id");
    assert_eq!(md.groups[&a].parent, Some(r.grupo));
    assert_eq!(md.groups[&d].parent, Some(r.grupo));
    assert_eq!(md.groups[&c].parent, Some(pai));
}

#[test]
fn a7b_quando_todas_as_pecas_de_p_saem_p_some() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let d = caixa_solta(&mut m, 5.0);
    let pai = grupo(&mut m, &[a, c], "P");
    let alvos = [
        AlvoRef::Face(faces_de(&m, a)[0]),
        AlvoRef::Face(faces_de(&m, c)[0]),
        AlvoRef::Face(faces_de(&m, d)[0]),
    ];
    let r = agrupar(&mut m, &alvos, None).expect("agrupa");
    assert_eq!(r.pecas, 3);
    assert!(!m.modelo().groups.contains_key(&pai), "P some");
}

#[test]
fn a8_grupo_p_mais_solta_vira_tres_pecas_e_p_some() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let d = caixa_solta(&mut m, 5.0);
    let pai = grupo(&mut m, &[a, c], "P");
    let fd = faces_de(&m, d)[0];
    let r = agrupar(&mut m, &[AlvoRef::Grupo(pai), AlvoRef::Face(fd)], None).expect("agrupa");
    assert_eq!(r.pecas, 3);
    assert!(!m.modelo().groups.contains_key(&pai), "P some");
    let md = m.modelo();
    assert_eq!(md.groups[&a].parent, Some(r.grupo));
    assert_eq!(md.groups[&c].parent, Some(r.grupo));
    let g = GruposDoUsuario::de_modelo(md);
    let mut pecas = g.grupo(r.grupo).expect("grupo do usuário").pecas.clone();
    pecas.sort();
    let mut esperadas = vec![a, c, d];
    esperadas.sort();
    assert_eq!(pecas, esperadas);
}

#[test]
fn a9_grupo_bloqueado_recusa_sem_mudar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let pai = grupo(&mut m, &[a, c], "P");
    m.operar(None, |r| {
        r.groups.get_mut(&a).expect("A").locked = true;
        Ok(())
    })
    .expect("trava A");
    let antes = fotografia(&m);
    let fa = faces_de(&m, a)[0];
    assert_eq!(
        agrupar(&mut m, &[AlvoRef::Face(fa)], None),
        Err(ErroAgrupar::Bloqueado)
    );
    assert_eq!(
        agrupar(&mut m, &[AlvoRef::Grupo(pai)], None),
        Err(ErroAgrupar::PecaBloqueadaNoGrupo)
    );
    assert_eq!(fotografia(&m), antes, "modelo idêntico");
}

#[test]
fn a10_faces_encostadas_agrupadas_e_o_puxar_nao_sobrepoe() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let b = caixa_solta(&mut m, 0.6);
    let fa = face_em_x(&m, a, 0.6);
    let fb = face_em_x(&m, b, 0.6);
    let r = agrupar(&mut m, &[AlvoRef::Face(fa), AlvoRef::Face(fb)], None).expect("agrupa");
    assert_eq!(r.pecas, 2);
    let fa_voltada = face_em_x(&m, a, 0.6);
    let res = puxar(&mut m, fa_voltada, 0.2, None);
    assert!(
        !matches!(res, Err(ErroPuxar::Sobreposto)),
        "o puxar não pode sobrepor: {:?}",
        res.as_ref().err()
    );
    let puxado = res.expect("o puxar dá Ok");
    assert!(puxado.mudou, "o puxar tem de mudar o modelo");
}

#[test]
fn a11_ida_e_volta_pela_geometria_mantem_o_grupo() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let alvos = [
        AlvoRef::Face(faces_de(&m, a)[0]),
        AlvoRef::Face(faces_de(&m, c)[0]),
    ];
    let r = agrupar(&mut m, &alvos, None).expect("agrupa");
    let antes = retrato(&m, r.grupo);
    let geo = para_geometria(&m).expect("vira geometria");
    let (volta, reparos) = de_geometria(&geo).expect("volta do arquivo");
    assert!(reparos.is_empty(), "0 reparos");
    assert_eq!(retrato(&volta, r.grupo), antes, "mesmo grupo");
}

#[test]
fn a12_grupo_automatico_com_duas_caixas_divide_so_a_caixa_agrupada() {
    let mut m = ModeloLivre::novo();
    let h = caixa_solta(&mut m, 0.0);
    caixa_grande_direta_em(&mut m, h, 2.0);
    assert_eq!(faces_de(&m, h).len(), 12, "H tem as duas caixas");
    let face = face_em_x(&m, h, 0.0);
    let r = agrupar(&mut m, &[AlvoRef::Face(face)], None).expect("agrupa");
    assert_eq!(r.pecas, 1);
    assert_ne!(r.grupo, h, "o grupo novo é outro id");
    let novo = filho_de(&m, r.grupo);
    assert_eq!(faces_de(&m, novo).len(), 6, "a caixa agrupada: 6 faces");
    assert_eq!(arestas_de(&m, novo).len(), 12, "com as 12 arestas dela");
    assert_eq!(
        faces_de(&m, h).len(),
        6,
        "H segue com as 6 faces da segunda caixa"
    );
    assert_eq!(arestas_de(&m, h).len(), 12, "com as 12 arestas dela");
    face_em_x(&m, h, 2.0);
    assert!(
        m.modelo()
            .groups
            .get(&h)
            .is_some_and(|g| g.parent.is_none()),
        "H continua na raiz, sem pai"
    );
}

/// O único grupo filho direto de `pai` (a peça que o `agrupar` criou dentro do grupo novo).
fn filho_de(m: &ModeloLivre, pai: u32) -> u32 {
    let filhos: Vec<u32> = m
        .modelo()
        .groups
        .iter()
        .filter(|(_, g)| g.parent == Some(pai))
        .map(|(k, _)| *k)
        .collect();
    assert_eq!(filhos.len(), 1, "um filho direto só");
    filhos[0]
}

/// Põe a caixa de 0,6 m com o canto em (x, 0, 0) direto no grupo `g`, pela mesma montagem de `caixa_direta_em`.
fn caixa_grande_direta_em(m: &mut ModeloLivre, g: u32, x: f64) {
    m.operar(None, |r| {
        let tmp = csg::to_group(r, &caixa(x, 0.0, 0.0, 0.6, 0.6, 0.6), "Tmp")?;
        for f in r.faces.values_mut() {
            if f.group == Some(tmp) {
                f.group = Some(g);
            }
        }
        for e in r.edges.values_mut() {
            if e.group == Some(tmp) {
                e.group = Some(g);
            }
        }
        for v in r.vertices.values_mut() {
            if v.group == Some(tmp) {
                v.group = Some(g);
            }
        }
        r.groups.remove(&tmp);
        Ok(())
    })
    .expect("caixa grande direta de teste");
}

// --------------------------------------------------------------------------- desagrupar (passo 3, D1 a D10 e T)

/// Uma classe posta no id dado (o núcleo recusa classe de id que não é grupo nem instância).
fn com_classe(m: &mut ModeloLivre, id: u32) {
    m.operar(None, |x| {
        x.classes.insert(id, "estante".into());
        Ok(())
    })
    .expect("classe de teste");
}

/// Põe uma caixa direta no grupo `g`: o grupo temporário dela passa para `g` (faces, arestas e pontas).
fn caixa_direta_em(m: &mut ModeloLivre, g: u32, x: f64) {
    m.operar(None, |r| {
        let tmp = csg::to_group(r, &caixa(x, 0.0, 0.0, 0.3, 0.3, 0.3), "Tmp")?;
        for f in r.faces.values_mut() {
            if f.group == Some(tmp) {
                f.group = Some(g);
            }
        }
        for e in r.edges.values_mut() {
            if e.group == Some(tmp) {
                e.group = Some(g);
            }
        }
        for v in r.vertices.values_mut() {
            if v.group == Some(tmp) {
                v.group = Some(g);
            }
        }
        r.groups.remove(&tmp);
        Ok(())
    })
    .expect("caixa direta de teste");
}

/// Trava ou destrava um grupo.
fn trancar(m: &mut ModeloLivre, g: u32, travado: bool) {
    m.operar(None, |x| {
        x.groups.get_mut(&g).expect("grupo de teste").locked = travado;
        Ok(())
    })
    .expect("trava de teste");
}

/// Só a geometria (faces, arestas e posições), sem os ids de grupo: para ver que nada se mexeu.
fn geometria(m: &ModeloLivre) -> String {
    let md = m.modelo();
    let mut linhas: Vec<String> = Vec::new();
    for (k, f) in &md.faces {
        linhas.push(format!("F{k} {:?} {:?}", f.outer, f.holes));
    }
    for (k, e) in &md.edges {
        linhas.push(format!("A{k} {} {}", e.a, e.b));
    }
    for (k, v) in &md.vertices {
        linhas.push(format!("V{k} {:?}", v.p));
    }
    linhas.join("\n")
}

fn ids_de_grupos(m: &ModeloLivre) -> BTreeSet<u32> {
    m.modelo().groups.keys().copied().collect()
}

/// D1: P com A e C soltas: as duas saem, nenhum grupo sobra.
#[test]
fn d1_p_de_a_e_c_solta_as_duas_e_nao_sobra_grupo() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let p = grupo(&mut m, &[a, c], "P");
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 0
        }
    );
    assert!(m.modelo().groups.is_empty(), "nenhum grupo sobra");
    assert!(
        m.modelo().faces.values().all(|f| f.group.is_none()),
        "as faces ficam soltas"
    );
}

/// D2: P com A e B encostadas: as duas ficam com grupo próprio, sem pai, e P some.
#[test]
fn d2_p_de_a_e_b_encostadas_ficam_com_grupo_proprio() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let b = caixa_solta(&mut m, 0.6);
    let p = grupo(&mut m, &[a, b], "P");
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 2
        }
    );
    assert!(!m.modelo().groups.contains_key(&p), "P some");
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([a, b]));
    assert!(
        m.modelo().groups.values().all(|g| g.parent.is_none()),
        "sem pai"
    );
}

/// D3: P com A e C, e uma caixa solta D encostada em C: C fica grupo, A sai, D fica como estava.
#[test]
fn d3_caixa_solta_encostada_em_c_so_c_fica() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let d = caixa_solta(&mut m, 2.6);
    let p = grupo(&mut m, &[a, c], "P");
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 1
        }
    );
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([c, d]));
}

/// D4: dois grupos de uma vez, cada um com uma peça, e as duas peças se encostam: duas separadas.
#[test]
fn d4_dois_grupos_de_uma_vez_contam_os_dois() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let b = caixa_solta(&mut m, 0.6);
    let p1 = grupo(&mut m, &[a], "P1");
    let p2 = grupo(&mut m, &[b], "P2");
    let res = desagrupar(&mut m, &[p1, p2], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 2,
            separadas: 2
        }
    );
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([a, b]));
}

/// D5: P bloqueado, ou uma peça bloqueada dentro dele: recusa e o modelo fica igual.
#[test]
fn d5_grupo_ou_peca_bloqueada_recusa_sem_mudar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let p = grupo(&mut m, &[a, c], "P");
    trancar(&mut m, p, true);
    let antes = fotografia(&m);
    assert_eq!(
        desagrupar(&mut m, &[p], None),
        Err(ErroDesagrupar::Bloqueado)
    );
    assert_eq!(fotografia(&m), antes, "P bloqueado: nada muda");
    trancar(&mut m, p, false);
    trancar(&mut m, c, true);
    let antes = fotografia(&m);
    assert_eq!(
        desagrupar(&mut m, &[p], None),
        Err(ErroDesagrupar::PecaBloqueadaNoGrupo)
    );
    assert_eq!(fotografia(&m), antes, "peça bloqueada dentro: nada muda");
}

/// D6: id que não é grupo do usuário, e lista vazia: `NadaEscolhido`, e o modelo fica igual.
#[test]
fn d6_id_que_nao_e_grupo_do_usuario_e_lista_vazia_recusam() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let _p = grupo(&mut m, &[a, c], "P");
    let antes = fotografia(&m);
    assert_eq!(
        desagrupar(&mut m, &[a], None),
        Err(ErroDesagrupar::NadaEscolhido),
        "a peça automática não é grupo do usuário"
    );
    assert_eq!(
        desagrupar(&mut m, &[9999], None),
        Err(ErroDesagrupar::NadaEscolhido)
    );
    assert_eq!(
        desagrupar(&mut m, &[], None),
        Err(ErroDesagrupar::NadaEscolhido)
    );
    assert_eq!(fotografia(&m), antes, "nada muda");
}

/// D7: filho oculto e filho com etiqueta continuam grupos, o oculto continua oculto, e não contam como separados.
#[test]
fn d7_filho_oculto_e_filho_com_etiqueta_continuam_grupos() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let p = grupo(&mut m, &[a, c], "P");
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("A").hidden = true;
        x.groups.get_mut(&c).expect("C").tag = Some("Gaveta".to_string());
        Ok(())
    })
    .expect("ocultar e etiquetar de teste");
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 0
        }
    );
    let md = m.modelo();
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([a, c]));
    assert!(md.groups[&a].hidden, "o oculto continua oculto");
    assert_eq!(md.groups[&c].tag.as_deref(), Some("Gaveta"));
    assert!(md.groups.values().all(|g| g.parent.is_none()));
}

/// D8: a classe presa a P sai junto com P.
#[test]
fn d8_classe_presa_ao_p_sai_com_ele() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let p = grupo(&mut m, &[a, c], "P");
    com_classe(&mut m, p);
    desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert!(!m.modelo().classes.contains_key(&p), "a classe de P sai");
}

/// D9: geometria direta em P e instância em P: a geometria fica solta (não encosta) e a instância fica sem pai.
#[test]
fn d9_geometria_direta_e_instancia_em_p() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let p = grupo(&mut m, &[a, c], "P");
    caixa_direta_em(&mut m, p, 5.0);
    let i = instancia_solta(&mut m);
    m.operar(None, |x| {
        x.instances.get_mut(&i).expect("instância").parent = Some(p);
        Ok(())
    })
    .expect("instância em P de teste");
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 0
        }
    );
    let md = m.modelo();
    assert!(
        md.instances[&i].parent.is_none(),
        "a instância fica sem pai"
    );
    assert!(
        md.faces.values().all(|f| f.group.is_none()),
        "a geometria direta fica solta"
    );
}

/// D10: agrupar A e C e desfazer devolve as mesmas faces, arestas e posições.
#[test]
fn d10_agrupar_e_desagrupar_devolve_a_mesma_geometria() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let antes = geometria(&m);
    let alvos: Vec<AlvoRef> = [alvos_de(&m, a), alvos_de(&m, c)].concat();
    let g = agrupar(&mut m, &alvos, None).expect("agrupar");
    desagrupar(&mut m, &[g.grupo], None).expect("desagrupar");
    assert_eq!(geometria(&m), antes, "a geometria volta igual");
    assert!(m.modelo().groups.is_empty(), "nenhum grupo sobra");
}

/// T: tempo de agrupar e desagrupar 770 caixas soltas. Só em release (`cargo test --release tempo -- --nocapture`).
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release --test agrupar tempo -- --nocapture"
)]
fn tempo_770_caixas_agrupadas_e_desagrupadas() {
    let mut m = ModeloLivre::novo();
    let grupos: Vec<u32> = m
        .operar(None, |r| {
            let mut ids = Vec::new();
            for i in 0..770 {
                let x = i as f64 * 0.8;
                ids.push(csg::to_group(
                    r,
                    &caixa(x, 0.0, 0.0, 0.6, 0.5, 0.7),
                    "Peça",
                )?);
            }
            Ok(ids)
        })
        .expect("770 caixas de teste");
    let alvos: Vec<AlvoRef> = grupos.iter().flat_map(|g| alvos_de(&m, *g)).collect();
    let inicio = std::time::Instant::now();
    let agr = agrupar(&mut m, &alvos, None).expect("agrupar 770");
    let t_agrupar = inicio.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(agr.pecas, 770);
    let inicio = std::time::Instant::now();
    let des = desagrupar(&mut m, &[agr.grupo], None).expect("desagrupar 770");
    let t_desagrupar = inicio.elapsed().as_secs_f64() * 1000.0;
    eprintln!("770 caixas: agrupar {t_agrupar:.1} ms, desagrupar {t_desagrupar:.1} ms");
    assert_eq!(
        des,
        Desagrupado {
            grupos: 1,
            separadas: 0
        }
    );
}

// --------------------------------------------------------------------------- rodada 1 de correção (R1 a R7)

/// Um grupo sem nada dentro, com o pai dado. Devolve o id dele (o próximo livre, como o núcleo dá).
fn grupo_vazio(m: &mut ModeloLivre, nome: &str, pai: Option<u32>) -> u32 {
    m.operar(None, |r| {
        let id = r.next_id + 1;
        r.next_id = id;
        r.groups.insert(
            id,
            Group {
                name: nome.to_string(),
                parent: pai,
                ..Default::default()
            },
        );
        Ok(id)
    })
    .expect("grupo vazio de teste")
}

/// Põe o grupo `filho` dentro de `pai`.
fn pendurar(m: &mut ModeloLivre, filho: u32, pai: u32) {
    m.operar(None, |x| {
        x.groups.get_mut(&filho).expect("grupo de teste").parent = Some(pai);
        Ok(())
    })
    .expect("pendura de teste");
}

/// Põe a instância `i` dentro do grupo `g`.
fn pendurar_instancia(m: &mut ModeloLivre, i: u32, g: u32) {
    m.operar(None, |x| {
        x.instances.get_mut(&i).expect("instância de teste").parent = Some(g);
        Ok(())
    })
    .expect("pendura de teste");
}

/// Põe a etiqueta `tag` no grupo `g`.
fn etiquetar(m: &mut ModeloLivre, g: u32, tag: &str) {
    m.operar(None, |x| {
        x.groups.get_mut(&g).expect("grupo de teste").tag = Some(tag.to_string());
        Ok(())
    })
    .expect("etiqueta de teste");
}

/// Oculta o grupo `g`.
fn ocultar(m: &mut ModeloLivre, g: u32) {
    m.operar(None, |x| {
        x.groups.get_mut(&g).expect("grupo de teste").hidden = true;
        Ok(())
    })
    .expect("ocultar de teste");
}

/// Caixa de 0,6 × 0,5 × 0,7 com o canto em (x, 0, 0), solta de verdade: faces, arestas e vértices sem grupo (o grupo
/// temporário dela sai com `ungroup`).
fn caixa_sem_grupo(m: &mut ModeloLivre, x: f64) {
    m.operar(None, |r| {
        let tmp = csg::to_group(r, &caixa(x, 0.0, 0.0, 0.6, 0.5, 0.7), "Tmp")?;
        r.ungroup(tmp)?;
        Ok(())
    })
    .expect("caixa solta de teste");
}

/// As faces sem grupo cujos cantos estão todos em x = `x`.
fn faces_soltas_em_x(m: &ModeloLivre, x: f64) -> Vec<u32> {
    let md = m.modelo();
    md.faces
        .iter()
        .filter(|(_, f)| f.group.is_none())
        .filter(|(_, f)| {
            f.outer
                .iter()
                .all(|v| md.vertices.get(v).is_some_and(|q| (q.p.x - x).abs() < 1e-9))
        })
        .map(|(k, _)| *k)
        .collect()
}

/// Cada peça filha de `pai` tem as 6 faces, as 12 arestas e os 8 vértices da caixa, todos com o grupo dela: nada de
/// vértice ou aresta fica de fora da peça.
fn conferir_pecas(m: &ModeloLivre, pai: u32) {
    let md = m.modelo();
    let pecas: Vec<u32> = md
        .groups
        .iter()
        .filter(|(_, g)| g.parent == Some(pai))
        .map(|(k, _)| *k)
        .collect();
    assert!(!pecas.is_empty(), "o grupo novo tem peças");
    for p in pecas {
        let faces = md.faces.values().filter(|f| f.group == Some(p)).count();
        let arestas = md.edges.values().filter(|e| e.group == Some(p)).count();
        let vertices = md.vertices.values().filter(|v| v.group == Some(p)).count();
        assert_eq!(
            (faces, arestas, vertices),
            (6, 12, 8),
            "peça {p}: faces, arestas e vértices com o grupo dela"
        );
    }
}

/// R2 / A13: P só com linhas: `Grupo(P)` já é um grupo do usuário inteiro, e nada muda.
#[test]
fn a13_grupo_so_com_linhas_ja_e_grupo() {
    let mut m = ModeloLivre::novo();
    let pai = grupo_vazio(&mut m, "P", None);
    let a = grupo_vazio(&mut m, "A", Some(pai));
    desenho::desenhar_linha(&mut m, Some(a), p(0.0, 0.0, 0.0), p(0.3, 0.0, 0.0), None)
        .expect("linha de teste");
    let antes = fotografia(&m);
    assert_eq!(
        agrupar(&mut m, &[AlvoRef::Grupo(pai)], None),
        Err(ErroAgrupar::JaEGrupo)
    );
    assert_eq!(fotografia(&m), antes, "modelo idêntico");
}

/// R2 / A14: P > Q, e Q só tem uma instância: `Grupo(P)` já é um grupo do usuário inteiro, e nada muda.
#[test]
fn a14_grupo_so_com_instancia_no_filho_ja_e_grupo() {
    let mut m = ModeloLivre::novo();
    let pai = grupo_vazio(&mut m, "P", None);
    let q = grupo_vazio(&mut m, "Q", Some(pai));
    let i = instancia_solta(&mut m);
    pendurar_instancia(&mut m, i, q);
    let antes = fotografia(&m);
    assert_eq!(
        agrupar(&mut m, &[AlvoRef::Grupo(pai)], None),
        Err(ErroAgrupar::JaEGrupo)
    );
    assert_eq!(fotografia(&m), antes, "modelo idêntico");
}

/// R6 / A15: H (grupo automático) com duas caixas, uma face de cada: H fica vazio e sai; o grupo novo tem 2 peças.
#[test]
fn a15_grupo_automatico_que_fica_vazio_sai_na_mesma_operacao() {
    let mut m = ModeloLivre::novo();
    let h = caixa_solta(&mut m, 0.0);
    caixa_grande_direta_em(&mut m, h, 2.0);
    let alvos = [
        AlvoRef::Face(face_em_x(&m, h, 0.0)),
        AlvoRef::Face(face_em_x(&m, h, 2.0)),
    ];
    let r = agrupar(&mut m, &alvos, None).expect("agrupa");
    assert_eq!(r.pecas, 2);
    assert!(!m.modelo().groups.contains_key(&h), "H ficou vazio e sai");
}

/// R3 / A1s: duas caixas soltas de verdade viram um grupo com duas peças, e cada peça leva as suas faces, arestas e
/// vértices (o grupo de cada um muda, não só a face).
#[test]
fn a1s_pecas_soltas_de_verdade_levam_faces_arestas_e_vertices() {
    let mut m = ModeloLivre::novo();
    caixa_sem_grupo(&mut m, 0.0);
    caixa_sem_grupo(&mut m, 2.0);
    let alvos = [
        AlvoRef::Face(faces_soltas_em_x(&m, 0.0)[0]),
        AlvoRef::Face(faces_soltas_em_x(&m, 2.0)[0]),
    ];
    let r = agrupar(&mut m, &alvos, None).expect("agrupa");
    assert_eq!((r.pecas, r.linhas), (2, 0));
    assert_eq!(m.modelo().faces.len(), 12, "as 12 faces das duas caixas");
    conferir_pecas(&m, r.grupo);
}

/// R3 / A4s: linhas soltas presas à caixa solta vão junto; a linha solta longe fica solta.
#[test]
fn a4s_linhas_soltas_presas_vao_junto_e_a_solta_longe_fica() {
    let mut m = ModeloLivre::novo();
    caixa_sem_grupo(&mut m, 0.0);
    desenho::desenhar_linha(&mut m, None, p(0.0, 0.0, 0.7), p(-0.3, -0.3, 0.7), None)
        .expect("linha 1");
    desenho::desenhar_linha(&mut m, None, p(-0.3, -0.3, 0.7), p(-0.6, -0.3, 0.7), None)
        .expect("linha 2");
    desenho::desenhar_linha(&mut m, None, p(0.3, 0.1, 0.7), p(0.3, 0.4, 0.7), None)
        .expect("linha apoiada");
    desenho::desenhar_linha(&mut m, None, p(5.0, 5.0, 0.0), p(5.3, 5.0, 0.0), None)
        .expect("linha longe");
    let qualquer_face = *m.modelo().faces.keys().next().expect("uma face");
    let r = agrupar(&mut m, &[AlvoRef::Face(qualquer_face)], None).expect("agrupa");
    assert_eq!(r.linhas, 3);
    let dentro = m.modelo().subtree(r.grupo);
    for (x, y) in [
        (p(0.0, 0.0, 0.7), p(-0.3, -0.3, 0.7)),
        (p(-0.3, -0.3, 0.7), p(-0.6, -0.3, 0.7)),
        (p(0.3, 0.1, 0.7), p(0.3, 0.4, 0.7)),
    ] {
        let (_, gr) = aresta_entre(&m, x, y).expect("a linha existe");
        assert!(gr.is_some_and(|g| dentro.contains(&g)), "a linha vai junto");
    }
    let (_, gr_longe) = aresta_entre(&m, p(5.0, 5.0, 0.0), p(5.3, 5.0, 0.0)).expect("linha longe");
    assert_eq!(gr_longe, None, "a linha longe fica solta");
}

/// R3 / A10s: duas caixas soltas encostadas, com vértices próprios. Solta, o puxar de 0,2 m para a outra é recusado;
/// agrupadas, o mesmo puxar dá Ok e muda o modelo.
#[test]
fn a10s_caixas_soltas_encostadas_recusam_o_puxar_e_agrupadas_aceitam() {
    let mut m = ModeloLivre::novo();
    caixa_sem_grupo(&mut m, 0.0);
    caixa_sem_grupo(&mut m, 0.6);
    let no_plano = m
        .modelo()
        .vertices
        .values()
        .filter(|v| (v.p.x - 0.6).abs() < 1e-9)
        .count();
    assert_eq!(
        no_plano, 8,
        "as duas caixas têm vértices próprios em x = 0,6"
    );
    let faces = faces_soltas_em_x(&m, 0.6);
    assert_eq!(faces.len(), 2, "uma face de cada caixa");
    // a caixa A foi criada primeiro: a face de id menor é a dela
    let fa = *faces.iter().min().expect("face de A");
    assert!(
        matches!(puxar(&mut m, fa, 0.2, None), Err(ErroPuxar::Sobreposto)),
        "solta, o puxar sobrepõe e é recusado"
    );
    let r = agrupar(
        &mut m,
        &[AlvoRef::Face(faces[0]), AlvoRef::Face(faces[1])],
        None,
    )
    .expect("agrupa");
    assert_eq!(r.pecas, 2);
    let puxado = puxar(&mut m, fa, 0.2, None).expect("agrupado, o puxar dá Ok");
    assert!(puxado.mudou, "o puxar muda o modelo");
}

/// R1 / D11: P = {A, B} encostadas, e B tem etiqueta: B não é candidata, e A encosta nela, então A fica grupo.
#[test]
fn d11_irmao_com_etiqueta_continua_grupo_e_a_encosta_nele() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let b = caixa_solta(&mut m, 0.6);
    let p = grupo(&mut m, &[a, b], "P");
    etiquetar(&mut m, b, "Gaveta");
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 1
        }
    );
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([a, b]));
}

/// R1 / D12: P > {A, Q > {B}}, e A encosta em B, que está dentro do filho Q: A fica grupo.
#[test]
fn d12_a_encosta_em_b_que_esta_dentro_de_um_filho_fica_grupo() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let b = caixa_solta(&mut m, 0.6);
    let p = grupo_vazio(&mut m, "P", None);
    let q = grupo_vazio(&mut m, "Q", Some(p));
    pendurar(&mut m, a, p);
    pendurar(&mut m, b, q);
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 1
        }
    );
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([a, q, b]));
}

/// R7 / D13: P com etiqueta "Cozinha": o filho sem etiqueta pega "Cozinha"; o que tem "Gaveta" fica com a sua.
#[test]
fn d13_filho_sem_etiqueta_herda_a_do_p() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let b = caixa_solta(&mut m, 2.0);
    let p = grupo(&mut m, &[a, b], "P");
    etiquetar(&mut m, p, "Cozinha");
    etiquetar(&mut m, b, "Gaveta");
    desagrupar(&mut m, &[p], None).expect("desagrupar");
    let md = m.modelo();
    assert_eq!(md.groups[&a].tag.as_deref(), Some("Cozinha"));
    assert_eq!(md.groups[&b].tag.as_deref(), Some("Gaveta"));
}

/// R7 / D13b: P oculto: os filhos ficam ocultos e continuam grupos (P oculto não deixa soltar ninguém).
#[test]
fn d13b_p_oculto_deixa_os_filhos_ocultos() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let p = grupo(&mut m, &[a, c], "P");
    ocultar(&mut m, p);
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 0
        }
    );
    let md = m.modelo();
    assert!(
        md.groups[&a].hidden && md.groups[&c].hidden,
        "os filhos ficam ocultos"
    );
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([a, c]));
}

/// R3 / D3s: P = {A, C} soltas de verdade, e uma caixa solta D encostada em C: só C fica grupo.
#[test]
fn d3s_caixa_solta_de_verdade_encostada_em_c_so_c_fica() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    caixa_sem_grupo(&mut m, 2.6);
    let p = grupo(&mut m, &[a, c], "P");
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 1
        }
    );
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([c]));
}

/// R3 / D3s: P = {A, C}, e uma linha solta encosta em C (sai da face dela, sem cortar a face): só C fica grupo.
#[test]
fn d3s_linha_solta_encostada_em_c_so_c_fica() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    desenho::desenhar_linha(&mut m, None, p(2.6, 0.1, 0.1), p(2.9, 0.1, 0.1), None)
        .expect("linha solta");
    let p = grupo(&mut m, &[a, c], "P");
    let res = desagrupar(&mut m, &[p], None).expect("desagrupar");
    assert_eq!(
        res,
        Desagrupado {
            grupos: 1,
            separadas: 1
        }
    );
    assert_eq!(ids_de_grupos(&m), BTreeSet::from([c]));
}

/// R3 / T1: 770 caixas soltas de verdade, todas as faces escolhidas: agrupar. Só em release.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release --locked -p modelo_livre --test agrupar tempo -- --nocapture"
)]
fn tempo_770_caixas_soltas_agrupar() {
    let mut m = ModeloLivre::novo();
    m.operar(None, |r| {
        for i in 0..770 {
            let x = i as f64 * 0.8;
            let tmp = csg::to_group(r, &caixa(x, 0.0, 0.0, 0.6, 0.5, 0.7), "Tmp")?;
            r.ungroup(tmp)?;
        }
        Ok(())
    })
    .expect("770 caixas soltas de teste");
    let alvos: Vec<AlvoRef> = m.modelo().faces.keys().map(|f| AlvoRef::Face(*f)).collect();
    let inicio = std::time::Instant::now();
    let agr = agrupar(&mut m, &alvos, None).expect("agrupar 770 soltas");
    let t = inicio.elapsed().as_secs_f64() * 1000.0;
    eprintln!("770 caixas soltas: agrupar {t:.1} ms");
    assert_eq!(agr.pecas, 770);
}

/// R3 / T2: um `Grupo(P)` com 770 caixas e mais uma solta: agrupar. Só em release.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release --locked -p modelo_livre --test agrupar tempo -- --nocapture"
)]
fn tempo_grupo_p_de_770_mais_uma_solta() {
    let mut m = ModeloLivre::novo();
    let filhos: Vec<u32> = m
        .operar(None, |r| {
            let mut ids = Vec::new();
            for i in 0..770 {
                let x = i as f64 * 0.8;
                ids.push(csg::to_group(
                    r,
                    &caixa(x, 0.0, 0.0, 0.6, 0.5, 0.7),
                    "Peça",
                )?);
            }
            Ok(ids)
        })
        .expect("770 caixas de teste");
    let pai = grupo(&mut m, &filhos, "P");
    // longe das 770 caixas (que vão de x = 0 a x = 615 m), dentro do limite de 1000 m do modelo
    caixa_sem_grupo(&mut m, -5.0);
    let solta: u32 = m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.group.is_none())
        .map(|(k, _)| *k)
        .expect("a solta");
    let inicio = std::time::Instant::now();
    let agr = agrupar(&mut m, &[AlvoRef::Grupo(pai), AlvoRef::Face(solta)], None)
        .expect("agrupar P e a solta");
    let t = inicio.elapsed().as_secs_f64() * 1000.0;
    eprintln!("Grupo(P) de 770 mais uma solta: agrupar {t:.1} ms");
    assert_eq!(agr.pecas, 771);
}

/// Prazo zero: agrupar e desagrupar recusam com `PrazoEstourado` e o modelo fica igual (como `j21_prazo_zero_recusa`).
#[test]
fn prazo_zero_recusa_agrupar_e_desagrupar_sem_mudar_nada() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let antes = fotografia(&m);
    let fa = faces_de(&m, a)[0];
    let fc = faces_de(&m, c)[0];
    let alvos = [AlvoRef::Face(fa), AlvoRef::Face(fc)];
    let erro = agrupar(&mut m, &alvos, Some(Duration::ZERO)).expect_err("prazo zero");
    assert_eq!(erro, ErroAgrupar::Livre(ErroLivre::PrazoEstourado));
    assert_eq!(fotografia(&m), antes);
    let grupo = agrupar(&mut m, &alvos, None)
        .expect("agrupa sem prazo")
        .grupo;
    let depois = fotografia(&m);
    let erro = desagrupar(&mut m, &[grupo], Some(Duration::ZERO)).expect_err("prazo zero");
    assert_eq!(erro, ErroDesagrupar::Livre(ErroLivre::PrazoEstourado));
    assert_eq!(fotografia(&m), depois);
}

// --------------------------------------------------------------------------- tirar do grupo aberto (G6a, t1 a t8)

/// t1: uma face de A tirada de P: A sai solta, e P segue com C e E como estavam.
#[test]
fn t1_uma_face_sai_solta_e_p_segue_com_as_outras() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let e = caixa_solta(&mut m, 4.0);
    let pai = grupo(&mut m, &[a, c, e], "P");
    let faces_a = faces_de(&m, a);
    let rc = retrato(&m, c);
    let re = retrato(&m, e);
    let fa = faces_a[0];
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None).expect("tira uma face de A");
    assert_eq!(
        r,
        Tirado {
            pecas: 1,
            separadas: 0
        }
    );
    let md = m.modelo();
    assert!(
        faces_a
            .iter()
            .all(|f| md.faces.get(f).is_some_and(|x| x.group.is_none())),
        "A sai solta: as faces dela ficam sem grupo"
    );
    assert!(!md.groups.contains_key(&a), "o grupo de A some");
    let g = GruposDoUsuario::de_modelo(md);
    assert_eq!(g.grupo(pai).expect("P segue").pecas.len(), 2);
    assert_eq!(retrato(&m, c), rc, "C igual");
    assert_eq!(retrato(&m, e), re, "E igual");
}

/// t2: as faces das três peças são o grupo inteiro: P some e nenhum grupo sobra.
#[test]
fn t2_faces_das_tres_pecas_desfazem_p() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let e = caixa_solta(&mut m, 4.0);
    let pai = grupo(&mut m, &[a, c, e], "P");
    let alvos = [
        AlvoRef::Face(faces_de(&m, a)[0]),
        AlvoRef::Face(faces_de(&m, c)[0]),
        AlvoRef::Face(faces_de(&m, e)[0]),
    ];
    let r = tirar_do_grupo(&mut m, pai, &alvos, None).expect("tira as três");
    assert_eq!(
        r,
        Tirado {
            pecas: 3,
            separadas: 0
        }
    );
    assert!(!m.modelo().groups.contains_key(&pai), "P some");
    assert!(m.modelo().groups.is_empty(), "nenhum grupo sobra");
}

/// t3: A e B encostadas dentro de P, C longe. Tirar A: A fica em grupo próprio, sem pai, porque encosta em B; B segue em P
/// sem mudança.
#[test]
fn t3_peca_que_encosta_em_outra_de_p_fica_grupo_sem_pai() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let b = caixa_solta(&mut m, 0.6);
    let c = caixa_solta(&mut m, 2.0);
    let pai = grupo(&mut m, &[a, b, c], "P");
    let rb = retrato(&m, b);
    let fa = faces_de(&m, a)[0];
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None).expect("tira A");
    assert_eq!(
        r,
        Tirado {
            pecas: 1,
            separadas: 1
        }
    );
    let md = m.modelo();
    assert!(
        md.groups.get(&a).is_some_and(|g| g.parent.is_none()),
        "A em grupo próprio, sem pai"
    );
    assert_eq!(retrato(&m, b), rb, "B segue em P sem mudança");
    assert_eq!(md.groups[&b].parent, Some(pai));
    assert!(md.groups.contains_key(&pai), "P segue com B e C");
}

/// t4: P com etiqueta: a peça tirada fica em grupo próprio com a mesma etiqueta (regra de `desagrupar`).
#[test]
fn t4_peca_tirada_de_p_com_etiqueta_fica_com_a_mesma_etiqueta() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let pai = grupo(&mut m, &[a, c], "P");
    etiquetar(&mut m, pai, "Gaveta");
    let fa = faces_de(&m, a)[0];
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None).expect("tira A");
    assert_eq!(
        r,
        Tirado {
            pecas: 1,
            separadas: 0
        }
    );
    let md = m.modelo();
    assert_eq!(
        md.groups.get(&a).and_then(|g| g.tag.as_deref()),
        Some("Gaveta"),
        "A leva a etiqueta de P"
    );
    assert!(
        md.groups.get(&a).is_some_and(|g| g.parent.is_none()),
        "A sem pai"
    );
    assert_eq!(
        md.groups.get(&pai).and_then(|g| g.tag.as_deref()),
        Some("Gaveta"),
        "P segue com a etiqueta"
    );
}

/// t5: peça bloqueada escolhida: recusa, e o modelo fica igual.
#[test]
fn t5_peca_bloqueada_escolhida_recusa_sem_mudar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let pai = grupo(&mut m, &[a, c], "P");
    trancar(&mut m, a, true);
    let antes = fotografia(&m);
    let fa = faces_de(&m, a)[0];
    assert_eq!(
        tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None),
        Err(ErroDesagrupar::PecaBloqueadaNoGrupo)
    );
    assert_eq!(fotografia(&m), antes, "modelo idêntico");
}

/// t6: lista vazia, alvo de fora de P, só uma linha de P, e um id que não é grupo do usuário: recusam sem mudar nada.
#[test]
fn t6_nada_escolhido_recusa_sem_mudar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let d = caixa_solta(&mut m, 5.0);
    let pai = grupo(&mut m, &[a, c], "P");
    let linha = desenho::desenhar_linha(
        &mut m,
        Some(pai),
        p(-3.0, -3.0, 0.0),
        p(-2.7, -3.0, 0.0),
        None,
    )
    .expect("linha de P")
    .arestas[0];
    let fd = faces_de(&m, d)[0];
    let fa = faces_de(&m, a)[0];
    let antes = fotografia(&m);
    assert_eq!(
        tirar_do_grupo(&mut m, pai, &[], None),
        Err(ErroDesagrupar::NadaEscolhido),
        "lista vazia"
    );
    assert_eq!(
        tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fd)], None),
        Err(ErroDesagrupar::NadaEscolhido),
        "alvo de fora de P"
    );
    assert_eq!(
        tirar_do_grupo(&mut m, pai, &[AlvoRef::Aresta(linha)], None),
        Err(ErroDesagrupar::NadaEscolhido),
        "só linha de P"
    );
    assert_eq!(
        tirar_do_grupo(&mut m, a, &[AlvoRef::Face(fa)], None),
        Err(ErroDesagrupar::NadaEscolhido),
        "A não é grupo do usuário"
    );
    assert_eq!(fotografia(&m), antes, "nada muda");
}

/// t7: alvo de P e alvo de fora na mesma lista: só o de P sai, e o de fora fica como estava.
#[test]
fn t7_alvo_de_p_sai_e_o_de_fora_fica_igual() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let d = caixa_solta(&mut m, 5.0);
    let pai = grupo(&mut m, &[a, c], "P");
    let rd = retrato(&m, d);
    let fa = faces_de(&m, a)[0];
    let fd = faces_de(&m, d)[0];
    let r =
        tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa), AlvoRef::Face(fd)], None).expect("tira A");
    assert_eq!(
        r,
        Tirado {
            pecas: 1,
            separadas: 0
        }
    );
    assert_eq!(retrato(&m, d), rd, "D fica igual");
    assert!(m.modelo().groups.contains_key(&d), "D segue grupo");
}

/// t8: prazo zero: recusa com `PrazoEstourado` antes de mudar, e o modelo fica igual.
#[test]
fn t8_prazo_zero_recusa_sem_mudar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let pai = grupo(&mut m, &[a, c], "P");
    let fa = faces_de(&m, a)[0];
    let antes = fotografia(&m);
    assert_eq!(
        tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], Some(Duration::ZERO)),
        Err(ErroDesagrupar::Livre(ErroLivre::PrazoEstourado))
    );
    assert_eq!(fotografia(&m), antes, "modelo idêntico");
}

/// t9: a peça tirada leva a etiqueta do ancestral mais próximo (G2, "Gaveta"), não a de P, que não tem etiqueta.
#[test]
fn t9_peca_tirada_leva_a_etiqueta_do_ancestral_mais_proximo() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let b = caixa_solta(&mut m, 0.6);
    let g2 = grupo(&mut m, &[a, b], "G2");
    etiquetar(&mut m, g2, "Gaveta");
    let pai = grupo(&mut m, &[g2], "P");
    let rb = retrato(&m, b);
    let fa = faces_de(&m, a)[0];
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None).expect("tira A");
    assert_eq!(r.pecas, 1);
    let md = m.modelo();
    assert_eq!(
        md.groups.get(&a).and_then(|g| g.tag.as_deref()),
        Some("Gaveta"),
        "A leva a etiqueta de G2"
    );
    assert!(
        md.groups.get(&a).is_some_and(|g| g.parent.is_none()),
        "A sem pai"
    );
    assert_eq!(retrato(&m, b), rb, "B não muda");
}

/// t10: um vértice só de A tira A (o vértice não toca peça de fora de P).
#[test]
fn t10_vertice_so_de_a_tira_a() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let pai = grupo(&mut m, &[a, c], "P");
    let fa = faces_de(&m, a)[0];
    let v = *m.modelo().faces[&fa]
        .loops()
        .flatten()
        .next()
        .expect("um vértice");
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Vertice(v)], None).expect("tira pelo vértice");
    assert_eq!(r.pecas, 1);
    assert!(faces_de(&m, a).is_empty(), "A saiu de P, solta");
}

/// t11: P oculto: a peça tirada fica em grupo próprio e oculta; P segue oculto.
#[test]
fn t11_p_oculto_deixa_a_peca_tirada_oculta_em_grupo_proprio() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let c = caixa_solta(&mut m, 2.0);
    let pai = grupo(&mut m, &[a, c], "P");
    ocultar(&mut m, pai);
    let fa = faces_de(&m, a)[0];
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None).expect("tira A de P oculto");
    assert_eq!(r.pecas, 1);
    let md = m.modelo();
    assert!(
        md.groups
            .get(&a)
            .is_some_and(|g| g.hidden && g.parent.is_none()),
        "A em grupo próprio e oculta"
    );
    assert!(
        md.groups.get(&pai).is_some_and(|g| g.hidden),
        "P segue oculto"
    );
}

/// t12a: P com o filho A e, à parte, uma caixa com geometria direta em P. Tirar A: P deixa de ser grupo (sem filho,
/// some) e a caixa fica solta, no mesmo lugar, sem vértice mexido.
#[test]
fn t12a_sobra_com_caixa_direta_fica_solta_no_lugar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let pai = grupo(&mut m, &[a], "P");
    caixa_direta_em(&mut m, pai, 2.0);
    let sobra = faces_de(&m, pai);
    assert!(!sobra.is_empty(), "a caixa direta tem faces em P");
    let antes = posicoes(&m);
    let fa = faces_de(&m, a)[0];
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None).expect("tira A");
    assert_eq!((r.pecas, r.separadas), (1, 0));
    assert!(!m.modelo().groups.contains_key(&pai), "P sem filho some");
    for f in &sobra {
        assert!(
            m.modelo().faces.get(f).is_some_and(|x| x.group.is_none()),
            "a face da caixa fica solta"
        );
    }
    assert_eq!(posicoes(&m), antes, "nenhum vértice se mexeu");
}

/// t12b: P com o filho A e, à parte, uma linha solta em P. Tirar A: P some e a linha fica solta, no lugar.
#[test]
fn t12b_sobra_com_linha_fica_solta_no_lugar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let pai = grupo(&mut m, &[a], "P");
    desenho::desenhar_linha(&mut m, Some(pai), p(2.0, 2.0, 0.0), p(2.3, 2.0, 0.0), None)
        .expect("linha em P");
    let linhas = arestas_de(&m, pai);
    assert!(!linhas.is_empty(), "a linha está em P");
    let antes = posicoes(&m);
    let fa = faces_de(&m, a)[0];
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None).expect("tira A");
    assert_eq!((r.pecas, r.separadas), (1, 0));
    assert!(!m.modelo().groups.contains_key(&pai), "P sem filho some");
    for e in &linhas {
        assert!(
            m.modelo().edges.get(e).is_some_and(|x| x.group.is_none()),
            "a linha fica solta"
        );
    }
    assert_eq!(posicoes(&m), antes, "nenhum vértice se mexeu");
}

/// t12c: P com o filho A e, à parte, um componente dentro de P. Tirar A: P some e o componente fica solto, com a
/// mesma posição.
#[test]
fn t12c_sobra_com_componente_fica_solto_no_lugar() {
    let mut m = ModeloLivre::novo();
    let a = caixa_solta(&mut m, 0.0);
    let pai = grupo(&mut m, &[a], "P");
    let comp = modelo_livre::casos::componente_no_grupo(&mut m, pai, p(2.0, 0.0, 0.0));
    let transformacao = m.modelo().instances[&comp].transform;
    let fa = faces_de(&m, a)[0];
    let r = tirar_do_grupo(&mut m, pai, &[AlvoRef::Face(fa)], None).expect("tira A");
    assert_eq!((r.pecas, r.separadas), (1, 0));
    assert!(!m.modelo().groups.contains_key(&pai), "P sem filho some");
    let inst = m
        .modelo()
        .instances
        .get(&comp)
        .expect("o componente segue no modelo");
    assert_eq!(inst.parent, None, "o componente fica solto");
    assert_eq!(inst.transform, transformacao, "o componente não se mexeu");
}
