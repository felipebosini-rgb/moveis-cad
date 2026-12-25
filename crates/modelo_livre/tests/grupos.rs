//! Testes dos grupos do usuário (`grupos.rs`, etapa 2E, G1) pela porta pública: os casos T1 a T15 do contrato G1.
//! Medidas em metros, inventadas: a caixa A tem 0,6 × 0,5 × 0,7 e fica na origem; B fica encostada em x = 0,6; C fica
//! solta em x = 3.

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::{DMat4, DVec3};
use modelo_livre::AlvoRef;
use modelo_livre::alvos::{AlvoAresta, AlvoFace, AlvoVertice, AlvosLivres};
use modelo_livre::desenho;
use modelo_livre::grupos::{expandir_grupo, normalizar_escolha};
use modelo_livre::seguro::{ErroLivre, ModeloLivre};
use modelo_livre::transformar::{self, ErroTransformar};
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::{Definition, Group, Instance};

fn ponto(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Retângulo horizontal em z = `z` (metros), anti-horário visto de cima.
fn retangulo(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        ponto(x, y, z),
        ponto(x + w, y, z),
        ponto(x + w, y + h, z),
        ponto(x, y + h, z),
    ]
}

/// Caixa (metros) como sólidos do núcleo.
fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<Poly> {
    csg::prism(&retangulo(x, y, w, d, z), ponto(0.0, 0.0, h), None)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

fn assert_ponto_perto(a: DVec3, b: DVec3) {
    for (x, y) in a.to_array().iter().zip(b.to_array()) {
        assert!(perto(*x, y), "{a:?} difere de {b:?}");
    }
}

/// Uma caixa de 0,6 × 0,5 × 0,7 com o canto em `x`, como grupo solto na raiz. Devolve o id do grupo.
fn peca(m: &mut ModeloLivre, x: f64) -> u32 {
    m.operar(None, |modelo| {
        csg::to_group(modelo, &caixa(x, 0.0, 0.0, 0.6, 0.5, 0.7), "Peça")
    })
    .expect("caixa de teste")
}

/// Põe `ids` (grupos ou instâncias) dentro de um grupo novo e devolve o id dele.
fn grupo(m: &mut ModeloLivre, ids: &[u32], nome: &str) -> u32 {
    m.operar(None, |x| x.group(ids, nome.to_string()))
        .expect("grupo de teste")
}

/// Um P com estas peças e um grupo filho vazio dentro dele. Devolve (P, filho vazio).
fn grupo_com_filho_vazio(m: &mut ModeloLivre, pecas: &[u32]) -> (u32, u32) {
    m.operar(None, |x| {
        let vazio = x.begin_group("Vazio".to_string());
        x.active_group = None;
        let mut ids = pecas.to_vec();
        ids.push(vazio);
        let pai = x.group(&ids, "P".to_string())?;
        Ok((pai, vazio))
    })
    .expect("grupo com filho vazio")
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

/// As faces e as arestas que são do grupo `g` (direto), como alvos.
fn alvos_do_grupo(a: &AlvosLivres, g: u32) -> Vec<AlvoRef> {
    a.faces
        .iter()
        .filter(|f| f.grupo == Some(g))
        .map(|f| AlvoRef::Face(f.id))
        .chain(
            a.arestas
                .iter()
                .filter(|e| e.grupo == Some(g))
                .map(|e| AlvoRef::Aresta(e.id)),
        )
        .collect()
}

/// O que é do grupo `c` (faces e arestas) e as pontas com x acima de 2 m (o lado da caixa C). Para ver que não mudou.
fn lado_de_c(a: &AlvosLivres, c: u32) -> (Vec<AlvoFace>, Vec<AlvoAresta>, Vec<AlvoVertice>) {
    (
        a.faces
            .iter()
            .filter(|f| f.grupo == Some(c))
            .cloned()
            .collect(),
        a.arestas
            .iter()
            .filter(|e| e.grupo == Some(c))
            .cloned()
            .collect(),
        a.vertices
            .iter()
            .filter(|v| v.ponto.x > 2.0)
            .cloned()
            .collect(),
    )
}

fn assert_de_cima(a: &AlvosLivres, alvo: AlvoRef, esperado: Option<u32>) {
    assert_eq!(a.grupo_de_cima(alvo), esperado, "{alvo:?}");
}

#[test]
fn t1_a_e_b_no_pai_e_c_comum() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let c = peca(&mut m, 3.0);
    let pai = grupo(&mut m, &[a, b], "P");
    let al = AlvosLivres::de_modelo(&m);
    for f in &al.faces {
        let esperado = if f.grupo == Some(c) { None } else { Some(pai) };
        assert_de_cima(&al, AlvoRef::Face(f.id), esperado);
    }
    for e in &al.arestas {
        let esperado = if e.grupo == Some(c) { None } else { Some(pai) };
        assert_de_cima(&al, AlvoRef::Aresta(e.id), esperado);
    }
    for v in &al.vertices {
        let esperado = if v.ponto.x > 2.0 { None } else { Some(pai) };
        assert_de_cima(&al, AlvoRef::Vertice(v.id), esperado);
    }
    assert_eq!(al.grupos.iter().count(), 1, "uma tabela só");
    let g = al.grupos.grupo(pai).expect("P na tabela");
    let mut esperadas = vec![a, b];
    esperadas.sort();
    assert_eq!(g.pecas, esperadas);
    assert_eq!(g.numero_de_pecas(), 2);
    let (lo, hi) = g.caixa.expect("caixa de P");
    assert_ponto_perto(lo, ponto(0.0, 0.0, 0.0));
    assert_ponto_perto(hi, ponto(1.2, 0.5, 0.7));
}

#[test]
fn t2_instancia_com_pai_no_grupo() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let i = instancia_solta(&mut m);
    m.operar(None, |x| x.set_parent(&[i], Some(pai)))
        .expect("põe a instância em P");
    let al = AlvosLivres::de_modelo(&m);
    assert_de_cima(&al, AlvoRef::Instancia(i), Some(pai));
    assert_eq!(al.grupos.grupo(pai).expect("P").numero_de_pecas(), 3);
}

