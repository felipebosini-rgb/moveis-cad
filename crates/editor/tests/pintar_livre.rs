//! Face pintada com material do projeto na sessão (P8b): a cena mostra a cor e a aparência do material, trocar a
//! cor no projeto muda a face sem tesselar de novo (e o desfazer volta), material apagado vale a cor de reserva, e
//! a malha da cena traz uma entrada de UV por triângulo.

use acervo::{Acervos, sha256_hex};
use editor::movel::ErroEdicao;
use editor::{Balde, Ferramenta, Modificadores, Sessao};
use modelo::{
    Ambiente, GeometriaLivre, Material, Medida, Nivel, ObjetoLivre, Projeto, TipoMaterial,
    Transformacao, nome_do_material_do_projeto,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{DVec3, ModeloLivre, caixa_em_mm, de_geometria, desenho, para_geometria, puxar};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use vista3d::{Aparencia, ReferenciaObjeto};

/// Cor de reserva da tinta (vale só quando o material some do projeto): [200, 100, 50].
const RESERVA: [u8; 4] = [200, 100, 50, 255];

fn material(nome: &str, cor: Option<[u8; 3]>) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(180),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor,
        textura: None,
        aparencia: None,
    }
}

/// Sessão com uma caixa de 600 mm cuja primeira face está pintada com o material "Tinta azul" (cor [10, 20, 30]).
/// Devolve a sessão, o id do material e o id do objeto.
fn sessao_com_face_pintada() -> (Sessao, modelo::Id<Material>, modelo::Id<ObjetoLivre>) {
    let mut p = Projeto::novo("Teste");
    let (mat, _) = p
        .transacao("material", |tx| {
            Ok(tx.inserir(material("Tinta azul", Some([10, 20, 30]))))
        })
        .expect("material");
    let mut m = de_geometria(&caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa"))
        .expect("abre a caixa")
        .0;
    let face = *m.modelo().faces.keys().next().expect("uma face");
    let tinta = Tinta::do_projeto(mat, [200, 100, 50]);
    pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta");
    let geometria: GeometriaLivre = para_geometria(&m).expect("geometria");
    let (id, _) = p
        .transacao("objeto", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa".into(),
                posicao: Transformacao::identidade(),
                geometria,
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    (Sessao::com_projeto(p), mat, id)
}

/// A cor e o nome da aparência do primeiro triângulo com a cor `cor` na cena do objeto `id`.
fn cor_do_objeto(s: &mut Sessao, id: modelo::Id<ObjetoLivre>, cor: [u8; 4]) -> Option<String> {
    let cena = s.cena_da_obra();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena");
    let i = objeto.malha.cores.iter().position(|c| *c == cor)?;
    cena.aparencia(objeto.malha.aparencias[i])
        .map(|a| a.nome.clone())
}

#[test]
fn a_cena_mostra_a_cor_e_a_aparencia_do_material_do_projeto() {
    let (mut s, _mat, id) = sessao_com_face_pintada();
    let nome =
        cor_do_objeto(&mut s, id, [10, 20, 30, 255]).expect("a face pintada tem a cor do material");
    assert_eq!(nome, "Tinta azul");
}

#[test]
fn trocar_a_cor_no_projeto_muda_a_cena_sem_tesselar_e_o_desfazer_volta() {
    let (mut s, mat, id) = sessao_com_face_pintada();
    s.cena_da_obra();
    let tesselacoes = s.tesselacoes_de_modelos_livres();
    s.aplicar_no_projeto(|p| {
        p.transacao("cor", |tx| {
            tx.alterar(mat, |m: &mut Material| m.cor = Some([1, 2, 3]))?;
            Ok(())
        })
    })
    .expect("muda a cor");
    assert!(
        cor_do_objeto(&mut s, id, [1, 2, 3, 255]).is_some(),
        "a cena mostra a cor nova"
    );
    assert_eq!(
        s.tesselacoes_de_modelos_livres(),
        tesselacoes,
        "mudar a cor não refaz a malha"
    );
    s.desfazer().expect("desfaz a cor");
    assert!(
        cor_do_objeto(&mut s, id, [10, 20, 30, 255]).is_some(),
        "o desfazer volta a cor"
    );
    assert_eq!(s.tesselacoes_de_modelos_livres(), tesselacoes);
}

#[test]
fn material_apagado_do_projeto_deixa_a_face_com_a_cor_de_reserva() {
    let (mut s, mat, id) = sessao_com_face_pintada();
    s.aplicar_no_projeto(|p| {
        p.transacao("apagar", |tx| {
            tx.remover(mat)?;
            Ok(())
        })
    })
    .expect("apaga o material");
    assert!(
        cor_do_objeto(&mut s, id, RESERVA).is_some(),
        "a face fica com a cor de reserva e nada quebra"
    );
}

#[test]
fn a_malha_da_cena_tem_uma_entrada_de_uv_por_triangulo() {
    let (mut s, _mat, id) = sessao_com_face_pintada();
    let cena = s.cena_da_obra();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena");
    assert_eq!(objeto.malha.uvs.len(), objeto.malha.triangulos.len());
}

/// A face de cima (a de normal mais voltada para +Z) do modelo livre `m`.
fn face_de_cima(m: &modelo_livre::ModeloLivre) -> u32 {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .max_by(|a, b| md.normal(*a).z.total_cmp(&md.normal(*b).z))
        .expect("uma face")
}

/// Projeto com a caixa 800 × 500 × 18 mm do modelo livre (só a face de cima pintada com o material `mat`) e uma
/// chapa 800 × 500 × 18 mm do mesmo material, com veio no comprimento. Devolve o projeto e o id da caixa.
fn projeto_de_caixa_pintada_e_chapa() -> (Projeto, modelo::Id<ObjetoLivre>) {
    use modelo::{Chapa, Fitas, Movel, Origem, Papel, Veio};
    let mm = |v: i32| Medida::de_decimos(v * 10);
    let mut p = Projeto::novo("Teste");
    let (mat, _) = p
        .transacao("material", |tx| {
            Ok(tx.inserir(material("Tinta azul", Some([10, 20, 30]))))
        })
        .expect("material");
    let mut m = de_geometria(&caixa_em_mm([800.0, 500.0, 18.0]).expect("caixa"))
        .expect("abre a caixa")
        .0;
    let tinta = Tinta::do_projeto(mat, [200, 100, 50]);
    let topo = face_de_cima(&m);
    pintar(&mut m, &[topo], Some(&tinta), Quais::Todas, None).expect("pinta");
    let geometria: GeometriaLivre = para_geometria(&m).expect("geometria");
    let (id, _) = p
        .transacao("montar", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                ambiente,
                nome: "Móvel".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 0,
                bancada: None,
            });
            tx.inserir(Chapa {
                movel,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento: mm(800),
                largura: mm(500),
                espessura: mm(18),
                material: mat,
                veio: Veio::Comprimento,
                fitas: Fitas::todas(None),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
                numero: 0,
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa".into(),
                posicao: Transformacao::identidade(),
                geometria,
                etiquetas: Vec::new(),
            }))
        })
        .expect("montar");
    (p, id)
}

/// Os triângulos de `malha` com os três cantos no topo da peça (z máximo).
fn triangulos_de_cima(malha: &vista3d::MalhaMundo) -> Vec<usize> {
    let topo = malha.posicoes.iter().map(|p| p[2]).fold(f64::MIN, f64::max);
    (0..malha.triangulos.len())
        .filter(|&i| {
            malha
                .vertices_do_triangulo(i)
                .iter()
                .all(|p| (p[2] - topo).abs() < 1e-6)
        })
        .collect()
}

/// Intervalo (menor, maior) dos valores de `u` ou `v` dos triângulos `tris` de `malha`.
fn intervalo_de_uv(malha: &vista3d::MalhaMundo, tris: &[usize], eixo: usize) -> (f32, f32) {
    tris.iter()
        .flat_map(|&i| malha.uvs[i].map(|uv| uv[eixo]))
        .fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
}

#[test]
fn o_veio_da_face_pintada_chega_a_cena_em_milimetros() {
    let (p, id) = projeto_de_caixa_pintada_e_chapa();
    let mut s = Sessao::com_projeto(p);
    let cena = s.cena_da_obra();
    let caixa = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena");
    let m = &caixa.malha;
    let xmin = m.posicoes.iter().map(|p| p[0]).fold(f64::MAX, f64::min);
    let ymin = m.posicoes.iter().map(|p| p[1]).fold(f64::MAX, f64::min);
    let de_cima = triangulos_de_cima(m);
    assert_eq!(
        de_cima.len(),
        2,
        "a face de cima é um retângulo: dois triângulos"
    );
    for &i in &de_cima {
        for (k, p) in m.vertices_do_triangulo(i).iter().enumerate() {
            let [u, v] = m.uvs[i][k].map(f64::from);
            assert!((u - (p[0] - xmin)).abs() < 0.01, "u {u} no canto {p:?}");
            assert!((v - (p[1] - ymin)).abs() < 0.01, "v {v} no canto {p:?}");
        }
    }
    for i in (0..m.triangulos.len()).filter(|i| !de_cima.contains(i)) {
        assert_eq!(m.uvs[i], [[0.0; 2]; 3], "fora da face de cima, uv zero");
    }
}

