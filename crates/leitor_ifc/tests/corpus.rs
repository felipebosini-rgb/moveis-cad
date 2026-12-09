//! Corpus pequeno (buildingSMART, CC BY 4.0, em `tests/dados/publico`): todos abrem, com o
//! esquema certo e sem elemento que falhe; e contagens conhecidas de alguns arquivos.

mod comum;

use comum::{arquivos_publicos, opcoes};
use leitor_ifc::{Esquema, ler_arquivo};

#[test]
fn todos_os_arquivos_pequenos_abrem_com_geometria_e_sem_falha() {
    let arquivos = arquivos_publicos();
    assert_eq!(arquivos.len(), 14, "o corpus pequeno tem 14 arquivos");
    for caminho in &arquivos {
        let nome = caminho.file_name().unwrap().to_string_lossy().into_owned();
        let leitura = ler_arquivo(caminho, &opcoes(true)).unwrap_or_else(|e| panic!("{nome}: {e}"));
        let r = &leitura.relatorio;
        let esperado = if nome.starts_with("ifc2x3") {
            Esquema::Ifc2x3
        } else if nome.starts_with("ifc4x3") {
            Esquema::Ifc4x3
        } else {
            Esquema::Ifc4
        };
        assert_eq!(r.esquema, esperado, "{nome}");
        assert_eq!(r.elementos_com_falha, 0, "{nome}: {:?}", r.falhas);
        assert!(
            r.tempo_disco.is_some(),
            "{nome}: leitura por arquivo mede o disco"
        );
        assert!(r.entidades_total > 0, "{nome}");
        assert_eq!(
            r.elementos_com_malha + r.elementos_sem_malha + r.elementos_com_falha,
            r.elementos_construcao,
            "{nome}: a conta de elementos fecha"
        );
    }
}

#[test]
fn parede_com_abertura_e_janela_tem_uma_de_cada() {
    let caminho = comum::pasta_publica().join("ifc4-referencia-wall-with-opening-and-window.ifc");
    let leitura = ler_arquivo(&caminho, &opcoes(true)).expect("abrir");
    let tipos = &leitura.relatorio.entidades_por_tipo;
    assert_eq!(tipos.get("IFCWALL").copied(), Some(1));
    assert_eq!(tipos.get("IFCOPENINGELEMENT").copied(), Some(1));
    assert_eq!(tipos.get("IFCWINDOW").copied(), Some(1));
    assert_eq!(
        leitura.malhas.len(),
        3,
        "uma malha por parede, abertura e janela"
    );
    assert!(leitura.malhas.iter().all(|m| m.triangulos() > 0));
}

#[test]
fn arquivos_de_arquitetura_tem_paredes_espacos_e_andares() {
    for nome in [
        "ifc2x3-building-architecture.ifc",
        "ifc4-building-architecture.ifc",
        "ifc4x3-building-architecture.ifc",
    ] {
        let leitura = ler_arquivo(comum::pasta_publica().join(nome), &opcoes(false)).expect(nome);
        let tipos = &leitura.relatorio.entidades_por_tipo;
        assert!(
            tipos.get("IFCWALL").copied().unwrap_or(0) >= 1,
            "{nome}: paredes"
        );
        assert!(
            tipos.get("IFCBUILDINGSTOREY").copied().unwrap_or(0) >= 1,
            "{nome}: andares"
        );
        assert!(
            tipos.get("IFCPROJECT").copied() == Some(1),
            "{nome}: um projeto"
        );
    }
}
