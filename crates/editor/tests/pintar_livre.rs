//! Face pintada com material do projeto na sessão (P8b): a cena mostra a cor e a aparência do material, trocar a
//! cor no projeto muda a face sem tesselar de novo (e o desfazer volta), material apagado vale a cor de reserva, e
//! a malha da cena traz uma entrada de UV por triângulo.

use editor::Sessao;
use modelo::{
    Ambiente, GeometriaLivre, Material, Medida, ObjetoLivre, Projeto, TipoMaterial, Transformacao,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{caixa_em_mm, de_geometria, para_geometria};
use vista3d::ReferenciaObjeto;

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