#[test]
fn t3_grupo_com_instancia_e_sem_filho_nao_e_do_usuario() {
    let mut m = ModeloLivre::novo();
    let i = instancia_solta(&mut m);
    m.operar(None, |x| {
        let g = x.begin_group("G".to_string());
        x.active_group = None;
        x.set_parent(&[i], Some(g))
    })
    .expect("instância no grupo");
    assert!(AlvosLivres::de_modelo(&m).grupos.vazia());
}

#[test]
fn t4_tres_niveis_so_o_de_cima_conta() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let c = peca(&mut m, 3.0);
    let p2 = grupo(&mut m, &[a, b], "P2");
    let p1 = grupo(&mut m, &[p2, c], "P1");
    let al = AlvosLivres::de_modelo(&m);
    for f in &al.faces {
        assert_de_cima(&al, AlvoRef::Face(f.id), Some(p1));
    }
    for e in &al.arestas {
        assert_de_cima(&al, AlvoRef::Aresta(e.id), Some(p1));
    }
    let tabela: Vec<u32> = al.grupos.iter().map(|g| g.id).collect();
    assert_eq!(tabela, vec![p1], "só P1 está na tabela");
    assert_eq!(al.grupos.grupo(p1).expect("P1").numero_de_pecas(), 3);
}

#[test]
fn t5_oculto_conta_na_lista_e_a_caixa_nao_conta_o_que_esta_oculto() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    // Uma face e uma aresta de A com `hidden` próprio (da entidade, não do grupo): continuam na expansão.
    let face_de_a = m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| f.group == Some(a))
        .map(|(k, _)| *k)
        .expect("face de A");
    let aresta_de_a = m
        .modelo()
        .edges
        .iter()
        .find(|(_, e)| e.group == Some(a))
        .map(|(k, _)| *k)
        .expect("aresta de A");
    m.operar(None, |x| {
        x.set_hidden(&[b], true)?;
        x.set_hidden(&[face_de_a, aresta_de_a], true)?;
        // Uma linha solta, desenhada direto em P, dentro da caixa A (assim a caixa só cresce pelo que é visível).
        let v1 = x.vertex_in(ponto(0.1, 0.1, 0.1), Some(pai));
        let v2 = x.vertex_in(ponto(0.2, 0.1, 0.1), Some(pai));
        let e = x.edge(v1, v2);
        x.edges.get_mut(&e).expect("aresta").group = Some(pai);
        Ok(())
    })
    .expect("oculta B e põe a linha");
    let alvos = expandir_grupo(m.modelo(), pai);
    let faces = alvos
        .iter()
        .filter(|x| matches!(x, AlvoRef::Face(_)))
        .count();
    let arestas = alvos
        .iter()
        .filter(|x| matches!(x, AlvoRef::Aresta(_)))
        .count();
    assert_eq!(faces, 12, "as faces de A e de B, a oculta inclusive");
    assert_eq!(arestas, 25, "as arestas de A e de B, mais a linha");
    let al = AlvosLivres::de_modelo(&m);
    let g = al.grupos.grupo(pai).expect("P");
    assert_eq!(g.numero_de_pecas(), 3, "A, B e P (a linha direta)");
    let (lo, hi) = g.caixa.expect("caixa de P");
    assert_ponto_perto(lo, ponto(0.0, 0.0, 0.0));
    assert_ponto_perto(hi, ponto(0.6, 0.5, 0.7));
}

