//! Copiar respeitando o grupo (contrato G2, passo 4): os casos K1 a K15 pela porta pública (`copiar_com`), com as opções
//! de grupo. Medidas em metros, inventadas. A caixa A é 0,6 × 0,5 × 0,7 na origem; B é igual, em x = 0,6; P é o grupo do
//! usuário que tem A e B. "Idêntico" quer dizer: o mesmo retrato (grupos, faces, arestas e pontas, com ids e posições)
//! antes e depois.

use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;
use std::time::Duration;

use glam::{DMat4, DVec3};
use modelo_livre::AlvoRef;
use modelo_livre::alvos::AlvosLivres;
use modelo_livre::desenho;
use modelo_livre::grupos::FiltroDeGrupo;
use modelo_livre::seguro::{ErroLivre, ModeloLivre};
use modelo_livre::transformar::{ErroTransformar, OpcoesDaCopia, copiar_com};
use sketchcraft::csg::{self, Poly};
use sketchcraft::geom;
use sketchcraft::model::{Definition, Edge, Face, Group, Instance, Model, Vertex};
use sketchcraft::model::{FaceColors, FaceUv, TexPlace};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn t(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(p(x, y, z))
}

/// Retângulo (metros) no plano z = `z`, anti-horário visto de cima.
fn rect(x: f64, y: f64, w: f64, d: f64, z: f64) -> [DVec3; 4] {
    [
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + d, z),
        p(x, y + d, z),
    ]
}

/// Caixa (metros) com o canto em (x, y, z), como sólidos do núcleo.
fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None)
}

/// Uma caixa comum (grupo solto na raiz, sem pai). Devolve o id do grupo.
fn caixa_comum(m: &mut ModeloLivre, x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> u32 {
    m.operar(None, |r| csg::to_group(r, &caixa(x, y, z, w, d, h), "Peça"))
        .expect("caixa de teste")
}

/// A caixa de 0,6 × 0,5 × 0,7 com o canto em (x, 0, 0). Devolve o id do grupo.
fn peca(m: &mut ModeloLivre, x: f64) -> u32 {
    caixa_comum(m, x, 0.0, 0.0, 0.6, 0.5, 0.7)
}

/// Põe `ids` dentro de um grupo novo e devolve o id dele.
fn grupo(m: &mut ModeloLivre, ids: &[u32], nome: &str) -> u32 {
    m.operar(None, |x| x.group(ids, nome.to_string()))
        .expect("grupo de teste")
}

/// Uma caixa de 0,3 m cujas faces e arestas são de `g` direto (geometria própria de `g`), sem grupo filho. Devolve os
/// ids das faces.
fn caixa_direta_em(m: &mut ModeloLivre, g: u32, x: f64) -> Vec<u32> {
    m.operar(None, |r| {
        let tmp = csg::to_group(r, &caixa(x, 0.0, 0.0, 0.3, 0.3, 0.3), "Tmp")?;
        let faces: Vec<u32> = r
            .faces
            .iter()
            .filter(|(_, f)| f.group == Some(tmp))
            .map(|(id, _)| *id)
            .collect();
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
        Ok(faces)
    })
    .expect("caixa direta de teste")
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

/// A cena do retângulo: A, B e P, e um retângulo de 0,2 m no grupo de A, em z = 0,9 (0,2 m acima do topo de A), sem
/// tocar a caixa. Devolve (modelo, A, B, P, a face do retângulo).
fn cena_do_retangulo() -> (ModeloLivre, u32, u32, u32, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let f = desenho::desenhar_retangulo(&mut m, Some(a), rect(0.1, 0.1, 0.2, 0.2, 0.9), None)
        .expect("o retângulo no grupo de A")
        .faces[0];
    (m, a, b, pai, f)
}

/// O retrato de um grupo e do que há dentro dele: grupos, faces, arestas e pontas, com ids, grupos e posições. Dois
/// retratos iguais são o mesmo grupo, sem mudança.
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

fn grupos_do_modelo(m: &ModeloLivre) -> BTreeSet<u32> {
    m.modelo().groups.keys().copied().collect()
}

/// Os grupos que não estavam em `antes`.
fn novos(antes: &BTreeSet<u32>, m: &ModeloLivre) -> Vec<u32> {
    m.modelo()
        .groups
        .keys()
        .copied()
        .filter(|g| !antes.contains(g))
        .collect()
}

/// O que vale ao fim de toda cópia que deu certo (K14): nenhum grupo vazio, e o modelo abre sem reparo.
fn conferir_saida(m: &ModeloLivre) {
    let md = m.modelo();
    let vazios: Vec<u32> = md
        .groups
        .keys()
        .copied()
        .filter(|g| {
            let dentro = md.subtree(*g);
            !md.faces
                .values()
                .any(|f| f.group.is_some_and(|x| dentro.contains(&x)))
                && !md
                    .edges
                    .values()
                    .any(|e| e.group.is_some_and(|x| dentro.contains(&x)))
                && !md
                    .instances
                    .values()
                    .any(|i| i.parent.is_some_and(|x| dentro.contains(&x)))
        })
        .collect();
    assert!(vazios.is_empty(), "grupos vazios: {vazios:?}");
    match ModeloLivre::de_model(md.clone()) {
        Ok((_, reparos)) => assert_eq!(reparos.len(), 0, "o resultado abre com reparo"),
        Err(_) => panic!("o resultado não abre"),
    }
}

/// O par de A e de B, dentro de um pai novo: duas peças, uma com 7 faces e 16 arestas (A com o retângulo) e a outra com
/// 6 faces e 12 arestas (B).
fn conferir_par_de_a_e_b(m: &ModeloLivre, pai_novo: u32) {
    let pecas = AlvosLivres::de_modelo(m)
        .grupos
        .grupo(pai_novo)
        .expect("o pai novo é grupo do usuário")
        .pecas
        .clone();
    assert_eq!(pecas.len(), 2, "duas peças");
    let md = m.modelo();
    let mut contagem: Vec<(usize, usize)> = pecas
        .iter()
        .map(|x| {
            (
                md.faces.values().filter(|f| f.group == Some(*x)).count(),
                md.edges.values().filter(|e| e.group == Some(*x)).count(),
            )
        })
        .collect();
    contagem.sort();
    assert_eq!(contagem, vec![(6, 12), (7, 16)]);
}

/// A recusa de uma cópia, sem o `Copiado` (que não precisa ser comparável).
fn erro_de<T>(r: Result<T, ErroTransformar>) -> ErroTransformar {
    match r {
        Err(e) => e,
        Ok(_) => panic!("a cópia devia recusar"),
    }
}

fn aberto(p: u32) -> OpcoesDaCopia<'static> {
    OpcoesDaCopia {
        filtro: FiltroDeGrupo::Aberto(p),
        grupos: &[],
    }
}

fn nenhum_aberto() -> OpcoesDaCopia<'static> {
    OpcoesDaCopia {
        filtro: FiltroDeGrupo::NenhumAberto,
        grupos: &[],
    }
}