#[test]
fn a_chapa_do_mesmo_material_tem_a_mesma_aparencia_e_o_mesmo_intervalo_de_uv() {
    let (p, id) = projeto_de_caixa_pintada_e_chapa();
    let mut s = Sessao::com_projeto(p);
    let cena = s.cena_da_obra();
    let caixa = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena");
    let chapa = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { .. }))
        .expect("chapa na cena");
    let tris_caixa = triangulos_de_cima(&caixa.malha);
    let tris_chapa = triangulos_de_cima(&chapa.malha);
    assert_eq!(tris_chapa.len(), 2);
    let aparencia_da_caixa = cena.aparencia(caixa.malha.aparencia_do_triangulo(tris_caixa[0]));
    let aparencia_da_chapa = cena.aparencia(chapa.malha.aparencia_do_triangulo(tris_chapa[0]));
    assert!(aparencia_da_caixa.is_some(), "a caixa tem aparência");
    assert_eq!(aparencia_da_caixa, aparencia_da_chapa, "mesma aparência");
    // O veio é no comprimento (800): u vai de 0 a 800 e v de 0 a 500, como na caixa.
    let (u_lo, u_hi) = intervalo_de_uv(&chapa.malha, &tris_chapa, 0);
    let (v_lo, v_hi) = intervalo_de_uv(&chapa.malha, &tris_chapa, 1);
    assert!(
        (u_lo - 0.0).abs() < 0.01 && (u_hi - 800.0).abs() < 0.01,
        "u {u_lo}..{u_hi}"
    );
    assert!(
        (v_lo - 0.0).abs() < 0.01 && (v_hi - 500.0).abs() < 0.01,
        "v {v_lo}..{v_hi}"
    );
    let (cu_lo, cu_hi) = intervalo_de_uv(&caixa.malha, &tris_caixa, 0);
    let (cv_lo, cv_hi) = intervalo_de_uv(&caixa.malha, &tris_caixa, 1);
    assert!((u_lo - cu_lo).abs() < 0.01 && (u_hi - cu_hi).abs() < 0.01);
    assert!((v_lo - cv_lo).abs() < 0.01 && (v_hi - cv_hi).abs() < 0.01);
}

/// Hash de mentira da foto de teste (64 letras hexadecimais, como o do arquivo).
const HASH_DA_FOTO: &str = "abababababababababababababababababababababababababababababababab";

/// Sessão aberta de um projeto com a caixa de 600 mm pintada com "Tinta azul" (sem foto) e com a foto de teste,
/// citada por um material de apoio ("Foto de apoio"). A imagem entra na sessão porque um material a cita; trocar a
/// foto do "Tinta azul" depois não precisa de imagem nova. Devolve a sessão, o material, o objeto e a foto.
fn sessao_com_foto_de_apoio() -> (
    Sessao,
    modelo::Id<Material>,
    modelo::Id<ObjetoLivre>,
    modelo::Id<modelo::Recurso>,
) {
    let mut p = Projeto::novo("Teste");
    let (foto, _) = p
        .transacao("foto", |tx| {
            Ok(tx.inserir(modelo::Recurso {
                hash: HASH_DA_FOTO.into(),
                extensao: "png".into(),
                nome_original: "foto.png".into(),
            }))
        })
        .expect("foto");
    let (mat, _) = p
        .transacao("materiais", |tx| {
            let mat = tx.inserir(material("Tinta azul", Some([10, 20, 30])));
            tx.inserir(Material {
                textura: Some(foto),
                ..material("Foto de apoio", None)
            });
            Ok(mat)
        })
        .expect("materiais");
    let mut m = de_geometria(&caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa"))
        .expect("abre a caixa")
        .0;
    let face = *m.modelo().faces.keys().next().expect("uma face");
    let tinta = Tinta::do_projeto(mat, [200, 100, 50]);
    pintar(&mut m, &[face], Some(&tinta), Quais::Todas, None).expect("pinta");
    let geometria: GeometriaLivre = para_geometria(&m).expect("geometria");
    let (id, _) = p
        .transacao("objeto", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa".into(),
                posicao: Transformacao::identidade(),
                geometria,
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    let mut bytes = std::collections::BTreeMap::new();
    bytes.insert(format!("{HASH_DA_FOTO}.png"), b"foto de teste".to_vec());
    let (s, _) = Sessao::de_arquivo(p, &bytes);
    (s, mat, id, foto)
}

/// A aparência da primeira face da cena do objeto `id` com a cor `cor` (copiada).
fn aparencia_da_cor(
    s: &mut Sessao,
    id: modelo::Id<ObjetoLivre>,
    cor: [u8; 4],
) -> Option<Aparencia> {
    let cena = s.cena_da_obra();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena");
    let i = objeto.malha.cores.iter().position(|c| *c == cor)?;
    cena.aparencia(objeto.malha.aparencias[i]).cloned()
}

#[test]
fn trocar_a_foto_e_o_nome_do_material_mudam_a_aparencia_sem_tesselar() {
    let (mut s, mat, id, foto) = sessao_com_foto_de_apoio();
    s.cena_da_obra();
    let tesselacoes = s.tesselacoes_de_modelos_livres();
    let antes = aparencia_da_cor(&mut s, id, [10, 20, 30, 255]).expect("a face tem aparência");
    assert_eq!(antes.textura_cor, None, "sem foto no material, sem textura");
    s.aplicar_no_projeto(|p| {
        p.transacao("foto", |tx| {
            tx.alterar(mat, |m: &mut Material| m.textura = Some(foto))?;
            Ok(())
        })
    })
    .expect("põe a foto");
    let com_foto = aparencia_da_cor(&mut s, id, [10, 20, 30, 255]).expect("a face tem aparência");
    assert!(com_foto.textura_cor.is_some(), "a cena mostra a foto");
    assert_eq!(
        s.tesselacoes_de_modelos_livres(),
        tesselacoes,
        "trocar a foto não refaz a malha"
    );
    s.aplicar_no_projeto(|p| {
        p.transacao("nome", |tx| {
            tx.alterar(mat, |m: &mut Material| m.nome = "Tinta verde".into())?;
            Ok(())
        })
    })
    .expect("muda o nome");
    let renomeada = aparencia_da_cor(&mut s, id, [10, 20, 30, 255]).expect("a face tem aparência");
    assert_eq!(renomeada.nome, "Tinta verde");
    assert_eq!(s.tesselacoes_de_modelos_livres(), tesselacoes);
}

// ---- P9a, primeira sentada: a ferramenta Pintar no modo de edição (clique, Shift e balde) ----

/// Sessão com uma caixa de 600 mm solta, no modo de edição, e o material "Tinta azul" (cor [10, 20, 30]) no projeto.
/// A vista é enquadrada, e o clique passa pela ferramenta (como em `grupos_livres.rs`).
fn sessao_com_caixa_e_material() -> (Sessao, modelo::Id<ObjetoLivre>, modelo::Id<Material>) {
    let m = de_geometria(&caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa"))
        .expect("abre a caixa")
        .0;
    let geometria: GeometriaLivre = para_geometria(&m).expect("geometria");
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().expect("objeto");
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).expect("objeto").ambiente;
    let (mat, _) = projeto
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
                o.posicao = Transformacao::identidade();
            })?;
            Ok(tx.inserir(material("Tinta azul", Some([10, 20, 30]))))
        })
        .expect("transacao");
    let mut s = Sessao::com_projeto(projeto);
    s.definir_viewport(1000.0, 800.0);
    s.atualizar_modelos_livres();
    let cena = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("na cena");
    s.duplo_clique(cena);
    assert_eq!(s.editando_livre(), Some(id));
    s.enquadrar_selecao();
    s.definir_ferramenta(Ferramenta::Pintar);
    (s, id, mat)
}

/// O modelo livre do objeto, como está no projeto.
fn modelo_do(s: &Sessao, id: modelo::Id<ObjetoLivre>) -> ModeloLivre {
    let o = s.projeto().modelos_livres().obter(id).expect("objeto");
    de_geometria(&o.geometria).expect("abre").0
}

/// O centro (metros, no objeto) da face `f`: a média dos vértices do contorno.
fn centro_da_face(m: &ModeloLivre, f: u32) -> DVec3 {
    let md = m.modelo();
    let face = &md.faces[&f];
    let soma = face
        .outer
        .iter()
        .fold(DVec3::ZERO, |acc, i| acc + md.vertices[i].p);
    soma / face.outer.len() as f64
}

/// O pixel (lógico) onde o ponto `p` (metros, no objeto) aparece na vista.
fn pixel_do_ponto(s: &mut Sessao, id: modelo::Id<ObjetoLivre>, p: DVec3) -> (f64, f64) {
    let t = vista3d::cena::posicao_do_modelo_livre(
        s.projeto(),
        s.projeto().modelos_livres().obter(id).expect("objeto"),
    );
    let (w, h) = s.viewport();
    let matriz = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) =
        vista3d::projetar_com(&matriz, editor::inferencia::mundo_de_metros(&t, p), w, h)
            .expect("na vista");
    (x, y)
}

