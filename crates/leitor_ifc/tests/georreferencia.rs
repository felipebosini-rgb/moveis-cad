//! Coordenadas grandes (revisão do PR 85, N3). A biblioteca guarda as posições em `f32`. Um modelo
//! longe da origem (georreferenciado) perde precisão: a 6,59 km o passo do `f32` é 0,5 mm, e a
//! 6,59e6 m do Esplanades, 0,5 m. A leitura pede a RTC do modelo à biblioteca (ela subtrai em f64
//! antes de estreitar) e guarda as posições relativas ao centro da caixa do objeto, com essa origem
//! em f64 (`MalhaLida::origem_mm`). Aqui: o sintético deslocado é do repositório; o Esplanades é
//! ignorado e precisa de `LEITOR_IFC_CORPUS` (ver `corpus_completo.rs`).

mod comum;

use comum::{opcoes, parede_com_aberturas_deslocada};
use leitor_ifc::{MalhaLida, Opcoes, ler_arquivo, ler_bytes};

/// Tolerância das caixas, em mm (a mesma da ida e volta).
const TOLERANCIA_MM: f64 = 0.1;
/// Caixa do modelo deslocado a km: 0,05 mm. Com a RTC, o erro medido é de ~0,01 mm; sem ela, o
/// controle dá 0,098 mm, que passaria na tolerância de 0,1 mm. Por isso este teste é mais apertado.
const TOLERANCIA_DESLOCADO_MM: f64 = 0.05;
/// Um vértice pode sair da caixa do objeto só por arredondamento: 1 mm.
const FOLGA_VERTICE_MM: f64 = 1.0;

/// Maior diferença, em mm, entre duas caixas (nos seis valores).
fn diferenca_de_caixas(a: &leitor_ifc::Caixa, b: &leitor_ifc::Caixa) -> f64 {
    (0..3)
        .flat_map(|i| {
            [
                (a.minimo[i] - b.minimo[i]).abs(),
                (a.maximo[i] - b.maximo[i]).abs(),
            ]
        })
        .fold(0.0, f64::max)
}

/// Quanto o pior vértice da malha sai da caixa dela (em mm; 0 se todos estão dentro).
fn maior_saida_da_caixa(malha: &MalhaLida) -> f64 {
    let c = &malha.caixa_mm;
    let mut pior: f64 = 0.0;
    for i in 0..malha.posicoes.len() / 3 {
        let p = malha.ponto_mm(i);
        for ((valor, minimo), maximo) in p.iter().zip(c.minimo).zip(c.maximo) {
            pior = pior.max(minimo - valor).max(valor - maximo);
        }
    }
    pior
}

/// Um `.ifc` com uma parede tesselada (`IFCTRIANGULATEDFACESET`) cujos vértices estão em coordenadas
/// absolutas grandes (`ox`, `oy` em mm, com fração: não são exatos em `f32` quando viram metros). É o
/// padrão de modelos de infraestrutura: a geometria carrega o ponto de origem, sem colocação própria.
/// Caixa esperada, em mm: x de `ox + 0,3` a `ox + 100000,2`; y de `oy + 0,7` a `oy + 200,9`; z de 0 a 3000.
fn tesselado_deslocado(ox: f64, oy: f64) -> Vec<u8> {
    let pontos = [
        (0.3, 0.7, 0.0),
        (100_000.2, 0.7, 0.0),
        (100_000.2, 200.9, 0.0),
        (0.3, 200.9, 3000.0),
        (0.3, 0.7, 3000.0),
        (100_000.2, 200.9, 3000.0),
    ];
    let lista: Vec<String> = pontos
        .iter()
        .map(|(x, y, z)| format!("({:.3},{:.3},{:.3})", ox + x, oy + y, z))
        .collect();
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('geo.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#100=IFCPROJECT('0xScRe4drECQ4DMSqUjd6d',$,'p',$,$,$,$,(#201),#301);\n\
#201=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.0E-5,#210,$);\n\
#202=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#201,$,.MODEL_VIEW.,$);\n\
#210=IFCAXIS2PLACEMENT3D(#900,$,$);\n\
#301=IFCUNITASSIGNMENT((#311));\n\
#311=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
#900=IFCCARTESIANPOINT((0.,0.,0.));\n\
#511=IFCLOCALPLACEMENT($,#512);\n#512=IFCAXIS2PLACEMENT3D(#900,$,$);\n\
#2000=IFCCARTESIANPOINTLIST3D(({}));\n\
#2001=IFCTRIANGULATEDFACESET(#2000,$,.F.,((1,2,3),(1,3,4),(2,6,3),(4,3,6),(1,5,4),(4,5,6)),$);\n\
#1020=IFCSHAPEREPRESENTATION(#202,'Body','Tessellation',(#2001));\n\
#1010=IFCPRODUCTDEFINITIONSHAPE($,$,(#1020));\n\
#1000=IFCWALL('1kTvXnbbzCWw8lcMd1dR4o',$,'W',$,$,#511,#1010,$,$);\n\
ENDSEC;\nEND-ISO-10303-21;\n",
        lista.join(",")
    )
    .into_bytes()
}