#[test]
fn t6_normalizar_escolha() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let c = peca(&mut m, 3.0);
    let pai = grupo(&mut m, &[a, b], "P");
    let al = AlvosLivres::de_modelo(&m);
    let face_a = al
        .faces
        .iter()
        .find(|f| f.grupo == Some(a))
        .expect("face de A")
        .id;
    let face_c = al
        .faces
        .iter()
        .find(|f| f.grupo == Some(c))
        .expect("face de C")
        .id;
    let nada: BTreeSet<AlvoRef> = BTreeSet::new();

    // (a) P aberto que não existe mais vira None.
    assert_eq!(
        normalizar_escolha(&al, Some(987_654), &nada),
        (None, BTreeSet::new())
    );
    // (b) Grupo que não é mais do usuário (A, que está dentro de P) sai.
    assert_eq!(
        normalizar_escolha(&al, None, &BTreeSet::from([AlvoRef::Grupo(a)])),
        (None, BTreeSet::new())
    );
    // (c) Nada aberto: a face de A vira o grupo P; a de C (comum) fica.
    assert_eq!(
        normalizar_escolha(
            &al,
            None,
            &BTreeSet::from([AlvoRef::Face(face_a), AlvoRef::Face(face_c)])
        ),
        (
            None,
            BTreeSet::from([AlvoRef::Grupo(pai), AlvoRef::Face(face_c)])
        )
    );
    // (d) P aberto: só o que é de P fica (a face de A), e o Grupo sai.
    assert_eq!(
        normalizar_escolha(
            &al,
            Some(pai),
            &BTreeSet::from([
                AlvoRef::Face(face_a),
                AlvoRef::Face(face_c),
                AlvoRef::Grupo(pai),
            ])
        ),
        (Some(pai), BTreeSet::from([AlvoRef::Face(face_a)]))
    );

    // (e) P aberto sem geometria, só com um filho vazio: vira None.
    let mut vazio = ModeloLivre::novo();
    let (pai_vazio, _filho) = vazio
        .operar(None, |x| {
            x.next_id += 1;
            let topo = x.next_id;
            x.next_id += 1;
            let filho = x.next_id;
            x.groups.insert(
                topo,
                Group {
                    name: "P".to_string(),
                    ..Default::default()
                },
            );
            x.groups.insert(
                filho,
                Group {
                    name: "F".to_string(),
                    parent: Some(topo),
                    ..Default::default()
                },
            );
            Ok((topo, filho))
        })
        .expect("grupos vazios de teste");
    let al_vazio = AlvosLivres::de_modelo(&vazio);
    assert_eq!(
        normalizar_escolha(&al_vazio, Some(pai_vazio), &nada),
        (None, BTreeSet::new())
    );
}

#[test]
fn t7_apagar_tudo_de_a_e_de_b_tira_a_e_b_e_p_e_deixa_c() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let c = peca(&mut m, 3.0);
    let pai = grupo(&mut m, &[a, b], "P");
    let al = AlvosLivres::de_modelo(&m);
    let antes_c = lado_de_c(&al, c);
    let mut alvos = alvos_do_grupo(&al, a);
    alvos.extend(alvos_do_grupo(&al, b));
    let r = desenho::apagar(&mut m, &alvos, None).expect("apaga A e B");
    assert!(r.mudou);
    for g in [a, b, pai] {
        assert!(!m.modelo().groups.contains_key(&g), "grupo {g} some");
    }
    assert_eq!(
        lado_de_c(&AlvosLivres::de_modelo(&m), c),
        antes_c,
        "C não muda"
    );
}

