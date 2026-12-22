//! Referências com malha (PR 3): o que não vira nativo volta como objeto de malha, com um .glb que o
//! `importador` lê e que cai no lugar certo (tolerância de 0,5 mm). Cobre a ida e volta com o nosso
//! exportador, a deduplicação dos .glb, a georreferência e a chamada do registrador por conteúdo.

mod comum;

use std::cell::Cell;
use std::fmt::Write as _;

use comum::oraculo::{Esperado, esperados};
use comum::{aplicar_e_validar, exportar_exemplo, opcoes, registrar_em_memoria};
use leitor_ifc::{
    Conversao, ErroAplicacao, MotivoReferencia, OpcoesConversao, ReferenciaLida, converter_bytes,
};
use modelo::{Id, Nivel, Projeto, Recurso};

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

/// Um objeto de `ifc_de_pavimentos`: um cubo de `lado` mm (uma porta, se `tipo` for `IFCDOOR`), no
/// pavimento de índice `pavimento`, com a origem dada no pavimento. Com `agregado_a` (índice de outro
/// objeto), o objeto é agregado a ele (`IfcRelAggregates`) e não contido no pavimento.
struct Objeto {
    nome: &'static str,
    tipo: &'static str,
    pavimento: usize,
    origem: [f64; 3],
    agregado_a: Option<usize>,
}

/// Índice de pavimento que quer dizer "nenhum": o objeto fica no mundo, sem `IfcRelContainedIn...`.
const SEM_PAVIMENTO: usize = usize::MAX;

/// Um objeto contido no pavimento (sem agregação).
fn objeto(nome: &'static str, tipo: &'static str, pavimento: usize, origem: [f64; 3]) -> Objeto {
    Objeto {
        nome,
        tipo,
        pavimento,
        origem,
        agregado_a: None,
    }
}

