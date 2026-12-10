//! Reconhecimento de formato e casos de arquivo inteiro: STEP com BOM e espaços, IFC5 (JSON),
//! texto qualquer, vazio, sem seção de dados, `.ifczip` bom e `.ifczip` com problemas.

mod comum;

use comum::{ifc_minimo, opcoes, zip_com};
use leitor_ifc::{Erro, Esquema, Opcoes, ler_bytes};

#[test]
fn step_com_bom_e_espacos_no_comeco_abre() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"\r\n  ");
    bytes.extend_from_slice(&ifc_minimo());
    let leitura = ler_bytes(bytes, &opcoes(false)).expect("abrir");
    assert_eq!(leitura.relatorio.esquema, Esquema::Ifc4);
    assert_eq!(leitura.relatorio.entidades_total, 2);
    assert_eq!(leitura.relatorio.aplicativo, None);
    assert_eq!(leitura.relatorio.origem.as_deref(), Some("Teste"));
}

#[test]
fn ifc5_em_json_e_recusado_com_mensagem_clara() {
    let erro = ler_bytes(
        b"{\"header\": {\"ifcxVersion\": \"IFCX_ALPHA\"}}".to_vec(),
        &opcoes(false),
    )
    .unwrap_err();
    assert!(matches!(erro, Erro::FormatoNaoSuportado { .. }), "{erro:?}");
    assert!(erro.to_string().contains("IFC5 (JSON)"), "{erro}");
    assert!(erro.to_string().contains("ainda não suportado"), "{erro}");
}

#[test]
fn texto_qualquer_vazio_e_html_nao_sao_ifc() {
    for bytes in [
        b"".as_slice(),
        b"oi, tudo bem?",
        b"<html></html>",
        b"PK\x03\x04 truncado",
    ] {
        let erro = ler_bytes(bytes.to_vec(), &opcoes(false)).unwrap_err();
        assert!(
            matches!(erro, Erro::NaoEIfc | Erro::ZipInvalido { .. }),
            "{erro:?}"
        );
    }
}

#[test]
fn step_sem_secao_de_dados_e_corrompido() {
    let sem_data =
        b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nEND-ISO-10303-21;\n".to_vec();
    let erro = ler_bytes(sem_data, &opcoes(false)).unwrap_err();
    assert!(matches!(erro, Erro::Corrompido { .. }), "{erro:?}");
}

#[test]
fn step_sem_entidades_e_corrompido() {
    let vazio = b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n".to_vec();
    let erro = ler_bytes(vazio, &opcoes(false)).unwrap_err();
    assert!(matches!(erro, Erro::Corrompido { .. }), "{erro:?}");
}

#[test]
fn ifczip_com_um_ifc_abre_mesmo_com_outras_entradas() {
    let ifc = ifc_minimo();
    let zip = zip_com(&[
        ("LEIAME.txt", b"nao sou ifc"),
        ("pasta/modelo.ifc", &ifc),
        ("imagens/", b""),
    ]);
    let leitura = ler_bytes(zip, &opcoes(false)).expect("abrir o zip");
    let resumo = leitura.relatorio.zip.expect("resumo do zip");
    assert_eq!(resumo.entradas, 3);
    assert_eq!(resumo.tamanho_descompactado, ifc.len() as u64);
    assert_eq!(leitura.texto.as_slice(), ifc.as_slice());
}

#[test]
fn ifczip_sem_ifc_varios_ifc_e_vazio_sao_recusados() {
    let ifc = ifc_minimo();
    let sem = zip_com(&[("leiame.txt", b"oi")]);
    assert_eq!(ler_bytes(sem, &opcoes(false)).unwrap_err(), Erro::ZipSemIfc);
    let dois = zip_com(&[("a.ifc", &ifc), ("b.IFC", &ifc)]);
    assert_eq!(
        ler_bytes(dois, &opcoes(false)).unwrap_err(),
        Erro::ZipVariosIfc { quantidade: 2 }
    );
    let vazio = zip_com(&[]);
    assert_eq!(
        ler_bytes(vazio, &opcoes(false)).unwrap_err(),
        Erro::ZipSemIfc
    );
}