#[test]
fn t8_apagar_so_as_faces_e_arestas_de_a_tira_a_e_p_fica_com_b() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let al = AlvosLivres::de_modelo(&m);
    desenho::apagar(&mut m, &alvos_do_grupo(&al, a), None).expect("apaga A");
    assert!(!m.modelo().groups.contains_key(&a), "A some");
    assert!(m.modelo().groups.contains_key(&pai), "P fica");
    let depois = AlvosLivres::de_modelo(&m);
    assert_eq!(depois.grupos.grupo(pai).expect("P").numero_de_pecas(), 1);
}

#[test]
fn t9_filho_vazio_de_p_some_e_automatico_vazio_de_fora_fica() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let (pai, filho_vazio) = grupo_com_filho_vazio(&mut m, &[a, b]);
    let automatico = m
        .operar(None, |x| {
            let g = x.begin_group("Automático".to_string());
            x.active_group = None;
            Ok(g)
        })
        .expect("grupo automático vazio");
    let al = AlvosLivres::de_modelo(&m);
    assert_eq!(al.grupos.grupo(pai).expect("P").numero_de_pecas(), 2);
    desenho::apagar(&mut m, &alvos_do_grupo(&al, a), None).expect("apaga tudo de A");
    assert!(!m.modelo().groups.contains_key(&a), "A some");
    assert!(
        !m.modelo().groups.contains_key(&filho_vazio),
        "o filho vazio de P some"
    );
    assert!(
        m.modelo().groups.contains_key(&automatico),
        "o automático vazio de fora fica"
    );
}

#[test]
fn t10_pai_que_fica_sem_filho_se_desfaz_e_a_linha_fica_solta() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let pai = grupo(&mut m, &[a], "P");
    m.operar(None, |x| {
        let v1 = x.vertex_in(ponto(0.1, 0.1, 0.1), Some(pai));
        let v2 = x.vertex_in(ponto(0.2, 0.1, 0.1), Some(pai));
        let e = x.edge(v1, v2);
        x.edges.get_mut(&e).expect("aresta").group = Some(pai);
        Ok(())
    })
    .expect("linha direta em P");
    let antes = AlvosLivres::de_modelo(&m);
    let linha = antes
        .arestas
        .iter()
        .find(|e| e.grupo == Some(pai))
        .expect("a linha de P")
        .id;
    desenho::apagar(&mut m, &alvos_do_grupo(&antes, a), None).expect("apaga A");
    let modelo = m.modelo();
    assert!(!modelo.groups.contains_key(&pai), "P some");
    let e = &modelo.edges[&linha];
    assert_eq!(e.group, None, "a linha fica solta");
    for v in [e.a, e.b] {
        assert_eq!(modelo.vertices[&v].group, None, "ponta {v} fica solta");
    }
}

#[test]
fn t11_apagar_o_grupo_inteiro_com_b_oculta() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    m.operar(None, |x| x.set_hidden(&[b], true))
        .expect("oculta B");
    let r = desenho::apagar(&mut m, &[AlvoRef::Grupo(pai)], None).expect("apaga P");
    assert_eq!(r.grupos, vec![pai]);
    assert!(r.mudou);
    for g in [a, b, pai] {
        assert!(!m.modelo().groups.contains_key(&g), "grupo {g} some");
    }
}

#[test]
fn t12_peca_bloqueada_dentro_recusa_com_a_frase_e_nada_muda() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("A").locked = true;
        Ok(())
    })
    .expect("bloqueia A");
    let antes = AlvosLivres::de_modelo(&m);
    let erro = desenho::apagar(&mut m, &[AlvoRef::Grupo(pai)], None).expect_err("recusa");
    assert_eq!(erro.to_string(), "Há uma peça bloqueada no grupo.");
    assert_eq!(
        AlvosLivres::de_modelo(&m),
        antes,
        "o modelo fica como estava"
    );

    // P bloqueado: o erro de grupo bloqueado de hoje.
    let mut m2 = ModeloLivre::novo();
    let a2 = peca(&mut m2, 0.0);
    let b2 = peca(&mut m2, 0.6);
    let pai2 = grupo(&mut m2, &[a2, b2], "P");
    m2.operar(None, |x| {
        x.groups.get_mut(&pai2).expect("P").locked = true;
        Ok(())
    })
    .expect("bloqueia P");
    let erro2 = desenho::apagar(&mut m2, &[AlvoRef::Grupo(pai2)], None).expect_err("recusa");
    assert!(
        erro2.to_string().contains("o grupo está bloqueado"),
        "{erro2}"
    );
}