/// Clica com Pintar no centro da primeira face do modelo, com os modificadores dados.
fn clicar_no_centro_da_face(s: &mut Sessao, id: modelo::Id<ObjetoLivre>, mods: Modificadores) {
    let m = modelo_do(s, id);
    let f = *m.modelo().faces.keys().next().expect("uma face");
    let pos = pixel_do_ponto(s, id, centro_da_face(&m, f));
    s.clicar_em(0, pos.0, pos.1, mods);
}

/// Quantas faces do modelo do objeto citam o material `mat`.
fn faces_pintadas(s: &Sessao, id: modelo::Id<ObjetoLivre>, mat: modelo::Id<Material>) -> usize {
    let nome = nome_do_material_do_projeto(mat);
    modelo_do(s, id)
        .modelo()
        .faces
        .values()
        .filter(|f| f.material.as_deref() == Some(nome.as_str()))
        .count()
}

#[test]
fn pintar_uma_face_pinta_so_ela_faz_um_passo_e_desfaz_e_refaz() {
    let (mut s, id, mat) = sessao_com_caixa_e_material();
    s.escolher_no_balde(Balde::Material(mat));
    assert_eq!(s.balde(), Balde::Material(mat));
    clicar_no_centro_da_face(&mut s, id, Modificadores::NENHUM);
    assert_eq!(faces_pintadas(&s, id, mat), 1);
    assert!(cor_do_objeto(&mut s, id, [10, 20, 30, 255]).is_some());
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert_eq!(faces_pintadas(&s, id, mat), 0);
    assert_eq!(s.refazer().as_deref(), Some("Pintar"));
    assert_eq!(faces_pintadas(&s, id, mat), 1);
}

#[test]
fn shift_numa_caixa_pinta_as_seis_faces_num_passo_so() {
    let (mut s, id, mat) = sessao_com_caixa_e_material();
    s.escolher_no_balde(Balde::Material(mat));
    let shift = Modificadores {
        shift: true,
        ..Modificadores::NENHUM
    };
    clicar_no_centro_da_face(&mut s, id, shift);
    assert_eq!(faces_pintadas(&s, id, mat), 6);
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert_eq!(faces_pintadas(&s, id, mat), 0);
}

#[test]
fn balde_vazio_nao_muda_nada_e_avisa() {
    let (mut s, id, mat) = sessao_com_caixa_e_material();
    assert_eq!(s.balde(), Balde::Vazio);
    clicar_no_centro_da_face(&mut s, id, Modificadores::NENHUM);
    assert_eq!(faces_pintadas(&s, id, mat), 0);
    assert_eq!(
        s.mensagem(),
        "Escolha um material no painel antes de pintar."
    );
}

// ---- P9a, segunda sentada: cilindro, grupos, peça bloqueada, Alt, só leitura e modo ----

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Projeto com os materiais "Tinta A" (cor [10, 20, 30]) e "Tinta B" (cor [200, 100, 50]).
fn projeto_com_dois_materiais() -> (Projeto, modelo::Id<Material>, modelo::Id<Material>) {
    let mut p = Projeto::novo("Teste");
    let ((a, b), _) = p
        .transacao("materiais", |tx| {
            let a = tx.inserir(material("Tinta A", Some([10, 20, 30])));
            let b = tx.inserir(material("Tinta B", Some([200, 100, 50])));
            Ok((a, b))
        })
        .expect("materiais");
    (p, a, b)
}

/// Põe o modelo `m` num objeto do projeto `p` e o abre em edição, com a ferramenta Pintar.
fn sessao_de(mut p: Projeto, m: &ModeloLivre) -> (Sessao, modelo::Id<ObjetoLivre>) {
    let geometria = para_geometria(m).expect("geometria");
    let (id, _) = p
        .transacao("objeto", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "P".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa".into(),
                posicao: Transformacao::identidade(),
                geometria: geometria.clone(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    let mut s = Sessao::com_projeto(p);
    s.definir_viewport(1000.0, 800.0);
    s.atualizar_modelos_livres();
    entrar_no_modo(&mut s, id);
    s.definir_ferramenta(Ferramenta::Pintar);
    (s, id)
}

/// Dá duplo clique no objeto, como a tela, e enquadra: deixa o modo de edição aberto nele.
fn entrar_no_modo(s: &mut Sessao, id: modelo::Id<ObjetoLivre>) {
    let cena = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("na cena");
    s.duplo_clique(cena);
    assert_eq!(s.editando_livre(), Some(id));
    s.enquadrar_selecao();
}

/// Uma caixa de 600 mm solta na raiz (como `caixa_solta` de `grupos_livres.rs`).
fn caixa_solta(m: &mut ModeloLivre, o: DVec3) {
    let r = [
        o,
        o + v(0.6, 0.0, 0.0),
        o + v(0.6, 0.6, 0.0),
        o + v(0.0, 0.6, 0.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, r, None)
        .expect("retângulo")
        .faces[0];
    let sinal = m.modelo().normal(f).z.signum();
    puxar::puxar(m, f, 0.6 * sinal, None).expect("puxa");
}

/// Uma caixa como peça (grupo automático). Devolve o id do grupo.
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

/// Põe `ids` num grupo do usuário (fechado). Devolve o id dele.
fn agrupar_em(m: &mut ModeloLivre, ids: &[u32]) -> u32 {
    m.operar(None, |x| x.group(ids, "Conjunto".to_string()))
        .expect("grupo")
}

/// A primeira face do modelo cujo centro tem x que satisfaz `pred`.
fn face_onde(m: &ModeloLivre, pred: impl Fn(f64) -> bool) -> u32 {
    m.modelo()
        .faces
        .keys()
        .copied()
        .find(|f| pred(centro_da_face(m, *f).x))
        .expect("face")
}

/// Duas caixas de 600 mm num grupo fechado (a em x 0, c em x 2), com uma face de A pintada na caixa a.
fn grupo_fechado_com_uma_face_de_a(a: modelo::Id<Material>) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    agrupar_em(&mut m, &[pa, pc]);
    let f_a = face_onde(&m, |x| x < 1.0);
    pintar(
        &mut m,
        &[f_a],
        Some(&Tinta::do_projeto(a, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta A");
    m
}

/// Uma caixa com todas as faces pintadas de `a`.
fn caixa_toda_de(a: modelo::Id<Material>) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let todas: Vec<u32> = m.modelo().faces.keys().copied().collect();
    pintar(
        &mut m,
        &todas,
        Some(&Tinta::do_projeto(a, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta tudo");
    m
}

/// Clica com a ferramenta em volta do ponto `p` (metros, no objeto), com os modificadores dados.
fn clicar_no_ponto(s: &mut Sessao, id: modelo::Id<ObjetoLivre>, p: DVec3, mods: Modificadores) {
    let pos = pixel_do_ponto(s, id, p);
    s.clicar_em(0, pos.0, pos.1, mods);
}

/// As faces do modelo do objeto que citam `mat`.
fn faces_com_material(
    s: &Sessao,
    id: modelo::Id<ObjetoLivre>,
    mat: modelo::Id<Material>,
) -> BTreeSet<u32> {
    let nome = nome_do_material_do_projeto(mat);
    modelo_do(s, id)
        .modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.material.as_deref() == Some(nome.as_str()))
        .map(|(k, _)| *k)
        .collect()
}

/// As faces laterais e as tampas de um cilindro (tampas: centro na menor ou na maior altura).
fn laterais_e_tampas(m: &ModeloLivre) -> (BTreeSet<u32>, BTreeSet<u32>) {
    let centros: Vec<(u32, DVec3)> = m
        .modelo()
        .faces
        .keys()
        .map(|&f| (f, centro_da_face(m, f)))
        .collect();
    let minz = centros.iter().map(|c| c.1.z).fold(f64::INFINITY, f64::min);
    let maxz = centros
        .iter()
        .map(|c| c.1.z)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut laterais = BTreeSet::new();
    let mut tampas = BTreeSet::new();
    for (f, c) in centros {
        if (c.z - minz).abs() < 1e-6 || (c.z - maxz).abs() < 1e-6 {
            tampas.insert(f);
        } else {
            laterais.insert(f);
        }
    }
    (laterais, tampas)
}

#[test]
fn cilindro_um_clique_pinta_a_lateral_inteira_e_nao_a_tampa() {
    let mut m = ModeloLivre::novo();
    let disco = desenho::desenhar_circulo(
        &mut m,
        None,
        v(0.0, 0.0, 0.0),
        DVec3::Z,
        DVec3::X,
        0.3,
        24,
        None,
    )
    .expect("círculo")
    .faces[0];
    puxar::puxar(&mut m, disco, 0.6, None).expect("puxa");
    let (p, a, _b) = projeto_com_dois_materiais();
    let (laterais, tampas) = laterais_e_tampas(&m);
    assert!(!laterais.is_empty() && tampas.len() == 2);
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(a));
    let f = *laterais.iter().next().expect("lateral");
    clicar_no_ponto(&mut s, id, centro_da_face(&m, f), Modificadores::NENHUM);
    assert_eq!(faces_com_material(&s, id, a), laterais);
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert!(faces_com_material(&s, id, a).is_empty());
}

#[test]
fn grupo_fechado_pinta_as_sem_material_respeita_a_de_a_e_o_shift_troca_todas() {
    let (p, a, b) = projeto_com_dois_materiais();
    let m = grupo_fechado_com_uma_face_de_a(a);
    let (mut s, id) = sessao_de(p, &m);
    let ponto = centro_da_face(&m, face_onde(&m, |x| x > 1.0));
    let shift = Modificadores {
        shift: true,
        ..Modificadores::NENHUM
    };
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(&mut s, id, ponto, Modificadores::NENHUM);
    assert_eq!(faces_com_material(&s, id, b).len(), 11);
    assert_eq!(faces_com_material(&s, id, a).len(), 1);
    assert_eq!(s.mensagem(), "Pintado com Tinta B.");
    clicar_no_ponto(&mut s, id, ponto, Modificadores::NENHUM);
    assert_eq!(faces_com_material(&s, id, b).len(), 11);
    assert_eq!(
        s.mensagem(),
        "Todas as faces do grupo já têm material. Shift + clique troca todas."
    );
    clicar_no_ponto(&mut s, id, ponto, shift);
    assert_eq!(faces_com_material(&s, id, b).len(), 12);
    assert!(faces_com_material(&s, id, a).is_empty());
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert_eq!(faces_com_material(&s, id, b).len(), 11);
    s.escolher_no_balde(Balde::SemMaterial);
    clicar_no_ponto(&mut s, id, ponto, Modificadores::NENHUM);
    assert_eq!(
        s.mensagem(),
        "Shift + clique tira a pintura do grupo inteiro."
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 11);
    clicar_no_ponto(&mut s, id, ponto, shift);
    assert_eq!(s.mensagem(), "Pintura retirada.");
    assert!(faces_com_material(&s, id, b).is_empty());
}

#[test]
fn grupo_aberto_pinta_dentro_e_recusa_fora_com_a_frase() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    let grupo = agrupar_em(&mut m, &[pa, pc]);
    peca(&mut m, v(5.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.abrir_grupo(grupo);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x < 1.0)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 1);
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x > 4.0)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 1);
    assert_eq!(
        s.mensagem(),
        "Isso está fora do grupo aberto. Para sair dele, feche o grupo."
    );
}

#[test]
fn peca_bloqueada_dentro_do_grupo_fica_como_estava_e_a_frase_diz() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    agrupar_em(&mut m, &[pa, pc]);
    m.operar(None, |x| {
        x.groups.get_mut(&pa).expect("a").locked = true;
        Ok(())
    })
    .expect("bloqueia a");
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x > 1.0)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 6);
    assert_eq!(
        s.mensagem(),
        "Pintado com Tinta B. A peça bloqueada ficou como estava."
    );
}