// ----------------------------------------------------------------------------------------------- K1 a K5: o filtro

/// K1: um retângulo solto no meio do topo de A, copiado para dentro dela. Com `NenhumAberto` ele fica solto e P não
/// muda. Com `Tudo` (o de hoje) o topo de A é cortado.
#[test]
fn k1_retangulo_solto_no_topo_de_a_nao_corta_o_grupo() {
    let monta = || {
        let mut m = ModeloLivre::novo();
        let a = peca(&mut m, 0.0);
        let b = peca(&mut m, 0.6);
        let pai = grupo(&mut m, &[a, b], "P");
        // 0,2 m centrado no topo de A (centro x 0,3; y 0,25), em z = 1,5
        let f = desenho::desenhar_retangulo(&mut m, None, rect(0.2, 0.15, 0.2, 0.2, 1.5), None)
            .expect("o retângulo solto")
            .faces[0];
        (m, pai, f)
    };
    let (mut m, pai, f) = monta();
    let antes = retrato(&m, pai);
    let c = copiar_com(
        &mut m,
        &[AlvoRef::Face(f)],
        t(0.0, 0.0, -0.8),
        nenhum_aberto(),
        None,
    )
    .expect("a cópia");
    assert_eq!(retrato(&m, pai), antes, "P fica idêntico");
    assert_eq!(
        m.modelo()
            .faces
            .values()
            .filter(|f| f.group.is_none())
            .count(),
        2,
        "duas faces soltas: a original e a cópia"
    );
    assert!(c.grupos.is_empty());
    conferir_saida(&m);

    let (mut m2, pai2, f2) = monta();
    let antes2 = retrato(&m2, pai2);
    copiar_com(
        &mut m2,
        &[AlvoRef::Face(f2)],
        t(0.0, 0.0, -0.8),
        OpcoesDaCopia::default(),
        None,
    )
    .expect("a cópia de sempre");
    assert_ne!(
        retrato(&m2, pai2),
        antes2,
        "com Tudo, o topo de A é cortado"
    );
}

/// Monta o caso K2: A, B e P, e uma caixa comum D (0,4 m) encostada em A, com um canto no canto (0,6; 0,5; 0,7) de A, de
/// B e de D ao mesmo tempo. A linha solta vai de (2;0;0) a (2;0;0,4). Devolve (modelo, P, A, D, a linha).
fn k2_monta(d_primeiro: bool) -> (ModeloLivre, u32, u32, u32, u32) {
    let mut m = ModeloLivre::novo();
    let (a, b, d);
    if d_primeiro {
        d = caixa_comum(&mut m, 0.6, 0.5, 0.0, 0.4, 0.4, 0.7);
        a = peca(&mut m, 0.0);
        b = peca(&mut m, 0.6);
    } else {
        a = peca(&mut m, 0.0);
        b = peca(&mut m, 0.6);
        d = caixa_comum(&mut m, 0.6, 0.5, 0.0, 0.4, 0.4, 0.7);
    }
    let pai = grupo(&mut m, &[a, b], "P");
    desenho::desenhar_linha(&mut m, None, p(2.0, 0.0, 0.0), p(2.0, 0.0, 0.4), None)
        .expect("a linha solta");
    let linha = m
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| e.group.is_none())
        .map(|(id, _)| *id)
        .expect("a linha solta");
    (m, pai, a, d, linha)
}

/// K2: a linha solta copiada por (−1,4; 0,5; 0,7), para (0,6; 0,5; 0,7)–(0,6; 0,5; 1,1), canto de A, de B e de D. Com
/// `NenhumAberto` a linha entra em D, nas duas ordens de criação (ids de A antes e depois de D).
fn k2(d_primeiro: bool) {
    let (mut m, pai, _a, d, linha) = k2_monta(d_primeiro);
    let antes_p = retrato(&m, pai);
    let arestas_antes: BTreeSet<u32> = m.modelo().edges.keys().copied().collect();
    copiar_com(
        &mut m,
        &[AlvoRef::Aresta(linha)],
        t(-1.4, 0.5, 0.7),
        nenhum_aberto(),
        None,
    )
    .expect("a linha copiada");
    assert_eq!(retrato(&m, pai), antes_p, "P idêntico");
    let novas: Vec<u32> = m
        .modelo()
        .edges
        .keys()
        .copied()
        .filter(|e| !arestas_antes.contains(e))
        .collect();
    assert!(!novas.is_empty(), "a linha nova existe");
    for e in novas {
        assert_eq!(m.modelo().edges[&e].group, Some(d), "a linha entra em D");
    }
    conferir_saida(&m);
}

#[test]
fn k2_linha_entra_em_d_quando_d_e_criada_antes_de_a() {
    k2(true);
}

#[test]
fn k2_linha_entra_em_d_quando_d_e_criada_depois_de_a() {
    k2(false);
}

/// Controle de K2: com `Tudo` (o de hoje) e o id de A menor que o de D, a mesma linha entra em A. Sem ele, o K2 não
/// provaria que o filtro é que decide.
#[test]
fn k2_controle_com_tudo_a_linha_entra_em_a() {
    let (mut m, _pai, a, _d, linha) = k2_monta(false);
    let arestas_antes: BTreeSet<u32> = m.modelo().edges.keys().copied().collect();
    copiar_com(
        &mut m,
        &[AlvoRef::Aresta(linha)],
        t(-1.4, 0.5, 0.7),
        OpcoesDaCopia::default(),
        None,
    )
    .expect("a linha copiada");
    let novas: Vec<u32> = m
        .modelo()
        .edges
        .keys()
        .copied()
        .filter(|e| !arestas_antes.contains(e))
        .collect();
    assert!(!novas.is_empty(), "a linha nova existe");
    for e in novas {
        assert_eq!(
            m.modelo().edges[&e].group,
            Some(a),
            "com Tudo, a linha entra em A"
        );
    }
}

