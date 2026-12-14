//! Planta importada (`Sessao::aplicar_no_projeto`, usada pela tela "Conferir planta") entra no
//! fluxo normal de alterações: marca o projeto como alterado, vai para a fila de registros que
//! o arquivo grava e volta com desfazer (PR 107a B2).

use editor::Sessao;
use modelo::Nivel;

fn nivel(nome: &str) -> Nivel {
    Nivel {
        nome: nome.into(),
        elevacao: 0.0,
        pe_direito: 2800.0,
        ordem: 0,
        etiquetas: Vec::new(),
    }
}

#[test]
fn aplicar_no_projeto_marca_alterado_entrega_registro_e_desfaz() {
    let mut s = Sessao::nova();
    s.marcar_como_salvo();
    assert!(!s.alterado());

    s.aplicar_no_projeto(|p| {
        p.transacao("Importar planta (DWG/DXF)", |tx| {
            Ok(tx.inserir(nivel("Térreo")))
        })
    })
    .expect("aplicar a planta");

    assert_eq!(s.projeto().niveis().len(), 1, "o nível entrou no projeto");
    assert!(s.alterado(), "a planta importada deixa o projeto alterado");
    assert!(
        s.tem_registros_pendentes(),
        "o registro da importação vai para o arquivo"
    );
    assert!(s.desfazer().is_some(), "a importação tem passo de desfazer");
    assert_eq!(
        s.projeto().niveis().len(),
        0,
        "o desfazer volta ao estado anterior"
    );
}
