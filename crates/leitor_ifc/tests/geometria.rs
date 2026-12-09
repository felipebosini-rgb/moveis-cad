//! Geometria: vértices que não viram ponto finito (M3), unidade de comprimento (I2) e vazios
//! (aberturas) aplicados ou não (I5). Os textos saem de `comum` ou de arquivos do corpus público.

mod comum;

use comum::{exportar_exemplo, opcoes, pasta_publica};
use leitor_ifc::{Opcoes, ler_arquivo, ler_bytes};

/// Um `.ifc` com um elemento cuja malha é a lista de triângulos dada (`IFCTRIANGULATEDFACESET`),
/// com a unidade de comprimento dada (`IFCSIUNIT` completo, ex.: milímetro ou metro).
fn ifc_com_triangulos(pontos: &str, faces: &str, unidade: &str) -> Vec<u8> {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('t.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#100=IFCPROJECT('0xScRe4drECQ4DMSqUjd6d',$,'p',$,$,$,$,(#201),#301);\n\
#201=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.0E-5,#210,$);\n\
#202=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#201,$,.MODEL_VIEW.,$);\n\
#210=IFCAXIS2PLACEMENT3D(#901,$,$);\n\
#301=IFCUNITASSIGNMENT((#311));\n\
{unidade}\n\
#511=IFCLOCALPLACEMENT($,#512);\n#512=IFCAXIS2PLACEMENT3D(#901,$,$);\n\
#901=IFCCARTESIANPOINT((0.,0.,0.));\n\
#2000=IFCCARTESIANPOINTLIST3D({pontos});\n\
#2001=IFCTRIANGULATEDFACESET(#2000,$,.F.,{faces},$);\n\
#1020=IFCSHAPEREPRESENTATION(#202,'Body','Tessellation',(#2001));\n\
#1010=IFCPRODUCTDEFINITIONSHAPE($,$,(#1020));\n\
#1000=IFCBUILDINGELEMENTPROXY('1kTvXnbbzCWw8lcMd1dR4o',$,'P',$,$,#511,#1010,$,$);\n\
ENDSEC;\nEND-ISO-10303-21;\n"
    )
    .into_bytes()
}

#[test]
fn vertice_que_nao_vira_f32_finito_some_com_seus_triangulos_e_os_outros_ficam_certos() {
    // O vértice 2 tem x = 1E39 mm: finito em f64, mas acima do máximo de f32 (3,4E38) na saída. A revisão
    // (M3) mostrou o descarte do vértice deslocando os índices dos outros. Aqui, o triângulo que
    // usa o vértice 2 some, e os dois que não usam ficam com as coordenadas certas.
    // Em metro: 9E37 m passa na admissão de REAL (até ~1E38) e, em mm na saída (×1000), não cabe
    // em f32 (3,4E38). Em milímetro isso não acontece: a biblioteca só admite reais até ~1E38.
    let pontos = "((0.,0.,0.),(9.E37,0.,0.),(1000.,0.,0.),(1000.,1000.,0.),(0.,1000.,0.))";
    let faces = "((1,3,4),(3,4,5),(2,3,4))";
    let metro = "#311=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);";
    let leitura = ler_bytes(ifc_com_triangulos(pontos, faces, metro), &opcoes(true)).expect("ler");
    assert_eq!(leitura.malhas.len(), 1, "{:?}", leitura.relatorio.falhas);
    let malha = &leitura.malhas[0];
    assert_eq!(malha.triangulos(), 2);
    assert!(malha.posicoes.iter().all(|c| c.is_finite()));
    // A biblioteca emite três vértices por triângulo (sem compartilhar): o que vale é que só
    // sobram as coordenadas dos quatro vértices válidos.
    let distintos: std::collections::BTreeSet<[i64; 3]> = malha
        .posicoes
        .chunks_exact(3)
        .map(|c| [c[0], c[1], c[2]].map(|x| f64::from(x).round() as i64))
        .collect();
    assert_eq!(distintos.len(), 4, "{distintos:?}");
    let mut triangulos: Vec<[[i64; 3]; 3]> = malha
        .indices
        .chunks_exact(3)
        .map(|t| {
            [t[0], t[1], t[2]].map(|i| {
                let k = i as usize * 3;
                [
                    f64::from(malha.posicoes[k]).round() as i64,
                    f64::from(malha.posicoes[k + 1]).round() as i64,
                    f64::from(malha.posicoes[k + 2]).round() as i64,
                ]
            })
        })
        .collect();
    for t in &mut triangulos {
        t.sort();
    }
    triangulos.sort();
    // Metro na entrada, milímetro na saída: 1000 unidades = 1.000.000 mm.
    let esperado_a = [[0, 0, 0], [1_000_000, 0, 0], [1_000_000, 1_000_000, 0]];
    let esperado_b = [
        [1_000_000, 0, 0],
        [1_000_000, 1_000_000, 0],
        [0, 1_000_000, 0],
    ];
    let mut esperados = [esperado_a, esperado_b];
    for t in &mut esperados {
        t.sort();
    }
    esperados.sort();
    assert_eq!(triangulos, esperados.to_vec());
}