#[test]
fn tesselado_em_coordenadas_grandes_sai_com_a_caixa_certa_a_um_decimo_de_milimetro() {
    // Revisão do PR 85, N3: sem a RTC, a biblioteca entrega os vértices em f32 absoluto (a 6,59 km,
    // 0,5 mm de passo) e a caixa sai errada em ~0,3 mm. Com a RTC, o erro some.
    let (ox, oy) = (3_000_000.0, 6_590_000.0);
    let leitura = ler_bytes(tesselado_deslocado(ox, oy), &opcoes(true)).expect("ler");
    let malha = leitura
        .malhas
        .first()
        .expect("a parede tesselada tem malha");
    let c = &malha.caixa_mm;
    let esperada_min = [ox + 0.3, oy + 0.7, 0.0];
    let esperada_max = [ox + 100_000.2, oy + 200.9, 3000.0];
    for k in 0..3 {
        assert!(
            (c.minimo[k] - esperada_min[k]).abs() <= TOLERANCIA_MM
                && (c.maximo[k] - esperada_max[k]).abs() <= TOLERANCIA_MM,
            "eixo {k}: caixa {:?}..{:?}, esperada {:?}..{:?}",
            c.minimo,
            c.maximo,
            esperada_min,
            esperada_max
        );
    }
    let saida = maior_saida_da_caixa(malha);
    let erro_caixa = (0..3)
        .flat_map(|k| {
            [
                (c.minimo[k] - esperada_min[k]).abs(),
                (c.maximo[k] - esperada_max[k]).abs(),
            ]
        })
        .fold(0.0, f64::max);
    eprintln!(
        "tesselado a 6,59 km: maior erro da caixa {erro_caixa:.4} mm; pior saída de vértice {saida:.4} mm"
    );
    assert!(saida <= FOLGA_VERTICE_MM, "vértice sai {saida} mm da caixa");
}

fn parede(malhas: &[MalhaLida]) -> &MalhaLida {
    malhas
        .iter()
        .find(|m| m.tipo_ifc == "IFCWALL")
        .expect("a parede tem malha")
}

#[test]
fn modelo_deslocado_km_mantem_as_caixas_e_os_vertices_dentro_delas() {
    // O modelo inteiro anda 3 km em x e 6.590 m em y (mm no projeto). Sem a RTC, o `f32` da
    // biblioteca erraria a caixa em até 0,5 mm; com ela, a caixa tem de bater a 0,1 mm.
    let (ox, oy) = (3_000_000.0, 6_590_000.0);
    let esperada = [
        ox - 50_000.0,
        oy - 100.0,
        0.0,
        ox + 50_000.0,
        oy + 100.0,
        3_000.0,
    ];
    for vazios in [true, false] {
        let leitura = ler_bytes(
            parede_com_aberturas_deslocada(20, ox, oy),
            &Opcoes {
                aplicar_vazios: vazios,
                ..opcoes(true)
            },
        )
        .expect("ler o modelo deslocado");
        let malha = parede(&leitura.malhas);
        let c = &malha.caixa_mm;
        let lida = [
            c.minimo[0],
            c.minimo[1],
            c.minimo[2],
            c.maximo[0],
            c.maximo[1],
            c.maximo[2],
        ];
        for (l, e) in lida.iter().zip(esperada) {
            assert!(
                (l - e).abs() <= TOLERANCIA_DESLOCADO_MM,
                "vazios {vazios}: caixa {lida:?}, esperada {esperada:?}"
            );
        }
        let saida = maior_saida_da_caixa(malha);
        let erro_caixa = lida
            .iter()
            .zip(esperada)
            .map(|(l, e)| (l - e).abs())
            .fold(0.0, f64::max);
        eprintln!(
            "modelo deslocado (vazios {vazios}): maior erro da caixa {erro_caixa:.4} mm; pior saída de vértice {saida:.4} mm"
        );
        assert!(
            saida <= FOLGA_VERTICE_MM,
            "vazios {vazios}: vértice sai {saida} mm da caixa"
        );
    }
}

