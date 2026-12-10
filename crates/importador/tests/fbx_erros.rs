//! Erros e limites da leitura de FBX: arquivo vazio, cabeçalho truncado, texto que não é
//! FBX, e cada limite de segurança (nós, triângulos, tamanho do arquivo).

mod fbx_comum;
use fbx_comum::*;

use importador::cena::Limites;

fn opcoes_com(alterar: impl FnOnce(&mut Limites)) -> Opcoes {
    let mut limites = Limites::default();
    alterar(&mut limites);
    Opcoes {
        limites,
        ..Opcoes::default()
    }
}

#[test]
fn bytes_vazios_sao_arquivo_invalido() {
    let erro = ler(&[]).expect_err("vazio");
    assert!(matches!(erro, ErroFbx::ArquivoInvalido { .. }), "{erro:?}");
    assert!(erro.to_string().contains("vazio"));
}

#[test]
fn texto_que_nao_e_fbx_da_erro_sem_panico() {
    let erro = ler(b"isto nao e um fbx nem de longe\n").expect_err("não é FBX");
    assert!(
        matches!(
            erro,
            ErroFbx::ArquivoInvalido { .. } | ErroFbx::Corrompido { .. }
        ),
        "{erro:?}"
    );
}

#[test]
fn cabecalho_binario_truncado_da_erro() {
    let completo = caixa_binaria(100.0, 100.0, 100.0, 1.0);
    for corte in [5, 21, 27, 40, completo.len() / 2] {
        let erro = ler(&completo[..corte]).expect_err("truncado");
        assert!(
            !matches!(erro, ErroFbx::FalhaInterna),
            "corte {corte}: {erro:?}"
        );
        assert!(
            erro.to_string().starts_with("Arquivo .fbx"),
            "mensagem: {erro}"
        );
    }
}

#[test]
fn ascii_truncado_da_erro() {
    let completo = caixa_ascii(100.0, 100.0, 100.0, Some(1.0));
    let erro = ler(&completo[..completo.len() / 3]).expect_err("truncado");
    assert!(matches!(erro, ErroFbx::Corrompido { .. }), "{erro:?}");
}

#[test]
fn nos_demais_que_o_limite_dao_limite_excedido() {
    let (vertices, faces) = caixa(1.0, 1.0, 1.0);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "Cubo", &vertices, &faces, None, None));
    arquivo.objetos.push(modelo_identidade(200, "A"));
    arquivo.objetos.push(modelo_identidade(201, "B"));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo.conexoes.push(ligar(201, 0));
    let erro = ler_com(&arquivo.bytes(), &opcoes_com(|l| l.max_nos = 1)).expect_err("limite");
    assert!(
        matches!(&erro, ErroFbx::LimiteExcedido { limite, .. } if *limite == "o número de nós"),
        "{erro:?}"
    );
    assert!(erro.to_string().contains("grande ou complexo demais"));
}

#[test]
fn triangulos_demais_pelo_limite_dao_limite_excedido() {
    // O cubo tem 12 triângulos; com o limite em 5, a leitura para antes de montar.
    let erro = ler_com(
        &caixa_ascii(100.0, 100.0, 100.0, Some(1.0)),
        &opcoes_com(|l| l.max_triangulos_lidos = 5),
    )
    .expect_err("limite");
    assert!(
        matches!(&erro, ErroFbx::LimiteExcedido { limite, valor: Some(12), maximo: 5 }
            if *limite == "o número de triângulos lidos"),
        "{erro:?}"
    );
}

#[test]
fn arquivo_grande_demais_pelo_tamanho_maximo() {
    let arquivo = caixa_ascii(100.0, 100.0, 100.0, Some(1.0));
    let erro = ler_com(&arquivo, &opcoes_com(|l| l.tamanho_max_bytes = 100)).expect_err("limite");
    assert!(
        matches!(&erro, ErroFbx::LimiteExcedido { limite, maximo: 100, .. }
            if limite.contains("tamanho do arquivo")),
        "{erro:?}"
    );
}

#[test]
fn limite_de_nos_no_binario_tambem_vale() {
    let erro = ler_com(
        &caixa_binaria(1.0, 1.0, 1.0, 1.0),
        &opcoes_com(|l| l.max_nos = 0),
    )
    .expect_err("limite");
    assert!(matches!(erro, ErroFbx::LimiteExcedido { .. }), "{erro:?}");
}

#[test]
fn erro_de_cena_vira_erro_de_fbx_com_causa() {
    // Passar do limite de medição não é mais erro (vira `medicao_incompleta`); o erro de cena
    // que sobra para o FBX é o cancelamento dentro da montagem.
    use std::error::Error;
    let acomp = importador::Acompanhamento::default();
    acomp.cancelar();
    let erro = importador::fbx::ler_fbx_acompanhado(
        &caixa_ascii(1.0, 1.0, 1.0, Some(1.0)),
        &SemRecursos,
        &Opcoes::default(),
        &acomp,
    )
    .expect_err("cancelada");
    assert!(
        matches!(erro, ErroFbx::Cena(importador::cena::ErroCena::Cancelado)),
        "{erro:?}"
    );
    assert!(erro.source().is_some());
    assert!(matches!(
        importador::ErroImportacao::from(erro),
        importador::ErroImportacao::Cancelado
    ));
}

#[test]
fn limite_de_medicao_no_fbx_nao_e_erro() {
    let cena = ler_com(
        &caixa_ascii(1.0, 1.0, 1.0, Some(1.0)),
        &opcoes_com(|l| l.max_triangulos_medidos = 3),
    )
    .expect("o limite de medição não derruba a leitura");
    assert!(cena.medicao_incompleta.is_some());
}

/// R1: um OBJ renomeado para `.fbx` não passa pelo leitor OBJ do ufbx (que não tem as regras
/// do nosso `obj`: eixo Y, `.mtl`, avisos). Tem de ser recusado como arquivo inválido.
#[test]
fn obj_com_extensao_fbx_e_recusado_como_arquivo_invalido() {
    let obj = b"v 0 0 0\nv 100 0 0\nv 100 100 0\nf 1 2 3\n";
    let erro = ler(obj).expect_err("OBJ não é FBX");
    assert!(matches!(erro, ErroFbx::ArquivoInvalido { .. }), "{erro:?}");
    assert!(
        erro.to_string().starts_with("Arquivo .fbx inválido"),
        "{erro}"
    );
}