/// K3: o retângulo plano (no grupo de A, em z = 0,9) copiado para o ar. Com `Aberto(P)` ele nasce num grupo novo, filho
/// de P, e P passa a ter 3 peças.
#[test]
fn k3_retangulo_plano_copiado_para_o_ar_nasce_filho_de_p() {
    let (mut m, _a, _b, pai, f) = cena_do_retangulo();
    let antes = grupos_do_modelo(&m);
    let c = copiar_com(
        &mut m,
        &[AlvoRef::Face(f)],
        t(0.0, 0.0, 5.0),
        aberto(pai),
        None,
    )
    .expect("a cópia");
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "um grupo novo");
    assert_eq!(m.modelo().groups[&novo[0]].parent, Some(pai));
    assert!(c.grupos.is_empty());
    assert_eq!(
        AlvosLivres::de_modelo(&m)
            .grupos
            .grupo(pai)
            .expect("P")
            .numero_de_pecas(),
        3,
        "A, B e a cópia"
    );
    conferir_saida(&m);
}

/// K4: só uma aresta de A copiada para o ar, com `Aberto(P)`: o mesmo resultado do K3.
#[test]
fn k4_aresta_de_a_copiada_para_o_ar_nasce_filho_de_p() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let aresta = AlvosLivres::de_modelo(&m)
        .arestas
        .iter()
        .find(|e| e.grupo == Some(a))
        .map(|e| e.id)
        .expect("uma aresta de A");
    let antes = grupos_do_modelo(&m);
    copiar_com(
        &mut m,
        &[AlvoRef::Aresta(aresta)],
        t(0.0, 0.0, 5.0),
        aberto(pai),
        None,
    )
    .expect("a aresta copiada");
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "um grupo novo");
    assert_eq!(m.modelo().groups[&novo[0]].parent, Some(pai));
    assert_eq!(
        AlvosLivres::de_modelo(&m)
            .grupos
            .grupo(pai)
            .expect("P")
            .numero_de_pecas(),
        3
    );
    conferir_saida(&m);
}

/// K5: o retângulo do K3 copiado para cair sobre o topo de uma caixa comum E, com `Aberto(P)`: nasce em filho novo de P,
/// e E fica idêntica.
#[test]
fn k5_retangulo_que_cai_sobre_caixa_comum_nao_entra_nela() {
    let (mut m, _a, _b, pai, f) = cena_do_retangulo();
    let e = caixa_comum(&mut m, 2.0, 0.0, 0.0, 0.6, 0.5, 0.7);
    let antes_e = retrato(&m, e);
    let antes = grupos_do_modelo(&m);
    // z = 0,9 vai para 0,7, o topo de E; x 0,1 a 0,3 vai para 2,1 a 2,3
    copiar_com(
        &mut m,
        &[AlvoRef::Face(f)],
        t(2.0, 0.0, -0.2),
        aberto(pai),
        None,
    )
    .expect("a cópia");
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "um grupo novo");
    assert_eq!(m.modelo().groups[&novo[0]].parent, Some(pai));
    assert_eq!(retrato(&m, e), antes_e, "E idêntica");
    conferir_saida(&m);
}

// ------------------------------------------------------------------------------------- K6 a K7: o grupo inteiro

/// K6: P copiado inteiro por (2; 0; 0), com o retângulo em A, e uma caixa comum C em cima do destino de A. A cópia
/// do retângulo cai em C, e mesmo assim vai para o par de A.
#[test]
fn k6_grupo_inteiro_com_retangulo_vai_para_o_par_mesmo_sobre_c() {
    let (mut m, a, b, pai, _f) = cena_do_retangulo();
    let pontas_a = pontas(&m, a);
    let pontas_b = pontas(&m, b);
    let c = caixa_comum(&mut m, 2.0, 0.0, 0.7, 0.6, 0.5, 0.2);
    let antes_p = retrato(&m, pai);
    let antes_c = retrato(&m, c);
    let antes = grupos_do_modelo(&m);
    let r = copiar_com(
        &mut m,
        &[],
        t(2.0, 0.0, 0.0),
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia do grupo");
    assert_eq!(novos(&antes, &m).len(), 3, "P', A' e B'");
    assert_eq!(r.grupos.len(), 1);
    let novo = r.grupos[0];
    assert_eq!(m.modelo().groups[&novo].parent, None, "pai novo, sem pai");
    conferir_par_de_a_e_b(&m, novo);
    conferir_pontas_do_par(&m, novo, &pontas_a, &pontas_b, t(2.0, 0.0, 0.0));
    assert_eq!(retrato(&m, pai), antes_p, "P idêntico");
    assert_eq!(retrato(&m, c), antes_c, "C idêntica");
    conferir_saida(&m);
}

/// K7: o mesmo do K6, com a cópia girada 90° em Z (C em (−0,5; 0; 0,7), 0,5 × 0,6 × 0,2), e com escala 2 seguida de
/// translação (3; 0; 0) (C em (3; 0; 1,4), 1,2 × 1,0 × 0,4).
fn k7(matriz: DMat4, c_origem: (f64, f64, f64), c_medida: (f64, f64, f64)) {
    let (mut m, a, b, pai, _f) = cena_do_retangulo();
    let pontas_a = pontas(&m, a);
    let pontas_b = pontas(&m, b);
    let (x, y, z) = c_origem;
    let (w, d, h) = c_medida;
    let c = caixa_comum(&mut m, x, y, z, w, d, h);
    let antes_p = retrato(&m, pai);
    let antes_c = retrato(&m, c);
    let r = copiar_com(
        &mut m,
        &[],
        matriz,
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia do grupo");
    assert_eq!(r.grupos.len(), 1);
    conferir_par_de_a_e_b(&m, r.grupos[0]);
    conferir_pontas_do_par(&m, r.grupos[0], &pontas_a, &pontas_b, matriz);
    assert_eq!(retrato(&m, pai), antes_p, "P idêntico");
    assert_eq!(retrato(&m, c), antes_c, "C idêntica");
    conferir_saida(&m);
}

#[test]
fn k7_grupo_girado_90_graus_em_z_vai_para_o_par() {
    k7(
        DMat4::from_rotation_z(FRAC_PI_2),
        (-0.5, 0.0, 0.7),
        (0.5, 0.6, 0.2),
    );
}

#[test]
fn k7_grupo_com_escala_2_e_translacao_vai_para_o_par() {
    k7(
        DMat4::from_translation(p(3.0, 0.0, 0.0)) * DMat4::from_scale(p(2.0, 2.0, 2.0)),
        (3.0, 0.0, 1.4),
        (1.2, 1.0, 0.4),
    );
}

// -------------------------------------------------------------------------------- K8 a K10: o que há dentro e os nós

/// K8: P com B oculta (o grupo) e uma instância com pai = P. O pai novo tem 2 peças e 1 instância, e o par de B está
/// oculto.
#[test]
fn k8_grupo_com_peca_oculta_e_instancia_copia_tudo() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    m.operar(None, |r| {
        r.groups.get_mut(&b).expect("B").hidden = true;
        Ok(())
    })
    .expect("oculta B");
    let i = instancia_solta(&mut m);
    m.operar(None, |r| {
        r.instances.get_mut(&i).expect("a instância").parent = Some(pai);
        Ok(())
    })
    .expect("a instância entra em P");
    let antes = grupos_do_modelo(&m);
    let r = copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia do grupo");
    assert_eq!(novos(&antes, &m).len(), 3, "P', A' e B'");
    assert_eq!(r.grupos.len(), 1);
    let g = AlvosLivres::de_modelo(&m)
        .grupos
        .grupo(r.grupos[0])
        .expect("o pai novo")
        .clone();
    assert_eq!(g.pecas.len(), 2, "duas peças");
    assert_eq!(g.instancias.len(), 1, "uma instância");
    let ocultas = g
        .pecas
        .iter()
        .filter(|x| m.modelo().groups[*x].hidden)
        .count();
    assert_eq!(ocultas, 1, "o par de B está oculto");
    conferir_saida(&m);
}

/// K9: grupos aninhados. P1 contém P2 (que tem A e B) e C. Copiar P1 leva a mesma árvore, com 5 grupos novos.
#[test]
fn k9_arvore_de_grupos_aninhados_vai_inteira() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let p2 = grupo(&mut m, &[a, b], "P2");
    let c = peca(&mut m, 3.0);
    let p1 = grupo(&mut m, &[p2, c], "P1");
    let antes = grupos_do_modelo(&m);
    let r = copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[p1],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia da árvore");
    assert_eq!(novos(&antes, &m).len(), 5, "cinco grupos novos");
    assert_eq!(r.grupos.len(), 1);
    let novo = r.grupos[0];
    let md = m.modelo();
    let arvore = md.subtree(novo);
    assert_eq!(arvore.len(), 5, "P1', P2', A', B' e C'");
    assert_eq!(md.groups[&novo].name, "P1");
    let p2n = arvore
        .iter()
        .copied()
        .find(|x| md.groups[x].name == "P2")
        .expect("P2 novo");
    assert_eq!(md.groups[&p2n].parent, Some(novo), "P2' dentro de P1'");
    assert_eq!(
        md.groups
            .iter()
            .filter(|(k, g)| arvore.contains(*k) && g.parent == Some(p2n))
            .count(),
        2,
        "A' e B' dentro de P2'"
    );
    assert_eq!(
        md.groups
            .iter()
            .filter(|(k, g)| arvore.contains(*k) && g.parent == Some(novo))
            .count(),
        2,
        "P2' e C' dentro de P1'"
    );
    conferir_saida(&m);
}

