//! Resultado gravado de cada ponto de partida e do exemplo da especificação.
//!
//! Para regravar depois de uma mudança intencional (e conferida) no motor:
//! `ATUALIZAR_DADOS=1 cargo test -p chapas --test resultado_gravado`.

mod comum;

use std::path::PathBuf;

use chapas::pontos_de_partida::{aereo, balcao, torre};
use comum::*;
use modelo::{Papel, Receita};

fn conferir(nome: &str, receita: &Receita) {
    let g = gerar_simples(receita, &[]);
    let json = serde_json::to_string_pretty(&g).expect("json") + "\n";
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(format!("{nome}.json"));
    if std::env::var_os("ATUALIZAR_DADOS").is_some() {
        std::fs::write(&caminho, &json).expect("gravar");
    }
    let gravado = std::fs::read_to_string(&caminho)
        .unwrap_or_else(|_| panic!("falta {}; rode com ATUALIZAR_DADOS=1", caminho.display()));
    assert!(
        gravado == json,
        "o resultado de {nome} mudou; confira e regrave com ATUALIZAR_DADOS=1"
    );
    // A mesma entrada gera a mesma saída byte a byte.
    let de_novo = serde_json::to_string_pretty(&gerar_simples(receita, &[])).expect("json") + "\n";
    assert_eq!(de_novo, json);
}

#[test]
fn balcao_gravado() {
    conferir(
        "balcao",
        &balcao(&materiais_partida(), &ferragens_partida()),
    );
}

#[test]
fn aereo_gravado() {
    conferir("aereo", &aereo(&materiais_partida(), &ferragens_partida()));
}

#[test]
fn torre_gravado() {
    conferir("torre", &torre(&materiais_partida(), &ferragens_partida()));
}

#[test]
fn exemplo_da_especificacao_gravado() {
    conferir("exemplo_especificacao", &exemplo_especificacao());
}

/// A lista de corte do balcão 800 conferida à mão (comprimento × largura × espessura).
#[test]
fn lista_de_corte_do_balcao_800() {
    let g = gerar_simples(&balcao(&materiais_partida(), &ferragens_partida()), &[]);
    let esperado = "\
nó 0 / lateral esquerda / 0                   720 mm × 560 mm × 15 mm
nó 0 / lateral direita / 0                    720 mm × 560 mm × 15 mm
nó 0 / base / 0                               770 mm × 560 mm × 15 mm
nó 0 / travessa frontal / 0                   770 mm × 80 mm × 15 mm
nó 0 / travessa traseira / 0                  770 mm × 80 mm × 15 mm
nó 0 / fundo / 0                              784 mm × 704 mm × 6 mm
nó 0 / rodapé / 0                             800 mm × 100 mm × 18 mm
nó 1 / prateleira regulável / 0               768 mm × 515,8 mm × 15 mm
nó 2 / porta / 0                              717 mm × 397 mm × 18 mm
nó 2 / porta / 1                              717 mm × 397 mm × 18 mm
";
    assert_eq!(lista_de_corte(&g), esperado);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    // 2 junções de 560 (3 minifix + 3 cavilhas cada); 4 de travessa, curtas (80 mm): a
    // frontal com o par minifix + cavilha centralizado, a traseira só com o minifix no meio
    // (a cavilha do par cairia no rasgo do fundo); 4 suportes, 2 portas × 2 dobradiças,
    // 2 puxadores.
    assert_eq!(g.ferragens.len(), 12 + (2 + 2 + 1 + 1) + 4 + 4 + 2);
    // Fundo: 800 − 2·15 + 2·(8 − 1) = 784; altura 720 − 2·15 + 2·7 = 704.
    let fundo = chapa(&g, Papel::Fundo, 0);
    assert_eq!(fundo.comprimento, mm(784.0));
}
