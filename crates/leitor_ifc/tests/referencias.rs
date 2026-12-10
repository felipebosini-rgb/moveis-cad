//! Referências com malha (PR 3): o que não vira nativo volta como objeto de malha, com um .glb que o
//! `importador` lê e que cai no lugar certo (tolerância de 0,5 mm). Cobre a ida e volta com o nosso
//! exportador, a deduplicação dos .glb, a georreferência e a chamada do registrador por conteúdo.

mod comum;

use std::cell::Cell;
use std::fmt::Write as _;

use comum::oraculo::{Esperado, esperados};
use comum::{aplicar_e_validar, exportar_exemplo, opcoes, registrar_em_memoria};
use leitor_ifc::{Conversao, ErroAplicacao, OpcoesConversao, ReferenciaLida, converter_bytes};
use modelo::{Projeto, Recurso};

/// Tolerância da caixa, em mm (o critério do PR 3).
const TOLERANCIA_MM: f64 = 0.5;

fn opcoes_conversao() -> OpcoesConversao {
    OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    }
}

/// A caixa do .glb de uma referência, no mundo do programa (mm, Z para cima), como o `importador` a
/// lê: as posições são metros com Y para cima, e a posição do objeto entra por último. A passagem é a
/// mesma de `vista3d::matriz_de_unidade_e_eixo` para eixo Y: (x, y, z) -> (x, -z, y) em mm.
fn caixa_lida(r: &ReferenciaLida) -> ([f64; 3], [f64; 3]) {
    let cena = importador::gltf::ler_glb(&r.glb, &importador::gltf::Opcoes::default())
        .expect("o importador lê o .glb");
    assert_eq!(cena.mm_por_unidade, 1000.0, "glTF é em metros");
    assert_eq!(
        cena.eixo_para_cima,
        importador::cena::Eixo::Y,
        "glTF tem Y para cima"
    );
    let t = r.posicao.translacao;
    let mut minimo = [f64::INFINITY; 3];
    let mut maximo = [f64::NEG_INFINITY; 3];
    let mut malhas = 0;
    for no in &cena.nos {
        let Some(malha) = no.malha.and_then(|i| cena.malhas.get(i)) else {
            continue;
        };
        malhas += 1;
        assert_eq!(
            no.matriz_global, IDENTIDADE,
            "o nó do .glb não tem transformação"
        );
        for tri in &malha.triangulos {
            for p in &tri.posicoes {
                let w = [
                    p[0] * 1000.0 + t[0],
                    -p[2] * 1000.0 + t[1],
                    p[1] * 1000.0 + t[2],
                ];
                for (k, c) in w.iter().enumerate() {
                    minimo[k] = minimo[k].min(*c);
                    maximo[k] = maximo[k].max(*c);
                }
            }
        }
    }
    assert_eq!(malhas, 1, "um nó com malha por .glb");
    (minimo, maximo)
}

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Maior diferença, em mm, entre a caixa lida e a esperada (nos seis valores).
fn diferenca(lida: ([f64; 3], [f64; 3]), esperada: &Esperado) -> f64 {
    let (mn, mx) = lida;
    (0..3)
        .map(|k| {
            (mn[k] - esperada.minimo[k])
                .abs()
                .max((mx[k] - esperada.maximo[k]).abs())
        })
        .fold(0.0, f64::max)
}

/// O deslocamento aplicado pela conversão, como vetor (x, y, z) em mm.
fn deslocamento(c: &Conversao) -> [f64; 3] {
    let (dx, dy) = c.relatorio.deslocamento_mm;
    [dx, dy, c.relatorio.zero_vertical_mm]
}