/// K10: dois grupos inteiros numa cópia só. Dois pais novos, na ordem pedida.
#[test]
fn k10_dois_grupos_inteiros_na_mesma_copia_na_ordem_pedida() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let c = peca(&mut m, 3.0);
    let d = peca(&mut m, 3.6);
    let q = grupo(&mut m, &[c, d], "Q");
    let r = copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[pai, q],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia dos dois");
    assert_eq!(r.grupos.len(), 2);
    assert_eq!(
        m.modelo().groups[&r.grupos[0]].name,
        "P",
        "o primeiro é o par de P"
    );
    assert_eq!(
        m.modelo().groups[&r.grupos[1]].name,
        "Q",
        "o segundo é o par de Q"
    );
    conferir_saida(&m);
}

// ------------------------------------------------------- K11 a K12: geometria direta e volume de A

/// K11 (a): geometria direta em P (uma caixa com as faces de P) copiada, sem `grupos`: o grupo novo tem pai P e nome
/// "Peça".
#[test]
fn k11_geometria_direta_de_p_copiada_vira_peca_filha_de_p() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let _vizinha = caixa_direta_em(&mut m, pai, 3.0);
    let faces = caixa_direta_em(&mut m, pai, 5.0);
    let alvos: Vec<AlvoRef> = faces.iter().map(|f| AlvoRef::Face(*f)).collect();
    let antes = grupos_do_modelo(&m);
    let r = copiar_com(
        &mut m,
        &alvos,
        t(0.0, 0.0, 5.0),
        OpcoesDaCopia::default(),
        None,
    )
    .expect("a cópia da geometria direta");
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "um grupo novo");
    assert_eq!(m.modelo().groups[&novo[0]].parent, Some(pai));
    assert_eq!(m.modelo().groups[&novo[0]].name, "Peça");
    assert!(r.grupos.is_empty());
    conferir_saida(&m);
}

/// K11 (b): uma caixa de geometria direta de P é movida até encostar na outra peça direta de P (que fica parada). A
/// parte que se separa vira grupo novo, filho de P, com o nome "Peça".
#[test]
fn k11_peca_direta_movida_ate_encostar_se_separa_com_pai_p() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let _parada = caixa_direta_em(&mut m, pai, 3.0);
    let movida = caixa_direta_em(&mut m, pai, 5.0);
    let alvos: Vec<AlvoRef> = movida.iter().map(|f| AlvoRef::Face(*f)).collect();
    let antes = grupos_do_modelo(&m);
    // de x 5,0 a 5,3 para x 3,3 a 3,6: encosta na face de x 3,3 da peça parada
    modelo_livre::transformar::transformar(&mut m, &alvos, t(-1.7, 0.0, 0.0), None)
        .expect("a peça anda");
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "a parte que se separou ganha grupo novo");
    assert_eq!(m.modelo().groups[&novo[0]].parent, Some(pai));
    assert_eq!(m.modelo().groups[&novo[0]].name, "Peça");
    conferir_saida(&m);
}

/// K12: o volume de A (só as faces dela) com `Aberto(P)`: grupo novo irmão de A, com pai P, como hoje.
#[test]
fn k12_volume_de_a_com_aberto_p_vira_irmao_de_a() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let faces: Vec<AlvoRef> = AlvosLivres::de_modelo(&m)
        .faces
        .iter()
        .filter(|f| f.grupo == Some(a))
        .map(|f| AlvoRef::Face(f.id))
        .collect();
    assert_eq!(faces.len(), 6, "as seis faces de A");
    let antes = grupos_do_modelo(&m);
    let r =
        copiar_com(&mut m, &faces, t(0.0, 3.0, 0.0), aberto(pai), None).expect("a cópia do volume");
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "um grupo novo");
    assert_eq!(
        m.modelo().groups[&novo[0]].parent,
        Some(pai),
        "irmão de A, filho de P"
    );
    assert_eq!(m.modelo().groups[&a].parent, Some(pai));
    assert!(r.grupos.is_empty());
    conferir_saida(&m);
}

