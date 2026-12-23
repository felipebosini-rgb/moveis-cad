//! Modelo livre na cena: o objeto entra com a malha que o editor passou, na posição dele na obra (com a
//! cota do piso do ambiente), com o papel de chapa (trava forma e material) e as aparências dele.

use std::collections::BTreeMap;
use std::sync::Arc;

use modelo::{Ambiente, GeometriaLivre, Id, Nivel, ObjetoLivre, Projeto, Transformacao};
use vista3d::cena::{
    Aparencia, CenaVista, CenasImportadas, ChavesDasTexturas, ImagensDoCatalogo,
    MalhaDoModeloLivre, MalhaMundo, MalhasDoModeloLivre, ReferenciaObjeto, TipoIa,
};

/// Projeto com um ambiente num nível de cota `cota` mm e um objeto de modelo livre nele.
fn projeto_com_modelo(cota: f64, posicao: [f64; 3]) -> (Projeto, Id<ObjetoLivre>) {
    let mut p = Projeto::novo("Modelo livre");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Piso".into(),
                elevacao: cota,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    let (ambiente, _) = p
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            }))
        })
        .expect("ambiente");
    let (id, _) = p
        .transacao("modelo livre", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Tampo".into(),
                posicao: Transformacao {
                    translacao: posicao,
                    ..Transformacao::identidade()
                },
                geometria: GeometriaLivre::vazia(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    (p, id)
}

/// Um triângulo de 600 mm no plano XY, com uma aparência de madeira (índice 1 da malha).
fn malha_de_um_triangulo() -> MalhaDoModeloLivre {
    MalhaDoModeloLivre {
        malha: MalhaMundo {
            posicoes: vec![[0.0, 0.0, 0.0], [600.0, 0.0, 0.0], [0.0, 600.0, 0.0]],
            triangulos: vec![[0, 1, 2]],
            cores: vec![[200, 100, 50, 255]],
            aparencias: vec![1],
            uvs: Vec::new(),
            arestas: vec![[0, 1]],
        },
        aparencias: vec![Aparencia::opaca("Madeira", [200, 100, 50], 0.5, 0.0)],
        soltas: Vec::new(),
    }
}

fn mapa(id: Id<ObjetoLivre>) -> MalhasDoModeloLivre {
    BTreeMap::from([(id, Arc::new(malha_de_um_triangulo()))])
}

#[test]
fn modelo_livre_entra_na_cena_com_a_posicao_da_obra_e_papel_de_chapa() {
    // Piso a 1000 mm; o objeto está a (100, 200, 300) mm do piso.
    let (p, id) = projeto_com_modelo(1000.0, [100.0, 200.0, 300.0]);
    let cena = CenaVista::montar_com_cache(
        &p,
        &CenasImportadas::new(),
        &ImagensDoCatalogo::new(),
        &mapa(id),
        &mut ChavesDasTexturas::new(),
    );
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena");
    // A malha local (0,0,0) vai a (100, 200, 1300): posição + cota do piso do ambiente.
    assert_eq!(objeto.malha.posicoes[0], [100.0, 200.0, 1300.0]);
    assert_eq!(objeto.malha.posicoes[1], [700.0, 200.0, 1300.0]);
    assert_eq!(objeto.nome, "Tampo");
    let papel = objeto.papel.as_ref().expect("papel de IA");
    assert_eq!(papel.grupo, "Tampo");
    assert_eq!(papel.tipo, TipoIa::Chapa);
    // A aparência local 1 vira a da cena (a primeira, pois a cena só tem esta).
    assert_eq!(objeto.malha.aparencias, vec![1]);
    assert_eq!(cena.aparencia(1).map(|a| a.nome.as_str()), Some("Madeira"));
}

#[test]
fn rotulo_repetido_ganha_numero_para_a_ia() {
    let (mut p, id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let ambiente = p
        .ambientes()
        .iter()
        .next()
        .map(|(a, _)| a)
        .expect("ambiente");
    let (outro, _) = p
        .transacao("outro modelo", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Tampo".into(),
                posicao: Transformacao::identidade(),
                geometria: GeometriaLivre::vazia(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("segundo");
    let mut mapa_duplo = mapa(id);
    mapa_duplo.insert(outro, Arc::new(malha_de_um_triangulo()));
    let cena = CenaVista::montar_com_cache(
        &p,
        &CenasImportadas::new(),
        &ImagensDoCatalogo::new(),
        &mapa_duplo,
        &mut ChavesDasTexturas::new(),
    );
    let grupos: Vec<String> = cena
        .objetos
        .iter()
        .filter_map(|o| o.papel.as_ref().map(|p| p.grupo.clone()))
        .collect();
    assert!(grupos.contains(&"Tampo".to_string()));
    assert!(grupos.contains(&"Tampo (2)".to_string()));
}

#[test]
fn sem_mapa_de_malhas_o_modelo_livre_nao_entra_na_cena() {
    let (p, _id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let cena = CenaVista::montar(&p, &CenasImportadas::new());
    assert!(
        !cena
            .objetos
            .iter()
            .any(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. }))
    );
}
