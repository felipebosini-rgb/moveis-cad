//! As duas amostras sintéticas do rvt-rs (ver `tests/dados/ORIGEM.md`): abrem, têm o ano certo, e o
//! IFC que sai delas é um IFC que o `leitor_ifc` abre.
//!
//! As amostras são só o contêiner: não têm elementos. Nenhum arquivo de pessoa é usado aqui.

use std::path::Path;

use leitor_rvt::{Confianca, Opcoes, ano_do_arquivo, ler_bytes};

const AMOSTRAS: [(&str, u32); 2] = [
    ("architectural-2024.rvt", 2024),
    ("structural-2023.rvt", 2023),
];

fn amostra(nome: &str) -> Vec<u8> {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome);
    std::fs::read(&caminho).unwrap_or_else(|e| panic!("amostra {nome} ilegível: {e}"))
}

/// Opções de teste: sem a trava de uma leitura por vez (os testes deste binário rodam em paralelo).
fn opcoes_de_teste() -> Opcoes {
    Opcoes {
        leituras_simultaneas_maximas: 64,
        ..Opcoes::default()
    }
}

#[test]
fn o_ano_sai_sem_ler_o_projeto_e_e_o_mesmo_da_leitura() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados");
    for (nome, ano) in AMOSTRAS {
        let opcoes = Opcoes::default();
        assert_eq!(ano_do_arquivo(pasta.join(nome), &opcoes), Some(ano));
        // Na dúvida, `None`: quem diz o motivo é a leitura completa.
        let pequeno = Opcoes {
            tamanho_maximo_arquivo: 10,
            ..Opcoes::default()
        };
        assert_eq!(ano_do_arquivo(pasta.join(nome), &pequeno), None);
    }
    for outro in ["ORIGEM.md", "nao-existe.rvt", "."] {
        assert_eq!(
            ano_do_arquivo(pasta.join(outro), &Opcoes::default()),
            None,
            "{outro}"
        );
    }
}

#[test]
fn amostras_abrem_com_o_ano_certo() {
    for (nome, ano) in AMOSTRAS {
        let leitura = ler_bytes(amostra(nome), &opcoes_de_teste())
            .unwrap_or_else(|e| panic!("{nome} não abriu: {e} / {:?}", e.detalhe_tecnico()));
        assert_eq!(leitura.relatorio.ano, ano, "{nome}");
        assert_eq!(leitura.relatorio.confianca, Confianca::Parcial, "{nome}");
        assert!(leitura.ifc.starts_with(b"ISO-10303-21;"), "{nome}");
    }
}

#[test]
fn amostras_sem_elementos_e_sem_aproximados() {
    for (nome, _) in AMOSTRAS {
        let relatorio = ler_bytes(amostra(nome), &opcoes_de_teste())
            .unwrap_or_else(|e| panic!("{nome} não abriu: {e}"))
            .relatorio;
        assert_eq!(relatorio.elementos, 0, "{nome}");
        assert_eq!(relatorio.elementos_com_forma, 0, "{nome}");
        assert!(relatorio.aproximados.is_empty(), "{nome}");
        assert!(relatorio.fontes.is_empty(), "{nome}");
    }
}

#[test]
fn ifc_gerado_abre_no_leitor_ifc() {
    for (nome, _) in AMOSTRAS {
        let leitura = ler_bytes(amostra(nome), &opcoes_de_teste())
            .unwrap_or_else(|e| panic!("{nome} não abriu: {e}"));
        leitor_ifc::ler_bytes(leitura.ifc, &leitor_ifc::Opcoes::default())
            .unwrap_or_else(|e| panic!("IFC de {nome} não abriu no leitor_ifc: {e}"));
    }
}