#[test]
fn t13_transformar_e_copiar_recusam_grupo_sem_expandir() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let antes = AlvosLivres::de_modelo(&m);
    let t = DMat4::from_translation(ponto(0.5, 0.0, 0.0));
    let e1 = transformar::transformar(&mut m, &[AlvoRef::Grupo(pai)], t, None)
        .expect_err("transformar recusa");
    assert!(
        matches!(&e1, ErroTransformar::Livre(ErroLivre::Inconsistente(s)) if s == "grupo sem expandir"),
        "transformar: {e1:?}"
    );
    let e2 =
        transformar::copiar(&mut m, &[AlvoRef::Grupo(pai)], t, None).expect_err("copiar recusa");
    assert!(
        matches!(&e2, ErroTransformar::Livre(ErroLivre::Inconsistente(s)) if s == "grupo sem expandir"),
        "copiar: {e2:?}"
    );
    assert_eq!(
        AlvosLivres::de_modelo(&m),
        antes,
        "o modelo fica como estava"
    );
}

#[test]
fn t14_operacao_que_nao_mexe_em_p_nao_tira_filho_vazio() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let (pai, filho_vazio) = grupo_com_filho_vazio(&mut m, &[a, b]);
    let alvos = expandir_grupo(m.modelo(), a);
    transformar::transformar(
        &mut m,
        &alvos,
        DMat4::from_translation(ponto(-0.3, 0.0, 0.0)),
        None,
    )
    .expect("move A para fora de contato");
    assert!(
        m.modelo().groups.contains_key(&filho_vazio),
        "o filho vazio fica"
    );
    assert_eq!(m.modelo().groups[&filho_vazio].parent, Some(pai));
    let al = AlvosLivres::de_modelo(&m);
    assert_eq!(al.grupos.grupo(pai).expect("P").numero_de_pecas(), 2);
}

#[test]
fn t15_salvar_e_abrir_nao_tem_reparo_e_a_mesma_tabela() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let _pai = grupo(&mut m, &[a, b], "P");
    let (aberto, reparos) = ModeloLivre::de_model(m.modelo().clone()).expect("abre o modelo salvo");
    assert!(reparos.is_empty(), "nenhum reparo");
    assert_eq!(
        AlvosLivres::de_modelo(&aberto).grupos,
        AlvosLivres::de_modelo(&m).grupos
    );
}

/// Uma classe posta no id dado (o núcleo recusa classe de id que não é grupo nem instância).
fn com_classe(m: &mut ModeloLivre, id: u32) {
    m.operar(None, |x| {
        x.classes.insert(id, "estante".into());
        Ok(())
    })
    .expect("classe de teste");
}

#[test]
fn r1_i_classe_de_a_sai_com_a() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let _pai = grupo(&mut m, &[a, b], "P");
    com_classe(&mut m, a);
    let al = AlvosLivres::de_modelo(&m);
    desenho::apagar(&mut m, &alvos_do_grupo(&al, a), None).expect("apaga A");
    assert!(!m.modelo().groups.contains_key(&a), "A some");
    assert!(
        !m.modelo().classes.contains_key(&a),
        "a classe de A sai junto"
    );
}

#[test]
fn r1_ii_classes_de_a_e_de_p_saem_com_p() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    com_classe(&mut m, a);
    com_classe(&mut m, pai);
    desenho::apagar(&mut m, &[AlvoRef::Grupo(pai)], None).expect("apaga P");
    assert!(!m.modelo().classes.contains_key(&a), "a classe de A sai");
    assert!(!m.modelo().classes.contains_key(&pai), "a classe de P sai");
}

