//! A9 + M4 (PR 4): a espessura da laje volta à faixa de 80 a 400 mm na criação. O arquivo antigo
//! com laje fora da faixa continua abrindo, e o projeto a aponta para o aviso.

use modelo::{Fase, Id, Laje, Nivel, PontoPlanta, Projeto};

fn laje(espessura: f64, nivel: Id<Nivel>) -> Laje {
    Laje {
        nome: "Laje".into(),
        nivel,
        ambiente: None,
        material: None,
        contorno: vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(4000.0, 0.0),
            PontoPlanta::novo(4000.0, 3000.0),
            PontoPlanta::novo(0.0, 3000.0),
        ],
        aberturas: vec![],
        elevacao_topo: 0.0,
        espessura,
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

fn projeto_com_nivel() -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("A9");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    (p, nivel)
}

/// M4: os limites exatos da faixa, na criação.
#[test]
fn a9_limites_exatos_da_espessura_na_criacao() {
    let (mut p, nivel) = projeto_com_nivel();
    for (espessura, aceita) in [
        (79.9, false),
        (80.0, true),
        (400.0, true),
        (400.1, false),
        (0.0, false),
        (-10.0, false),
    ] {
        let resultado = p.transacao("laje", |tx| tx.inserir_laje(laje(espessura, nivel)));
        assert_eq!(
            resultado.is_ok(),
            aceita,
            "espessura {espessura}: esperado aceita={aceita}, veio {:?}",
            resultado.err()
        );
    }
}

/// A9: um arquivo com laje de 5 mm abre (a validação geral só exige espessura positiva), e o
/// projeto aponta essa laje para o aviso. Qualquer outra transação continua funcionando.
#[test]
fn a9_laje_fora_da_faixa_em_arquivo_antigo_nao_recusa_e_fica_apontada() {
    let (mut p, nivel) = projeto_com_nivel();
    let (id_antiga, _) = p
        .transacao("arquivo antigo", |tx| Ok(tx.inserir(laje(5.0, nivel))))
        .expect("a validação geral aceita espessura positiva");
    assert_eq!(p.lajes_fora_da_faixa(), vec![id_antiga]);
    p.transacao("outra edição", |tx| {
        tx.alterar(nivel, |n| n.nome = "Térreo 2".into())
    })
    .expect("a edição não é recusada por causa da laje antiga");
}
