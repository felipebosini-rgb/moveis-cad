//! Véu do que está fora do grupo aberto (contrato G8): com um grupo do modelo livre aberto, as faces e os componentes do
//! mesmo objeto que não são dele saem cobertos por um véu claro. É só desenho (`veu_livre`): a malha da cena, a
//! captura, a medida e o projeto não mudam. Caixas de 600 mm inventadas, câmera fixa, como em `grupo_ferramentas.rs`, de
//! onde copiamos os auxiliares. A geometria é em metros; a tela e os destaques, em milímetros.

use std::collections::BTreeSet;
use std::sync::Arc;

use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::casos::componente_no_grupo;
use modelo_livre::{DVec3, ModeloLivre, desenho, para_geometria, puxar};
use vista3d::{ModoVista, ReferenciaObjeto};

/// A cor do véu: a de `COR_DO_VEU` em `edicao_livre.rs`, escrita à mão (como faz `desenho_livre_vistas.rs`).
const VEU: [u8; 4] = [0xf7, 0xf2, 0xe9, 150];
/// A cor da face escolhida: a de `azul_face` em `montar_destaques`.
const AZUL_FACE: [u8; 4] = [40, 100, 230, 70];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Uma caixa de 600 mm no ponto `o`, solta na raiz, sem grupo.
fn caixa_solta(m: &mut ModeloLivre, o: DVec3) {
    let r = [
        o,
        o + v(0.6, 0.0, 0.0),
        o + v(0.6, 0.6, 0.0),
        o + v(0.0, 0.6, 0.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, r, None).unwrap().faces[0];
    let sinal = m.modelo().normal(f).z.signum();
    puxar::puxar(m, f, 0.6 * sinal, None).unwrap();
}

/// Uma caixa de 600 mm como grupo automático (peça, sem grupo filho). Devolve o id do grupo.
fn peca(m: &mut ModeloLivre, o: DVec3) -> u32 {
    let antes: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    caixa_solta(m, o);
    let novas: Vec<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    m.operar(None, |x| x.group(&novas, "Peça".to_string()))
        .expect("peça")
}

/// Põe `ids` (grupos de peça) dentro de um grupo do usuário novo.
fn agrupar_em(m: &mut ModeloLivre, ids: &[u32]) -> u32 {
    m.operar(None, |x| x.group(ids, "Conjunto".to_string()))
        .expect("grupo do usuário")
}

/// Uma caixa de 600 mm dentro de um grupo do usuário de uma peça só. Devolve o id desse grupo.
fn grupo_de_caixa(m: &mut ModeloLivre, o: DVec3) -> u32 {
    let p = peca(m, o);
    agrupar_em(m, &[p])
}

/// Cena: A (x 0) e C (x 2 m) no grupo P; B, caixa solta, em x 0,6 m, encostada em A; Q, grupo do usuário, em x 3 m.
/// Devolve modelo, P e Q.
fn cena() -> (ModeloLivre, u32, u32) {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    caixa_solta(&mut m, v(0.6, 0.0, 0.0));
    let q = grupo_de_caixa(&mut m, v(3.0, 0.0, 0.0));
    (m, p, q)
}

/// Sessão com o modelo `m` em edição (como em `grupo_ferramentas.rs`), com o objeto na identidade.
fn sessao_com(m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
    sessao_com_na_posicao(m, Transformacao::identidade())
}

/// Como `sessao_com`, com o objeto na posição `posicao` (em vez da identidade).
fn sessao_com_na_posicao(m: &ModeloLivre, posicao: Transformacao) -> (Sessao, Id<ObjetoLivre>) {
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
                elevacao: 0.0,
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

fn cid_do(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap_or(0)
}

/// Move o cursor até `p` e clica com a ferramenta atual.
fn clicar_no(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) {
    let pos = pixel_do_ponto(s, id, p);
    s.fita_mover(pos.0, pos.1);
    let cid = cid_do(s, id);
    s.clicar_em(cid, pos.0, pos.1, Modificadores::default());
}

#[test]
fn v1_grupo_aberto_poe_veu_em_b_e_q_e_fechado_tira_tudo() {
    let (m, p, _) = cena();
    let (mut s, _id) = sessao_com(&m);
    assert!(s.veu_livre().is_empty(), "fechado: sem véu");
    assert!(
        s.destaques_livres().is_empty(),
        "fechado e sem escolha: nada"
    );
    s.abrir_grupo(p);
    assert!(
        s.destaques_livres().is_empty(),
        "com P aberto e sem escolha, os destaques seguem vazios: o véu tem lista própria"
    );
    let d = s.veu_livre();
    assert_eq!(d.len(), 24, "12 triângulos de B e 12 de Q");
    for t in d.iter() {
        assert_eq!(t.cor, VEU, "tudo em véu");
        for ponto in [t.a, t.b, t.c] {
            let x = ponto[0];
            assert!(x >= 599.0, "x {x} mm: fora de B e de Q");
            assert!(
                !(2001.0..=2599.0).contains(&x),
                "x {x} mm: dentro de C, que é do grupo"
            );
        }
    }
    s.fechar_grupo();
    assert!(s.veu_livre().is_empty(), "fechado de novo: vazia");
}

#[test]
fn v2_face_escolhida_de_a_sai_por_cima_do_veu() {
    let (m, p, _) = cena();
    let (mut s, id) = sessao_com(&m);
    s.abrir_grupo(p);
    // O centro da face de A voltada para a frente (y 0).
    clicar_no(&mut s, id, v(0.3, 0.0, 0.3));
    let veu = s.veu_livre();
    assert_eq!(veu.len(), 24, "o véu: 12 triângulos de B e 12 de Q");
    assert!(veu.iter().all(|t| t.cor == VEU), "tudo em véu");
    let d = s.destaques_livres();
    assert_eq!(d.len(), 2, "a face escolhida: 2 triângulos");
    assert!(
        d.iter().all(|t| t.cor == AZUL_FACE),
        "a face escolhida em azul"
    );
}

#[test]
fn v3_abrir_e_fechar_nao_mudam_a_malha_nem_o_projeto() {
    let (m, p, _) = cena();
    let (mut s, _id) = sessao_com(&m);
    let cena_antes = s.cena();
    let projeto_antes = s.projeto().clone();
    let versao_antes = s.versao_do_projeto();
    s.abrir_grupo(p);
    assert_eq!(
        s.cena().objetos,
        cena_antes.objetos,
        "a malha da cena com P aberto"
    );
    s.fechar_grupo();
    assert_eq!(
        s.cena().objetos,
        cena_antes.objetos,
        "a malha da cena depois de fechar"
    );
    assert_eq!(s.projeto(), &projeto_antes, "o projeto não muda");
    assert_eq!(s.versao_do_projeto(), versao_antes, "a versão não muda");
}

#[test]
fn v4_a_captura_da_ponta_de_b_nao_muda_com_o_grupo_aberto() {
    let (m, p, _) = cena();
    let (mut s, id) = sessao_com(&m);
    s.definir_ferramenta(Ferramenta::Linha);
    // A ponta de B mais longe de A e de C: (1,2 m, 0, 0,6 m).
    let (x, y) = pixel_do_ponto(&mut s, id, v(1.2, 0.0, 0.6));
    s.fita_mover(x, y);
    let antes = s.captura_livre().map(|c| (c.ponto, c.ponto_objeto, c.tipo));
    assert!(antes.is_some(), "a captura acha a ponta de B");
    s.abrir_grupo(p);
    s.fita_mover(x, y);
    let depois = s.captura_livre().map(|c| (c.ponto, c.ponto_objeto, c.tipo));
    assert_eq!(depois, antes, "a captura é a mesma com P aberto");
}

#[test]
fn v5_o_cache_refaz_quando_o_grupo_aberto_muda() {
    let (m, p, q) = cena();
    let (mut s, id) = sessao_com(&m);
    s.abrir_grupo(p);
    let um = s.veu_livre();
    let dois = s.veu_livre();
    assert!(
        Arc::ptr_eq(&um, &dois),
        "o mesmo quadro devolve a mesma lista"
    );
    assert_eq!(um.len(), 24, "com P aberto: véu em B e Q");
    // Trocar a escolha (clicar numa face de A) não refaz o véu: a mesma lista.
    clicar_no(&mut s, id, v(0.3, 0.0, 0.3));
    assert!(
        Arc::ptr_eq(&um, &s.veu_livre()),
        "trocar a escolha devolve o mesmo véu"
    );
    // A câmera anda com P aberto: o véu não depende dela, então a mesma lista.
    s.definir_azimute_da_camera(30.0);
    assert!(
        Arc::ptr_eq(&um, &s.veu_livre()),
        "mudar a câmera devolve o mesmo véu"
    );
    // Abrir Q com P ainda aberto (a escolha é zerada, a câmera e a malha não mudam): véu em A, B e C.
    s.abrir_grupo(q);
    assert_eq!(s.veu_livre().len(), 36, "com Q aberto: véu em A, B e C");
    // Fechar, e abrir P de novo: volta a 24.
    s.fechar_grupo();
    s.abrir_grupo(p);
    assert_eq!(s.veu_livre().len(), 24, "de volta a P aberto");
}

#[test]
fn v6_no_raio_x_nao_ha_veu_e_na_maquete_ha() {
    let (m, p, _) = cena();
    let (mut s, _id) = sessao_com(&m);
    s.abrir_grupo(p);
    s.definir_modo_vista(ModoVista::RaioX);
    assert!(s.veu_livre().is_empty(), "no raio X, sem escolha: sem véu");
    s.definir_modo_vista(ModoVista::Maquete {
        variante: vista3d::VarianteMaquete::default(),
    });
    assert_eq!(s.veu_livre().len(), 24, "de volta à Maquete: o véu");
}

#[test]
fn v7_componente_fora_de_p_recebe_veu_e_o_de_dentro_nao() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a]);
    // Dentro de P: a instância de 0,6 m com origem em x 2 m (2000 a 2600 mm).
    componente_no_grupo(&mut m, p, v(2.0, 0.0, 0.0));
    let q = grupo_de_caixa(&mut m, v(4.0, 0.0, 0.0));
    // Fora de P, dentro de Q: origem em x 6 m (6000 a 6600 mm).
    componente_no_grupo(&mut m, q, v(6.0, 0.0, 0.0));
    let (mut s, _id) = sessao_com(&m);
    s.abrir_grupo(p);
    let d = s.veu_livre();
    assert_eq!(
        d.len(),
        24,
        "o box de Q e o componente de Q: 12 triângulos cada"
    );
    for t in d.iter() {
        assert_eq!(t.cor, VEU, "tudo em véu");
        for ponto in [t.a, t.b, t.c] {
            let x = ponto[0];
            let no_q = (3999.0..=4601.0).contains(&x);
            let no_componente_de_q = (5999.0..=6601.0).contains(&x);
            assert!(
                no_q || no_componente_de_q,
                "x {x} mm: fora de Q, ou no componente de P"
            );
        }
    }
}