// ------------------------------------------------------------------ K13 e K15: recusas (modelo igual)

/// K13 (a): A bloqueada, copiando P inteiro: recusa com a frase de peça bloqueada e nada muda.
#[test]
fn k13_peca_bloqueada_dentro_do_grupo_pedido_recusa() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    m.operar(None, |r| {
        r.groups.get_mut(&a).expect("A").locked = true;
        Ok(())
    })
    .expect("bloqueia A");
    let antes = fotografia(&m);
    let erro = erro_de(copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    ));
    assert_eq!(erro, ErroTransformar::PecaBloqueadaNoGrupo);
    assert_eq!(erro.to_string(), "Há uma peça bloqueada no grupo.");
    assert_eq!(fotografia(&m), antes, "o modelo fica igual");
}

/// K13 (b): P bloqueado, copiando P inteiro: recusa com o erro de grupo bloqueado, e nada muda.
#[test]
fn k13_grupo_pedido_bloqueado_recusa() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    m.operar(None, |r| {
        r.groups.get_mut(&pai).expect("P").locked = true;
        Ok(())
    })
    .expect("bloqueia P");
    let antes = fotografia(&m);
    let erro = erro_de(copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    ));
    assert_eq!(
        erro,
        ErroTransformar::Livre(ErroLivre::Inconsistente(
            "o grupo está bloqueado".to_string()
        ))
    );
    assert_eq!(fotografia(&m), antes, "o modelo fica igual");
}

/// K13 (c): id que não é grupo do usuário de cima (A, que está dentro de P): "grupo sem expandir". E o filtro que
/// nomeia um grupo que não existe mais (K13, nova decisão): "o grupo escolhido não existe mais". Modelo igual nos dois.
#[test]
fn k13_grupo_que_nao_e_do_usuario_ou_nao_existe_mais_recusa() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let _pai = grupo(&mut m, &[a, b], "P");
    let antes = fotografia(&m);
    let erro = erro_de(copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[a],
            ..Default::default()
        },
        None,
    ));
    assert_eq!(
        erro,
        ErroTransformar::Livre(ErroLivre::Inconsistente("grupo sem expandir".to_string()))
    );
    assert_eq!(fotografia(&m), antes, "o modelo fica igual");

    for id in [9999, a] {
        let erro = erro_de(copiar_com(&mut m, &[], t(0.0, 3.0, 0.0), aberto(id), None));
        assert_eq!(
            erro,
            ErroTransformar::Livre(ErroLivre::Inconsistente(
                "o grupo escolhido não existe mais".to_string()
            )),
            "Aberto({id})"
        );
        assert_eq!(fotografia(&m), antes, "o modelo fica igual");
    }
}

/// K15: prazo zero com `grupos: [P]`: erro de prazo, e o modelo fica igual.
#[test]
fn k15_prazo_zero_com_grupo_pedido_recusa_e_nada_muda() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let antes = fotografia(&m);
    let erro = erro_de(copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        Some(Duration::ZERO),
    ));
    assert_eq!(erro, ErroTransformar::Livre(ErroLivre::PrazoEstourado));
    assert_eq!(fotografia(&m), antes, "o modelo fica igual");
}

// ----------------------------------------------------------------------------------------------- K16 a K20: a parte plana

/// Um grupo de peça vazio, na raiz. Devolve o id.
fn grupo_vazio(m: &mut ModeloLivre) -> u32 {
    m.operar(None, |r| {
        r.next_id += 1;
        let id = r.next_id;
        r.groups.insert(
            id,
            Group {
                name: "Peça".to_string(),
                ..Default::default()
            },
        );
        Ok(id)
    })
    .expect("grupo vazio de teste")
}

/// Um id novo no modelo de teste, como em `instancia_solta`.
fn novo_id(r: &mut Model) -> u32 {
    r.next_id += 1;
    r.next_id
}

fn vertice(r: &mut Model, g: u32, x: f64, y: f64) -> u32 {
    let id = novo_id(r);
    r.vertices.insert(
        id,
        Vertex {
            p: p(x, y, 0.9),
            group: Some(g),
        },
    );
    id
}

/// As arestas que fecham o anel `pontos` (em ordem), direto no grupo `g`.
fn anel(r: &mut Model, g: u32, pontos: &[u32]) {
    for i in 0..pontos.len() {
        let id = novo_id(r);
        r.edges.insert(
            id,
            Edge {
                a: pontos[i],
                b: pontos[(i + 1) % pontos.len()],
                group: Some(g),
                ..Default::default()
            },
        );
    }
}

/// Uma moldura de 0,4 × 0,4 com furo de 0,2 × 0,2, no plano z = 0,9, direto no grupo `g`. Com `face` falso, só o contorno
/// de 4 linhas, sem face (K17); com `furo` falso, a face sem furo.
fn moldura_direta_em(m: &mut ModeloLivre, g: u32, face: bool, furo: bool) {
    m.operar(None, |r| {
        let fora: Vec<u32> = [(0.1, 0.1), (0.5, 0.1), (0.5, 0.5), (0.1, 0.5)]
            .iter()
            .map(|(x, y)| vertice(r, g, *x, *y))
            .collect();
        anel(r, g, &fora);
        let dentro: Vec<u32> = [(0.2, 0.2), (0.4, 0.2), (0.4, 0.4), (0.2, 0.4)]
            .iter()
            .map(|(x, y)| vertice(r, g, *x, *y))
            .collect();
        if furo {
            anel(r, g, &dentro);
        }
        if face {
            let id = novo_id(r);
            r.faces.insert(
                id,
                Face {
                    outer: fora.clone(),
                    holes: if furo {
                        vec![dentro.clone()]
                    } else {
                        Vec::new()
                    },
                    group: Some(g),
                    ..Default::default()
                },
            );
        }
        Ok(())
    })
    .expect("moldura de teste");
}

/// As posições das pontas de `g` (faces e arestas direto nele), ordenadas.
fn pontas(m: &ModeloLivre, g: u32) -> Vec<DVec3> {
    let md = m.modelo();
    let mut ids: BTreeSet<u32> = BTreeSet::new();
    for f in md.faces.values().filter(|f| f.group == Some(g)) {
        ids.extend(f.outer.iter().copied());
        ids.extend(f.holes.iter().flatten().copied());
    }
    for e in md.edges.values().filter(|e| e.group == Some(g)) {
        ids.extend([e.a, e.b]);
    }
    ordenar(ids.iter().map(|v| md.vertices[v].p).collect())
}

fn ordenar(mut ps: Vec<DVec3>) -> Vec<DVec3> {
    ps.sort_by(|a, b| {
        a.x.total_cmp(&b.x)
            .then(a.y.total_cmp(&b.y))
            .then(a.z.total_cmp(&b.z))
    });
    ps
}

