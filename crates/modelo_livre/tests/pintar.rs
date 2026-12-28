//! Pintura de faces com um material do projeto (P7a): a entrada na tabela `materials`, a ida e volta pela geometria, o
//! bloqueio, o que sai quando não há mais uso, e as operações que mexem numa face pintada. Metros na geometria; a
//! caixa de teste sai de `caixa_em_mm` (milímetros na entrada).

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::DVec3;
use modelo::{
    Ambiente, GeometriaLivre, Historico, Id, Material as MaterialDoProjeto, ObjetoLivre, Projeto,
    Transformacao, nome_do_material_do_projeto,
};
use modelo_livre::ModeloLivre;
use modelo_livre::alvos::AlvoRef;
use modelo_livre::desenho;
use modelo_livre::juntar::juntar;
use modelo_livre::pintar::{Pintado, Quais, Tinta, pintar};
use modelo_livre::puxar::puxar;
use modelo_livre::{caixa_em_mm, de_geometria, para_geometria};
use sketchcraft::csg::{prism, to_group};
use sketchcraft::model::{Definition, FaceUv, Material, Model, TexPlace};

fn caixa(lados_mm: [f64; 3]) -> ModeloLivre {
    let geometria = caixa_em_mm(lados_mm).expect("caixa de teste");
    de_geometria(&geometria).expect("abre a caixa").0
}

fn todas_as_faces(m: &ModeloLivre) -> Vec<u32> {
    m.modelo().faces.keys().copied().collect()
}

/// A face cuja normal aponta mais para `direcao`.
fn face_virada_para(m: &ModeloLivre, direcao: DVec3) -> u32 {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .max_by(|a, b| {
            md.normal(*a)
                .dot(direcao)
                .total_cmp(&md.normal(*b).dot(direcao))
        })
        .expect("uma face")
}

fn material_da_face(m: &ModeloLivre, face: u32) -> Option<String> {
    m.modelo().faces.get(&face).and_then(|f| f.material.clone())
}

fn nome_de(id: Id<MaterialDoProjeto>) -> String {
    nome_do_material_do_projeto(id)
}

fn entradas_do_projeto(m: &ModeloLivre) -> Vec<String> {
    m.modelo()
        .materials
        .keys()
        .filter(|n| n.starts_with(modelo::PREFIXO_DO_MATERIAL_DO_PROJETO))
        .cloned()
        .collect()
}

/// Um projeto com um ambiente e um objeto livre de uma caixa de 600 x 400 x 300 mm (a montagem de `vista3d`).
fn projeto_com_caixa() -> (Projeto, Id<ObjetoLivre>) {
    let mut p = Projeto::novo("Pintura");
    let (ambiente, _) = p
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 1,
            }))
        })
        .expect("ambiente");
    let (id, _) = p
        .transacao("modelo livre", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa".into(),
                posicao: Transformacao::identidade(),
                geometria: caixa_em_mm([600.0, 400.0, 300.0]).expect("caixa de teste"),
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    (p, id)
}

fn geometria_do_objeto(p: &Projeto, id: Id<ObjetoLivre>) -> GeometriaLivre {
    p.vista()
        .modelos_livres()
        .iter()
        .find(|(objeto, _)| *objeto == id)
        .map(|(_, o)| o.geometria.clone())
        .expect("o objeto")
}

/// Pinta a face `face` do objeto `id` com `tinta`: abre a geometria, pinta, grava e registra o passo.
fn pintar_no_objeto(
    p: &mut Projeto,
    h: &mut Historico,
    id: Id<ObjetoLivre>,
    face: u32,
    tinta: &Tinta,
) {
    let mut m = de_geometria(&geometria_do_objeto(p, id)).expect("abre").0;
    pintar(&mut m, &[face], Some(tinta), Quais::Todas, None).expect("pinta");
    let nova = para_geometria(&m).expect("geometria");
    let (_, registro) = p
        .transacao("Pintar", |tx| tx.alterar(id, |o| o.geometria = nova))
        .expect("grava a pintura");
    h.registrar(registro);
}