/// Um IFC com um pavimento na origem dada (mm) e um cubo de `lado` mm por objeto: cada objeto é
/// `(nome, origem)` (no referencial do pavimento). Todos usam a mesma representação (um `IfcFacetedBrep`),
/// então dois objetos de mesmo nome e mesma forma têm a mesma geometria em lugares diferentes.
fn ifc_de_cubos(lado: f64, pavimento: [f64; 3], objetos: &[(&str, [f64; 3])]) -> Vec<u8> {
    let mut t = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('cubos.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
#2=IFCUNITASSIGNMENT((#1));\n\
#3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);\n\
#4=IFCAXIS2PLACEMENT3D(#5,$,$);\n\
#5=IFCCARTESIANPOINT((0.,0.,0.));\n\
#6=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#3,$,.MODEL_VIEW.,$);\n\
#8=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'p',$,$,$,$,(#3),#2);\n",
    );
    let [px, py, pz] = pavimento;
    writeln!(
        t,
        "#20=IFCCARTESIANPOINT(({px:.6}E0,{py:.6}E0,{pz:.6}E0));\n\
#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n\
#22=IFCLOCALPLACEMENT($,#21);\n\
#23=IFCBUILDINGSTOREY('{}',$,'Pavimento',$,$,#22,$,$,.ELEMENT.,0.);",
        guid(0, "2Pav")
    )
    .expect("texto");
    // Forma do cubo: 8 vértices e 6 faces.
    let cantos = [
        [0, 0, 0],
        [1, 0, 0],
        [1, 1, 0],
        [0, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [1, 1, 1],
        [0, 1, 1],
    ];
    for (i, c) in cantos.iter().enumerate() {
        writeln!(
            t,
            "#{}=IFCCARTESIANPOINT(({:.6}E0,{:.6}E0,{:.6}E0));",
            100 + i,
            c[0] as f64 * lado,
            c[1] as f64 * lado,
            c[2] as f64 * lado
        )
        .expect("texto");
    }
    let faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let mut ids_faces = Vec::new();
    for (f, face) in faces.iter().enumerate() {
        let base = 200 + 3 * f as u32;
        let lista: Vec<String> = face.iter().map(|i| format!("#{}", 100 + i)).collect();
        writeln!(t, "#{base}=IFCPOLYLOOP(({}));", lista.join(",")).expect("texto");
        writeln!(t, "#{}=IFCFACEOUTERBOUND(#{base},.T.);", base + 1).expect("texto");
        writeln!(t, "#{}=IFCFACE((#{}));", base + 2, base + 1).expect("texto");
        ids_faces.push(format!("#{}", base + 2));
    }
    writeln!(
        t,
        "#300=IFCCLOSEDSHELL(({}));\n#301=IFCFACETEDBREP(#300);\n#302=IFCSHAPEREPRESENTATION(#6,'Body','Brep',(#301));\n#303=IFCPRODUCTDEFINITIONSHAPE($,$,(#302));",
        ids_faces.join(",")
    )
    .expect("texto");
    // Os objetos: um ponto, um eixo e um placement relativo ao pavimento, e o produto.
    let mut produtos = Vec::new();
    for (i, (nome, origem)) in objetos.iter().enumerate() {
        let n = 400 + 4 * i as u32;
        writeln!(
            t,
            "#{n}=IFCCARTESIANPOINT(({:.6}E0,{:.6}E0,{:.6}E0));\n#{}=IFCAXIS2PLACEMENT3D(#{n},$,$);\n#{}=IFCLOCALPLACEMENT(#22,#{});\n#{}=IFCBUILDINGELEMENTPROXY('{}',$,'{nome}',$,$,#{},#303,$,$);",
            origem[0],
            origem[1],
            origem[2],
            n + 1,
            n + 2,
            n + 1,
            n + 3,
            guid(1 + i as u32, "2Obj"),
            n + 2,
        )
        .expect("texto");
        produtos.push(format!("#{}", n + 3));
    }
    writeln!(
        t,
        "#900=IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,({}),#23);\nENDSEC;\nEND-ISO-10303-21;",
        guid(0, "2Rel"),
        produtos.join(",")
    )
    .expect("texto");
    t.into_bytes()
}

/// Um GlobalId de 22 caracteres com o prefixo e o número `i` (o IFC aceita, o conversor também).
fn guid(i: u32, prefixo: &str) -> String {
    format!("{prefixo}{i:0>width$}", width = 22 - prefixo.len())
}

#[test]
fn chapas_e_moveis_do_exemplo_voltam_como_referencia_com_caixa_certa() {
    let (ifc, projeto, perfil, _) = exportar_exemplo(0);
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    aplicar_e_validar("perfil completo", &c).expect("o resultado aplicado passa na validação");

    let (todos, _) = esperados(&projeto, &perfil);
    let esperados_ref: Vec<&Esperado> = todos
        .iter()
        .filter(|e| matches!(e.tipo, "IFCPLATE" | "IFCFURNITURE"))
        .collect();
    assert!(!esperados_ref.is_empty(), "o exemplo tem chapas e móveis");
    assert_eq!(
        c.referencias.len(),
        esperados_ref.len(),
        "um objeto de malha por chapa e por móvel"
    );

    let mut maior = 0.0f64;
    for e in &esperados_ref {
        let r = c
            .referencias
            .iter()
            .find(|r| r.global_id == e.global_id)
            .unwrap_or_else(|| panic!("sem referência para {} ({})", e.global_id, e.tipo));
        // O Id do objeto é o UUID do GlobalId, e o GlobalId volta a ser o mesmo.
        assert_eq!(
            ifc::guid_ifc(*r.id.uuid().as_bytes()),
            e.global_id,
            "Id = GlobalId"
        );
        let d = deslocamento(&c);
        let esperada = Esperado {
            tipo: e.tipo,
            global_id: e.global_id.clone(),
            minimo: [e.minimo[0] - d[0], e.minimo[1] - d[1], e.minimo[2] - d[2]],
            maximo: [e.maximo[0] - d[0], e.maximo[1] - d[1], e.maximo[2] - d[2]],
        };
        maior = maior.max(diferenca(caixa_lida(r), &esperada));
    }
    assert!(
        maior <= TOLERANCIA_MM,
        "a caixa lida pelo importador difere {maior:.4} mm da esperada"
    );
    // Os móveis do Axiordos saem com o aviso de que são de referência.
    let moveis = esperados_ref
        .iter()
        .filter(|e| e.tipo == "IFCFURNITURE")
        .count();
    let avisos = c.avisos.iter().filter(|a| a.codigo == "IR021").count();
    assert_eq!(avisos, moveis, "um aviso IR021 por móvel do Axiordos");
    // A contagem fecha: cada tipo lido soma nativos, de referência e ignorados.
    for (tipo, n) in &c.relatorio.contagens {
        assert_eq!(
            n.lidos,
            n.nativos + n.para_referencia + n.ignorados,
            "{tipo}"
        );
    }
}

#[test]
fn cubos_iguais_em_lugares_diferentes_dao_um_glb_e_duas_posicoes() {
    let ifc = ifc_de_cubos(
        1000.0,
        [0.0, 0.0, 0.0],
        &[
            ("Cubo", [0.0, 0.0, 0.0]),
            ("Outro nome", [3000.0, 0.0, 0.0]),
        ],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    assert_eq!(c.referencias.len(), 2);
    assert_eq!(
        c.glbs_distintos(),
        1,
        "mesma forma e mesmo tipo: um .glb só, nomes à parte"
    );
    assert!(std::sync::Arc::ptr_eq(
        &c.referencias[0].glb,
        &c.referencias[1].glb
    ));
    assert_ne!(
        c.referencias[0].posicao.translacao, c.referencias[1].posicao.translacao,
        "duas posições"
    );
    let d = deslocamento(&c);
    let caixas = [
        ([0.0, 0.0, 0.0], [1000.0, 1000.0, 1000.0]),
        ([3000.0, 0.0, 0.0], [4000.0, 1000.0, 1000.0]),
    ];
    for (r, (mn, mx)) in c.referencias.iter().zip(caixas) {
        let esperada = Esperado {
            tipo: "IFCBUILDINGELEMENTPROXY",
            global_id: r.global_id.clone(),
            minimo: [mn[0] - d[0], mn[1] - d[1], mn[2] - d[2]],
            maximo: [mx[0] - d[0], mx[1] - d[1], mx[2] - d[2]],
        };
        assert!(diferenca(caixa_lida(r), &esperada) <= TOLERANCIA_MM);
    }
}

#[test]
fn elemento_georreferenciado_cai_junto_do_vizinho_com_meio_mm() {
    // Pavimento a 6,6 km da origem (6,6e6 mm): a malha guarda só a forma, e a posição vai em f64.
    let origem = 6_600_000.0;
    let ifc = ifc_de_cubos(
        1000.0,
        [origem, origem, 0.0],
        &[("A", [0.0, 0.0, 0.0]), ("B", [1000.0, 0.0, 0.0])],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    assert_eq!(c.referencias.len(), 2, "os dois cubos viram referência");
    assert_eq!(c.relatorio.origem_do_deslocamento, "IfcBuildingStorey");
    assert_eq!(
        deslocamento(&c),
        [origem, origem, 0.0],
        "o pavimento é a origem"
    );
    // No programa, sem a origem de 6,6 km: A ocupa x de 0 a 1000 e B de 1000 a 2000 (y e z iguais).
    let caixa_de = |nome: &str| {
        let r = c
            .referencias
            .iter()
            .find(|r| r.nome.starts_with(nome))
            .expect("a referência");
        caixa_lida(r)
    };
    let esperadas = [
        ("A", ([0.0, 0.0, 0.0], [1000.0, 1000.0, 1000.0])),
        ("B", ([1000.0, 0.0, 0.0], [2000.0, 1000.0, 1000.0])),
    ];
    for (nome, (mn, mx)) in esperadas {
        let (lmn, lmx) = caixa_de(nome);
        for (k, ((a, b), (c, d))) in lmn.iter().zip(mn).zip(lmx.iter().zip(mx)).enumerate() {
            assert!((a - b).abs() <= TOLERANCIA_MM, "{nome} mínimo {k}: {lmn:?}");
            assert!((c - d).abs() <= TOLERANCIA_MM, "{nome} máximo {k}: {lmx:?}");
        }
    }
    // Os vizinhos encostam: o máximo de A em x é o mínimo de B em x.
    assert!((caixa_de("A").1[0] - caixa_de("B").0[0]).abs() <= TOLERANCIA_MM);
}

#[test]
fn aplicar_chama_o_registrador_uma_vez_por_glb_distinto() {
    let ifc = ifc_de_cubos(
        1000.0,
        [0.0, 0.0, 0.0],
        &[
            ("Cubo", [0.0, 0.0, 0.0]),
            ("Cubo", [3000.0, 0.0, 0.0]),
            ("Caixa", [6000.0, 0.0, 0.0]),
        ],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    assert_eq!(c.referencias.len(), 3);
    assert_eq!(
        c.glbs_distintos(),
        1,
        "a mesma forma e o mesmo tipo: um .glb para as três"
    );
    let chamadas = Cell::new(0usize);
    let mut projeto = Projeto::novo("teste");
    let resumo = projeto
        .transacao("importar IFC", |tx| {
            c.aplicar(
                tx,
                &mut |bytes: &[u8], nome: &str| -> Result<Recurso, std::convert::Infallible> {
                    chamadas.set(chamadas.get() + 1);
                    assert_eq!(&bytes[..4], b"glTF", "o .glb tem o cabeçalho do formato");
                    registrar_em_memoria(bytes, nome)
                },
            )
            .map_err(|e| match e {
                ErroAplicacao::Modelo(m) => m,
                ErroAplicacao::Registro(nunca) => match nunca {},
            })
        })
        .expect("aplicar")
        .0;
    assert_eq!(chamadas.get(), 1, "uma chamada por .glb distinto");
    assert_eq!(resumo.recursos, 1);
    assert_eq!(resumo.referencias, 3);
    projeto.validar().expect("o projeto passa na validação");
}