#[test]
fn alt_copia_o_material_da_face_pintada_e_nao_faz_passo() {
    let (p, a, _b) = projeto_com_dois_materiais();
    let m = caixa_toda_de(a);
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::SemMaterial);
    let alt = Modificadores {
        alt: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(&mut s, id, centro_da_face(&m, face_onde(&m, |_| true)), alt);
    assert_eq!(s.balde(), Balde::Material(a));
    assert_eq!(s.mensagem(), "Material copiado: Tinta A.");
    assert_eq!(s.desfazer(), None);
}

#[test]
fn alt_numa_face_sem_material_poe_o_balde_em_tirar_e_nao_faz_passo() {
    let (p, a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(a));
    let alt = Modificadores {
        alt: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(&mut s, id, centro_da_face(&m, face_onde(&m, |_| true)), alt);
    assert_eq!(s.balde(), Balde::SemMaterial);
    assert_eq!(
        s.mensagem(),
        "A face está sem material. O balde agora tira a pintura."
    );
    assert_eq!(s.desfazer(), None);
}

#[test]
fn alt_dentro_de_grupo_fechado_copia_e_nao_faz_passo() {
    let (p, a, _b) = projeto_com_dois_materiais();
    let m = grupo_fechado_com_uma_face_de_a(a);
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::SemMaterial);
    let alt = Modificadores {
        alt: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x < 1.0)),
        alt,
    );
    assert_eq!(s.balde(), Balde::Material(a));
    assert_eq!(s.mensagem(), "Material copiado: Tinta A.");
    assert_eq!(s.desfazer(), None);
}

#[test]
fn shift_mais_alt_vale_como_alt() {
    let (p, a, b) = projeto_com_dois_materiais();
    let m = caixa_toda_de(a);
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    let shift_alt = Modificadores {
        shift: true,
        alt: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |_| true)),
        shift_alt,
    );
    assert_eq!(s.balde(), Balde::Material(a));
    assert_eq!(faces_com_material(&s, id, a).len(), 6);
    assert_eq!(s.desfazer(), None);
}

#[test]
fn projeto_so_para_leitura_nao_entra_a_ferramenta_pintar() {
    let (p, _a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, _id) = sessao_de(p, &m);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.definir_somente_leitura(true);
    s.definir_ferramenta(Ferramenta::Pintar);
    assert_ne!(s.ferramenta(), Ferramenta::Pintar);
    assert_eq!(
        s.mensagem(),
        "O projeto está aberto só para leitura: não dá para pintar."
    );
}

#[test]
fn pintar_fora_do_modo_nao_entra() {
    let mut s = Sessao::nova();
    s.definir_ferramenta(Ferramenta::Pintar);
    assert_ne!(s.ferramenta(), Ferramenta::Pintar);
    assert_eq!(
        s.mensagem(),
        "Entre num modelo livre (duplo clique) para pintar."
    );
}

#[test]
fn balde_sobrevive_a_fechar_e_abrir_o_modo() {
    let (p, a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(a));
    s.sair_da_edicao_livre();
    assert_eq!(s.balde(), Balde::Material(a));
    entrar_no_modo(&mut s, id);
    s.definir_ferramenta(Ferramenta::Pintar);
    assert_eq!(s.balde(), Balde::Material(a));
    assert!(faces_com_material(&s, id, a).is_empty());
}

// ---- P9a, balde e desfazer: o material do balde vem do catálogo (passo desfazível) ----

/// Catálogo com uma chapa, "MDF-B18" (MDF Branco 18), para trazer ao projeto por `trazer_material_do_catalogo`.
fn catalogo_com_uma_chapa() -> catalogo::CatalogoDaEmpresa {
    catalogo::CatalogoDaEmpresa {
        materiais: vec![Material {
            nome: "MDF Branco 18".into(),
            codigo: "MDF-B18".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(180),
                comprimento: Medida::de_decimos(27500),
                largura: Medida::de_decimos(18500),
                tem_veio: false,
                refilo: Medida::ZERO,
            },
            cor: Some([200, 200, 200]),
            textura: None,
            aparencia: None,
        }],
        ..catalogo::CatalogoDaEmpresa::default()
    }
}

#[test]
fn material_do_balde_que_sai_no_desfazer_volta_a_vazio_e_o_refazer_mantem() {
    let (p, _a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, _id) = sessao_de(p, &m);
    let (mat, _) = s
        .trazer_material_do_catalogo(&catalogo_com_uma_chapa(), "MDF-B18", None)
        .expect("traz do catálogo");
    s.escolher_no_balde(Balde::Material(mat));
    assert_eq!(s.balde(), Balde::Material(mat));
    assert!(s.desfazer().is_some());
    assert_eq!(s.balde(), Balde::Vazio);
    assert_eq!(
        s.mensagem(),
        "O material que estava no balde saiu do projeto. Escolha outro."
    );
    assert!(s.refazer().is_some());
    assert_eq!(s.balde(), Balde::Vazio);
}

#[test]
fn desfazer_so_a_pintura_mantem_o_material_no_balde() {
    let (p, _a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    let (mat, _) = s
        .trazer_material_do_catalogo(&catalogo_com_uma_chapa(), "MDF-B18", None)
        .expect("traz do catálogo");
    s.escolher_no_balde(Balde::Material(mat));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |_| true)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, mat).len(), 1);
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert_eq!(faces_com_material(&s, id, mat).len(), 0);
    assert_eq!(s.balde(), Balde::Material(mat));
}

// ---- P9 correções, sentada 1: mensagens de nada mudou, componente, realce e balde ----

#[test]
fn grupo_bloqueado_sem_mudanca_diz_grupo_bloqueado() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    let grupo = agrupar_em(&mut m, &[pa, pc]);
    m.operar(None, |x| {
        x.groups.get_mut(&grupo).expect("grupo").locked = true;
        Ok(())
    })
    .expect("bloqueia o grupo");
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x > 1.0)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(s.mensagem(), "Grupo bloqueado.");
}