/// Confere o estado do objeto: sem `pintura`, a face não cita material e não há entrada; com ela, a face cita o
/// material, a tabela `materials` tem só essa entrada (com a cor `cor`), e o projeto cita só esse material. A ida e
/// volta da geometria não tem reparo em nenhum dos casos.
fn confere_estado(
    p: &Projeto,
    id: Id<ObjetoLivre>,
    face: u32,
    pintura: Option<(Id<MaterialDoProjeto>, [f32; 3])>,
) {
    let g = geometria_do_objeto(p, id);
    let (m, reparos) = de_geometria(&g).expect("abre");
    assert!(reparos.is_empty(), "{reparos:?}");
    let md = m.modelo();
    match pintura {
        Some((material, cor)) => {
            let nome = nome_de(material);
            assert_eq!(material_da_face(&m, face), Some(nome.clone()));
            assert_eq!(
                md.materials.keys().cloned().collect::<Vec<_>>(),
                vec![nome.clone()]
            );
            assert_eq!(md.materials[&nome].color, cor);
            assert_eq!(
                p.vista().materiais_referenciados(),
                BTreeSet::from([material])
            );
        }
        None => {
            assert_eq!(material_da_face(&m, face), None);
            assert!(md.materials.is_empty(), "{:?}", md.materials.keys());
            assert!(p.vista().materiais_referenciados().is_empty());
        }
    }
}

#[test]
fn desfazer_e_refazer_a_troca_de_material_voltam_certo() {
    let (mut p, id) = projeto_com_caixa();
    let mut h = Historico::novo(100);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let b: Id<MaterialDoProjeto> = Id::novo();
    let cor_a = [200.0 / 255.0, 100.0 / 255.0, 50.0 / 255.0];
    let cor_b = [10.0 / 255.0, 20.0 / 255.0, 30.0 / 255.0];
    let face = todas_as_faces(&de_geometria(&geometria_do_objeto(&p, id)).expect("abre").0)[0];

    // passo 1: a face de A; passo 2: a mesma face de B
    pintar_no_objeto(
        &mut p,
        &mut h,
        id,
        face,
        &Tinta::do_projeto(a, [200, 100, 50]),
    );
    pintar_no_objeto(
        &mut p,
        &mut h,
        id,
        face,
        &Tinta::do_projeto(b, [10, 20, 30]),
    );
    confere_estado(&p, id, face, Some((b, cor_b)));

    h.desfazer(&mut p).expect("desfaz").expect("há passo");
    confere_estado(&p, id, face, Some((a, cor_a)));

    h.refazer(&mut p).expect("refaz").expect("há passo");
    confere_estado(&p, id, face, Some((b, cor_b)));

    // depois do refazer, um desfazer leva a A, e o seguinte, à caixa sem pintura e sem entrada
    h.desfazer(&mut p).expect("desfaz").expect("há passo");
    confere_estado(&p, id, face, Some((a, cor_a)));
    h.desfazer(&mut p).expect("desfaz").expect("há passo");
    confere_estado(&p, id, face, None);
}

#[test]
fn pintar_uma_face_guarda_o_material_e_a_cor_na_tabela() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let tinta = Tinta::do_projeto(a, [200, 100, 50]);
    let face = todas_as_faces(&m)[0];
    let r = pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta");
    assert_eq!(
        r,
        Pintado {
            mudaram: 1,
            bloqueadas: 0
        }
    );
    let nome = nome_de(a);
    let md = m.modelo();
    assert_eq!(
        md.faces
            .values()
            .filter(|f| f.material.as_deref() == Some(nome.as_str()))
            .count(),
        1
    );
    assert_eq!(
        md.faces.values().filter(|f| f.material.is_none()).count(),
        5
    );
    assert_eq!(
        md.materials[&nome].color,
        [200.0 / 255.0, 100.0 / 255.0, 50.0 / 255.0]
    );
}

#[test]
fn ida_e_volta_pela_geometria_nao_tem_reparo() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let tinta = Tinta::do_projeto(a, [200, 100, 50]);
    let face = todas_as_faces(&m)[0];
    pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta");
    let g = para_geometria(&m).expect("geometria");
    let (volta, reparos) = de_geometria(&g).expect("abre de volta");
    assert!(reparos.is_empty(), "{reparos:?}");
    assert_eq!(para_geometria(&volta).expect("geometria de novo"), g);
    assert_eq!(material_da_face(&volta, face), Some(nome_de(a)));
    assert!(g.materiais_do_projeto().contains(&a));
}

