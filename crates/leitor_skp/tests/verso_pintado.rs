//! Diagnóstico do verso pintado (etapa 2, item 3) nos dois fixtures da OpenSKP que o têm. Só roda com
//! `OPENSKP_FIXTURES=<pasta>` (sem a variável, pula). Confere o aviso de cada fixture (2.595 e 42
//! triângulos). Com `LEITOR_SKP_VERSO_SAIDA=<arquivo>`, grava uma linha por chapa (medidas e material) e
//! um resumo, para comparar antes e depois de uma mudança.

mod comum;

use std::path::Path;

use comum::opcoes_padrao;

const FIXTURES_COM_VERSO_PINTADO: [&str; 2] = [
    "coedge_orientation_regression.skp",
    "capilla_quiroz_v17.skp",
];

#[test]
fn verso_pintado_nos_fixtures() {
    let Some(pasta) = std::env::var_os("OPENSKP_FIXTURES") else {
        eprintln!("aviso: OPENSKP_FIXTURES não definida; diagnóstico do verso pulado");
        return;
    };
    let mut linhas = Vec::new();
    for nome in FIXTURES_COM_VERSO_PINTADO {
        let caminho = Path::new(&pasta).join(nome);
        let bytes = std::fs::read(&caminho).expect("fixture legível");
        let lido =
            leitor_skp::ler_como_cena(bytes, &opcoes_padrao()).expect("fixture lido como cena");
        let cena = &lido.cena;
        let mut com_material = 0usize;
        let mut chapas = 0usize;
        for (i, no) in cena.nos.iter().enumerate() {
            let Some(c) = no.candidata else { continue };
            chapas += 1;
            let material = c.material.map_or("-".to_string(), |m| m.to_string());
            if c.material.is_some() {
                com_material += 1;
            }
            linhas.push(format!(
                "{nome} no={i} {:.3} {:.3} {:.3} material={material}",
                c.comprimento_mm, c.largura_mm, c.espessura_mm
            ));
        }
        // Triângulos de frente sem pintura: material sem nome (a cena leva o nome vazio como None).
        let sem_pintura = cena
            .malhas
            .iter()
            .flat_map(|m| &m.triangulos)
            .filter(|t| t.material.is_some_and(|i| cena.materiais[i].nome.is_none()))
            .count();
        let avisos_verso: Vec<&String> =
            cena.avisos.iter().filter(|a| a.contains("verso")).collect();
        // Os números da revisão da etapa 1 (achado I4): 2.595 e 42 triângulos de verso pintado com frente sem pintura.
        let esperado = match nome {
            "coedge_orientation_regression.skp" => "2595 triângulo(s)",
            _ => "42 triângulo(s)",
        };
        assert!(
            avisos_verso.iter().any(|a| a.starts_with(esperado)),
            "{nome}: esperava o aviso com {esperado}, veio {avisos_verso:?}"
        );
        linhas.push(format!(
            "{nome} resumo: chapas={chapas} chapas_com_material={com_material} \
             triangulos_frente_sem_pintura={sem_pintura} avisos_verso={avisos_verso:?}"
        ));
    }
    let texto = linhas.join("\n");
    if let Some(destino) = std::env::var_os("LEITOR_SKP_VERSO_SAIDA") {
        std::fs::write(destino, format!("{texto}\n")).expect("grava a saída do diagnóstico");
    }
    eprintln!("{texto}");
}