/// As pontas da cópia são as do original transformadas por `t` (tolerância 1e-9).
fn conferir_pontas(copia: &[DVec3], original: &[DVec3], t: DMat4) {
    let esperado = ordenar(original.iter().map(|q| t.transform_point3(*q)).collect());
    assert_eq!(copia.len(), esperado.len(), "número de pontas");
    for (o, e) in copia.iter().zip(&esperado) {
        assert!((*o - *e).length() < 1e-9, "ponta {o:?} diferente de {e:?}");
    }
}

/// Os grupos que são filhos diretos de `g`.
fn filhos(m: &ModeloLivre, g: u32) -> Vec<u32> {
    m.modelo()
        .groups
        .iter()
        .filter(|(_, x)| x.parent == Some(g))
        .map(|(id, _)| *id)
        .collect()
}

/// As pontas de cada peça do par `pai_novo` são as do original transformado por `t_`: a de 7 faces é a de A
/// (`pontas_a`), a de 6 faces é a de B (`pontas_b`).
fn conferir_pontas_do_par(
    m: &ModeloLivre,
    pai_novo: u32,
    pontas_a: &[DVec3],
    pontas_b: &[DVec3],
    t_: DMat4,
) {
    let md = m.modelo();
    for peca in filhos(m, pai_novo) {
        let faces = md.faces.values().filter(|f| f.group == Some(peca)).count();
        let original = if faces == 7 { pontas_a } else { pontas_b };
        conferir_pontas(&pontas(m, peca), original, t_);
    }
}