#[test]
fn caixas_com_e_sem_vazios_batem_no_modelo_deslocado() {
    let (ox, oy) = (3_000_000.0, 6_590_000.0);
    let com = ler_bytes(parede_com_aberturas_deslocada(20, ox, oy), &opcoes(true)).expect("ler");
    let sem = ler_bytes(
        parede_com_aberturas_deslocada(20, ox, oy),
        &Opcoes {
            aplicar_vazios: false,
            ..opcoes(true)
        },
    )
    .expect("ler");
    let d = diferenca_de_caixas(&parede(&com.malhas).caixa_mm, &parede(&sem.malhas).caixa_mm);
    assert!(d <= TOLERANCIA_MM, "caixa com e sem vazios difere {d} mm");
}

/// Esplanades (georreferenciado, y ≈ 6,59e9 mm), do corpus público (CC BY 4.0, não vai para o
/// repositório). Com `LEITOR_IFC_CORPUS` apontando para a pasta que o tenha. Falha se não achar
/// (um teste ignorado que passa em silêncio não prova nada).
#[test]
#[ignore = "precisa do Esplanades_AR.ifc em LEITOR_IFC_CORPUS; rodar com --release --ignored"]
fn esplanades_caixas_com_e_sem_vazios_e_vertices_dentro_da_caixa() {
    let variavel = std::env::var("LEITOR_IFC_CORPUS").expect("defina LEITOR_IFC_CORPUS");
    let caminho = std::env::split_paths(&variavel)
        .filter_map(|pasta| std::fs::read_dir(pasta).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("Esplanades") && n.ends_with(".ifc"))
        })
        .expect("Esplanades_AR.ifc não está em LEITOR_IFC_CORPUS");
    let com = ler_arquivo(&caminho, &opcoes(true)).expect("ler com vazios");
    let sem = ler_arquivo(
        &caminho,
        &Opcoes {
            aplicar_vazios: false,
            ..opcoes(true)
        },
    )
    .expect("ler sem vazios");
    let mut maior_diferenca: f64 = 0.0;
    let mut pior_saida: f64 = 0.0;
    let mut pareados = 0usize;
    for malha in &com.malhas {
        pior_saida = pior_saida.max(maior_saida_da_caixa(malha));
        if let Some(outra) = sem.malhas.iter().find(|m| m.global_id == malha.global_id) {
            pareados += 1;
            maior_diferenca =
                maior_diferenca.max(diferenca_de_caixas(&malha.caixa_mm, &outra.caixa_mm));
        }
    }
    for malha in &sem.malhas {
        pior_saida = pior_saida.max(maior_saida_da_caixa(malha));
    }
    eprintln!(
        "Esplanades: {} malhas com vazios, {} sem; pareadas {pareados}; maior diferença entre caixas {maior_diferenca:.4} mm; pior saída de vértice {pior_saida:.4} mm",
        com.malhas.len(),
        sem.malhas.len()
    );
    assert!(pareados > 0, "nenhum elemento pareado");
    assert!(
        maior_diferenca <= TOLERANCIA_MM,
        "caixas com e sem vazios diferem {maior_diferenca} mm"
    );
    assert!(
        pior_saida <= FOLGA_VERTICE_MM,
        "vértice sai {pior_saida} mm da caixa"
    );
}
