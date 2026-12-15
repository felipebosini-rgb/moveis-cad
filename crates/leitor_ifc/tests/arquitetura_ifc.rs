//! Casos de arquitetura do leitor de IFC com arquivos pequenos gerados aqui (texto STEP): o
//! sentido de abertura das portas (portas de correr e duplas não viram folha com dobradiça), e as
//! lajes e coberturas (rebaixo, cobertura e a cobertura exportada pelo próprio Axiordos).

mod comum;

use comum::opcoes;
use leitor_ifc::{Conversao, OpcoesConversao, converter_bytes};

fn opcoes_conversao() -> OpcoesConversao {
    OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    }
}

fn converter_texto(texto: String) -> Conversao {
    converter_bytes(texto.into_bytes(), &opcoes(false), &opcoes_conversao())
        .expect("converter o arquivo de teste")
}

/// Uma parede de 4000 x 200 x 3000 mm com um vão de 800 x 2100 mm e uma porta de 800 x 2100 mm,
/// com `OperationType` `operacao` (texto STEP, sem os pontos do enum).
fn ifc_parede_com_porta(operacao: &str) -> String {
    [
        "ISO-10303-21;",
        "HEADER;",
        "FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');",
        "FILE_NAME('p.ifc','2026-12-10T00:00:00',('a'),('o'),'x','x','');",
        "FILE_SCHEMA(('IFC4'));",
        "ENDSEC;",
        "DATA;",
        "#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#2),#3);",
        "#2=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);",
        "#3=IFCUNITASSIGNMENT((#5));",
        "#4=IFCAXIS2PLACEMENT3D(#6,$,$);",
        "#5=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);",
        "#6=IFCCARTESIANPOINT((0.,0.,0.));",
        "#7=IFCAXIS2PLACEMENT3D(#6,#8,#9);",
        "#8=IFCDIRECTION((0.,0.,1.));",
        "#9=IFCDIRECTION((1.,0.,0.));",
        "#10=IFCBUILDINGSTOREY('0000000000000000000010',$,'Terreo',$,$,#11,$,$,.ELEMENT.,0.);",
        "#11=IFCLOCALPLACEMENT($,#7);",
        "#20=IFCWALLSTANDARDCASE('0000000000000000000020',$,'P1',$,$,#21,#22,$,.STANDARD.);",
        "#21=IFCLOCALPLACEMENT(#11,#7);",
        "#22=IFCPRODUCTDEFINITIONSHAPE($,$,(#23));",
        "#23=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#24));",
        "#24=IFCEXTRUDEDAREASOLID(#25,#7,#8,3000.);",
        "#25=IFCRECTANGLEPROFILEDEF(.AREA.,$,#26,4000.,200.);",
        "#26=IFCAXIS2PLACEMENT2D(#27,$);",
        "#27=IFCCARTESIANPOINT((2000.,0.));",
        "#28=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000028',$,$,$,(#20),#10);",
        "#30=IFCOPENINGELEMENT('0000000000000000000030',$,'V1',$,$,#31,#32,$,.OPENING.);",
        "#31=IFCLOCALPLACEMENT(#21,#7);",
        "#32=IFCPRODUCTDEFINITIONSHAPE($,$,(#33));",
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34));",
        "#34=IFCEXTRUDEDAREASOLID(#36,#7,#8,1050.);",
        "#36=IFCRECTANGLEPROFILEDEF(.AREA.,$,#39,800.,220.);",
        "#39=IFCAXIS2PLACEMENT2D(#41,$);",
        "#41=IFCCARTESIANPOINT((1400.,0.));",
        "#42=IFCRELVOIDSELEMENT('0000000000000000000042',$,$,$,#20,#30);",
        "#50=IFCDOOR('0000000000000000000050',$,'Porta 1',$,$,#51,$,$,2100.,800.,.DOOR.,",
    ]
    .join("\n")
        + &format!(
            ".{operacao}.,$);\n{}",
            [
                "#51=IFCLOCALPLACEMENT(#31,#7);",
                "#52=IFCRELFILLSELEMENT('0000000000000000000052',$,$,$,#30,#50);",
                "ENDSEC;",
                "END-ISO-10303-21;",
            ]
            .join("\n")
        )
}

/// Porta de correr e porta dupla não têm dobradiça só com o `OperationType`: a folha única com
/// dobradiça seria um arco de giro inventado. O sentido fica `None` e sai o aviso IR006.
#[test]
fn porta_de_correr_e_dupla_nao_viram_folha_com_dobradica() {
    for operacao in [
        "SLIDING_TO_LEFT",
        "SLIDING_TO_RIGHT",
        "DOUBLE_DOOR_SINGLE_SWING",
    ] {
        let c = converter_texto(ifc_parede_com_porta(operacao));
        assert_eq!(c.aberturas.len(), 1, "{operacao}");
        let ab = &c.aberturas[0].1;
        assert_eq!(ab.sentido, None, "{operacao}: sem dobradiça inventada");
        assert!(
            c.avisos.iter().any(|a| a.codigo == "IR006"),
            "{operacao}: o aviso IR006 avisa que o sentido não foi lido"
        );
    }
}

/// A folha de giro simples continua lida, com a dobradiça do `OperationType`.
#[test]
fn porta_de_giro_simples_continua_com_dobradica() {
    let c = converter_texto(ifc_parede_com_porta("SINGLE_SWING_LEFT"));
    let ab = &c.aberturas[0].1;
    assert_eq!(
        ab.sentido,
        Some(modelo::SentidoAbertura {
            dobradica: modelo::LadoPorta::Esquerda,
            abre_para_referencia: true,
        })
    );
    assert!(!c.avisos.iter().any(|a| a.codigo == "IR006"));
}
