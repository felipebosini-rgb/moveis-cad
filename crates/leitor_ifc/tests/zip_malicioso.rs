//! `.ifczip` malicioso: zip bomba (razão alta), tamanho declarado mentiroso, muitas entradas.
//! Os zips são montados aqui pelo crate `zip` (nada de arquivo de fora).

mod comum;

use comum::{ifc_minimo, opcoes, zip_com};
use leitor_ifc::{Erro, Opcoes, ler_bytes};

#[test]
fn zip_bomba_com_a_razao_configurada_e_recusada() {
    // 1 MB de zeros compacta por volta de 1000:1; com a razão máxima de 10:1 já é zip bomba.
    let conteudo = vec![0u8; 1024 * 1024];
    let zip = zip_com(&[("m.ifc", &conteudo)]);
    let opcoes = Opcoes {
        razao_compressao_maxima: 10,
        ..opcoes(false)
    };
    let erro = ler_bytes(zip, &opcoes).unwrap_err();
    assert!(
        matches!(erro, Erro::ZipBomba { limite: 10, .. }),
        "{erro:?}"
    );
}

#[test]
fn zip_bomba_com_a_razao_padrao_de_mil_para_um_e_recusada() {
    // 40 MB de zeros: deflate passa de 1000:1, então a razão padrão recusa.
    let conteudo = vec![0u8; 40 * 1024 * 1024];
    let zip = zip_com(&[("m.ifc", &conteudo)]);
    let erro = ler_bytes(zip, &opcoes(false)).unwrap_err();
    match erro {
        Erro::ZipBomba { razao, limite } => {
            assert_eq!(limite, 1000);
            assert!(razao > 1000, "razão {razao}");
        }
        outro => panic!("esperava zip bomba, veio {outro:?}"),
    }
}

#[test]
fn tamanho_declarado_menor_que_o_real_e_recusado_pelo_proprio_zip() {
    // Uma entrada de 1000 bytes cujo diretório central diz 10 bytes. A biblioteca de zip recusa
    // na leitura ("larger than its declared uncompressed size"): o nosso laço por bloco (com o
    // teste direto em `ifczip.rs`) é a segunda linha, e não é o que pega este caso.
    let conteudo = vec![b'a'; 1000];
    let mut zip = zip_com(&[("m.ifc", &conteudo)]);
    // Diretório central: assinatura PK\x01\x02; o tamanho descompactado fica no deslocamento 24.
    let central = zip
        .windows(4)
        .rposition(|w| w == b"PK\x01\x02")
        .expect("diretório central");
    zip[central + 24..central + 28].copy_from_slice(&10u32.to_le_bytes());
    let erro = ler_bytes(zip, &opcoes(false)).unwrap_err();
    match erro {
        Erro::ZipInvalido { detalhe } => assert!(detalhe.contains("declared"), "{detalhe}"),
        outro => panic!("esperava ZipInvalido do zip, veio {outro:?}"),
    }
}

#[test]
fn compactado_mentiroso_nao_esconde_a_zip_bomba() {
    // 50 MB de espaços (razão real de cerca de 1000:1 num zip de 48 KB) com o tamanho compactado
    // do cabeçalho trocado por 0x0FFFFFFF: com o denominador declarado, a razão daria 0; o
    // denominador é o tamanho real do arquivo, então a bomba é recusada (revisão do PR 85, I1).
    let mut dados = b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n".to_vec();
    dados.extend(std::iter::repeat_n(b' ', 50_000_000));
    dados.extend_from_slice(b"ENDSEC;\nEND-ISO-10303-21;\n");
    let mut zip = zip_com(&[("m.ifc", &dados)]);
    let central = zip
        .windows(4)
        .rposition(|w| w == b"PK\x01\x02")
        .expect("diretório central");
    zip[central + 20..central + 24].copy_from_slice(&0x0FFF_FFFFu32.to_le_bytes());
    let erro = ler_bytes(zip, &opcoes(false)).unwrap_err();
    assert!(
        matches!(erro, Erro::ZipBomba { limite: 1000, .. }),
        "{erro:?}"
    );
}

#[test]
fn zip_com_muitas_entradas_e_recusado() {
    let ifc = ifc_minimo();
    let mut entradas: Vec<(String, Vec<u8>)> = (0..4100)
        .map(|i| (format!("arquivo{i}.txt"), b"x".to_vec()))
        .collect();
    entradas.push(("modelo.ifc".into(), ifc));
    let refs: Vec<(&str, &[u8])> = entradas
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    let erro = ler_bytes(zip_com(&refs), &opcoes(false)).unwrap_err();
    assert!(matches!(erro, Erro::ZipInvalido { .. }), "{erro:?}");
}