#[test]
fn nada_mudou_com_peca_bloqueada_no_grupo_diz_o_motivo_na_ordem_certa() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    agrupar_em(&mut m, &[pa, pc]);
    m.operar(None, |x| {
        x.groups.get_mut(&pa).expect("a").locked = true;
        Ok(())
    })
    .expect("bloqueia a");
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    let na_peca_c = centro_da_face(&m, face_onde(&m, |x| x > 1.0));
    clicar_no_ponto(&mut s, id, na_peca_c, Modificadores::NENHUM);
    assert_eq!(
        s.mensagem(),
        "Pintado com Tinta B. A peça bloqueada ficou como estava."
    );
    // A de A está bloqueada e sem material; a de C já tem: sem Shift, vale a frase do Shift.
    clicar_no_ponto(&mut s, id, na_peca_c, Modificadores::NENHUM);
    assert_eq!(
        s.mensagem(),
        "Todas as faces do grupo já têm material. Shift + clique troca todas."
    );
    // Com Shift, nada muda e a peça bloqueada é o motivo.
    let shift = Modificadores {
        shift: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(&mut s, id, na_peca_c, shift);
    assert_eq!(s.mensagem(), "Há uma peça bloqueada no grupo.");
    assert_eq!(faces_com_material(&s, id, b).len(), 6);
}

#[test]
fn componente_no_grupo_fechado_pinta_o_resto_e_diz_que_o_componente_ficou() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    let grupo = agrupar_em(&mut m, &[pa, pc]);
    modelo_livre::casos::componente_no_grupo(&mut m, grupo, v(4.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    // O topo da caixa do componente (0,6 m a partir da origem dele).
    clicar_no_ponto(&mut s, id, v(4.3, 0.3, 0.6), Modificadores::NENHUM);
    assert_eq!(faces_com_material(&s, id, b).len(), 12);
    assert_eq!(
        s.mensagem(),
        "Pintado com Tinta B. O componente ficou como estava."
    );
}

/// Topo da caixa do componente de origem (4; 0; 0) m (caixa de 0,6 m): onde o clique cai nele.
const TOPO_DO_COMPONENTE_EM_4: (f64, f64, f64) = (4.3, 0.3, 0.6);

#[test]
fn componente_solto_sem_grupo_aberto_diz_componente_nao_se_pinta_sem_passo() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    peca(&mut m, v(0.0, 0.0, 0.0));
    modelo_livre::casos::componente_solto(&mut m, v(4.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    let (x, y, z) = TOPO_DO_COMPONENTE_EM_4;
    clicar_no_ponto(&mut s, id, v(x, y, z), Modificadores::NENHUM);
    assert_eq!(s.mensagem(), "Componente não se pinta.");
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(s.desfazer(), None, "sem passo");
}

#[test]
fn componente_dentro_do_grupo_aberto_diz_componente_nao_se_pinta_sem_passo() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    let grupo = agrupar_em(&mut m, &[pa, pc]);
    modelo_livre::casos::componente_no_grupo(&mut m, grupo, v(4.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.abrir_grupo(grupo);
    s.escolher_no_balde(Balde::Material(b));
    let (x, y, z) = TOPO_DO_COMPONENTE_EM_4;
    clicar_no_ponto(&mut s, id, v(x, y, z), Modificadores::NENHUM);
    assert_eq!(s.mensagem(), "Componente não se pinta.");
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(s.desfazer(), None, "sem passo");
}

#[test]
fn componente_solto_com_grupo_aberto_diz_a_frase_de_fora_do_grupo_sem_passo() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    let grupo = agrupar_em(&mut m, &[pa, pc]);
    modelo_livre::casos::componente_solto(&mut m, v(4.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.abrir_grupo(grupo);
    s.escolher_no_balde(Balde::Material(b));
    let (x, y, z) = TOPO_DO_COMPONENTE_EM_4;
    clicar_no_ponto(&mut s, id, v(x, y, z), Modificadores::NENHUM);
    assert_eq!(
        s.mensagem(),
        "Isso está fora do grupo aberto. Para sair dele, feche o grupo."
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(s.desfazer(), None, "sem passo");
}

#[test]
fn grupo_fechado_so_com_componentes_diz_componente_nao_se_pinta_sem_passo() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let c1 = modelo_livre::casos::componente_solto(&mut m, v(0.0, 0.0, 0.0));
    let c2 = modelo_livre::casos::componente_solto(&mut m, v(2.0, 0.0, 0.0));
    agrupar_em(&mut m, &[c1, c2]);
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(&mut s, id, v(0.3, 0.3, 0.6), Modificadores::NENHUM);
    assert_eq!(s.mensagem(), "Componente não se pinta.");
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(s.desfazer(), None, "sem passo");
}

#[test]
fn puxar_sobre_componente_solto_diz_aponte_para_uma_face_sem_passo() {
    let (p, _a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    peca(&mut m, v(0.0, 0.0, 0.0));
    modelo_livre::casos::componente_solto(&mut m, v(4.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.definir_ferramenta(Ferramenta::Puxar);
    let (x, y, z) = TOPO_DO_COMPONENTE_EM_4;
    clicar_no_ponto(&mut s, id, v(x, y, z), Modificadores::NENHUM);
    assert_eq!(s.mensagem(), "Aponte para uma face deste modelo.");
    assert_eq!(s.desfazer(), None, "sem passo");
}

#[test]
fn com_pintar_o_realce_das_faces_escolhidas_some_e_volta_ao_trocar_de_ferramenta() {
    let (p, _a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.definir_ferramenta(Ferramenta::Selecionar);
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |_| true)),
        Modificadores::NENHUM,
    );
    assert!(
        !s.destaques_livres().is_empty(),
        "a face escolhida tem realce"
    );
    s.definir_ferramenta(Ferramenta::Pintar);
    assert!(
        s.destaques_livres().is_empty(),
        "com Pintar, a face escolhida não tem realce"
    );
    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(!s.destaques_livres().is_empty(), "o realce volta");
}

#[test]
fn balde_com_material_que_sai_no_desfazer_fora_do_pintar_nao_escreve_a_frase() {
    let (p, _a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, _id) = sessao_de(p, &m);
    let (mat, _) = s
        .trazer_material_do_catalogo(&catalogo_com_uma_chapa(), "MDF-B18", None)
        .expect("traz do catálogo");
    s.escolher_no_balde(Balde::Material(mat));
    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(s.desfazer().is_some());
    assert_eq!(s.balde(), Balde::Vazio);
    assert_ne!(
        s.mensagem(),
        "O material que estava no balde saiu do projeto. Escolha outro."
    );
}

#[test]
fn grupo_com_todas_as_pecas_bloqueadas_sem_mudanca_diz_ha_peca_bloqueada() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    agrupar_em(&mut m, &[pa, pc]);
    m.operar(None, |x| {
        x.groups.get_mut(&pa).expect("a").locked = true;
        x.groups.get_mut(&pc).expect("c").locked = true;
        Ok(())
    })
    .expect("bloqueia as duas");
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x > 1.0)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(s.mensagem(), "Há uma peça bloqueada no grupo.");
}

// ---- P9b, sentada 2: caminho do programa (soltar com desenho), repetições, grupos, bloqueio e Alt ----

/// Arrasta com Pintar do ponto `a` ao ponto `b` (metros, no objeto), como o programa faz no soltar (`soltar_com_desenho`).
fn arrastar_no_pintar(
    s: &mut Sessao,
    id: modelo::Id<ObjetoLivre>,
    a: DVec3,
    b: DVec3,
    mods: Modificadores,
) {
    let pa = pixel_do_ponto(s, id, a);
    let pb = pixel_do_ponto(s, id, b);
    s.soltar_com_desenho(0, pa, pb, mods, 4.0);
}

#[test]
fn shift_pelo_soltar_com_desenho_pinta_a_peca_inteira_num_passo() {
    let (mut s, id, mat) = sessao_com_caixa_e_material();
    s.escolher_no_balde(Balde::Material(mat));
    let m = modelo_do(&s, id);
    let ponto = centro_da_face(&m, face_onde(&m, |x| x > 0.3));
    let shift = Modificadores {
        shift: true,
        ..Modificadores::NENHUM
    };
    arrastar_no_pintar(&mut s, id, ponto, ponto, shift);
    assert_eq!(faces_pintadas(&s, id, mat), 6);
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert_eq!(faces_pintadas(&s, id, mat), 0);
}

#[test]
fn arrasto_da_face_a_a_b_pinta_so_a_b_num_passo() {
    let (mut s, id, mat) = sessao_com_caixa_e_material();
    s.escolher_no_balde(Balde::Material(mat));
    let m = modelo_do(&s, id);
    let fb = face_onde(&m, |x| x > 0.5);
    let a = centro_da_face(&m, face_onde(&m, |x| x < 0.1));
    arrastar_no_pintar(&mut s, id, a, centro_da_face(&m, fb), Modificadores::NENHUM);
    assert_eq!(faces_com_material(&s, id, mat), BTreeSet::from([fb]));
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert!(faces_com_material(&s, id, mat).is_empty());
}

#[test]
fn repetir_o_clique_na_mesma_face_nao_faz_passo() {
    let (mut s, id, mat) = sessao_com_caixa_e_material();
    s.escolher_no_balde(Balde::Material(mat));
    clicar_no_centro_da_face(&mut s, id, Modificadores::NENHUM);
    clicar_no_centro_da_face(&mut s, id, Modificadores::NENHUM);
    assert_eq!(faces_pintadas(&s, id, mat), 1);
    assert_eq!(s.mensagem(), "A face já tem esse material.");
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert_eq!(s.desfazer(), None);
    assert_eq!(faces_pintadas(&s, id, mat), 0);
}

#[test]
fn face_solta_sem_material_tira_a_pintura_num_passo() {
    let (p, a, _b) = projeto_com_dois_materiais();
    let m = caixa_toda_de(a);
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::SemMaterial);
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |_| true)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, a).len(), 5);
    assert_eq!(s.mensagem(), "Pintura retirada.");
    assert_eq!(s.desfazer().as_deref(), Some("Tirar a pintura"));
    assert_eq!(faces_com_material(&s, id, a).len(), 6);
}

