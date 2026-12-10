//! Conversão do corpus público: o pequeno (sempre roda, em `tests/dados/publico/`) e o grande
//! (`#[ignore]`, com `LEITOR_IFC_CORPUS=<pasta>`; os IFC não vão para o repositório).

mod comum;

use std::path::{Path, PathBuf};

use comum::{aplicar_e_validar, arquivos_publicos, opcoes};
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

#[test]
fn corpus_pequeno_aplicado_passa_na_validacao() {
    let mut falhas = Vec::new();
    for caminho in arquivos_publicos() {
        let c = converter(&caminho);
        if let Err(e) = aplicar_e_validar(&caminho.display().to_string(), &c) {
            falhas.push(e);
        }
    }
    assert!(falhas.is_empty(), "{falhas:#?}");
}

/// Piso de regressão por arquivo (paredes nativas / paredes lidas). O Clinic segue a meta de 80%
/// do plano. Duplex e Esplanades ficam no número medido na revisão do PR 2 (63,2% e 65,4%) menos
/// uma folga de 3 pontos; quem não chega à meta tem o motivo em docs/leitor-ifc-conversao.md.
const PISO_DUPLEX: f64 = 0.60;
const PISO_CLINIC: f64 = 0.80;
const PISO_ESPLANADES: f64 = 0.62;

/// Medição do corpus grande: roda só com `LEITOR_IFC_CORPUS=<pasta com os .ifc>`. Imprime uma
/// tabela por arquivo (lidas, nativas, referência por motivo, aberturas, cômodos, pisos, forros,
/// avisos, tempo) e afirma: (1) aplicar + validar em todos, (2) o invariante do relatório,
/// (3) o piso de paredes nativas de cada arquivo.
#[test]
#[ignore = "corpus grande: rodar com LEITOR_IFC_CORPUS=/mnt/project-files/leitor-ifc/corpus-publico/"]
fn corpus_grande_mede_e_confere_a_meta() {
    let Some(pasta) = std::env::var_os("LEITOR_IFC_CORPUS") else {
        eprintln!("LEITOR_IFC_CORPUS não definido: nada a medir");
        return;
    };
    let pasta = PathBuf::from(pasta);
    let arquivos = [
        ("Duplex_A.ifc", PISO_DUPLEX),
        ("Clinic_Architectural.ifc", PISO_CLINIC),
        ("Esplanades_AR.ifc", PISO_ESPLANADES),
    ];
    let mut falhas: Vec<String> = Vec::new();
    println!(
        "| arquivo | lidas | nativas | % | piso | referência | aberturas | cômodos | pisos | forros | avisos | tempo |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    for (nome_arquivo, piso) in arquivos {
        let caminho = pasta.join(nome_arquivo);
        if !caminho.exists() {
            falhas.push(format!("{nome_arquivo}: não encontrado"));
            continue;
        }
        let c = converter(&caminho);
        conferir_invariante(&caminho, &c);
        if let Err(e) = aplicar_e_validar(nome_arquivo, &c) {
            falhas.push(e);
        }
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
        let mut avisos = std::collections::BTreeMap::<&str, usize>::new();
        for a in &c.avisos {
            *avisos.entry(a.codigo).or_default() += 1;
        }
        let proporcao = if lidas > 0 {
            nativas as f64 / lidas as f64
        } else {
            0.0
        };
        println!(
            "| {nome_arquivo} | {lidas} | {nativas} | {:.1} | {:.0} | {referencia} {motivos:?} | {} | {} | {} | {} | {avisos:?} | {:?} |",
            proporcao * 100.0,
            piso * 100.0,
            c.aberturas.len(),
            c.comodos.len(),
            c.pisos.len(),
            c.forros.len(),
            c.relatorio.tempo
        );
        if lidas == 0 || proporcao < piso {
            falhas.push(format!(
                "{nome_arquivo}: {nativas} de {lidas} paredes nativas ({:.1}%), piso {:.0}%",
                proporcao * 100.0,
                piso * 100.0
            ));
        }
    }
    // A tabela sai inteira antes da falha, para o relatório mostrar todos os arquivos.
    assert!(falhas.is_empty(), "{falhas:#?}");
}

/// Medição da opção `aceitar_pontas_em_angulo` (trapézio e paralelogramo): roda os três arquivos
/// com a opção desligada e imprime as paredes nativas, para comparar com a tabela principal. Não
/// afirma meta: é só a medida que vai para docs/leitor-ifc-conversao.md.
#[test]
#[ignore = "corpus grande: rodar com LEITOR_IFC_CORPUS=/mnt/project-files/leitor-ifc/corpus-publico/"]
fn corpus_grande_sem_pontas_em_angulo_mede_a_opcao() {
    let Some(pasta) = std::env::var_os("LEITOR_IFC_CORPUS") else {
        eprintln!("LEITOR_IFC_CORPUS não definido: nada a medir");
        return;
    };
    let pasta = PathBuf::from(pasta);
    let sem_opcao = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        aceitar_pontas_em_angulo: false,
        ..OpcoesConversao::default()
    };
    for nome_arquivo in [
        "Duplex_A.ifc",
        "Clinic_Architectural.ifc",
        "Esplanades_AR.ifc",
    ] {
        let caminho = pasta.join(nome_arquivo);
        let c = converter_arquivo(&caminho, &opcoes(false), &sem_opcao)
            .unwrap_or_else(|e| panic!("{nome_arquivo}: {e:?}"));
        conferir_invariante(&caminho, &c);
        let parede = c
            .relatorio
            .contagens
            .get("IFCWALL")
            .cloned()
            .unwrap_or_default();
        let std_ = c
            .relatorio
            .contagens
            .get("IFCWALLSTANDARDCASE")
            .cloned()
            .unwrap_or_default();
        println!(
            "sem aceitar_pontas_em_angulo | {nome_arquivo}: nativas {} de {}",
            parede.nativos + std_.nativos,
            parede.lidos + std_.lidos
        );
    }
}