#[test]
fn r1_iii_p_que_se_desfaz_com_classe_perde_a_classe() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let pai = grupo(&mut m, &[a], "P");
    m.operar(None, |x| {
        let v1 = x.vertex_in(ponto(0.1, 0.1, 0.1), Some(pai));
        let v2 = x.vertex_in(ponto(0.2, 0.1, 0.1), Some(pai));
        let e = x.edge(v1, v2);
        x.edges.get_mut(&e).expect("aresta").group = Some(pai);
        Ok(())
    })
    .expect("linha direta em P");
    com_classe(&mut m, pai);
    let antes = AlvosLivres::de_modelo(&m);
    desenho::apagar(&mut m, &alvos_do_grupo(&antes, a), None).expect("apaga A");
    assert!(!m.modelo().groups.contains_key(&pai), "P some");
    assert!(!m.modelo().classes.contains_key(&pai), "a classe de P sai");
}

#[test]
fn r1_iv_instancia_com_classe_apagada_leva_a_classe() {
    let mut m = ModeloLivre::novo();
    let i = instancia_solta(&mut m);
    com_classe(&mut m, i);
    desenho::apagar(&mut m, &[AlvoRef::Instancia(i)], None).expect("apaga a instância");
    assert!(!m.modelo().instances.contains_key(&i), "a instância some");
    assert!(
        !m.modelo().classes.contains_key(&i),
        "a classe da instância sai"
    );
}

/// Tempo da limpeza de grupos (medição, não é teste de regressão). Rodar em release, um de cada vez:
/// `cargo test --release --locked -j 2 -p modelo_livre --test grupos -- --ignored --nocapture --test-threads=1`
#[test]
#[ignore]
fn tempo_da_limpeza_com_385_grupos_do_usuario() {
    let mut m = ModeloLivre::novo();
    for k in 0..385 {
        let a = peca(&mut m, k as f64 * 1.4);
        let b = peca(&mut m, k as f64 * 1.4 + 0.6);
        grupo(&mut m, &[a, b], "P");
    }
    assert_eq!(AlvosLivres::de_modelo(&m).grupos.iter().count(), 385);
    let inicio = std::time::Instant::now();
    m.operar(None, |_| Ok(())).expect("operação sem mudança");
    let tempo = inicio.elapsed();
    assert_eq!(AlvosLivres::de_modelo(&m).grupos.iter().count(), 385);
    println!(
        "limpeza: 770 peças em 385 grupos, operar sem mudança: {:.1} ms",
        tempo.as_secs_f64() * 1e3
    );
}

#[test]
fn r3_a_tirar_de_p_os_dois_e_p_some_so_com_um_p_fica() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    m.operar(None, |x| x.set_parent(&[a, b], None))
        .expect("tira A e B de P");
    assert!(!m.modelo().groups.contains_key(&pai), "P sem nada some");
    let al = AlvosLivres::de_modelo(&m);
    assert!(
        !alvos_do_grupo(&al, a).is_empty() && !alvos_do_grupo(&al, b).is_empty(),
        "A e B ficam com as faces"
    );
    assert!(al.grupos.vazia(), "sem P, nenhum grupo do usuário");

    // só A sai: P fica com B
    let mut m2 = ModeloLivre::novo();
    let a2 = peca(&mut m2, 0.0);
    let b2 = peca(&mut m2, 0.6);
    let pai2 = grupo(&mut m2, &[a2, b2], "P");
    m2.operar(None, |x| x.set_parent(&[a2], None))
        .expect("tira A de P");
    assert!(m2.modelo().groups.contains_key(&pai2), "P fica com B");
    assert_eq!(m2.modelo().groups[&a2].parent, None, "A saiu de P");
    assert_eq!(
        AlvosLivres::de_modelo(&m2)
            .grupos
            .grupo(pai2)
            .expect("P")
            .numero_de_pecas(),
        1
    );
}

#[test]
fn r3_b_p_com_a_e_instancia_se_desfaz_e_a_instancia_fica_solta() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let pai = grupo(&mut m, &[a], "P");
    let i = instancia_solta(&mut m);
    m.operar(None, |x| x.set_parent(&[i], Some(pai)))
        .expect("põe a instância em P");
    let al = AlvosLivres::de_modelo(&m);
    desenho::apagar(&mut m, &alvos_do_grupo(&al, a), None).expect("apaga A");
    assert!(
        !m.modelo().groups.contains_key(&pai),
        "P some: sem grupo filho, desfaz-se"
    );
    assert_eq!(
        m.modelo().instances[&i].parent,
        None,
        "a instância fica solta"
    );
}