#[test]
fn grupo_fechado_segundo_clique_nao_faz_passo_e_desfazer_volta_a_pintura_anterior() {
    let (p, a, b) = projeto_com_dois_materiais();
    let m = grupo_fechado_com_uma_face_de_a(a);
    let (mut s, id) = sessao_de(p, &m);
    let ponto = centro_da_face(&m, face_onde(&m, |x| x > 1.0));
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(&mut s, id, ponto, Modificadores::NENHUM);
    assert_eq!(faces_com_material(&s, id, b).len(), 11);
    clicar_no_ponto(&mut s, id, ponto, Modificadores::NENHUM);
    assert_eq!(
        s.mensagem(),
        "Todas as faces do grupo já têm material. Shift + clique troca todas."
    );
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert!(faces_com_material(&s, id, b).is_empty());
    assert_eq!(faces_com_material(&s, id, a).len(), 1);
    assert_eq!(s.desfazer(), None);
}

#[test]
fn grupo_fechado_tirar_sem_shift_nao_faz_passo_e_desfazer_volta_a_pintura_anterior() {
    let (p, a, b) = projeto_com_dois_materiais();
    let m = grupo_fechado_com_uma_face_de_a(a);
    let (mut s, id) = sessao_de(p, &m);
    let ponto = centro_da_face(&m, face_onde(&m, |x| x > 1.0));
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(&mut s, id, ponto, Modificadores::NENHUM);
    s.escolher_no_balde(Balde::SemMaterial);
    clicar_no_ponto(&mut s, id, ponto, Modificadores::NENHUM);
    assert_eq!(
        s.mensagem(),
        "Shift + clique tira a pintura do grupo inteiro."
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 11);
    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert!(faces_com_material(&s, id, b).is_empty());
    assert_eq!(s.desfazer(), None);
}

#[test]
fn peca_bloqueada_numa_face_solta_diz_peca_bloqueada() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    m.operar(None, |x| {
        x.groups.get_mut(&pa).expect("a").locked = true;
        Ok(())
    })
    .expect("bloqueia a");
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |_| true)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(s.mensagem(), "Peça bloqueada.");
}

#[test]
fn peca_oculta_no_grupo_fechado_e_pintada() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    agrupar_em(&mut m, &[pa, pc]);
    m.operar(None, |x| {
        x.groups.get_mut(&pa).expect("a").hidden = true;
        Ok(())
    })
    .expect("oculta a");
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x > 1.0)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 12);
    assert_eq!(s.mensagem(), "Pintado com Tinta B.");
}

