//! Testes da etapa Q0: coleção sintética, gabaritos `.laudo.json`, textos em português e
//! verificação básica dos tipos de `inspecao`.

use inspecao::sinteticos::{gerar_colecao_padrao, gravar_colecao_em};
use inspecao::{Achado, Codigo, Correcao, Gravidade, RegrasDeInspecao, textos};

#[test]
fn todos_os_codigos_tem_tres_frases_em_portugues() {
    for &codigo in &Codigo::TODOS {
        let achado = Achado {
            codigo,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: 1,
            medida: None,
            correcao: Correcao::Nenhuma,
            dados_extras: None,
        };
        let t = textos(&achado);
        assert!(!t.o_que_e.trim().is_empty(), "{codigo:?} o_que_e");
        assert!(
            !t.o_que_acontece.trim().is_empty(),
            "{codigo:?} o_que_acontece"
        );
        assert!(!t.o_que_fazer.trim().is_empty(), "{codigo:?} o_que_fazer");
    }
}

#[test]
fn colecao_sintetica_gera_arquivos_e_gabaritos_validos() {
    let colecao = gerar_colecao_padrao();
    assert!(colecao.len() >= 15);
    let tmp = std::env::temp_dir().join("axiordos_q0_teste_colecao");
    let _ = std::fs::remove_dir_all(&tmp);
    gravar_colecao_em(&tmp, &colecao).expect("gravar coleção");
    for b in &colecao {
        assert!(tmp.join(&b.nome_arquivo).exists());
        assert!(tmp.join(format!("{}.laudo.json", b.nome_arquivo)).exists());
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn regras_padrao_fazem_ida_e_volta_json() {
    let r = RegrasDeInspecao::padrao();
    let json = serde_json::to_string(&r).expect("serializar");
    let volta: RegrasDeInspecao = serde_json::from_str(&json).expect("desserializar");
    assert_eq!(r, volta);
}