#[test]
fn v8_corte_3d_que_tira_b_tira_tambem_o_veu_dela() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let c = peca(&mut m, v(2.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a, c]);
    // B sobe 1 m: a 800 mm, o corte tira B inteira e deixa Q (de 0 a 600 mm) inteiro.
    caixa_solta(&mut m, v(0.6, 0.0, 1.0));
    grupo_de_caixa(&mut m, v(3.0, 0.0, 0.0));
    let (mut s, _id) = sessao_com(&m);
    s.abrir_grupo(p);
    s.definir_altura_corte_3d(800.0);
    s.alternar_corte_3d();
    let d = s.veu_livre();
    assert_eq!(d.len(), 12, "só o véu de Q: 12 triângulos");
    assert!(
        d.iter()
            .all(|t| [t.a, t.b, t.c].iter().all(|ponto| ponto[0] >= 2999.0)),
        "nenhum véu de B: o corte a tirou"
    );
}

#[test]
fn v9_peca_de_grupo_aninhado_dentro_de_p_nao_recebe_veu() {
    let mut m = ModeloLivre::novo();
    // P > meio > peça: a peça A tem P como grupo de cima, então não recebe véu. A caixa B, ao lado, recebe.
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let meio = agrupar_em(&mut m, &[a]);
    let p = agrupar_em(&mut m, &[meio]);
    caixa_solta(&mut m, v(0.6, 0.0, 0.0));
    let (mut s, _id) = sessao_com(&m);
    s.abrir_grupo(p);
    let d = s.veu_livre();
    assert_eq!(d.len(), 12, "só o véu de B: 12 triângulos");
    for t in d.iter() {
        for ponto in [t.a, t.b, t.c] {
            let x = ponto[0];
            assert!(x >= 599.0, "x {x} mm: a peça de P recebeu véu");
        }
    }
}