#[test]
fn shift_fora_do_grupo_aberto_recusa_e_alt_copia_o_material() {
    let (p, a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    let grupo = agrupar_em(&mut m, &[pa, pc]);
    peca(&mut m, v(5.0, 0.0, 0.0));
    let fora = face_onde(&m, |x| x > 4.0);
    pintar(
        &mut m,
        &[fora],
        Some(&Tinta::do_projeto(a, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta A fora");
    let (mut s, id) = sessao_de(p, &m);
    s.abrir_grupo(grupo);
    s.escolher_no_balde(Balde::Material(b));
    let ponto = centro_da_face(&m, fora);
    let shift = Modificadores {
        shift: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(&mut s, id, ponto, shift);
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(
        s.mensagem(),
        "Isso está fora do grupo aberto. Para sair dele, feche o grupo."
    );
    let alt = Modificadores {
        alt: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(&mut s, id, ponto, alt);
    assert_eq!(s.balde(), Balde::Material(a));
    assert_eq!(s.mensagem(), "Material copiado: Tinta A.");
    assert_eq!(s.desfazer(), None);
}

#[test]
fn grupo_dentro_de_grupo_fechado_pinta_todos_os_niveis() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    let dentro = agrupar_em(&mut m, &[pa, pc]);
    let pe = peca(&mut m, v(5.0, 0.0, 0.0));
    agrupar_em(&mut m, &[dentro, pe]);
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x > 1.0 && x < 3.0)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 18);
}

#[test]
fn esc_com_pintar_volta_a_selecionar_com_o_modo_aberto_e_o_balde_igual() {
    let (p, a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(a));
    s.definir_ferramenta(Ferramenta::Pintar);
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert_eq!(s.editando_livre(), Some(id));
    assert_eq!(s.balde(), Balde::Material(a));
}

#[test]
fn alt_numa_face_de_material_que_saiu_do_projeto_avisa_e_nao_copia() {
    let (_p, a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let f = face_onde(&m, |_| true);
    pintar(
        &mut m,
        &[f],
        Some(&Tinta::do_projeto(a, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta");
    let mut so_b = Projeto::novo("Teste");
    so_b.transacao("materiais", |tx| {
        Ok(tx.inserir(material("Tinta B", Some([200, 100, 50]))))
    })
    .expect("material");
    let (mut s, id) = sessao_de(so_b, &m);
    s.escolher_no_balde(Balde::SemMaterial);
    let alt = Modificadores {
        alt: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(&mut s, id, centro_da_face(&m, f), alt);
    assert_eq!(s.balde(), Balde::SemMaterial);
    assert_eq!(
        s.mensagem(),
        "O material desta face não está mais no projeto."
    );
    assert_eq!(s.desfazer(), None);
}

#[test]
fn peca_bloqueada_sem_material_com_a_outra_pintada_diz_o_aviso_do_shift() {
    let (p, a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    agrupar_em(&mut m, &[pa, pc]);
    let de_c: Vec<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| centro_da_face(&m, *f).x > 1.0)
        .collect();
    pintar(
        &mut m,
        &de_c,
        Some(&Tinta::do_projeto(a, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta a peça C");
    m.operar(None, |x| {
        x.groups.get_mut(&pa).expect("a").locked = true;
        Ok(())
    })
    .expect("bloqueia a");
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(b));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |x| x > 1.0)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, b).len(), 0);
    assert_eq!(faces_com_material(&s, id, a).len(), 6);
    assert_eq!(
        s.mensagem(),
        "Todas as faces do grupo já têm material. Shift + clique troca todas."
    );
}

#[test]
fn grupo_de_dentro_com_o_de_fora_aberto_pinta_a_face() {
    let (p, _a, b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    let pa = peca(&mut m, v(0.0, 0.0, 0.0));
    let pc = peca(&mut m, v(2.0, 0.0, 0.0));
    let dentro = agrupar_em(&mut m, &[pa, pc]);
    let pe = peca(&mut m, v(5.0, 0.0, 0.0));
    let fora = agrupar_em(&mut m, &[dentro, pe]);
    let (mut s, id) = sessao_de(p, &m);
    s.abrir_grupo(fora);
    s.escolher_no_balde(Balde::Material(b));
    let ponto = centro_da_face(&m, face_onde(&m, |x| x > 1.0 && x < 3.0));
    clicar_no_ponto(&mut s, id, ponto, Modificadores::NENHUM);
    assert_eq!(faces_com_material(&s, id, b).len(), 1);
    let shift = Modificadores {
        shift: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(&mut s, id, ponto, shift);
    assert_eq!(faces_com_material(&s, id, b).len(), 6);
    assert_eq!(s.mensagem(), "Pintado com Tinta B.");
}

#[test]
fn alt_numa_face_com_material_que_nao_e_do_projeto_nao_copia() {
    let (p, _a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let f = face_onde(&m, |_| true);
    m.operar(None, |md| {
        md.materials
            .insert("madeira".to_string(), Default::default());
        md.faces.get_mut(&f).expect("face").material = Some("madeira".to_string());
        Ok(())
    })
    .expect("marca a face com madeira");
    let (mut s, id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::SemMaterial);
    let alt = Modificadores {
        alt: true,
        ..Modificadores::NENHUM
    };
    clicar_no_ponto(&mut s, id, centro_da_face(&m, f), alt);
    assert_eq!(s.balde(), Balde::SemMaterial);
    assert_eq!(
        s.mensagem(),
        "O material desta face não é do projeto e não dá para copiar."
    );
    assert_eq!(s.desfazer(), None);
}

// ---- P10: "Do acervo…" no Pintar (trazer o material do acervo para o balde) ----

/// Pasta temporária apagada ao sair do teste.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        let caminho =
            std::env::temp_dir().join(format!("axiordos-pintar-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).expect("cria a pasta temporária");
        Pasta(caminho)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn png(valor: u8) -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mascara = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mascara);
            }
        }
        !crc
    }
    fn adler32(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in bytes {
            a = (a + u32::from(x)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn bloco(saida: &mut Vec<u8>, tipo: &[u8; 4], dados: &[u8]) {
        saida.extend_from_slice(&(dados.len() as u32).to_be_bytes());
        let mut com_tipo = tipo.to_vec();
        com_tipo.extend_from_slice(dados);
        saida.extend_from_slice(&com_tipo);
        saida.extend_from_slice(&crc32(&com_tipo).to_be_bytes());
    }
    let bruto = [0u8, valor, valor, valor];
    let tamanho = bruto.len() as u16;
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&tamanho.to_le_bytes());
    zlib.extend_from_slice(&(!tamanho).to_le_bytes());
    zlib.extend_from_slice(&bruto);
    zlib.extend_from_slice(&adler32(&bruto).to_be_bytes());
    let mut saida = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bloco(
        &mut saida,
        b"IHDR",
        &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0],
    );
    bloco(&mut saida, b"IDAT", &zlib);
    bloco(&mut saida, b"IEND", &[]);
    saida
}

fn montar_acervo(pasta: &Path) -> Acervos {
    fs::create_dir_all(pasta.join("materiais")).unwrap();
    fs::create_dir_all(pasta.join("ceus")).unwrap();
    fs::create_dir_all(pasta.join("LICENCAS")).unwrap();
    fs::write(
        pasta.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        pasta.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let cor_wood = png(40);
    let ceu = b"HDR de teste".to_vec();
    let arquivos = [
        ("materiais/Wood049_cor.png", "cor", cor_wood.clone()),
        ("materiais/Wood049_relevo.png", "relevo", png(120)),
        ("materiais/Wood049_rugosidade.png", "rugosidade", png(200)),
        ("materiais/Stone001_cor.png", "cor", png(90)),
        ("materiais/Stone001_relevo.png", "relevo", png(60)),
        ("materiais/Stone001_rugosidade.png", "rugosidade", png(30)),
        ("ceus/quarry_01.hdr", "ceu", ceu),
    ];
    let mut registros = Vec::new();
    for (caminho, papel, bytes) in &arquivos {
        fs::write(pasta.join(caminho), bytes).unwrap();
        registros.push(json!({
            "caminho": caminho,
            "papel": papel,
            "sha256": sha256_hex(bytes),
            "bytes": bytes.len(),
        }));
    }
    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [
            {
                "id": "ambientcg/Wood049",
                "revisao": 2,
                "nome": "Carvalho de teste",
                "categoria": "madeira",
                "fonte": "ambientCG",
                "url": "https://ambientcg.com/view?id=Wood049",
                "autor": "ambientCG",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": &registros[0..3],
                "tamanho_mm": [2750.0, 1850.0],
                "valores": { "rugosidade": 0.4, "metal": 0.0 },
                "alterado": "sem alteração"
            },
            {
                "id": "ambientcg/Stone001",
                "revisao": 1,
                "nome": "Pedra de teste",
                "categoria": "pedra",
                "fonte": "ambientCG",
                "url": "https://ambientcg.com/view?id=Stone001",
                "autor": "ambientCG",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": &registros[3..6],
                "tamanho_mm": [600.0, 600.0],
                "alterado": "sem alteração"
            },
            {
                "id": "polyhaven/quarry_01",
                "revisao": 1,
                "nome": "Pedreira de teste",
                "categoria": "ceu",
                "fonte": "Poly Haven",
                "url": "https://polyhaven.com/a/quarry_01",
                "autor": "Poly Haven",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": &registros[6..7],
                "alterado": "sem alteração"
            }
        ]
    });
    fs::write(
        pasta.join("acervo.json"),
        serde_json::to_vec_pretty(&manifesto).unwrap(),
    )
    .unwrap();
    Acervos::abrir_um(pasta).expect("o acervo de teste abre")
}

fn recursos_para_arquivo(s: &Sessao) -> BTreeMap<String, Vec<u8>> {
    let mut mapa: BTreeMap<String, Vec<u8>> = s
        .arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect();
    for (id, bytes) in s.imagens_dos_materiais() {
        if let Some(recurso) = s.projeto().obter(*id) {
            mapa.insert(
                format!("{}.{}", recurso.hash, recurso.extensao),
                bytes.to_vec(),
            );
        }
    }
    mapa
}

/// Nomes das aparências que a cena dá à malha do objeto (a do material do projeto tem o nome do material).
fn aparencias_do_objeto(s: &mut Sessao, id: modelo::Id<ObjetoLivre>) -> Vec<String> {
    let cena = s.cena_da_obra();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena");
    objeto
        .malha
        .aparencias
        .iter()
        .filter_map(|a| cena.aparencia(*a).map(|ap| ap.nome.clone()))
        .collect()
}

/// Sessão no modo Pintar com uma caixa solta, e o acervo de teste (dois materiais e um céu).
fn sessao_com_caixa_e_acervo(
    pasta: &Pasta,
) -> (Sessao, Acervos, ModeloLivre, modelo::Id<ObjetoLivre>) {
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let (p, _a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (s, id) = sessao_de(p, &m);
    (s, acervo, m, id)
}

#[test]
fn p10_trazer_do_acervo_pe_no_balde_com_um_passo_e_a_ferramenta_continua_pintar() {
    let pasta = Pasta::nova("trazer");
    let (mut s, acervo, _m, _id) = sessao_com_caixa_e_acervo(&pasta);
    let materiais_antes = s.projeto().materiais().len();

    let mat = s
        .por_acervo_no_balde(&acervo, "ambientcg/Wood049")
        .expect("traz do acervo e põe no balde");

    assert_eq!(s.balde(), Balde::Material(mat));
    assert_eq!(s.ferramenta(), Ferramenta::Pintar);
    assert_eq!(s.projeto().materiais().len(), materiais_antes + 1);
    assert_eq!(s.mensagem(), "Carvalho de teste está no balde.");
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Trazer Carvalho de teste do acervo")
    );
    assert_eq!(s.projeto().materiais().len(), materiais_antes);
}

#[test]
fn p10_pintar_com_o_material_do_acervo_e_outro_passo_e_desfazer_em_dois() {
    let pasta = Pasta::nova("pintar");
    let (mut s, acervo, m, id) = sessao_com_caixa_e_acervo(&pasta);
    let mat = s
        .por_acervo_no_balde(&acervo, "ambientcg/Wood049")
        .expect("traz do acervo e põe no balde");

    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |_| true)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, mat).len(), 1);

    assert_eq!(s.desfazer().as_deref(), Some("Pintar"));
    assert_eq!(s.balde(), Balde::Material(mat));
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Trazer Carvalho de teste do acervo")
    );
    assert_eq!(s.balde(), Balde::Vazio);
    assert_eq!(
        s.mensagem(),
        "O material que estava no balde saiu do projeto. Escolha outro."
    );
    assert!(s.refazer().is_some());
    assert_eq!(s.balde(), Balde::Vazio);
    // O refazer traz o material de volta, com a foto dele na sessão.
    let foto = s
        .projeto()
        .obter(mat)
        .expect("o material volta com o refazer")
        .textura
        .expect("o material tem a foto do acervo");
    assert!(s.imagens_dos_materiais().get(&foto).is_some());
}

#[test]
fn p10_trazer_de_novo_o_mesmo_item_nao_faz_passo_novo() {
    let pasta = Pasta::nova("de-novo");
    let (mut s, acervo, _m, _id) = sessao_com_caixa_e_acervo(&pasta);
    let primeiro = s
        .por_acervo_no_balde(&acervo, "ambientcg/Wood049")
        .expect("primeira vez");
    let segundo = s
        .por_acervo_no_balde(&acervo, "ambientcg/Wood049")
        .expect("segunda vez");
    assert_eq!(primeiro, segundo);

    assert_eq!(
        s.desfazer().as_deref(),
        Some("Trazer Carvalho de teste do acervo")
    );
    assert!(s.desfazer().is_none());
}

#[test]
fn p10_item_de_ceu_ou_inexistente_da_erro_e_nao_muda_o_balde() {
    let pasta = Pasta::nova("erro");
    let (mut s, acervo, _m, _id) = sessao_com_caixa_e_acervo(&pasta);

    let erro = match s.por_acervo_no_balde(&acervo, "polyhaven/quarry_01") {
        Ok(_) => panic!("céu não vira material no balde"),
        Err(e) => e,
    };
    assert!(matches!(erro, ErroEdicao::Acervo(_)));
    assert_eq!(s.balde(), Balde::Vazio);

    // Erro do céu com um material já no balde: ele continua, sem passo e sem material novo.
    let (p, a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, _id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(a));
    let materiais_antes = s.projeto().materiais().len();
    let erro = match s.por_acervo_no_balde(&acervo, "polyhaven/quarry_01") {
        Ok(_) => panic!("céu não vira material no balde"),
        Err(e) => e,
    };
    assert!(matches!(erro, ErroEdicao::Acervo(_)));
    assert_eq!(s.balde(), Balde::Material(a));
    assert_eq!(s.projeto().materiais().len(), materiais_antes);
    assert!(s.desfazer().is_none(), "o erro não faz passo");

    let (p, a, _b) = projeto_com_dois_materiais();
    let mut m = ModeloLivre::novo();
    caixa_solta(&mut m, v(0.0, 0.0, 0.0));
    let (mut s, _id) = sessao_de(p, &m);
    s.escolher_no_balde(Balde::Material(a));
    let erro = match s.por_acervo_no_balde(&acervo, "nao/existe") {
        Ok(_) => panic!("item inexistente não vira material no balde"),
        Err(e) => e,
    };
    assert!(matches!(erro, ErroEdicao::Acervo(_)));
    assert_eq!(s.balde(), Balde::Material(a));
    assert_eq!(s.ferramenta(), Ferramenta::Pintar);
}

#[test]
fn p10_pintura_do_acervo_reaberta_sem_o_acervo_mostra_a_foto() {
    let pasta = Pasta::nova("reabrir");
    let raiz = pasta.0.join("acervo");
    let (mut s, acervo, m, id) = sessao_com_caixa_e_acervo(&pasta);
    let mat = s
        .por_acervo_no_balde(&acervo, "ambientcg/Wood049")
        .expect("traz do acervo e põe no balde");
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |_| true)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, mat).len(), 1);

    // Salva o que vai para o arquivo e apaga a pasta do acervo: reabrir não pode precisar dela.
    let projeto_salvo = s.projeto().clone();
    let recursos_salvos = recursos_para_arquivo(&s);
    drop(acervo);
    fs::remove_dir_all(&raiz).expect("remove a pasta do acervo");

    let (mut s2, avisos) = Sessao::de_arquivo(projeto_salvo, &recursos_salvos);
    assert!(avisos.is_empty(), "{avisos:?}");
    s2.projeto().validar().expect("projeto reaberto confere");
    s2.definir_viewport(1000.0, 800.0);
    s2.atualizar_modelos_livres();
    assert!(
        aparencias_do_objeto(&mut s2, id)
            .iter()
            .any(|nome| nome == "Carvalho de teste")
    );

    // A face pintada na sessão reaberta tem a foto (a textura de cor) e os bytes são os do acervo.
    let cena = s2.cena_da_obra();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena");
    let face_com_foto = objeto
        .malha
        .aparencias
        .iter()
        .filter_map(|a| cena.aparencia(*a))
        .any(|ap| ap.nome == "Carvalho de teste" && ap.textura_cor.is_some());
    assert!(face_com_foto, "a face reaberta não tem a foto");
    let foto = s2
        .projeto()
        .obter(mat)
        .expect("o material reaberto")
        .textura
        .expect("o material reaberto tem a foto");
    let bytes = s2
        .imagens_dos_materiais()
        .get(&foto)
        .expect("a foto está na sessão reaberta");
    assert_eq!(bytes.to_vec(), png(40), "a foto é a do acervo de teste");
}