#[test]
fn pintar_de_novo_com_o_mesmo_nao_muda_nada() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let tinta = Tinta::do_projeto(a, [200, 100, 50]);
    let face = todas_as_faces(&m)[0];
    pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta");
    let antes = para_geometria(&m).expect("geometria");
    let r = pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta de novo");
    assert_eq!(r, Pintado::default());
    assert_eq!(para_geometria(&m).expect("geometria"), antes);
    // lista vazia e id que não é face: nada muda
    assert_eq!(
        pintar(&mut m, &[], Some(&tinta), Quais::Todas, None).expect("vazia"),
        Pintado::default()
    );
    assert_eq!(
        pintar(&mut m, &[99999], Some(&tinta), Quais::Todas, None).expect("inexistente"),
        Pintado::default()
    );
    assert_eq!(para_geometria(&m).expect("geometria"), antes);
}

/// Pintar a face tira a imagem, as coordenadas e a cor por vértice dela: tudo era do material antigo.
#[test]
fn pintar_tira_imagem_coordenadas_e_cores_da_face() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let face = todas_as_faces(&m)[0];
    let quadro = FaceUv {
        outer: vec![[0.0, 0.0]; 4],
        holes: vec![],
    };
    m.operar(None, |md| {
        let f = md.faces.get_mut(&face).expect("a face");
        f.tex = Some(TexPlace {
            material: "x".into(),
            u: [1.0, 0.0, 0.0],
            v: [0.0, 1.0, 0.0],
            origin: [0.0; 3],
        });
        f.uv = Some(quadro.clone());
        f.uv2 = Some(quadro.clone());
        f.vcol = Some(Default::default());
        Ok(())
    })
    .expect("põe imagem, coordenadas e cor na face");
    let f = &m.modelo().faces[&face];
    assert!(
        f.tex.is_some() && f.uv.is_some() && f.uv2.is_some() && f.vcol.is_some(),
        "a porta deixou a face sem um dos quatro"
    );

    let a: Id<MaterialDoProjeto> = Id::novo();
    pintar(
        &mut m,
        &[face],
        Some(&Tinta::do_projeto(a, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta");
    let f = &m.modelo().faces[&face];
    assert_eq!(f.material.as_deref(), Some(nome_de(a).as_str()));
    assert!(f.tex.is_none(), "a imagem era do material antigo");
    assert!(f.uv.is_none(), "as coordenadas da imagem também");
    assert!(f.uv2.is_none(), "a segunda coordenada também");
    assert!(f.vcol.is_none(), "a cor por vértice também");
}

/// Pintar outra face com o mesmo material e outra cor de reserva troca a cor da entrada que já existe, sem
/// criar outra.
#[test]
fn outra_face_com_o_mesmo_material_e_outra_cor_atualiza_a_entrada() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let faces = todas_as_faces(&m);
    let (primeira, segunda) = (faces[0], faces[1]);
    pintar(
        &mut m,
        &[primeira],
        Some(&Tinta::do_projeto(a, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta a primeira");
    let r = pintar(
        &mut m,
        &[segunda],
        Some(&Tinta::do_projeto(a, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta a segunda");
    assert_eq!(r.mudaram, 1);
    let nome = nome_de(a);
    assert_eq!(entradas_do_projeto(&m), vec![nome.clone()]);
    assert_eq!(
        m.modelo().materials[&nome].color,
        [10.0 / 255.0, 20.0 / 255.0, 30.0 / 255.0]
    );
    assert_eq!(material_da_face(&m, primeira), Some(nome.clone()));
    assert_eq!(material_da_face(&m, segunda), Some(nome));
}

#[test]
fn id_repetido_conta_uma_vez() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let tinta = Tinta::do_projeto(Id::novo(), [200, 100, 50]);
    let face = todas_as_faces(&m)[0];
    let r = pintar(&mut m, &[face, face], Some(&tinta), Quais::Todas, None).expect("pinta");
    assert_eq!(r.mudaram, 1);
}

#[test]
fn trocar_o_material_tira_a_entrada_antiga_e_tirar_a_pintura_limpa_tudo() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let b: Id<MaterialDoProjeto> = Id::novo();
    let face = todas_as_faces(&m)[0];
    let ta = Tinta::do_projeto(a, [200, 100, 50]);
    let tb = Tinta::do_projeto(b, [10, 20, 30]);
    pintar(&mut m, &[face], Some(&ta), Quais::Todas, None).expect("pinta A");
    let r = pintar(&mut m, &[face], Some(&tb), Quais::Todas, None).expect("troca por B");
    assert_eq!(r.mudaram, 1);
    assert_eq!(entradas_do_projeto(&m), vec![nome_de(b)]);
    pintar(&mut m, &[face], None, Quais::Todas, None).expect("tira a pintura");
    assert_eq!(material_da_face(&m, face), None);
    assert!(entradas_do_projeto(&m).is_empty());
}

#[test]
fn so_sem_material_nao_troca_as_faces_ja_pintadas() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let b: Id<MaterialDoProjeto> = Id::novo();
    let face = todas_as_faces(&m)[0];
    pintar(
        &mut m,
        &[face],
        Some(&Tinta::do_projeto(a, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta A");
    let todas = todas_as_faces(&m);
    let r = pintar(
        &mut m,
        &todas,
        Some(&Tinta::do_projeto(b, [10, 20, 30])),
        Quais::SoSemMaterial,
        None,
    )
    .expect("pinta o resto");
    assert_eq!(r.mudaram, 5);
    assert_eq!(material_da_face(&m, face), Some(nome_de(a)));
}

#[test]
fn face_de_grupo_bloqueado_conta_e_nao_muda() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    m.operar(None, |md| {
        for grupo in md.groups.values_mut() {
            grupo.locked = true;
        }
        Ok(())
    })
    .expect("trava o grupo");
    let face = todas_as_faces(&m)[0];
    let tinta = Tinta::do_projeto(Id::novo(), [200, 100, 50]);
    let r = pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta");
    assert_eq!(
        r,
        Pintado {
            mudaram: 0,
            bloqueadas: 1
        }
    );
    assert_eq!(material_da_face(&m, face), None);
}

#[test]
fn entrada_sem_prefixo_fica_e_entrada_citada_so_por_definicao_fica() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    m.operar(None, |md| {
        md.materials.insert(
            "madeira".into(),
            Material {
                color: [0.5, 0.5, 0.5],
                ..Default::default()
            },
        );
        Ok(())
    })
    .expect("entrada sem prefixo");
    let a: Id<MaterialDoProjeto> = Id::novo();
    let face = todas_as_faces(&m)[0];
    pintar(
        &mut m,
        &[face],
        Some(&Tinta::do_projeto(a, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta A");
    assert!(m.modelo().materials.contains_key("madeira"));

    // A fica só numa face de um componente: a face da raiz perde a pintura, e a entrada sobrevive
    let nome = nome_de(a);
    m.operar(None, |md| {
        let copia: Model = md.clone();
        // o id do componente vem do contador do núcleo: 1 já é de outra entidade
        let chave: u32 = 1_000_000;
        md.next_id = md.next_id.max(chave + 1);
        md.definitions.insert(
            chave,
            Definition {
                name: "peca".into(),
                model: Arc::new(copia),
                ..Default::default()
            },
        );
        for f in md.faces.values_mut() {
            f.material = None;
            f.tex = None;
        }
        Ok(())
    })
    .expect("componente cita A");
    assert!(m.modelo().materials.contains_key(&nome));
}

/// Base de um prisma de 0,6 m x 0,4 m a partir de `x0`, no plano z = 0.
fn base(x0: f64) -> [DVec3; 4] {
    [
        DVec3::new(x0, 0.0, 0.0),
        DVec3::new(x0 + 0.6, 0.0, 0.0),
        DVec3::new(x0 + 0.6, 0.4, 0.0),
        DVec3::new(x0, 0.4, 0.0),
    ]
}

#[test]
fn juntar_duas_pecas_pintadas_guarda_as_duas_cores() {
    let mut m = ModeloLivre::novo();
    let (ga, gb) = m
        .operar(None, |md| {
            let pa = prism(&base(0.0), DVec3::new(0.0, 0.0, 0.3), None);
            let ga = to_group(md, &pa, "A")?;
            let pb = prism(&base(0.6), DVec3::new(0.0, 0.0, 0.3), None);
            let gb = to_group(md, &pb, "B")?;
            Ok((ga, gb))
        })
        .expect("duas caixas encostadas");
    let a: Id<MaterialDoProjeto> = Id::novo();
    let b: Id<MaterialDoProjeto> = Id::novo();
    let faces_de = |m: &ModeloLivre, g: u32| -> Vec<u32> {
        m.modelo()
            .faces
            .iter()
            .filter(|(_, f)| f.group == Some(g))
            .map(|(id, _)| *id)
            .collect()
    };
    let faces_a = faces_de(&m, ga);
    let faces_b = faces_de(&m, gb);
    pintar(
        &mut m,
        &faces_a,
        Some(&Tinta::do_projeto(a, [200, 0, 0])),
        Quais::Todas,
        None,
    )
    .expect("pinta A");
    pintar(
        &mut m,
        &faces_b,
        Some(&Tinta::do_projeto(b, [0, 0, 200])),
        Quais::Todas,
        None,
    )
    .expect("pinta B");
    // a juntagem recebe uma face de cada peça (como a tela faz); grupo não é alvo de juntar
    let j = juntar(
        &mut m,
        &[AlvoRef::Face(faces_a[0]), AlvoRef::Face(faces_b[0])],
        None,
    )
    .expect("junta");
    let do_resultado: Vec<Option<String>> = faces_de(&m, j.grupo)
        .into_iter()
        .map(|f| material_da_face(&m, f))
        .collect();
    assert!(do_resultado.contains(&Some(nome_de(a))));
    assert!(do_resultado.contains(&Some(nome_de(b))));
    assert_eq!(entradas_do_projeto(&m).len(), 2);
    let g = para_geometria(&m).expect("geometria");
    let (volta, reparos) = de_geometria(&g).expect("abre de volta");
    assert!(reparos.is_empty(), "{reparos:?}");
    assert_eq!(para_geometria(&volta).expect("geometria de novo"), g);
}

#[test]
fn puxar_face_pintada_mantem_a_pintura() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let lateral = face_virada_para(&m, DVec3::X);
    pintar(
        &mut m,
        &[lateral],
        Some(&Tinta::do_projeto(a, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta");
    puxar(&mut m, lateral, 0.1, None).expect("puxa a face");
    assert_eq!(material_da_face(&m, lateral), Some(nome_de(a)));
    assert!(entradas_do_projeto(&m).contains(&nome_de(a)));
}

#[test]
fn cortar_face_pintada_com_retangulo_deixa_as_duas_partes_pintadas() {
    let mut m = caixa([600.0, 400.0, 300.0]);
    let a: Id<MaterialDoProjeto> = Id::novo();
    let topo = face_virada_para(&m, DVec3::Z);
    pintar(
        &mut m,
        &[topo],
        Some(&Tinta::do_projeto(a, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta o topo");
    let cantos = [
        DVec3::new(0.1, 0.1, 0.3),
        DVec3::new(0.3, 0.1, 0.3),
        DVec3::new(0.3, 0.2, 0.3),
        DVec3::new(0.1, 0.2, 0.3),
    ];
    // desenhado dentro do grupo da caixa (como em `celulas.rs`): só assim o retângulo corta a face
    let grupo_da_caixa = m.modelo().faces[&topo].group;
    desenho::desenhar_retangulo(&mut m, grupo_da_caixa, cantos, None).expect("retângulo no topo");
    let md = m.modelo();
    let topos: Vec<u32> = md
        .faces
        .keys()
        .copied()
        .filter(|f| md.normal(*f).z > 0.99)
        .collect();
    assert!(topos.len() >= 2, "o retângulo divide o topo");
    assert!(
        topos
            .iter()
            .all(|f| material_da_face(&m, *f) == Some(nome_de(a)))
    );
}

#[test]
fn apagar_face_pintada_tira_a_entrada() {
    let mut m = ModeloLivre::novo();
    let d = desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(2.2, 0.0, 0.0),
            DVec3::new(2.2, 0.2, 0.0),
            DVec3::new(2.0, 0.2, 0.0),
        ],
        None,
    )
    .expect("retângulo solto");
    let face = d.faces[0];
    let a: Id<MaterialDoProjeto> = Id::novo();
    pintar(
        &mut m,
        &[face],
        Some(&Tinta::do_projeto(a, [200, 100, 50])),
        Quais::Todas,
        None,
    )
    .expect("pinta");
    assert!(entradas_do_projeto(&m).contains(&nome_de(a)));
    desenho::apagar(&mut m, &[AlvoRef::Face(face)], None).expect("apaga a face");
    assert!(!entradas_do_projeto(&m).contains(&nome_de(a)));
}