#[test]
fn unidade_de_comprimento_sai_do_arquivo_e_a_escala_acompanha() {
    // Milímetro (IFCSIUNIT com prefixo) e polegada (IFCCONVERSIONBASEDUNIT, o arquivo de
    // referência de tessellation). Revisão do PR 85, I2: o filtro tinha um typo e tudo saía METRE.
    let (milimetro, _, _, _) = exportar_exemplo(0);
    let leitura = ler_bytes(milimetro, &opcoes(false)).expect("ler o exemplo");
    assert_eq!(leitura.relatorio.unidade_comprimento, "MILLIMETRE");
    assert!((leitura.relatorio.escala_metros - 0.001).abs() < 1e-12);

    let polegada =
        pasta_publica().join("ifc4-referencia-column-straight-rectangle-tessellation.ifc");
    let leitura = ler_arquivo(&polegada, &opcoes(false)).expect("ler a referência em polegadas");
    assert_eq!(leitura.relatorio.unidade_comprimento, "inch");
    assert!((leitura.relatorio.escala_metros - 0.0254).abs() < 1e-12);

    let sem_unidade = ler_bytes(comum::ifc_minimo(), &opcoes(false)).expect("ler");
    assert_eq!(sem_unidade.relatorio.unidade_comprimento, "METRE");
    assert!((sem_unidade.relatorio.escala_metros - 1.0).abs() < 1e-12);
}

#[test]
fn unidade_vem_da_atribuicao_do_projeto_e_nao_da_primeira_do_arquivo() {
    // Revisão do PR 85, M-d: o arquivo tem duas atribuições de unidades. A primeira (metro) é de
    // outro contexto; a do IFCPROJECT (UnitsInContext, nono argumento) é em milímetro. A unidade
    // do relatório e a escala da geometria têm de seguir a do projeto.
    let texto = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('u.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#100=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'p',$,$,$,$,$,#301);\n\
#300=IFCUNITASSIGNMENT((#310));\n#310=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
#301=IFCUNITASSIGNMENT((#311));\n#311=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
ENDSEC;\nEND-ISO-10303-21;\n";
    let leitura = ler_bytes(texto.as_bytes().to_vec(), &opcoes(false)).expect("ler");
    assert_eq!(leitura.relatorio.unidade_comprimento, "MILLIMETRE");
    assert!((leitura.relatorio.escala_metros - 0.001).abs() < 1e-12);
}

#[test]
fn vazios_mudam_a_malha_e_a_caixa_do_elemento_nao_muda() {
    // Com vazios (padrão), a parede do exemplo sai com as aberturas recortadas: mais triângulos.
    // A caixa externa não muda com um furo interno (ida e volta continua valendo).
    let (bytes, _, _, _) = exportar_exemplo(0);
    let com = ler_bytes(
        bytes.clone(),
        &Opcoes {
            aplicar_vazios: true,
            ..opcoes(true)
        },
    )
    .expect("com vazios");
    let sem = ler_bytes(
        bytes,
        &Opcoes {
            aplicar_vazios: false,
            ..opcoes(true)
        },
    )
    .expect("sem vazios");
    assert_ne!(
        com.relatorio.triangulos_total, sem.relatorio.triangulos_total,
        "com vazios a malha tem de mudar"
    );
    // Com vazios, as aberturas não viram malha (são contadas): a parede e os outros têm a mesma caixa.
    assert_eq!(
        com.malhas.len() + com.relatorio.aberturas_nao_geradas,
        sem.malhas.len()
    );
    assert!(com.relatorio.aberturas_nao_geradas > 0);
    assert!(com.malhas.iter().all(|m| m.tipo_ifc != "IFCOPENINGELEMENT"));
    for a in &com.malhas {
        let b = sem
            .malhas
            .iter()
            .find(|m| m.global_id == a.global_id)
            .expect("o mesmo elemento sem vazios");
        assert_eq!(a.caixa_mm, b.caixa_mm, "caixa de {}", a.global_id);
    }
}