#[test]
fn nomes_com_caminho_viram_so_o_nome_e_nunca_vao_a_disco() {
    let ifc = ifc_minimo();
    for nome in ["../../x.ifc", "/abs/x.ifc", "..\\..\\x.ifc", "a/../b/x.ifc"] {
        let zip = zip_com(&[(nome, &ifc)]);
        let leitura = ler_bytes(zip, &opcoes(false)).unwrap_or_else(|e| panic!("{nome}: {e}"));
        assert_eq!(leitura.relatorio.entidades_total, 2, "{nome}");
    }
    // Nenhum arquivo foi criado fora da memória: a pasta de trabalho não ganhou nada.
    assert!(!std::path::Path::new("x.ifc").exists());
}

#[test]
fn ifczip_truncado_e_recusado() {
    let ifc = ifc_minimo();
    let zip = zip_com(&[("m.ifc", &ifc)]);
    let cortado = zip[..zip.len() / 2].to_vec();
    let erro = ler_bytes(cortado, &opcoes(false)).unwrap_err();
    assert!(matches!(erro, Erro::ZipInvalido { .. }), "{erro:?}");
}

#[test]
fn ifczip_com_tamanho_declarado_acima_do_limite_e_recusado_sem_descompactar() {
    let ifc = ifc_minimo();
    let zip = zip_com(&[("m.ifc", &ifc)]);
    let opcoes = Opcoes {
        tamanho_maximo_descompactado: 10,
        ..opcoes(false)
    };
    let erro = ler_bytes(zip, &opcoes).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::LimiteExcedido {
                qual: leitor_ifc::Limite::TamanhoDescompactado,
                ..
            }
        ),
        "{erro:?}"
    );
}

/// Um `.ifc` mínimo com a separação de linhas dada entre o cabeçalho e a seção de dados
/// (`ENDSEC; DATA;` numa linha só, ou arquivo só com CR).
fn ifc_com_quebras(quebra: &str, esquema: &str) -> Vec<u8> {
    let texto = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('x.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('{esquema}'));\nENDSEC;{quebra}DATA;\n#1=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Projeto',$,$,$,$,$,$);\n#2=IFCWALL('1uvZtXNMH1pOIkI7U4_LGR',$,'Parede',$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n"
    );
    texto.into_bytes()
}

#[test]
fn secao_de_dados_em_linha_unica_ou_so_com_cr_abre() {
    // Revisão do PR 85 (I3): `ENDSEC; DATA;` na mesma linha e arquivo só com CR eram recusados.
    for quebra in ["\n", " ", "\r", "\r\n"] {
        let leitura = ler_bytes(ifc_com_quebras(quebra, "IFC4"), &opcoes(false))
            .unwrap_or_else(|e| panic!("separador {quebra:?}: {e:?}"));
        assert_eq!(leitura.relatorio.entidades_total, 2, "separador {quebra:?}");
    }
    let so_cr: Vec<u8> = ifc_com_quebras("\r", "IFC4")
        .into_iter()
        .map(|b| if b == b'\n' { b'\r' } else { b })
        .collect();
    assert_eq!(
        ler_bytes(so_cr, &opcoes(false))
            .expect("arquivo só com CR")
            .relatorio
            .entidades_total,
        2
    );
}

#[test]
fn esquema_fora_dos_tres_conhecidos_avisa_e_nao_finge_geometria() {
    // Revisão do PR 85 (I4): IFC2X2 dava `Ok` vazio, sem aviso nenhum.
    let leitura = ler_bytes(ifc_com_quebras("\n", "IFC2X2_FINAL"), &opcoes(true))
        .expect("o arquivo lê; o aviso diz o que não foi feito");
    assert!(matches!(leitura.relatorio.esquema, Esquema::Outro(_)));
    assert_eq!(leitura.relatorio.elementos_construcao, 0);
    assert!(leitura.malhas.is_empty());
    assert!(
        leitura
            .relatorio
            .avisos
            .iter()
            .any(|a| a.contains("IFC2X2_FINAL") && a.contains("geometria")),
        "{:?}",
        leitura.relatorio.avisos
    );
}

#[test]
fn ifczip_do_macos_nao_conta_como_ifc() {
    // Revisão do PR 85 (M12): `__MACOSX/._modelo.ifc` (metadado do Finder) não pode fazer o zip
    // parecer ter dois `.ifc`.
    let ifc = ifc_minimo();
    let zip = zip_com(&[
        ("modelo.ifc", &ifc),
        ("__MACOSX/._modelo.ifc", b"metadado do finder"),
        ("pasta/._outro.ifc", b"metadado do finder"),
    ]);
    let leitura = ler_bytes(zip, &opcoes(false)).expect("um .ifc de verdade");
    assert_eq!(leitura.relatorio.zip.map(|z| z.entradas), Some(3));
}