/// Cor (0 a 255) da entrada da tabela de materiais do modelo livre `id` que a face pintada com `mat` cita.
fn cor_da_entrada_da_tinta(
    s: &Sessao,
    id: modelo::Id<ObjetoLivre>,
    mat: modelo::Id<Material>,
) -> [u8; 3] {
    let m = modelo_do(s, id);
    let nome = nome_do_material_do_projeto(mat);
    let entrada = m
        .modelo()
        .materials
        .get(&nome)
        .expect("a tinta está na tabela de materiais");
    entrada.color.map(|c| (c * 255.0).round() as u8)
}

/// Cor (0 a 255) do material `mat` na lista do painel do Pintar.
fn cor_no_painel(s: &Sessao, mat: modelo::Id<Material>) -> [u8; 3] {
    s.materiais_para_pintar()
        .iter()
        .find(|m| m.id == mat)
        .expect("o material está no painel")
        .cor
}

/// Cada canal de `obtida` a no máximo `tolerancia` de `esperada`.
fn perto(obtida: [u8; 3], esperada: [u8; 3], tolerancia: u8) -> bool {
    obtida
        .iter()
        .zip(esperada)
        .all(|(o, e)| o.abs_diff(e) <= tolerancia)
}

#[test]
fn painel_mostra_a_cor_da_foto_para_material_sem_cor_e_a_cadastrada_fica() {
    let pasta = Pasta::nova("painel-cor");
    let (mut s, acervo, _m, _id) = sessao_com_caixa_e_acervo(&pasta);
    let carvalho = s
        .por_acervo_no_balde(&acervo, "ambientcg/Wood049")
        .expect("traz do acervo e põe no balde");
    assert_eq!(
        s.projeto()
            .materiais()
            .obter(carvalho)
            .expect("no projeto")
            .cor,
        None,
        "o carvalho do acervo vem sem cor cadastrada"
    );
    // A foto é cinza 40: o painel mostra 40 por canal, e não o tom de madeira que o nome daria.
    let cor = cor_no_painel(&s, carvalho);
    assert!(perto(cor, [40, 40, 40], 1), "cor do painel: {cor:?}");

    let tinta_a = s
        .materiais_para_pintar()
        .iter()
        .find(|m| m.nome == "Tinta A")
        .map(|m| m.id)
        .expect("o projeto tem a Tinta A");
    assert_eq!(cor_no_painel(&s, tinta_a), [10, 20, 30]);
}

#[test]
fn pintar_com_material_sem_cor_grava_a_cor_da_foto_na_tinta() {
    let pasta = Pasta::nova("tinta-foto");
    let (mut s, acervo, m, id) = sessao_com_caixa_e_acervo(&pasta);
    // A cena já existe quando o material chega: a face pintada tem de aparecer nela com a cor do painel.
    s.cena_da_obra();
    let carvalho = s
        .por_acervo_no_balde(&acervo, "ambientcg/Wood049")
        .expect("traz do acervo e põe no balde");
    let face = face_de_cima(&m);
    clicar_no_ponto(&mut s, id, centro_da_face(&m, face), Modificadores::NENHUM);
    assert_eq!(faces_com_material(&s, id, carvalho).len(), 1);
    let cor = cor_da_entrada_da_tinta(&s, id, carvalho);
    assert!(perto(cor, [40, 40, 40], 1), "cor da tinta gravada: {cor:?}");

    let painel = cor_no_painel(&s, carvalho);
    let cena = s.cena_da_obra();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena");
    let de_cima = triangulos_de_cima(&objeto.malha);
    assert_eq!(
        de_cima.len(),
        2,
        "a face de cima é um retângulo: dois triângulos"
    );
    for i in de_cima {
        assert_eq!(
            objeto.malha.cores[i],
            [painel[0], painel[1], painel[2], 255],
            "triângulo da face pintada na cena, com a cor do painel"
        );
    }
}

#[test]
fn pintar_com_material_de_cor_cadastrada_grava_a_cadastrada() {
    let pasta = Pasta::nova("tinta-cadastrada");
    let (mut s, _acervo, m, id) = sessao_com_caixa_e_acervo(&pasta);
    let tinta_a = s
        .materiais_para_pintar()
        .iter()
        .find(|m| m.nome == "Tinta A")
        .map(|m| m.id)
        .expect("o projeto tem a Tinta A");
    s.escolher_no_balde(Balde::Material(tinta_a));
    clicar_no_ponto(
        &mut s,
        id,
        centro_da_face(&m, face_onde(&m, |_| true)),
        Modificadores::NENHUM,
    );
    assert_eq!(faces_com_material(&s, id, tinta_a).len(), 1);
    assert_eq!(cor_da_entrada_da_tinta(&s, id, tinta_a), [10, 20, 30]);
}

/// Abrir o projeto precisa encher o cache das médias das fotos antes de enquadrar, para o Pintar não
/// parar a tela ao ser ligado. O teste lê o fonte de `sessao.rs`: a chamada existe uma vez e vem antes
/// do primeiro `s.enquadrar_tudo();` que a segue.
#[test]
fn abrir_o_projeto_prepara_as_cores_das_fotos_antes_de_enquadrar() {
    let fonte = include_str!("../src/sessao.rs");
    const CHAMADA: &str = "vista3d::cena::preparar_cores_das_fotos(";
    assert_eq!(
        fonte.matches(CHAMADA).count(),
        1,
        "a abertura chama o preparo das cores uma vez"
    );
    let posicao_da_chamada = fonte.find(CHAMADA).expect("a chamada existe");
    assert!(
        fonte[posicao_da_chamada..].contains("s.enquadrar_tudo();"),
        "depois do preparo a abertura enquadra a vista"
    );
}