/// Um IFC com um pavimento por `(nome, elevação em mm)`, um terreno (`IfcSite` com o mesmo cubo como
/// corpo, se `terreno`) e os objetos. Cada pavimento tem o placement na própria elevação, e os
/// objetos têm o placement do pavimento deles (um objeto agregado também, para a origem ficar
/// explícita). Todos os cubos são o mesmo `IfcFacetedBrep` de `lado` mm.
fn ifc_de_pavimentos(
    lado: f64,
    pavimentos: &[(&str, f64)],
    terreno: bool,
    objetos: &[Objeto],
) -> Vec<u8> {
    let mut t = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('pavimentos.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
#2=IFCUNITASSIGNMENT((#1));\n\
#3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);\n\
#4=IFCAXIS2PLACEMENT3D(#5,$,$);\n\
#5=IFCCARTESIANPOINT((0.,0.,0.));\n\
#6=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#3,$,.MODEL_VIEW.,$);\n\
#8=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'p',$,$,$,$,(#3),#2);\n\
#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCAXIS2PLACEMENT3D(#20,$,$);\n#22=IFCLOCALPLACEMENT($,#21);\n",
    );
    // Forma do cubo (as mesmas 8 pontas e 6 faces de `ifc_de_cubos`), nos ids 100..303.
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
    // Pavimentos: placement em (0, 0, elevação), e o `IfcBuildingStorey` (ids 2000 + 10 * i).
    for (i, (nome, elevacao)) in pavimentos.iter().enumerate() {
        let p = 2000 + 10 * i as u32;
        writeln!(
            t,
            "#{p}=IFCCARTESIANPOINT((0.,0.,{elevacao:.6}E0));\n#{}=IFCAXIS2PLACEMENT3D(#{p},$,$);\n#{}=IFCLOCALPLACEMENT($,#{});\n#{}=IFCBUILDINGSTOREY('{}',$,'{nome}',$,$,#{},$,$,.ELEMENT.,{elevacao:.6}E0);",
            p + 1,
            p + 2,
            p + 1,
            p + 3,
            guid(i as u32, "2Pav"),
            p + 2,
        )
        .expect("texto");
    }
    if terreno {
        writeln!(
            t,
            "#900=IFCSITE('{}',$,'Terreno',$,$,#22,#303,$,.ELEMENT.,$,$,$,$,$);",
            guid(0, "2Ter")
        )
        .expect("texto");
    }
    // Objetos: o placement fica no do pavimento (relativo a ele), e o produto usa o cubo.
    let mut produtos = Vec::new();
    for (i, o) in objetos.iter().enumerate() {
        let n = 400 + 8 * i as u32;
        // Sem pavimento: o placement é o do mundo (#22), e o objeto não entra em pavimento nenhum.
        let pavimento_pl = if o.pavimento == SEM_PAVIMENTO {
            22
        } else {
            2000 + 10 * o.pavimento as u32 + 2
        };
        let [x, y, z] = o.origem;
        let produto = if o.tipo == "IFCDOOR" {
            format!(
                "{}('{}',$,'{}',$,$,#{},#303,$,$,$,$,$,$)",
                o.tipo,
                guid(1 + i as u32, "2Obj"),
                o.nome,
                n + 2
            )
        } else {
            format!(
                "{}('{}',$,'{}',$,$,#{},#303,$,$)",
                o.tipo,
                guid(1 + i as u32, "2Obj"),
                o.nome,
                n + 2
            )
        };
        writeln!(
            t,
            "#{n}=IFCCARTESIANPOINT(({x:.6}E0,{y:.6}E0,{z:.6}E0));\n#{}=IFCAXIS2PLACEMENT3D(#{n},$,$);\n#{}=IFCLOCALPLACEMENT(#{pavimento_pl},#{});\n#{}={produto};",
            n + 1,
            n + 2,
            n + 1,
            n + 3,
        )
        .expect("texto");
        produtos.push(n + 3);
    }
    // Contenção no pavimento (só os que não são agregados), e agregação (filho -> pai).
    for p in 0..pavimentos.len() {
        let contidos: Vec<String> = objetos
            .iter()
            .enumerate()
            .filter(|(_, o)| o.pavimento == p && o.agregado_a.is_none())
            .map(|(i, _)| format!("#{}", produtos[i]))
            .collect();
        if !contidos.is_empty() {
            writeln!(
                t,
                "#{}=IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,({}),#{});",
                3000 + p,
                guid(p as u32, "2Con"),
                contidos.join(","),
                2000 + 10 * p as u32 + 3
            )
            .expect("texto");
        }
    }
    for (i, o) in objetos.iter().enumerate() {
        if let Some(pai) = o.agregado_a {
            writeln!(
                t,
                "#{}=IFCRELAGGREGATES('{}',$,$,$,#{},(#{}));",
                3100 + i,
                guid(i as u32, "2Agr"),
                produtos[pai],
                produtos[i]
            )
            .expect("texto");
        }
    }
    t.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    t.into_bytes()
}

/// O nível (Id e elevação, em mm) do ambiente, se ele tem um.
fn nivel_do_ambiente(c: &Conversao, ambiente: Id<modelo::Ambiente>) -> Option<(Id<Nivel>, f64)> {
    let nivel = c
        .ambientes
        .iter()
        .find(|(id, _)| *id == ambiente)?
        .1
        .nivel?;
    let (_, n) = c.niveis.iter().find(|(id, _)| *id == nivel)?;
    Some((nivel, n.elevacao))
}

/// O Id do nível de nome `nome` no conversão.
fn id_do_nivel(c: &Conversao, nome: &str) -> Id<Nivel> {
    c.niveis
        .iter()
        .find(|(_, n)| n.nome == nome)
        .unwrap_or_else(|| panic!("nível {nome} não achado"))
        .0
}

