//! Ponta a ponta: o móvel criado pelo retângulo é gravado e reaberto igual, e a fabricação acusa a
//! marca "A definir" até a pessoa escolher o material de cada parte.

mod comum;

use arquivo::{Abertura, Configuracao, Documento};
use chapas::IdsAleatorios;
use comum::{catalogo, cena, ret};
use croqui::elevacao::{face, face_no_toque};
use croqui_movel::{TipoDeMovel, criar_movel};
use editor::{EdicaoDoMovel, PapelDoMaterial, Sessao};
use fabricacao::{Verificacao, perfis_de_fabrica, verificar_exportacao};
use modelo::{Id, Movel, PontoPlanta};

fn fb026(v: &[Verificacao]) -> Vec<&Verificacao> {
    v.iter().filter(|x| x.codigo == "FB026").collect()
}

#[test]
fn movel_do_retangulo_sobrevive_a_gravacao_e_a_fabricacao_acusa_a_marca() {
    // Sala sem material: o móvel nasce com as chapas "A definir".
    let c = cena(0.0);
    let (baixo, nivel) = (c.baixo, c.nivel);
    let mut p = c.projeto;
    let alvo = face_no_toque(&p, nivel, baixo, PontoPlanta::novo(2000.0, 50.0)).expect("toque");
    let f = face(&p, nivel, &alvo).expect("face");
    let (criado, _) = criar_movel(
        &mut p,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("criar");
    let movel: Id<Movel> = criado.movel;

    // Grava e reabre numa pasta temporária, com a recuperação dentro dela.
    let dir = std::env::temp_dir().join(format!("axiordos-ate-o-corte-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("pasta temporária");
    let caminho = dir.join("obra.axarq");
    let cfg = || {
        let mut cfg = Configuracao::padrao();
        cfg.pasta_recuperacao = Some(dir.join("recuperacao"));
        cfg
    };
    let mut doc = Documento::novo(&p, cfg()).expect("documento novo");
    doc.salvar_como(&caminho, &p).expect("salvar");
    doc.fechar().expect("fechar");
    let reaberto = match Documento::abrir(&caminho, cfg()).expect("abrir") {
        Abertura::Aberto(a) => *a,
        outra => panic!("o arquivo recém-salvo devia abrir limpo: {outra:?}"),
    };
    assert!(reaberto.projeto == p, "o projeto reaberto tem de ser igual");
    reaberto.documento.fechar().expect("fechar o reaberto");
    let reaberto_projeto = reaberto.projeto;

    // A fabricação acusa o móvel com a marca: um achado por móvel.
    let perfil = perfis_de_fabrica().remove(0);
    let v = verificar_exportacao(&reaberto_projeto, &perfil);
    let achados = fb026(&v);
    assert_eq!(achados.len(), 1, "{v:?}");
    assert_eq!(achados[0].movel, Some(movel));
    assert!(achados[0].chapa.is_some(), "o achado leva a peça");
    assert!(
        achados[0].mensagem.starts_with("O móvel \"Balcão\" ("),
        "{}",
        achados[0].mensagem
    );

    // Escolhe a caixa. O rodapé é cortado com o material da frente (regra do motor), então a
    // troca da caixa não o pega: ficam 2 peças, o fundo e o rodapé.
    let mut s = Sessao::com_projeto(reaberto_projeto);
    let (caixa, _) = s
        .trazer_material_do_catalogo(&catalogo(), "MDF-B18", None)
        .expect("material da caixa");
    s.editar_movel(
        movel,
        EdicaoDoMovel::Material {
            trecho: 0,
            papel: PapelDoMaterial::Caixa,
            material: caixa,
        },
    )
    .expect("trocar o material da caixa");
    let v = verificar_exportacao(s.projeto(), &perfil);
    let achados = fb026(&v);
    assert_eq!(achados.len(), 1, "{v:?}");
    assert!(
        achados[0]
            .mensagem
            .contains("tem 2 peças com material a definir"),
        "{}",
        achados[0].mensagem
    );

    // Escolhe o fundo: sobra o rodapé, com "1 peça".
    let (fundo, _) = s
        .trazer_material_do_catalogo(&catalogo(), "MDF-B06", None)
        .expect("material do fundo");
    s.editar_movel(
        movel,
        EdicaoDoMovel::Material {
            trecho: 0,
            papel: PapelDoMaterial::Fundo,
            material: fundo,
        },
    )
    .expect("trocar o material do fundo");
    let v = verificar_exportacao(s.projeto(), &perfil);
    let achados = fb026(&v);
    assert_eq!(achados.len(), 1, "{v:?}");
    assert!(
        achados[0]
            .mensagem
            .contains("tem 1 peça com material a definir"),
        "{}",
        achados[0].mensagem
    );

    // Escolhe a frente (o material que o rodapé leva): nenhum FB026.
    let (frente, _) = s
        .trazer_material_do_catalogo(&catalogo(), "MDF-M18", None)
        .expect("material da frente");
    s.editar_movel(
        movel,
        EdicaoDoMovel::Material {
            trecho: 0,
            papel: PapelDoMaterial::Frente,
            material: frente,
        },
    )
    .expect("trocar o material da frente");
    let v = verificar_exportacao(s.projeto(), &perfil);
    assert!(fb026(&v).is_empty(), "{v:?}");

    let _ = std::fs::remove_dir_all(&dir);
}
