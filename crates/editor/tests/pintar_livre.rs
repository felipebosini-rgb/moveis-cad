//! Face pintada com material do projeto na sessão (P8b): a cena mostra a cor e a aparência do material, trocar a
//! cor no projeto muda a face sem tesselar de novo (e o desfazer volta), material apagado vale a cor de reserva, e
//! a malha da cena traz uma entrada de UV por triângulo.

use editor::Sessao;
use modelo::{
    Ambiente, GeometriaLivre, Material, Medida, ObjetoLivre, Projeto, TipoMaterial, Transformacao,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{caixa_em_mm, de_geometria, para_geometria};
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
