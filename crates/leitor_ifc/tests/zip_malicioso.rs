//! `.ifczip` malicioso: zip bomba (razão alta), tamanho declarado mentiroso, muitas entradas.
//! Os zips são montados aqui pelo crate `zip` (nada de arquivo de fora).

mod comum;

use comum::{ifc_minimo, opcoes, zip_com};
use leitor_ifc::{Erro, Limite, Opcoes, ler_bytes};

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
fn tamanho_declarado_mentiroso_nao_passa_do_limite_real() {
    // Uma entrada de 1000 bytes cuja cabeçalho central diz 10 bytes. O limite é 500: a conta
    // real (feita a cada bloco) tem de pegar, ou a leitura da entrada falha por inconsistência.
    let conteudo = vec![b'a'; 1000];
    let mut zip = zip_com(&[("m.ifc", &conteudo)]);
    // Diretório central: assinatura PK\x01\x02; o tamanho descompactado fica no deslocamento 24.
    let central = zip
        .windows(4)
        .rposition(|w| w == b"PK\x01\x02")
        .expect("diretório central");
    zip[central + 24..central + 28].copy_from_slice(&10u32.to_le_bytes());
    let opcoes = Opcoes {
        tamanho_maximo_descompactado: 500,
        ..opcoes(false)
    };
    let erro = ler_bytes(zip, &opcoes).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::LimiteExcedido {
                qual: Limite::TamanhoDescompactado,
                ..
            } | Erro::ZipInvalido { .. }
        ),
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