/// A referência cujo nome começa por `nome` (o nome leva o tipo IFC entre parênteses).
fn referencia_nomeada<'a>(c: &'a Conversao, nome: &str) -> &'a ReferenciaLida {
    c.referencias
        .iter()
        .find(|r| r.nome.starts_with(nome))
        .unwrap_or_else(|| panic!("referência {nome} não achada"))
}

#[test]
fn referencia_sem_pavimento_com_pavimentos_fora_do_zero_mantem_a_cota_do_mundo() {
    // Pavimentos a 1000 e 3000 mm, e um cubo de 500 mm sem pavimento, na origem do mundo: a base dele
    // está em 0 e o centro em 250. O ambiente do elemento não tem nível. A `posicao` da referência é a
    // cota do mundo do arquivo (250): a aplicação a põe relativa ao piso do ambiente final, que é o
    // nível mais baixo do projeto (1000 mm aqui, S3), e a cota na obra volta a dar 250 (ver
    // `referencia_sem_pavimento_sai_na_cota_do_arquivo_com_qualquer_nivel_no_projeto`).
    let ifc = ifc_de_pavimentos(
        500.0,
        &[("Térreo", 1000.0), ("Superior", 3000.0)],
        false,
        &[objeto(
            "Solto",
            "IFCBUILDINGELEMENTPROXY",
            SEM_PAVIMENTO,
            [0.0, 0.0, 0.0],
        )],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    let solto = referencia_nomeada(&c, "Solto");
    assert!(
        nivel_do_ambiente(&c, solto.ambiente).is_none(),
        "o ambiente do elemento sem pavimento não tem nível"
    );
    assert!(
        (solto.posicao.translacao[2] - 250.0).abs() < TOLERANCIA_MM,
        "centro do cubo na cota do mundo: {}",
        solto.posicao.translacao[2]
    );
}

#[test]
fn cota_da_referencia_e_relativa_ao_nivel_do_ambiente() {
    // O cubo do pavimento de 3000 mm tem a cota do mundo em 3000 mm, e o leitor a entrega assim. Depois
    // de aplicada, a `posicao` guardada é relativa ao nível, como a do `Movel`: 250 mm, e a obra põe a
    // base em 3000 mm.
    let ifc = ifc_de_pavimentos(
        500.0,
        &[("Térreo", 0.0), ("Superior", 3000.0)],
        false,
        &[
            objeto("Terreo", "IFCBUILDINGELEMENTPROXY", 0, [0.0, 0.0, 0.0]),
            objeto("Superior", "IFCBUILDINGELEMENTPROXY", 1, [1000.0, 0.0, 0.0]),
        ],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    let superior = referencia_nomeada(&c, "Superior");
    let (nivel, elevacao) =
        nivel_do_ambiente(&c, superior.ambiente).expect("o ambiente tem o nível Superior");
    assert_eq!(nivel, id_do_nivel(&c, "Superior"));
    assert!(
        (elevacao - 3000.0).abs() < TOLERANCIA_MM,
        "elevação {elevacao}"
    );
    // Do leitor: a cota do mundo (centro em 3250) e x = 1000 + 250.
    assert!(
        (superior.posicao.translacao[2] - 3250.0).abs() < TOLERANCIA_MM,
        "cota do mundo: z = {}",
        superior.posicao.translacao[2]
    );
    assert!((superior.posicao.translacao[0] - 1250.0).abs() < TOLERANCIA_MM);
    let (minimo, _) = caixa_lida(superior);
    assert!(
        (minimo[2] - 3000.0).abs() < TOLERANCIA_MM,
        "no mundo, a base do cubo está em 3000 mm: {}",
        minimo[2]
    );
    // Depois de aplicada, a posição guardada é relativa ao nível: z = 250, e a obra põe o centro em
    // 3250 mm.
    let mut projeto = Projeto::novo("teste");
    aplicar_no_projeto(&mut projeto, &c);
    let malha = projeto.obter(superior.id).expect("a malha entrou");
    assert!(
        (malha.posicao.translacao[2] - 250.0).abs() < TOLERANCIA_MM,
        "relativa ao nível: z = {}",
        malha.posicao.translacao[2]
    );
    assert!((projeto.posicao_da_malha_na_obra(malha).translacao[2] - 3250.0).abs() < TOLERANCIA_MM);
    // O térreo, na elevação zero, não muda (centro em 250 mm).
    assert!((referencia_nomeada(&c, "Terreo").posicao.translacao[2] - 250.0).abs() < TOLERANCIA_MM);
}

/// Aplica a conversão no projeto (a importação comum), como a aplicação do app.
fn aplicar_no_projeto(projeto: &mut Projeto, c: &Conversao) {
    projeto
        .transacao("importar IFC", |tx| {
            c.aplicar(tx, &mut |bytes, nome| registrar_em_memoria(bytes, nome))
                .map_err(|e| match e {
                    ErroAplicacao::Modelo(m) => m,
                    ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("aplicar a importação");
}

/// Reimporta a conversão sobre o projeto que já a tem.
fn reimportar_no_projeto(projeto: &mut Projeto, c: &Conversao) {
    projeto
        .transacao("reimportar IFC", |tx| {
            c.aplicar_reimportacao(tx, &mut |bytes, nome| registrar_em_memoria(bytes, nome))
                .map_err(|e| match e {
                    ErroAplicacao::Modelo(m) => m,
                    ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("reimportar o IFC");
}

/// Um projeto com um só pavimento, `nome` a `elevacao` mm.
fn projeto_com_nivel(nome: &str, elevacao: f64) -> Projeto {
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("pavimento do projeto", |tx| {
            tx.inserir(Nivel {
                nome: nome.into(),
                elevacao,
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("pavimento");
    projeto
}

#[test]
fn referencia_sem_pavimento_sai_na_cota_do_arquivo_com_qualquer_nivel_no_projeto() {
    // I-2, a tabela da revisão: o cubo sem pavimento tem a base em 0 no arquivo, e o centro em 250.
    // Qualquer que seja o nível mais baixo do projeto e o do arquivo, ele sai em 250 na obra, e a
    // prévia não acusa mudança depois de aplicar.
    // R2-4: o caso "sem nível no projeto" (projeto vazio) entra na mesma tabela.
    let casos = [
        (Some(-3000.0), 0.0),
        (Some(-3000.0), 1000.0),
        (Some(0.0), 1000.0),
        (Some(0.0), 0.0),
        (None, 0.0),
        (None, 1000.0),
    ];
    for (do_projeto, do_arquivo) in casos {
        let caso = match do_projeto {
            Some(e) => format!("projeto em {e}, arquivo em {do_arquivo}"),
            None => format!("projeto sem nível, arquivo em {do_arquivo}"),
        };
        let ifc = ifc_de_pavimentos(
            500.0,
            &[("Térreo", do_arquivo)],
            false,
            &[objeto(
                "Solto",
                "IFCBUILDINGELEMENTPROXY",
                SEM_PAVIMENTO,
                [0.0, 0.0, 0.0],
            )],
        );
        let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
        let mut projeto = match do_projeto {
            Some(e) => projeto_com_nivel("Subsolo", e),
            None => Projeto::novo("teste"),
        };
        aplicar_no_projeto(&mut projeto, &c);
        let malha = projeto
            .obter(referencia_nomeada(&c, "Solto").id)
            .expect("a malha entrou");
        let na_obra = projeto.posicao_da_malha_na_obra(malha);
        assert!(
            (na_obra.translacao[2] - 250.0).abs() < 1e-6,
            "{caso}: centro na obra em {}",
            na_obra.translacao[2]
        );
        assert!(
            c.comparar(&projeto).nada_a_aplicar(),
            "{caso}: a prévia acusa mudança depois de aplicar"
        );
    }
}

#[test]
fn reimportacao_com_ambiente_de_outro_nivel_no_projeto_mantem_a_altura_do_arquivo() {
    // I-2, a outra raiz: a reimportação mantém o ambiente do projeto (`preservar_malha`). A malha
    // levada para uma sala do pavimento Superior (3000 mm) tem de continuar na altura que o arquivo
    // diz (centro em 250 mm, do pavimento Térreo), e não 3000 mm acima.
    let ifc = ifc_de_pavimentos(
        500.0,
        &[("Térreo", 0.0), ("Superior", 3000.0)],
        false,
        &[
            objeto("Cubo", "IFCBUILDINGELEMENTPROXY", 0, [0.0, 0.0, 0.0]),
            objeto("Outro", "IFCBUILDINGELEMENTPROXY", 1, [1000.0, 0.0, 0.0]),
        ],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    let mut projeto = Projeto::novo("teste");
    aplicar_no_projeto(&mut projeto, &c);
    let id = referencia_nomeada(&c, "Cubo").id;
    let sala = referencia_nomeada(&c, "Outro").ambiente;
    projeto
        .transacao("levar o cubo para a sala do Superior", |tx| {
            tx.alterar(id, |o| o.ambiente = sala)
        })
        .expect("mudar de ambiente");
    reimportar_no_projeto(&mut projeto, &c);
    let malha = projeto.obter(id).expect("a malha continua no projeto");
    assert_eq!(
        malha.ambiente, sala,
        "a reimportação mantém o ambiente do projeto"
    );
    let na_obra = projeto.posicao_da_malha_na_obra(malha);
    assert!(
        (na_obra.translacao[2] - 250.0).abs() < 1e-6,
        "centro na obra em {} (o do arquivo é 250)",
        na_obra.translacao[2]
    );
    assert!(
        c.comparar(&projeto).nada_a_aplicar(),
        "reimportar o mesmo arquivo não pode acusar mudança"
    );
}

#[test]
fn elemento_agregado_sobe_ao_pavimento_do_pai() {
    // Um montante só agregado a um pai contido no pavimento Superior: não está em pavimento nenhum
    // por conta própria, e tem de achar o do pai (antes da correção, ficava sem nível).
    let ifc = ifc_de_pavimentos(
        500.0,
        &[("Térreo", 0.0), ("Superior", 3000.0)],
        false,
        &[
            objeto("Pai", "IFCBUILDINGELEMENTPROXY", 1, [0.0, 0.0, 0.0]),
            Objeto {
                nome: "Montante",
                tipo: "IFCMEMBER",
                pavimento: 1,
                origem: [500.0, 0.0, 0.0],
                agregado_a: Some(0),
            },
        ],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    let montante = referencia_nomeada(&c, "Montante");
    let (nivel, elevacao) =
        nivel_do_ambiente(&c, montante.ambiente).expect("o montante agregado tem pavimento");
    assert_eq!(nivel, id_do_nivel(&c, "Superior"));
    assert!((elevacao - 3000.0).abs() < TOLERANCIA_MM);
    // Centro do montante de 500 mm no pavimento: x = 500 + 250, z = 3000 + 250 (cota do mundo).
    assert!((montante.posicao.translacao[2] - 3250.0).abs() < TOLERANCIA_MM);
    assert!((montante.posicao.translacao[0] - 750.0).abs() < TOLERANCIA_MM);
}

#[test]
fn ciclo_de_agregacao_termina_e_fica_sem_pavimento() {
    // Dois elementos agregados um ao outro, sem pavimento: a subida pela estrutura para num ciclo.
    let ifc = ifc_de_pavimentos(
        500.0,
        &[("Térreo", 0.0)],
        false,
        &[
            Objeto {
                nome: "A",
                tipo: "IFCMEMBER",
                pavimento: 0,
                origem: [0.0, 0.0, 0.0],
                agregado_a: Some(1),
            },
            Objeto {
                nome: "B",
                tipo: "IFCMEMBER",
                pavimento: 0,
                origem: [2000.0, 0.0, 0.0],
                agregado_a: Some(0),
            },
        ],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    assert_eq!(c.referencias.len(), 2);
    for r in &c.referencias {
        assert!(
            nivel_do_ambiente(&c, r.ambiente).is_none(),
            "{}: sem pavimento",
            r.nome
        );
    }
}

#[test]
fn porta_sem_vao_vai_para_referencia_com_a_propria_malha() {
    let ifc = ifc_de_pavimentos(
        500.0,
        &[("Térreo", 0.0)],
        false,
        &[objeto("Porta", "IFCDOOR", 0, [0.0, 0.0, 0.0])],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    assert_eq!(c.referencias.len(), 1, "a porta tem corpo: vira referência");
    assert_eq!(c.referencias[0].tipo_ifc, "IFCDOOR");
    assert!(
        c.pendentes_de_referencia
            .iter()
            .any(|p| p.motivo == MotivoReferencia::PortaOuJanelaSemVao),
        "motivo PortaOuJanelaSemVao"
    );
    let porta = c.relatorio.contagens.get("IFCDOOR").expect("contagem");
    assert_eq!(
        (porta.lidos, porta.para_referencia, porta.ignorados),
        (1, 1, 0)
    );
    assert!(
        !c.avisos.iter().any(|a| a.codigo == "IR013"),
        "não sai como ignorada"
    );
}

#[test]
fn terreno_com_corpo_vai_para_referencia_e_nao_some() {
    let ifc = ifc_de_pavimentos(
        500.0,
        &[("Térreo", 0.0)],
        true,
        &[objeto(
            "Caixa",
            "IFCBUILDINGELEMENTPROXY",
            0,
            [2000.0, 0.0, 0.0],
        )],
    );
    let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
    assert_eq!(c.referencias.len(), 2, "o terreno e a caixa");
    let terreno = c
        .relatorio
        .contagens
        .get("IFCSITE")
        .expect("contagem do terreno");
    assert_eq!(
        (terreno.lidos, terreno.para_referencia, terreno.ignorados),
        (1, 1, 0)
    );
    referencia_nomeada(&c, "Terreno");
}

#[test]
fn aplicar_duas_vezes_com_referencias_nao_repete_o_recurso() {
    // O exemplo do exportador e um arquivo do corpus pequeno: a segunda aplicação no mesmo projeto
    // reaproveita os recursos (nenhum novo), e o projeto segue válido.
    let pequeno = std::fs::read(comum::pasta_publica().join("ifc4-building-structural.ifc"))
        .expect("arquivo do corpus pequeno");
    let casos = [
        ("exemplo do exportador", exportar_exemplo(0).0),
        ("corpus pequeno", pequeno),
    ];
    for (rotulo, ifc) in casos {
        let c = converter_bytes(ifc, &opcoes(false), &opcoes_conversao()).expect("converter");
        assert!(!c.referencias.is_empty(), "{rotulo}: tem referências");
        let mut projeto = Projeto::novo("teste");
        let primeira = projeto
            .transacao("importar IFC", |tx| comum::aplicar_em_memoria(&c, tx))
            .expect("primeira aplicação")
            .0;
        let recursos = projeto.recursos().iter().count();
        assert_eq!(
            primeira.recursos, recursos,
            "{rotulo}: recursos da primeira"
        );
        let segunda = projeto
            .transacao("importar IFC", |tx| comum::aplicar_em_memoria(&c, tx))
            .expect("segunda aplicação (antes: RecursoRepetido)")
            .0;
        assert_eq!(segunda.recursos, 0, "{rotulo}: nenhum recurso novo");
        assert_eq!(
            projeto.recursos().iter().count(),
            recursos,
            "{rotulo}: nenhum recurso repetido"
        );
        projeto
            .validar()
            .expect("projeto válido depois de duas aplicações");
    }
}