#[test]
fn v10_corte_a_300_mm_nao_deixa_o_veu_de_b_passar_da_cota() {
    let (m, p, _) = cena();
    let (mut s, _id) = sessao_com(&m);
    s.abrir_grupo(p);
    // B vai de 0 a 600 mm em z: o corte a 300 mm deixa só a parte de baixo.
    s.definir_altura_corte_3d(300.0);
    s.alternar_corte_3d();
    let d = s.veu_livre();
    // O véu de B é o que está entre x 599 e 1201 mm (A é de P, C também, e Q fica em x 3000 mm).
    let de_b: Vec<_> = d
        .iter()
        .filter(|t| {
            [t.a, t.b, t.c]
                .iter()
                .all(|ponto| (599.0..=1201.0).contains(&ponto[0]))
        })
        .collect();
    assert!(!de_b.is_empty(), "o véu de B existe com o corte a 300 mm");
    for t in de_b {
        for ponto in [t.a, t.b, t.c] {
            let z = ponto[2];
            assert!(z <= 301.0, "z {z} mm: passa da cota do corte de 300 mm");
        }
    }
}

/// Os triângulos da malha do modelo livre em `s.cena()`, cada um como três pontos (f64, em mm).
fn triangulos_da_malha(s: &mut Sessao) -> Vec<[[f64; 3]; 3]> {
    let cena = s.cena();
    cena.objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. }))
        .flat_map(|o| {
            let p = &o.malha.posicoes;
            o.malha
                .triangulos
                .iter()
                .map(move |t| [p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]])
        })
        .collect()
}

