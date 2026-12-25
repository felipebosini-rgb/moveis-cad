//! A prévia da lista (`primeiras_linhas`): as primeiras linhas são as da lista que sai, e a
//! quantidade conta o projeto inteiro, não só as três linhas mostradas.

mod comum;

use fabricacao::perfil::{CampoColuna, Coluna, MedidaEnviada, Perfil, perfis_de_fabrica};
use fabricacao::{ferragens_do_projeto, linhas_para_colar, pecas_do_projeto, primeiras_linhas};
use modelo::Projeto;

fn coluna(campo: CampoColuna, titulo: &str) -> Coluna {
    Coluna {
        campo,
        titulo: titulo.to_owned(),
        texto: None,
    }
}

/// O perfil 0 de fábrica, com medida final e as colunas Quantidade, Nome, Comprimento e Largura.
fn perfil_de_teste() -> Perfil {
    let mut perfil = perfis_de_fabrica().remove(0);
    perfil.medidas.medida_enviada = MedidaEnviada::Final;
    perfil.lista.colunas = vec![
        coluna(CampoColuna::Quantidade, "Quantidade"),
        coluna(CampoColuna::Nome, "Nome"),
        coluna(CampoColuna::Comprimento, "Comprimento"),
        coluna(CampoColuna::Largura, "Largura"),
    ];
    perfil
}

fn linha(celulas: &[&str]) -> Vec<String> {
    celulas.iter().map(|c| c.to_string()).collect()
}

#[test]
fn tres_primeiras_linhas_do_exemplo() {
    let ex = comum::exemplo();
    let perfil = perfil_de_teste();
    let pecas = pecas_do_projeto(&ex.projeto, &perfil);
    let ferragens = ferragens_do_projeto(&ex.projeto, &perfil);
    let esperado = vec![
        linha(&["1", "Lateral esquerda", "720,0", "560,0"]),
        linha(&["1", "Lateral direita", "720,0", "560,0"]),
        linha(&["1", "Base", "564,0", "560,0"]),
    ];
    assert_eq!(
        primeiras_linhas(&ex.projeto, &perfil, &pecas, &ferragens, 3),
        esperado
    );

    // A prévia nunca põe a linha de títulos, com ou sem cabeçalho no perfil.
    let mut com_titulos = perfil.clone();
    com_titulos.lista.cabecalho = true;
    assert_eq!(
        primeiras_linhas(&ex.projeto, &com_titulos, &pecas, &ferragens, 3),
        esperado
    );
    let mut sem_titulos = perfil.clone();
    sem_titulos.lista.cabecalho = false;
    assert_eq!(
        primeiras_linhas(&ex.projeto, &sem_titulos, &pecas, &ferragens, 3),
        esperado
    );
}

#[test]
fn a_quantidade_conta_o_projeto_inteiro() {
    let ex = comum::exemplo();
    let perfil = perfil_de_teste();
    let pecas = pecas_do_projeto(&ex.projeto, &perfil);
    let ferragens = ferragens_do_projeto(&ex.projeto, &perfil);
    let linhas = primeiras_linhas(&ex.projeto, &perfil, &pecas, &ferragens, 4);
    assert_eq!(linhas.len(), 4);
    assert_eq!(linhas[3], linha(&["2", "Prateleira", "564,0", "540,0"]));
}

#[test]
fn limite_zero_maior_que_a_lista_e_projeto_vazio() {
    let ex = comum::exemplo();
    let perfil = perfil_de_teste();
    let pecas = pecas_do_projeto(&ex.projeto, &perfil);
    let ferragens = ferragens_do_projeto(&ex.projeto, &perfil);

    assert!(primeiras_linhas(&ex.projeto, &perfil, &pecas, &ferragens, 0).is_empty());

    // 9 linhas de peças e 5 de ferragens: o limite de 1000 traz tudo.
    let tudo = primeiras_linhas(&ex.projeto, &perfil, &pecas, &ferragens, 1000);
    assert_eq!(tudo.len(), 14);

    let vazio = Projeto::novo("Vazio");
    let pecas_vazias = pecas_do_projeto(&vazio, &perfil);
    let ferragens_vazias = ferragens_do_projeto(&vazio, &perfil);
    assert!(primeiras_linhas(&vazio, &perfil, &pecas_vazias, &ferragens_vazias, 1000).is_empty());
}

#[test]
fn a_previa_e_a_lista_que_se_cola() {
    let ex = comum::exemplo();
    for perfil in perfis_de_fabrica() {
        let pecas = pecas_do_projeto(&ex.projeto, &perfil);
        let ferragens = ferragens_do_projeto(&ex.projeto, &perfil);
        let colado = linhas_para_colar(&ex.projeto, &perfil, &pecas, &ferragens);
        let mut esperado: Vec<Vec<String>> = colado
            .split("\r\n")
            .filter(|l| !l.is_empty())
            .map(|l| l.split('\t').map(str::to_owned).collect())
            .collect();
        if perfil.lista.cabecalho {
            esperado.remove(0);
        }
        assert_eq!(
            primeiras_linhas(&ex.projeto, &perfil, &pecas, &ferragens, usize::MAX),
            esperado,
            "{}",
            perfil.identificacao.nome
        );
    }
}

#[test]
fn perfil_que_ainda_nao_vale_tambem_tem_previa() {
    let ex = comum::exemplo();
    let mut perfil = perfil_de_teste();
    perfil.lista.colunas = vec![
        coluna(CampoColuna::Quantidade, "Quantidade"),
        coluna(CampoColuna::Nome, ""),
        coluna(CampoColuna::TextoFixo, "Texto"),
    ];
    assert!(!perfil.validar().is_empty());
    let pecas = pecas_do_projeto(&ex.projeto, &perfil);
    let ferragens = ferragens_do_projeto(&ex.projeto, &perfil);
    let linhas = primeiras_linhas(&ex.projeto, &perfil, &pecas, &ferragens, 3);
    assert_eq!(linhas.len(), 3);
    assert_eq!(linhas[0], linha(&["1", "Lateral esquerda", ""]));
}
