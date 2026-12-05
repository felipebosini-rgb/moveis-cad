//! Ida e volta de todos os DXF de referência (gravados pelo AutoCAD 2020): ler, gravar, ler de
//! novo e comparar o que o documento tem; e o ponto fixo: gravar o que foi relido dá os mesmos
//! bytes. Etapa 1 do CAD 2D (sem equivalente no Pascal, que conferia arquivo por arquivo).

mod comum;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use cad2d::documento::{Documento2D, Entidade2D, Forma2D};
use cad2d::{gravar_dxf, ler_dxf};
use comum::*;

fn arquivos() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(pasta())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".dxf"))
        .collect();
    v.sort();
    v
}

fn contagem(lista: &[Entidade2D]) -> String {
    let mut por_tipo: BTreeMap<&str, usize> = BTreeMap::new();
    for e in lista {
        *por_tipo.entry(e.nome_dxf()).or_default() += 1;
    }
    por_tipo
        .iter()
        .map(|(t, n)| format!("{t}={n}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// O que o documento tem, em texto: listas, contagens por tipo e as guardadas. Dois documentos
/// com a mesma assinatura têm o mesmo conteúdo para efeito da ida e volta (os `Id` mudam a cada
/// leitura e por isso ficam de fora).
fn assinatura(d: &Documento2D) -> String {
    let mut s = String::new();
    let nomes = |v: Vec<&str>| v.join("|");
    writeln!(s, "unidade={} ltscale={}", d.unidade, d.escala_tipos_linha).unwrap();
    writeln!(
        s,
        "camadas={}",
        nomes(d.camadas.iter().map(|c| c.nome.as_str()).collect())
    )
    .unwrap();
    writeln!(
        s,
        "tipos={}",
        nomes(d.tipos_linha.iter().map(|c| c.nome.as_str()).collect())
    )
    .unwrap();
    writeln!(
        s,
        "estilos={}",
        nomes(d.estilos_texto.iter().map(|c| c.nome.as_str()).collect())
    )
    .unwrap();
    for e in &d.estilos_cota {
        writeln!(s, "estilo_cota {} {}", e.nome, e.variaveis.len()).unwrap();
    }
    writeln!(s, "modelo {}", contagem(&d.modelo)).unwrap();
    for b in &d.blocos {
        writeln!(
            s,
            "bloco {} anonimo={} {}",
            b.nome,
            b.anonimo,
            contagem(&b.entidades)
        )
        .unwrap();
    }
    for f in &d.folhas {
        writeln!(s, "folha {} {}", f.nome, contagem(&f.entidades)).unwrap();
    }
    writeln!(
        s,
        "folha_ativa={:?} associacao={}",
        d.folha_ativa, d.tem_associacao
    )
    .unwrap();
    for lista in d.listas() {
        for e in lista {
            if let Forma2D::Cota(c) = &e.forma {
                writeln!(
                    s,
                    "cota {:?} {} {} ligada={} ajustes={}",
                    c.tipo,
                    c.estilo,
                    c.nome_bloco,
                    c.ligada(),
                    c.ajustes.len()
                )
                .unwrap();
            }
            if let Forma2D::Guardada { tipo, .. } = &e.forma {
                writeln!(s, "guardada {tipo}").unwrap();
            }
        }
    }
    s
}

type Gravador = fn(&Documento2D) -> Result<cad2d::Gravacao, cad2d::ErroDxf>;

fn conferir_arquivo(nome: &str, gravador: Gravador) {
    let l1 = ler(nome);
    let g1 = gravador(&l1.documento).unwrap_or_else(|e| panic!("{nome}: gravar: {e}"));
    let l2 = ler_dxf(&g1.bytes).unwrap_or_else(|e| panic!("{nome}: reler: {e}"));
    assert_eq!(l2.documento.versao_lida, "AC1015", "{nome}");
    let (a, b) = (assinatura(&l1.documento), assinatura(&l2.documento));
    assert!(
        a == b,
        "{nome}: o documento mudou na ida e volta\n--- lido\n{a}\n--- relido\n{b}"
    );
    let g2 = gravador(&l2.documento).unwrap_or_else(|e| panic!("{nome}: gravar de novo: {e}"));
    assert!(
        g1.bytes == g2.bytes,
        "{nome}: a gravação não é um ponto fixo"
    );
    // Os limites e a vista inicial saem do desenho; a relida tem os mesmos.
    assert_eq!(
        cad2d::documento::limites(&l1.documento).is_some(),
        cad2d::documento::limites(&l2.documento).is_some(),
        "{nome}: limites"
    );
    // O que o gravador escreve o leitor entende sem reclamar.
    assert!(
        l2.avisos.is_empty(),
        "{nome}: avisos ao reler o gravado: {:?}",
        l2.avisos
    );
}

/// Roda `conferir` em cada arquivo da pasta, repartidos entre as threads para o tempo ficar perto
/// do maior (o cad8, 2,8 MB).
fn em_todos_os_arquivos(conferir: impl Fn(&str) + Sync) {
    let todos = arquivos();
    assert!(
        todos.len() >= 47,
        "faltam arquivos de referência: {}",
        todos.len()
    );
    let fila = std::sync::Mutex::new(todos.iter().rev().cloned().collect::<Vec<_>>());
    // Os maiores primeiro: o cad8 sai da fila antes dos pequenos.
    {
        let mut f = fila.lock().unwrap();
        f.sort_by_key(|n| std::fs::metadata(pasta().join(n)).unwrap().len());
    }
    std::thread::scope(|s| {
        let trabalhadores = std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .min(8);
        let mut juntas = Vec::new();
        for _ in 0..trabalhadores {
            juntas.push(s.spawn(|| {
                loop {
                    let Some(nome) = fila.lock().unwrap().pop() else {
                        break;
                    };
                    conferir(&nome);
                }
            }));
        }
        for j in juntas {
            if let Err(e) = j.join() {
                std::panic::resume_unwind(e);
            }
        }
    });
}

// Etapa 1: lê, grava, relê e confere o conteúdo e o ponto fixo, para cada arquivo da pasta.
#[test]
fn ida_e_volta_de_todos_os_dxf() {
    em_todos_os_arquivos(|nome| conferir_arquivo(nome, gravar_dxf));
}

// Etapa 2: com os ganchos reais das cotas a ida e volta dos 47 arquivos continua igual, e os
// bytes são os mesmos dos ganchos padrão (nenhuma cota lida do AutoCAD é refeita sem ser
// marcada: o desenho do AutoCAD vale).
#[test]
fn ida_e_volta_de_todos_os_dxf_com_os_ganchos_das_cotas() {
    em_todos_os_arquivos(|nome| {
        conferir_arquivo(nome, cad2d::cotas::gravar_dxf_com_cotas);
        let l = ler(nome);
        let padrao = gravar_dxf(&l.documento).unwrap_or_else(|e| panic!("{nome}: gravar: {e}"));
        let cotas = cad2d::cotas::gravar_dxf_com_cotas(&l.documento)
            .unwrap_or_else(|e| panic!("{nome}: gravar com os ganchos das cotas: {e}"));
        assert!(
            padrao.bytes == cotas.bytes,
            "{nome}: os bytes com os ganchos das cotas mudaram"
        );
        assert_eq!(padrao.avisos, cotas.avisos, "{nome}: avisos");
    });
}