/// O maior desvio (mm) entre `t` e `da_malha`, na melhor rotação da ordem dos três pontos. Zero é o mesmo triângulo.
fn desvio_do_triangulo(t: [[f64; 3]; 3], da_malha: [[f64; 3]; 3]) -> f64 {
    (0..3)
        .map(|r| {
            (0..3)
                .flat_map(|i| (0..3).map(move |k| (t[i][k] - da_malha[(i + r) % 3][k]).abs()))
                .fold(0.0, f64::max)
        })
        .fold(f64::INFINITY, f64::min)
}

/// A maior altura (z, mm) do véu sobre B (x entre 599 e 1201 mm).
fn topo_do_veu_de_b(d: &[vista3d::Destaque3d]) -> f64 {
    d.iter()
        .filter(|t| {
            [t.a, t.b, t.c]
                .iter()
                .all(|ponto| (599.0..=1201.0).contains(&ponto[0]))
        })
        .flat_map(|t| [t.a, t.b, t.c])
        .map(|ponto| ponto[2])
        .fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn v11_veu_de_objeto_girado_e_deslocado_bate_com_a_malha() {
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a]);
    // B: caixa solta, fora de P. Q: grupo com uma caixa e um componente, também fora de P.
    caixa_solta(&mut m, v(0.6, 0.0, 0.0));
    let q = grupo_de_caixa(&mut m, v(3.0, 0.0, 0.0));
    componente_no_grupo(&mut m, q, v(5.0, 0.0, 0.0));
    // O objeto girado 30 graus em Z e deslocado 1000 mm em x e 500 mm em y: a posição não é a identidade.
    let posicao =
        Transformacao::translacao(1000.0, 500.0, 0.0).compor(&Transformacao::rotacao_z(30.0));
    let (mut s, _id) = sessao_com_na_posicao(&m, posicao);
    s.abrir_grupo(p);
    let veu = s.veu_livre();
    assert_eq!(
        veu.len(),
        36,
        "B, a caixa de Q e o componente de Q: 12 triângulos cada"
    );
    let malha = triangulos_da_malha(&mut s);
    for t in veu.iter() {
        let tri = [t.a, t.b, t.c];
        let desvio = malha
            .iter()
            .map(|da_malha| desvio_do_triangulo(tri, *da_malha))
            .fold(f64::INFINITY, f64::min);
        assert!(
            desvio == 0.0,
            "triângulo do véu fora da malha: desvio máximo {desvio} mm"
        );
    }
}

#[test]
fn v12_realista_nao_recorta_o_veu_e_a_maquete_volta_a_cortar() {
    let (m, p, _) = cena();
    let (mut s, _id) = sessao_com(&m);
    s.abrir_grupo(p);
    // B vai de 0 a 600 mm em z; o corte a 300 mm.
    s.definir_altura_corte_3d(300.0);
    s.alternar_corte_3d();
    let maquete = ModoVista::Maquete {
        variante: vista3d::VarianteMaquete::default(),
    };
    s.definir_modo_vista(maquete);
    let na_maquete = topo_do_veu_de_b(&s.veu_livre());
    assert!(
        (299.0..=301.0).contains(&na_maquete),
        "na Maquete o véu de B para em 301 mm: topo {na_maquete} mm"
    );
    s.definir_modo_vista(ModoVista::Realista);
    let no_realista = topo_do_veu_de_b(&s.veu_livre());
    assert!(
        (599.0..=601.0).contains(&no_realista),
        "no Realista o véu de B vai até 600 mm: topo {no_realista} mm"
    );
    s.definir_modo_vista(maquete);
    let de_volta = topo_do_veu_de_b(&s.veu_livre());
    assert!(
        (299.0..=301.0).contains(&de_volta),
        "de volta à Maquete, 301 mm de novo: topo {de_volta} mm"
    );
}