/// K16: a moldura com furo, numa peça de P, copiada com o grupo: a cópia tem 1 face com furo e 8 arestas, nas posições
/// do original transformado.
#[test]
fn k16_moldura_com_furo_copiada_com_o_grupo_nao_e_tampada() {
    let mut m = ModeloLivre::novo();
    let a = grupo_vazio(&mut m);
    moldura_direta_em(&mut m, a, true, true);
    let pai = grupo(&mut m, &[a], "P");
    let antes = pontas(&m, a);
    let t_ = t(2.0, 0.0, 0.0);
    let r = copiar_com(
        &mut m,
        &[],
        t_,
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia do grupo");
    let a2 = filhos(&m, r.grupos[0])[0];
    let md = m.modelo();
    let faces: Vec<&Face> = md.faces.values().filter(|f| f.group == Some(a2)).collect();
    assert_eq!(faces.len(), 1, "uma face");
    assert_eq!(faces[0].holes.len(), 1, "a face tem o furo");
    assert_eq!(
        md.edges.values().filter(|e| e.group == Some(a2)).count(),
        8,
        "8 arestas"
    );
    conferir_pontas(&pontas(&m, a2), &antes, t_);
    conferir_saida(&m);
}

/// K17: o contorno de 4 linhas, sem face, copiado com o grupo: nasce sem face, com 4 arestas, e `mudou`.
#[test]
fn k17_contorno_de_4_linhas_sem_face_copiado_com_o_grupo() {
    let mut m = ModeloLivre::novo();
    let a = grupo_vazio(&mut m);
    moldura_direta_em(&mut m, a, false, false);
    let pai = grupo(&mut m, &[a], "P");
    let antes = pontas(&m, a);
    let t_ = t(2.0, 0.0, 0.0);
    let r = copiar_com(
        &mut m,
        &[],
        t_,
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia do grupo");
    assert!(r.mudou, "a cópia mudou o modelo");
    let a2 = filhos(&m, r.grupos[0])[0];
    let md = m.modelo();
    assert_eq!(
        md.faces.values().filter(|f| f.group == Some(a2)).count(),
        0,
        "sem face"
    );
    assert_eq!(
        md.edges.values().filter(|e| e.group == Some(a2)).count(),
        4,
        "4 arestas"
    );
    conferir_pontas(&pontas(&m, a2), &antes, t_);
    conferir_saida(&m);
}

/// K19: duas caixinhas separadas na mesma peça: um par só, com 12 faces (é a prova da mutação de um par por volume).
#[test]
fn k19_duas_caixas_na_mesma_peca_viram_um_par_so() {
    let mut m = ModeloLivre::novo();
    let a = grupo_vazio(&mut m);
    caixa_direta_em(&mut m, a, 0.0);
    caixa_direta_em(&mut m, a, 1.0);
    let pai = grupo(&mut m, &[a], "P");
    let antes = pontas(&m, a);
    let t_ = t(2.0, 0.0, 0.0);
    let r = copiar_com(
        &mut m,
        &[],
        t_,
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia do grupo");
    let pares = filhos(&m, r.grupos[0]);
    assert_eq!(pares.len(), 1, "um par só");
    assert_eq!(
        m.modelo()
            .faces
            .values()
            .filter(|f| f.group == Some(pares[0]))
            .count(),
        12,
        "12 faces"
    );
    conferir_pontas(&pontas(&m, pares[0]), &antes, t_);
    conferir_saida(&m);
}

/// K20: duas linhas separadas de A, no ar, copiadas com `Aberto(P)`: 1 grupo novo, filho de P, com 2 arestas.
#[test]
fn k20_duas_linhas_separadas_copiadas_para_o_ar_viram_um_grupo_so() {
    let (mut m, a, _b, pai, _f) = cena_do_retangulo();
    desenho::desenhar_linha(&mut m, Some(a), p(0.1, 0.1, 1.2), p(0.3, 0.1, 1.2), None)
        .expect("a primeira linha");
    desenho::desenhar_linha(&mut m, Some(a), p(0.1, 0.3, 1.2), p(0.3, 0.3, 1.2), None)
        .expect("a segunda linha");
    let alvos: Vec<AlvoRef> = m
        .modelo()
        .edges
        .iter()
        .filter(|(_, e)| e.group == Some(a) && m.modelo().vertices[&e.a].p.z > 1.0)
        .map(|(id, _)| AlvoRef::Aresta(*id))
        .collect();
    assert_eq!(alvos.len(), 2, "as duas linhas");
    let antes = grupos_do_modelo(&m);
    copiar_com(&mut m, &alvos, t(0.0, 0.0, 5.0), aberto(pai), None).expect("as linhas copiadas");
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "um grupo novo só");
    assert_eq!(m.modelo().groups[&novo[0]].parent, Some(pai));
    assert_eq!(
        m.modelo()
            .edges
            .values()
            .filter(|e| e.group == Some(novo[0]))
            .count(),
        2,
        "2 arestas"
    );
    conferir_saida(&m);
}

/// K21: `Aberto(P)`, o retângulo do K3 copiado para cair sobre uma linha solta: a solta fica igual (mesmo id, mesmas
/// pontas, sem grupo), e o retângulo vai para um grupo novo, filho de P.
#[test]
fn k21_desenho_que_cai_sobre_solta_nao_mexe_na_solta() {
    let (mut m, _a, _b, pai, f) = cena_do_retangulo();
    desenho::desenhar_linha(&mut m, None, p(0.1, 0.1, 2.0), p(0.3, 0.1, 2.0), None)
        .expect("a linha solta");
    let soltas: Vec<(u32, u32, u32)> = m
        .modelo()
        .edges
        .iter()
        .filter(|(_, e)| e.group.is_none())
        .map(|(id, e)| (*id, e.a, e.b))
        .collect();
    assert_eq!(soltas.len(), 1, "uma linha solta");
    let antes = grupos_do_modelo(&m);
    copiar_com(
        &mut m,
        &[AlvoRef::Face(f)],
        t(0.0, 0.0, 1.1),
        aberto(pai),
        None,
    )
    .expect("a cópia");
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "um grupo novo");
    assert_eq!(m.modelo().groups[&novo[0]].parent, Some(pai));
    for (id, a, b) in soltas {
        let e = &m.modelo().edges[&id];
        assert_eq!((e.a, e.b, e.group), (a, b, None), "a solta fica igual");
    }
    conferir_saida(&m);
}

// ----------------------------------------------------------------------------------------------- K22 e C7

/// K22: um grupo do usuário só com filhos vazios não ganha par e não sai em `Copiado.grupos`. (Não roda `conferir_saida`:
/// os grupos vazios de antes da cópia continuariam ali.)
#[test]
fn k22_grupo_so_com_filhos_vazios_nao_ganha_par() {
    let (mut m, _a, _b, pai, _f) = cena_do_retangulo();
    let vazio = grupo_vazio(&mut m);
    let q = grupo(&mut m, &[vazio], "Q");
    let antes_q = retrato(&m, q);
    let antes = grupos_do_modelo(&m);
    let r = copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[pai, q],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia dos dois grupos");
    assert_eq!(r.grupos.len(), 1, "só P ganha par");
    assert_eq!(
        novos(&antes, &m).len(),
        3,
        "P', A' e B', e mais nenhum grupo"
    );
    assert_eq!(retrato(&m, q), antes_q, "Q idêntico");
}

/// C7: tempo de copiar um grupo de 770 caixas inteiro. Só em release (`cargo test --release tempo -- --nocapture`);
/// imprime o tempo, sem limite.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release tempo -- --nocapture"
)]
fn tempo_grupo_de_770_caixas_copiado_inteiro() {
    let mut m = ModeloLivre::novo();
    // 770 peças, cada uma com a sua caixa direta (um grupo de peça por caixa, como um armário com 770 peças)
    let mut pecas: Vec<u32> = Vec::new();
    for i in 0..770 {
        let a = grupo_vazio(&mut m);
        caixa_direta_em(&mut m, a, i as f64 * 0.6);
        pecas.push(a);
    }
    let pai = grupo(&mut m, &pecas, "P");
    let faces_antes = m.modelo().faces.len();
    let antes = grupos_do_modelo(&m);
    let inicio = std::time::Instant::now();
    let r = copiar_com(
        &mut m,
        &[],
        t(0.0, 3.0, 0.0),
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia do grupo");
    eprintln!(
        "770 caixas, grupo inteiro: {:.1} ms",
        inicio.elapsed().as_secs_f64() * 1000.0
    );
    assert_eq!(r.grupos.len(), 1);
    assert_eq!(
        m.modelo().faces.len(),
        faces_antes * 2,
        "as 770 caixas, com 6 faces cada, mais a cópia"
    );
    assert_eq!(
        novos(&antes, &m).len(),
        771,
        "770 peças e o P, um par de cada"
    );
}

/// C7: 60 linhas de A, no ar, copiadas com `Aberto(P)` num modelo de cerca de 20 mil entidades: um grupo novo só.
/// Só em release; imprime o tempo e a contagem de entidades, sem limite.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "tempos medidos em release: cargo test --release tempo -- --nocapture"
)]
fn tempo_60_linhas_para_o_ar_num_modelo_de_20_mil_entidades() {
    let mut m = ModeloLivre::novo();
    for i in 0..770 {
        caixa_comum(&mut m, i as f64 * 0.6, 3.0, 0.0, 0.3, 0.3, 0.3);
    }
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    for i in 0..60 {
        let x = 0.1 + i as f64 * 0.01;
        desenho::desenhar_linha(&mut m, Some(a), p(x, 0.1, 1.2), p(x, 0.3, 1.2), None)
            .expect("uma linha");
    }
    let (entidades, alvos) = {
        let md = m.modelo();
        let entidades = md.faces.len() + md.edges.len() + md.vertices.len();
        let alvos: Vec<AlvoRef> = md
            .edges
            .iter()
            .filter(|(_, e)| e.group == Some(a) && md.vertices[&e.a].p.z > 1.0)
            .map(|(id, _)| AlvoRef::Aresta(*id))
            .collect();
        (entidades, alvos)
    };
    eprintln!("entidades no modelo: {entidades}");
    assert_eq!(alvos.len(), 60, "as 60 linhas");
    let antes = grupos_do_modelo(&m);
    let inicio = std::time::Instant::now();
    copiar_com(&mut m, &alvos, t(0.0, 0.0, 5.0), aberto(pai), None).expect("as linhas copiadas");
    eprintln!(
        "60 linhas para o ar, com Aberto(P): {:.1} ms",
        inicio.elapsed().as_secs_f64() * 1000.0
    );
    let novo = novos(&antes, &m);
    assert_eq!(novo.len(), 1, "um grupo novo só");
    assert_eq!(m.modelo().groups[&novo[0]].parent, Some(pai));
}

