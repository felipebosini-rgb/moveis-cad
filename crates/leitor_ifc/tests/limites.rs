//! Limites próprios: tamanho do arquivo, entidades, profundidade de referências, triângulos por
//! objeto e no total, e referências cíclicas (que não podem prender nem derrubar a leitura).

mod comum;

use comum::{exportar_exemplo, ifc_minimo, opcoes};
use leitor_ifc::{Erro, Limite, Opcoes, ler_arquivo, ler_bytes};

fn limite_de(erro: &Erro) -> Option<Limite> {
    match erro {
        Erro::LimiteExcedido { qual, .. } => Some(*qual),
        _ => None,
    }
}

#[test]
fn arquivo_maior_que_o_limite_e_recusado_antes_de_ler_o_conteudo() {
    let caminho =
        std::env::temp_dir().join(format!("leitor_ifc_grande_{}.ifc", std::process::id()));
    std::fs::write(&caminho, ifc_minimo()).unwrap();
    let pequeno = Opcoes {
        tamanho_maximo_arquivo: 100,
        ..opcoes(false)
    };
    let erro = ler_arquivo(&caminho, &pequeno).unwrap_err();
    assert!(
        matches!(erro, Erro::ArquivoGrande { limite: 100, .. }),
        "{erro:?}"
    );
    let erro = ler_bytes(ifc_minimo(), &pequeno).unwrap_err();
    assert!(
        matches!(erro, Erro::ArquivoGrande { limite: 100, .. }),
        "{erro:?}"
    );
    let _ = std::fs::remove_file(&caminho);
}

#[test]
fn pasta_no_lugar_de_arquivo_e_recusada() {
    let erro = ler_arquivo(std::env::temp_dir(), &opcoes(false)).unwrap_err();
    assert_eq!(erro, Erro::NaoEArquivo);
}

#[test]
fn entidades_demais_param_antes_da_geometria() {
    let (bytes, _, _, _) = exportar_exemplo(0);
    let poucas = Opcoes {
        entidades_maximas: 10,
        ..opcoes(true)
    };
    let erro = ler_bytes(bytes, &poucas).unwrap_err();
    assert_eq!(limite_de(&erro), Some(Limite::Entidades), "{erro:?}");
}

fn cadeia(comprimento: u32) -> Vec<u8> {
    let mut texto =
        String::from("ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n");
    for i in 1..comprimento {
        texto.push_str(&format!("#{i}=IFCX(#{});\n", i + 1));
    }
    texto.push_str(&format!(
        "#{comprimento}=IFCX($);\nENDSEC;\nEND-ISO-10303-21;\n"
    ));
    texto.into_bytes()
}

#[test]
fn cadeia_de_referencias_longa_demais_e_recusada() {
    let erro = ler_bytes(cadeia(100), &opcoes(false)).unwrap_err();
    assert_eq!(
        limite_de(&erro),
        Some(Limite::ProfundidadeReferencias),
        "{erro:?}"
    );
    let leitura = ler_bytes(cadeia(30), &opcoes(false)).expect("cadeia curta passa");
    assert_eq!(leitura.relatorio.profundidade_referencias, 30);
}

#[test]
fn referencias_circulares_nao_prendem_a_leitura() {
    let texto = b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCX(#2);\n#2=IFCX(#1);\n#3=IFCX(#3);\nENDSEC;\nEND-ISO-10303-21;\n".to_vec();
    let inicio = std::time::Instant::now();
    let leitura = ler_bytes(texto, &opcoes(true)).expect("ciclo não é erro: é aviso");
    assert!(
        leitura.relatorio.ciclos_referencias >= 2,
        "{:?}",
        leitura.relatorio.ciclos_referencias
    );
    assert!(
        leitura
            .relatorio
            .avisos
            .iter()
            .any(|a| a.contains("circular"))
    );
    assert!(inicio.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn triangulos_demais_por_objeto_e_no_total_param_a_geometria() {
    let (bytes, _, _, _) = exportar_exemplo(0);
    let por_objeto = Opcoes {
        triangulos_maximos_por_objeto: 2,
        ..opcoes(true)
    };
    // Com 2 triângulos de teto, a biblioteca recusa pela memória do objeto (teto de 2 × 252 bytes)
    // antes de a conta de triângulos ser feita; ver `memoria_do_objeto.rs`.
    let erro = ler_bytes(bytes.clone(), &por_objeto).unwrap_err();
    assert_eq!(limite_de(&erro), Some(Limite::MemoriaPorObjeto), "{erro:?}");
    let total = Opcoes {
        triangulos_maximos_total: 10,
        ..opcoes(true)
    };
    let erro = ler_bytes(bytes, &total).unwrap_err();
    assert_eq!(limite_de(&erro), Some(Limite::TriangulosTotal), "{erro:?}");
}

#[test]
fn memoria_estimada_passa_do_aviso_e_fica_no_relatorio() {
    let (bytes, _, _, _) = exportar_exemplo(0);
    let aviso = Opcoes {
        memoria_aviso: 1,
        ..opcoes(true)
    };
    let leitura = ler_bytes(bytes, &aviso).expect("ler");
    assert!(leitura.relatorio.memoria_estimada > 1);
    assert!(
        leitura
            .relatorio
            .avisos
            .iter()
            .any(|a| a.contains("memória estimada"))
    );
}
