//! Tempo do quadro com muitas faces escolhidas no modo de edição (PR 2A, correções item 7): o custo de montar os
//! destaques (a face, a aresta e a ponta escolhidas, pelo id) e o de um quadro igual ao anterior (a lista guardada).
//! Um modelo de 3334 caixas de 600 mm tem 20 mil faces; a escolha é o que a caixa de seleção pega, todas.
//!
//! Marcado `#[ignore]`: é uma medida, não um teste de regra. Rodar com
//! `cargo test --release -p editor --test tempo_dos_destaques -- --ignored --nocapture --test-threads=1`.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, GeometriaLivre, Id, ObjetoLivre, Projeto, Transformacao};
use modelo_livre::casos::caixas_diretas;
use modelo_livre::para_geometria;
use vista3d::ReferenciaObjeto;

/// Um projeto com um modelo livre de geometria dada, para abrir como se viesse do arquivo.
fn projeto_com_modelo(geometria: GeometriaLivre) -> (Projeto, Id<ObjetoLivre>) {
    let mut projeto = Projeto::novo("Teste");
    let (id, _) = projeto
        .transacao("Montar", |tx| {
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
                nome: "Grade".into(),
                posicao: Transformacao {
                    translacao: [0.0, 0.0, 0.0],
                    rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                },
                geometria,
                etiquetas: Vec::new(),
            }))
        })
        .expect("montar");
    (projeto, id)
}

fn mediana(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

#[test]
#[ignore = "medida de tempo: rodar em release, com --ignored"]
fn quadro_com_20_mil_faces_escolhidas() {
    let modelo = caixas_diretas(3334);
    let geometria = para_geometria(&modelo).expect("a grade abre");
    let (projeto, id) = projeto_com_modelo(geometria);
    let (mut s, _) = Sessao::de_arquivo(projeto, &BTreeMap::new());
    s.definir_viewport(1366.0, 768.0);
    s.definir_ferramenta(Ferramenta::Selecionar);
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena");
    s.duplo_clique(cid);
    s.enquadrar_tudo();
    // Caixa da esquerda para a direita, na vista inteira: escolhe o que está inteiro dentro, as faces todas.
    s.selecionar_caixa_na_edicao((0.0, 0.0), (1366.0, 768.0), Modificadores::default());
    let escolhidos = s.escolhidos_livres().len();
    println!("escolhidos: {escolhidos} alvos");
    assert!(
        escolhidos >= 19_000,
        "a escolha tem as faces do modelo: {escolhidos}"
    );

    // Quadro com câmera que anda a cada quadro: cada um refaz a lista (o caso caro).
    let mut refeitos = Vec::new();
    for i in 0..15 {
        s.definir_azimute_da_camera(f64::from(i) * 0.7);
        let t = Instant::now();
        let d = s.destaques_livres();
        refeitos.push(t.elapsed());
        std::hint::black_box(d.len());
    }
    // Quadro igual ao anterior: a lista guardada.
    let mut iguais = Vec::new();
    for _ in 0..15 {
        let t = Instant::now();
        let d = s.destaques_livres();
        iguais.push(t.elapsed());
        std::hint::black_box(d.len());
    }
    let n = s.destaques_livres().len();
    println!("destaques: {n} triângulos");
    println!(
        "quadro com a câmera mudando (lista refeita): mediana {:.2} ms, máx {:.2} ms",
        mediana(refeitos.clone()).as_secs_f64() * 1e3,
        refeitos.iter().max().expect("medidas").as_secs_f64() * 1e3
    );
    println!(
        "quadro igual ao anterior (lista guardada): mediana {:.3} ms",
        mediana(iguais).as_secs_f64() * 1e3
    );
}