/// K18: aresta solta `hidden`, aresta `soft` (lado de duas faces) e a face de cima com `hidden`, `tex`, `uv` e `vcol`.
/// Na cópia por translação, as marcas e as texturas são iguais às do original (o `tex` não é andado com a cópia).
#[test]
fn k18_arestas_e_faces_com_marcas_e_textura_sobrevivem_a_copia() {
    let mut m = ModeloLivre::novo();
    let a = grupo_vazio(&mut m);
    caixa_direta_em(&mut m, a, 0.0);
    desenho::desenhar_linha(&mut m, Some(a), p(0.1, 0.1, 1.2), p(0.3, 0.1, 1.2), None)
        .expect("a linha solta");
    let pai = grupo(&mut m, &[a], "P");
    let (linha, aresta_de_caixa, topo) = {
        let md = m.modelo();
        let linha = md
            .edges
            .iter()
            .find(|(_, e)| e.group == Some(a) && md.vertices[&e.a].p.z > 1.0)
            .map(|(id, _)| *id)
            .expect("a linha");
        let aresta_de_caixa = md
            .edges
            .iter()
            .find(|(_, e)| e.group == Some(a) && md.vertices[&e.a].p.z < 1.0)
            .map(|(id, _)| *id)
            .expect("uma aresta da caixa");
        let topo = md
            .faces
            .iter()
            .find(|(_, f)| {
                f.group == Some(a)
                    && f.outer
                        .iter()
                        .all(|v| (md.vertices[v].p.z - 0.3).abs() < 1e-9)
            })
            .map(|(id, _)| *id)
            .expect("a face de cima");
        (linha, aresta_de_caixa, topo)
    };
    let pontas_linha: Vec<DVec3> = {
        let md = m.modelo();
        let e = &md.edges[&linha];
        vec![md.vertices[&e.a].p, md.vertices[&e.b].p]
    };
    m.operar(None, |r| {
        r.materials.insert("madeira".into(), Default::default());
        r.edges.get_mut(&linha).expect("a linha").hidden = true;
        r.edges.get_mut(&aresta_de_caixa).expect("a aresta").soft = true;
        let f = r.faces.get_mut(&topo).expect("a face de cima");
        f.hidden = true;
        f.material = Some("madeira".to_string());
        f.tex = Some(TexPlace {
            material: "madeira".to_string(),
            u: [1.0, 0.0, 0.0],
            v: [0.0, 1.0, 0.0],
            origin: [0.0, 0.0, 0.3],
        });
        f.uv = Some(FaceUv {
            outer: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            holes: Vec::new(),
        });
        f.vcol = Some(FaceColors {
            outer: vec![[1.0, 0.0, 0.0, 1.0]; 4],
            holes: Vec::new(),
        });
        Ok(())
    })
    .expect("as marcas e as texturas");
    let original = m.modelo().faces[&topo].clone();
    let pontas_a = pontas(&m, a);
    let t_ = t(2.0, 0.0, 0.0);
    let r = copiar_com(
        &mut m,
        &[],
        t_,
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("a cópia do grupo");
    let a2 = filhos(&m, r.grupos[0])[0];
    conferir_pontas(&pontas(&m, a2), &pontas_a, t_);
    let md = m.modelo();
    let arestas: Vec<&Edge> = md.edges.values().filter(|e| e.group == Some(a2)).collect();
    let escondidas: Vec<&Edge> = arestas.iter().copied().filter(|e| e.hidden).collect();
    assert_eq!(escondidas.len(), 1, "a aresta solta escondida");
    conferir_pontas(
        &ordenar(vec![
            md.vertices[&escondidas[0].a].p,
            md.vertices[&escondidas[0].b].p,
        ]),
        &pontas_linha,
        t_,
    );
    assert_eq!(
        arestas.iter().filter(|e| e.soft).count(),
        1,
        "a aresta soft"
    );
    let escondidas_face: Vec<&Face> = md
        .faces
        .values()
        .filter(|f| f.group == Some(a2) && f.hidden)
        .collect();
    assert_eq!(escondidas_face.len(), 1, "a face escondida");
    let f2 = escondidas_face[0];
    assert_eq!(f2.material, original.material, "material");
    assert_eq!(f2.tex, original.tex, "textura");
    assert_eq!(f2.uv, original.uv, "uv");
    assert_eq!(f2.vcol, original.vcol, "vcol");
    conferir_saida(&m);
}

/// K23: uma linha de 5 mm na mesma peça de uma caixa de 0,6 m, copiadas com escala 0,001 em torno da origem e translação
/// de 3 m. A linha encolhe abaixo da menor medida (1e-5 m): a cópia toda é recusada, e o modelo fica igual.
#[test]
fn k23_linha_que_a_escala_encolhe_abaixo_da_menor_medida_recusa_a_copia_toda() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let pai = grupo(&mut m, &[a], "P");
    desenho::desenhar_linha(&mut m, Some(a), p(0.0, 0.0, 0.8), p(0.005, 0.0, 0.8), None)
        .expect("uma linha de 5 mm");
    let antes = retrato(&m, pai);
    let escala = t(3.0, 0.0, 0.0) * DMat4::from_scale(p(0.001, 0.001, 0.001));
    let e = erro_de(copiar_com(
        &mut m,
        &[],
        escala,
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    ));
    assert!(
        matches!(e, ErroTransformar::Colapsa),
        "a linha encolhida deve dar Colapsa"
    );
    assert_eq!(retrato(&m, pai), antes, "o modelo fica igual");
}

/// Volume (m³) das faces que estão direto no grupo `g`, pelos tetraedros das faces trianguladas (como `volume_do_grupo`
/// em `tests/copiar.rs`).
fn volume_direto(m: &ModeloLivre, g: Option<u32>) -> f64 {
    let md: &Model = m.modelo();
    let mut soma = 0.0;
    for f in md.faces.values().filter(|f| f.group == g) {
        let ext = md.pts(&f.outer);
        let furos: Vec<Vec<DVec3>> = f.holes.iter().map(|h| md.pts(h)).collect();
        for tri in geom::triangulate(&ext, &furos, geom::newell(&ext)) {
            soma += tri[0].dot(tri[1].cross(tri[2])) / 6.0;
        }
    }
    soma
}

/// K24: P com duas caixas de 0,21 m³ cada, copiado com espelho em X (escala −1 em X) e translação de 5 m. As duas peças
/// da cópia saem no par de P, cada uma com o volume da peça de origem e com sinal positivo.
#[test]
fn k24_grupo_espelhado_em_x_sai_com_volume_positivo_e_duas_pecas() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    assert!((volume_direto(&m, Some(a)) - 0.21).abs() <= 1e-9);
    let espelho = t(5.0, 0.0, 0.0) * DMat4::from_scale(p(-1.0, 1.0, 1.0));
    let r = copiar_com(
        &mut m,
        &[],
        espelho,
        OpcoesDaCopia {
            grupos: &[pai],
            ..Default::default()
        },
        None,
    )
    .expect("o espelho do grupo");
    assert_eq!(r.grupos.len(), 1);
    let pecas = filhos(&m, r.grupos[0]);
    assert_eq!(pecas.len(), 2, "duas peças no par");
    for g in &pecas {
        let v = volume_direto(&m, Some(*g));
        assert!((v - 0.21).abs() <= 1e-9, "volume da peça espelhada: {v}");
    }
}
