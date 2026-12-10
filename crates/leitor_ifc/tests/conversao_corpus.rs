//! Conversão do corpus público: o pequeno (sempre roda, em `tests/dados/publico/`) e o grande
//! (`#[ignore]`, com `LEITOR_IFC_CORPUS=<pasta>`; os IFC não vão para o repositório).

mod comum;

use std::path::{Path, PathBuf};

use comum::{arquivos_publicos, opcoes};
use leitor_ifc::{Conversao, OpcoesConversao, converter_arquivo};

fn opcoes_conversao() -> OpcoesConversao {
    OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    }
}

fn converter(caminho: &Path) -> Conversao {
    converter_arquivo(caminho, &opcoes(false), &opcoes_conversao())
        .unwrap_or_else(|e| panic!("{}: {e:?}", caminho.display()))
}

/// Invariante do relatório: para cada tipo IFC lido, `lidos = nativos + referência + ignorados`.
fn conferir_invariante(caminho: &Path, c: &Conversao) {
    for (tipo, n) in &c.relatorio.contagens {
        assert_eq!(
            n.lidos,
            n.nativos + n.para_referencia + n.ignorados,
            "{}: {tipo} não fecha: {n:?}",
            caminho.display()
        );
    }
    let referencia: usize = c
        .relatorio
        .contagens
        .values()
        .map(|n| n.para_referencia)
        .sum();
    assert_eq!(
        referencia,
        c.pendentes_de_referencia.len(),
        "{}: pendentes e contagem de referência divergem",
        caminho.display()
    );
}

#[test]
fn todos_os_arquivos_pequenos_convertem_e_fecham_o_relatorio() {
    let arquivos = arquivos_publicos();
    assert!(arquivos.len() >= 14, "corpus pequeno incompleto");
    for caminho in &arquivos {
        let c = converter(caminho);
        conferir_invariante(caminho, &c);
    }
}

#[test]
fn parede_com_abertura_e_janela_vira_uma_parede_e_uma_janela() {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados/publico/ifc4-referencia-wall-with-opening-and-window.ifc");
    let c = converter(&caminho);
    conferir_invariante(&caminho, &c);
    assert_eq!(c.paredes.len(), 1, "uma parede");
    assert_eq!(c.aberturas.len(), 1, "uma janela");
    assert_eq!(c.aberturas[0].1.tipo, modelo::TipoAbertura::Janela);
    assert_eq!(c.aberturas[0].1.parede, c.paredes[0].0);
}

#[test]
fn arquivos_de_arquitetura_nas_tres_versoes_dao_resultados_coerentes() {
    // As três versões têm 4 paredes, mas nenhuma vira nativa: as paredes usam malha
    // (IFCFACETEDBREP ou IFCTRIANGULATEDFACESET) ou mais de um item de corpo, que a etapa 1 não
    // converte. Elas vão para referência com o motivo (malhas são do PR 3). Espaços e nível
    // convertem nas três.
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/dados/publico");
    for n in [
        "ifc2x3-building-architecture.ifc",
        "ifc4-building-architecture.ifc",
        "ifc4x3-building-architecture.ifc",
    ] {
        let caminho = pasta.join(n);
        let c = converter(&caminho);
        conferir_invariante(&caminho, &c);
        let walls = c
            .relatorio
            .contagens
            .get("IFCWALL")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            (walls.lidos, walls.nativos, walls.para_referencia),
            (4, 0, 4),
            "{n}: paredes"
        );
        assert_eq!(c.comodos.len(), 2, "{n}: cômodos");
        assert_eq!(c.niveis.len(), 1, "{n}: níveis");
        assert!(c.paredes.is_empty() && c.aberturas.is_empty(), "{n}");
    }
}

/// Medição do corpus grande: roda só com `LEITOR_IFC_CORPUS=<pasta com os .ifc>`. Imprime uma
/// tabela por arquivo (lidos, nativos, referência por motivo, aberturas, cômodos, pisos, forros,
/// tempo) e confere a meta: pelo menos 80% das paredes retas viram nativas.
#[test]
#[ignore = "corpus grande: rodar com LEITOR_IFC_CORPUS=/mnt/project-files/leitor-ifc/corpus-publico/"]
fn corpus_grande_mede_e_confere_a_meta() {
    let Some(pasta) = std::env::var_os("LEITOR_IFC_CORPUS") else {
        eprintln!("LEITOR_IFC_CORPUS não definido: nada a medir");
        return;
    };
    let pasta = PathBuf::from(pasta);
    let arquivos = [
        "Duplex_A.ifc",
        "Clinic_Architectural.ifc",
        "Esplanades_AR.ifc",
    ];
    let mut fora_da_meta: Vec<String> = Vec::new();
    println!(
        "| arquivo | lidas | nativas | referência | aberturas | cômodos | pisos | forros | tempo |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    for nome_arquivo in arquivos {
        let caminho = pasta.join(nome_arquivo);
        if !caminho.exists() {
            eprintln!("{} não encontrado", caminho.display());
            continue;
        }
        let c = converter(&caminho);
        conferir_invariante(&caminho, &c);
        let parede = c
            .relatorio
            .contagens
            .get("IFCWALL")
            .cloned()
            .unwrap_or_default();
        let parede_std = c
            .relatorio
            .contagens
            .get("IFCWALLSTANDARDCASE")
            .cloned()
            .unwrap_or_default();
        let lidas = parede.lidos + parede_std.lidos;
        let nativas = parede.nativos + parede_std.nativos;
        let referencia = parede.para_referencia + parede_std.para_referencia;
        let motivos = c
            .pendentes_de_referencia
            .iter()
            .filter(|p| p.tipo_ifc.starts_with("IFCWALL"))
            .fold(
                std::collections::BTreeMap::<String, usize>::new(),
                |mut m, p| {
                    *m.entry(format!("{:?}", p.motivo)).or_default() += 1;
                    m
                },
            );
        println!(
            "| {} | {} | {} | {} {:?} | {} | {} | {} | {} | {:?} |",
            nome_arquivo,
            lidas,
            nativas,
            referencia,
            motivos,
            c.aberturas.len(),
            c.comodos.len(),
            c.pisos.len(),
            c.forros.len(),
            c.relatorio.tempo
        );
        if lidas > 0 {
            let proporcao = nativas as f64 / lidas as f64;
            println!(
                "{nome_arquivo}: {:.1}% das paredes nativas",
                proporcao * 100.0
            );
            if proporcao < 0.8 {
                fora_da_meta.push(format!(
                    "{nome_arquivo}: {nativas} de {lidas} paredes nativas ({:.1}%)",
                    proporcao * 100.0
                ));
            }
        }
    }
    // A tabela sai inteira antes da falha, para o relatório mostrar todos os arquivos.
    assert!(
        fora_da_meta.is_empty(),
        "meta de 80% de paredes nativas não atingida: {fora_da_meta:?}"
    );
}