#[test]
fn r3_c_tres_niveis_cada_apagada_leva_so_o_seu_nivel() {
    // P1 contém P2 (que contém A) e C: apagar A tira A e P2, e P1 fica com C
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let c = peca(&mut m, 3.0);
    let p2 = grupo(&mut m, &[a], "P2");
    let p1 = grupo(&mut m, &[p2, c], "P1");
    let al = AlvosLivres::de_modelo(&m);
    desenho::apagar(&mut m, &alvos_do_grupo(&al, a), None).expect("apaga A");
    let g = m.modelo();
    assert!(
        !g.groups.contains_key(&a) && !g.groups.contains_key(&p2),
        "A e P2 somem"
    );
    assert!(
        g.groups.contains_key(&p1) && g.groups.contains_key(&c),
        "P1 fica com C"
    );
    assert_eq!(g.groups[&c].parent, Some(p1), "C continua dentro de P1");

    // apagar C (P1 contém P2, com A): P1, P2 e A ficam
    let mut m2 = ModeloLivre::novo();
    let a2 = peca(&mut m2, 0.0);
    let c2 = peca(&mut m2, 3.0);
    let p2b = grupo(&mut m2, &[a2], "P2");
    let p1b = grupo(&mut m2, &[p2b, c2], "P1");
    let al2 = AlvosLivres::de_modelo(&m2);
    desenho::apagar(&mut m2, &alvos_do_grupo(&al2, c2), None).expect("apaga C");
    let g2 = m2.modelo();
    assert!(!g2.groups.contains_key(&c2), "C some");
    assert!(
        g2.groups.contains_key(&p1b) && g2.groups.contains_key(&p2b) && g2.groups.contains_key(&a2),
        "P1, P2 e A ficam"
    );
}

#[test]
fn r3_d_etiqueta_bloqueada_dentro_de_p_recusa_e_nada_muda() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let pai = grupo(&mut m, &[a], "P");
    let i = instancia_solta(&mut m);
    m.operar(None, |x| {
        x.set_parent(&[i], Some(pai))?;
        x.instances.get_mut(&i).expect("instância").tag = Some("Ferragem".to_string());
        x.locked_tags.insert("Ferragem".to_string());
        Ok(())
    })
    .expect("etiqueta bloqueada dentro de P");
    let antes = AlvosLivres::de_modelo(&m);
    let erro = desenho::apagar(&mut m, &[AlvoRef::Grupo(pai)], None).expect_err("recusa");
    assert_eq!(erro.to_string(), "Há uma peça bloqueada no grupo.");
    assert_eq!(
        AlvosLivres::de_modelo(&m),
        antes,
        "o modelo fica como estava"
    );
}

#[test]
fn r3_e_previa_de_grupo_nao_tem_segmento() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    let b = peca(&mut m, 0.6);
    let pai = grupo(&mut m, &[a, b], "P");
    let previa = transformar::previa(&m, &[AlvoRef::Grupo(pai)]);
    assert!(
        previa.segmentos.is_empty(),
        "prévia de grupo: nenhum segmento"
    );
    let copia = transformar::previa_da_copia(&m, &[AlvoRef::Grupo(pai)]);
    assert!(
        copia.segmentos.is_empty(),
        "prévia da cópia: nenhum segmento"
    );
}

#[test]
fn soltas_so_a_linha_que_nao_e_lado_de_face() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, 0.0);
    grupo(&mut m, &[a], "Conjunto");
    desenho::desenhar_linha(
        &mut m,
        None,
        ponto(2.0, 0.0, 0.0),
        ponto(3.0, 0.0, 0.0),
        None,
    )
    .expect("linha solta");
    let alvos = AlvosLivres::de_modelo(&m);
    let linha = alvos
        .arestas
        .iter()
        .find(|a| a.grupo.is_none())
        .expect("a linha solta é alvo")
        .id;
    assert_eq!(alvos.soltas, BTreeSet::from([linha]));
}

#[test]
fn soltas_ficam_vazias_sem_grupo_do_usuario() {
    let mut m = ModeloLivre::novo();
    peca(&mut m, 0.0);
    desenho::desenhar_linha(
        &mut m,
        None,
        ponto(2.0, 0.0, 0.0),
        ponto(3.0, 0.0, 0.0),
        None,
    )
    .expect("linha solta");
    assert!(AlvosLivres::de_modelo(&m).soltas.is_empty());
}
