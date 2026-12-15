//! Testes dos achados da revisão do PR 135 no leitor de IFC. Cada teste afirma o comportamento
//! certo e falhava antes da correção do achado dele.

mod comum;

use comum::{opcoes, registrar_em_memoria};
use leitor_ifc::{Conversao, OpcoesConversao, TipoObjeto, converter_bytes};
use modelo::{Cobertura, Fase, Id, ObjetoMalha, PontoPlanta, Projeto, Uuid};

fn opcoes_conversao() -> OpcoesConversao {
    OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    }
}

fn converter(texto: String, geometria: bool) -> Conversao {
    converter_bytes(texto.into_bytes(), &opcoes(geometria), &opcoes_conversao()).expect("converter")
}

/// Cabeçalho e pavimento (`Terreo`, GlobalId `...0010`) de um IFC mínimo em milímetros.
fn cabecalho() -> String {
    "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\n\
FILE_NAME('r.ifc','2026-12-10T00:00:00',('a'),('o'),'x','x','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#2),#3);\n\
#2=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);\n\
#3=IFCUNITASSIGNMENT((#5));\n#4=IFCAXIS2PLACEMENT3D(#6,$,$);\n\
#5=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#6=IFCCARTESIANPOINT((0.,0.,0.));\n\
#7=IFCAXIS2PLACEMENT3D(#6,#8,#9);\n#8=IFCDIRECTION((0.,0.,1.));\n#9=IFCDIRECTION((1.,0.,0.));\n\
#10=IFCBUILDINGSTOREY('0000000000000000000010',$,'Terreo',$,$,#11,$,$,.ELEMENT.,0.);\n\
#11=IFCLOCALPLACEMENT($,#7);\n"
        .to_owned()
}

/// UUID de um GlobalId do IFC (22 caracteres), decodificado aqui pelo alfabeto do IFC: é o Id que o
/// leitor dá ao objeto (o GlobalId como número de 128 bits, em big-endian).
fn uuid_do_guid(guid: &str) -> Uuid {
    const ALFABETO: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
    let n = guid.bytes().fold(0u128, |n, c| {
        let valor = ALFABETO
            .iter()
            .position(|&a| a == c)
            .expect("caractere do IFC");
        (n << 6) | valor as u128
    });
    Uuid::from_u128(n)
}

/// Cobertura de terceiros (Revit): um `IfcRoof` sem corpo, agregando um `IfcSlab` `.ROOF.` com
/// corpo de 5 x 4 m. Nada do Axiordos no arquivo. `IfcRoof` = `...0040`, laje = `...0060`.
fn ifc_cobertura_de_terceiros() -> String {
    cabecalho()
        + "#40=IFCROOF('0000000000000000000040',$,'Telhado',$,$,#11,$,$,.FLAT_ROOF.);\n\
#60=IFCSLAB('0000000000000000000060',$,'Telhado laje',$,$,#61,#62,$,.ROOF.);\n\
#61=IFCLOCALPLACEMENT(#11,#63);\n#63=IFCAXIS2PLACEMENT3D(#64,$,$);\n#64=IFCCARTESIANPOINT((0.,0.,2800.));\n\
#62=IFCPRODUCTDEFINITIONSHAPE($,$,(#65));\n\
#65=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#66));\n\
#66=IFCEXTRUDEDAREASOLID(#67,#7,#8,120.);\n\
#67=IFCRECTANGLEPROFILEDEF(.AREA.,$,#68,5000.,4000.);\n#68=IFCAXIS2PLACEMENT2D(#69,$);\n\
#69=IFCCARTESIANPOINT((2500.,2000.));\n\
#90=IFCRELAGGREGATES('0000000000000000000090',$,$,$,#40,(#60));\n\
#91=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000091',$,$,$,(#40),#10);\n\
ENDSEC;\nEND-ISO-10303-21;\n"
}

/// R2 (I2): a laje de cobertura de um IFC de terceiros não some. Vai como malha de referência, com
/// o aviso IR027 (a leitura nativa de cobertura ainda não existe).
#[test]
fn cobertura_de_terceiros_vira_malha_de_referencia_com_aviso() {
    let c = converter(ifc_cobertura_de_terceiros(), true);
    assert_eq!(
        c.lajes.len(),
        0,
        "a laje de cobertura não é laje estrutural"
    );
    assert_eq!(
        c.referencias.len(),
        1,
        "a cobertura sumiu: nem laje, nem malha de referência (pendentes: {:?})",
        c.pendentes_de_referencia
    );
    assert!(
        c.avisos.iter().any(|a| a.codigo == "IR027"),
        "falta o aviso IR027"
    );
}

/// R2 (I2), ida e volta do Axiordos: se o projeto já tem a cobertura cujo Id é o GlobalId do
/// `IfcRoof`, a malha da laje dela não entra de novo (nem na prévia, nem na aplicação).
#[test]
fn cobertura_que_o_projeto_ja_tem_nao_ganha_malha_de_laje_de_novo() {
    let c = converter(ifc_cobertura_de_terceiros(), true);
    let (id_nivel, nivel) = c.niveis[0].clone();
    let mut p = Projeto::novo("obra");
    p.transacao("cobertura e nível do projeto", |tx| {
        tx.inserir_com_id(id_nivel, nivel)?;
        tx.inserir_com_id(
            Id::<Cobertura>::de_uuid(uuid_do_guid("0000000000000000000040")),
            Cobertura {
                nivel: id_nivel,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(5000.0, 0.0),
                    PontoPlanta::novo(5000.0, 4000.0),
                    PontoPlanta::novo(0.0, 4000.0),
                ],
                aguas: Vec::new(),
                beiral: 0.0,
                platibanda: None,
                material: None,
                acabamento: String::new(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            },
        )?;
        Ok(())
    })
    .expect("o projeto com a cobertura");

    let previa = c.comparar(&p);
    assert_eq!(
        previa.entram.get(&TipoObjeto::Referencia),
        None,
        "a prévia manda a malha da laje de cobertura entrar de novo"
    );

    p.transacao("reimportar", |tx| {
        c.aplicar_reimportacao(tx, &mut registrar_em_memoria)
            .map_err(|e| match e {
                leitor_ifc::ErroAplicacao::Modelo(m) => m,
                leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
            })
    })
    .expect("reimportar");
    let malha_da_laje = Id::<ObjetoMalha>::de_uuid(uuid_do_guid("0000000000000000000060"));
    assert!(
        p.obter(malha_da_laje).is_none(),
        "a malha da laje de cobertura entrou além da cobertura nativa"
    );
    assert!(
        p.obter(Id::<Cobertura>::de_uuid(uuid_do_guid(
            "0000000000000000000040"
        )))
        .is_some()
    );
}
