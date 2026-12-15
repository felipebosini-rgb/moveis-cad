//! Testes dos achados da revisão do PR 135 no leitor de IFC. Cada teste afirma o comportamento
//! certo e falhava antes da correção do achado dele.

mod comum;

use comum::{aplicar_em_memoria, exportar_exemplo, opcoes, registrar_em_memoria};
use leitor_ifc::{Conversao, OpcoesConversao, TipoObjeto, converter_bytes};
use modelo::{
    Abertura, CaminhoDaEscada, Cobertura, DetalheDaEsquadria, Escada, Fase, Id, ObjetoMalha,
    PontoPlanta, Projeto, TipoDeEscada, TipoDeFolha, Uuid,
};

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

/// Parede de 4000 x 200 mm com uma porta de 800 x 2100 mm (`IfcDoor` `...0050`) no vão, com o
/// `OperationType` dado (texto STEP, sem os pontos do enum).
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

/// R4 (I5): a porta de correr do IFC tem o detalhe de folha de correr (uma folha), e sem sentido.
#[test]
fn porta_de_correr_do_ifc_ganha_detalhe_de_correr() {
    let c = converter(ifc_parede_com_porta("SLIDING_TO_LEFT"), true);
    assert_eq!(c.aberturas.len(), 1, "a porta é nativa");
    let a: &Abertura = &c.aberturas[0].1;
    assert_eq!(a.sentido, None, "correr não tem dobradiça");
    let d: &DetalheDaEsquadria = a.detalhe.as_ref().expect("porta de correr sem detalhe");
    assert_eq!((d.folha, d.folhas), (TipoDeFolha::Correr, 1));
}

/// R4 (I5): a porta dupla do IFC tem duas folhas (sem dobradiça, o sentido fica vazio).
#[test]
fn porta_dupla_do_ifc_ganha_duas_folhas() {
    let c = converter(ifc_parede_com_porta("DOUBLE_DOOR_DOUBLE_SWING"), true);
    assert_eq!(c.aberturas.len(), 1, "a porta é nativa");
    let a: &Abertura = &c.aberturas[0].1;
    assert_eq!(a.sentido, None);
    let d = a.detalhe.as_ref().expect("porta dupla sem detalhe");
    assert_eq!(d.folhas, 2);
}

/// Guarda: a porta de giro simples segue como antes, com o sentido e sem detalhe.
#[test]
fn porta_de_giro_simples_nao_ganha_detalhe() {
    let c = converter(ifc_parede_com_porta("SINGLE_SWING_LEFT"), true);
    let a: &Abertura = &c.aberturas[0].1;
    assert!(a.sentido.is_some());
    assert!(a.detalhe.is_none());
}

/// R4 (I5), reimportação: o código e o material que a pessoa deu ao detalhe da porta sobrevivem à
/// reimportação do mesmo arquivo (a folha e o número de folhas vêm do arquivo).
#[test]
fn reimportacao_mantem_codigo_do_detalhe_da_porta() {
    let c = converter(ifc_parede_com_porta("SLIDING_TO_LEFT"), true);
    let mut p = Projeto::novo("obra");
    p.transacao("importar", |tx| aplicar_em_memoria(&c, tx))
        .expect("importar");
    let id_abertura = c.aberturas[0].0;
    p.transacao("codigo da pessoa", |tx| {
        tx.alterar(id_abertura, |a| {
            a.detalhe = Some(DetalheDaEsquadria {
                folha: TipoDeFolha::Correr,
                folhas: 1,
                material: None,
                acabamento: "Alumínio".into(),
                codigo: Some("C-01".into()),
            })
        })
        .map(drop)
    })
    .expect("editar");
    p.transacao("reimportar", |tx| {
        c.aplicar_reimportacao(tx, &mut registrar_em_memoria)
            .map_err(erro)
    })
    .expect("reimportar");
    let d = p
        .obter(id_abertura)
        .and_then(|a| a.detalhe.clone())
        .expect("o detalhe sumiu na reimportação");
    assert_eq!(d.codigo.as_deref(), Some("C-01"));
    assert_eq!(d.acabamento, "Alumínio");
}

fn erro(e: leitor_ifc::ErroAplicacao<std::convert::Infallible>) -> modelo::Erro {
    match e {
        leitor_ifc::ErroAplicacao::Modelo(m) => m,
        leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
    }
}

/// A mesma parede de `ifc_parede_com_porta`, com um segundo item no vão que faz um L: o M5 manda a
/// parede para malha de referência (IR018).
fn ifc_parede_com_vao_em_l() -> String {
    ifc_parede_com_porta("SINGLE_SWING_LEFT").replace(
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34));",
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34,#35));\n\
#35=IFCEXTRUDEDAREASOLID(#37,#7,#8,500.);\n#37=IFCRECTANGLEPROFILEDEF(.AREA.,$,#43,400.,220.);\n\
#43=IFCAXIS2PLACEMENT2D(#44,$);\n#44=IFCCARTESIANPOINT((2000.,0.));",
    )
}

/// R5 (I1 ao contrário): a parede nativa de uma importação anterior que, no arquivo novo, vira malha
/// de referência (aqui, vão em L) fica no projeto e não ganha a malha com o mesmo Id. A prévia conta
/// isso como mudança da referência, não como entrada.
#[test]
fn nativo_que_vira_malha_na_reimportacao_nao_duplica() {
    let antes = converter(ifc_parede_com_porta("SINGLE_SWING_LEFT"), true);
    assert_eq!(antes.paredes.len(), 1, "a parede começa nativa");
    let id_parede = antes.paredes[0].0;
    let mut p = Projeto::novo("obra");
    p.transacao("importar", |tx| {
        antes.aplicar(tx, &mut registrar_em_memoria).map_err(erro)
    })
    .expect("importar");

    let depois = converter(ifc_parede_com_vao_em_l(), true);
    assert!(
        depois.paredes.is_empty(),
        "o vão em L tira a parede do nativo"
    );
    assert_eq!(
        depois.referencias.len(),
        1,
        "a parede vira malha de referência"
    );

    let previa = depois.comparar(&p);
    assert_eq!(
        previa.entram.get(&TipoObjeto::Referencia),
        None,
        "a prévia conta a malha como entrada, mas ela não entra"
    );
    assert_eq!(
        previa.conflitos.get(&TipoObjeto::Referencia),
        Some(&1),
        "a prévia não mostra o conflito de nativo com malha"
    );
    assert_eq!(
        previa.mudam.get(&TipoObjeto::Referencia),
        None,
        "o conflito não é mudança que se aplica"
    );

    p.transacao("reimportar", |tx| {
        depois
            .aplicar_reimportacao(tx, &mut registrar_em_memoria)
            .map_err(erro)
    })
    .expect("reimportar");
    assert!(
        p.obter(id_parede).is_some(),
        "a parede nativa saiu do projeto"
    );
    assert!(
        p.obter(Id::<ObjetoMalha>::de_uuid(id_parede.uuid()))
            .is_none(),
        "a mesma parede ficou duas vezes: nativa e como malha com o mesmo Id"
    );
}

/// R8 (M5): o vão de porta (800 x 220 x 2100 mm) feito de dois blocos empilhados com 0,05 mm de folga
/// é um retângulo para a tolerância do leitor (0,1 mm). A checagem de volume antiga, com erro relativo
/// de 1e-6, mandava esse vão para referência: a parede nativa ia para malha.
#[test]
fn vao_em_dois_blocos_com_folga_de_005_mm_continua_nativo() {
    let texto = ifc_parede_com_porta("SINGLE_SWING_LEFT").replace(
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34));",
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34,#35));\n\
#35=IFCEXTRUDEDAREASOLID(#36,#70,#8,1049.95);\n#70=IFCAXIS2PLACEMENT3D(#71,#8,#9);\n\
#71=IFCCARTESIANPOINT((0.,0.,1050.05));",
    );
    let c = converter(texto, true);
    assert_eq!(
        c.aberturas.len(),
        1,
        "o vão de dois blocos com folga de 0,05 mm devia ser nativo"
    );
    assert!(
        c.referencias.is_empty(),
        "o vão foi para referência: {:?}",
        c.referencias.iter().map(|r| &r.nome).collect::<Vec<_>>()
    );
}

/// Guarda do R8: um recesso de 6 cm no canto do vão (lacuna de 60 x 60 mm, bem acima da tolerância de
/// 0,1 mm) continua fazendo o vão ir para referência. A tolerância nova não aceita lacuna de verdade.
#[test]
fn vao_com_degrau_de_6_cm_no_canto_continua_em_referencia() {
    let texto = ifc_parede_com_porta("SINGLE_SWING_LEFT").replace(
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34));",
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#80,#85));\n\
#80=IFCEXTRUDEDAREASOLID(#36,#7,#8,2040.);\n\
#85=IFCEXTRUDEDAREASOLID(#81,#84,#8,60.);\n#81=IFCRECTANGLEPROFILEDEF(.AREA.,$,#82,740.,220.);\n\
#82=IFCAXIS2PLACEMENT2D(#83,$);\n#83=IFCCARTESIANPOINT((1370.,0.));\n\
#84=IFCAXIS2PLACEMENT3D(#86,#8,#9);\n#86=IFCCARTESIANPOINT((0.,0.,2040.));",
    );
    let c = converter(texto, true);
    assert!(
        c.aberturas.is_empty(),
        "o vão com recesso de 6 cm virou abertura retangular"
    );
    assert_eq!(
        c.referencias.len(),
        1,
        "o vão com recesso vai para referência"
    );
}

/// S1 (revisão 2 do PR 135): ida e volta com o exportador real. Um telhado de 2 águas do Axiordos,
/// exportado e reimportado no mesmo projeto, não ganha malha de água ao lado da cobertura nativa. O
/// `IfcRelAggregates` saía sem parênteses, e a 2ª água não era lida como filha da cobertura.
#[test]
fn cobertura_de_duas_aguas_faz_ida_e_volta_sem_malha_de_agua() {
    let mut projeto = Projeto::novo("Casa");
    projeto
        .transacao("nível e cobertura de duas águas", |tx| {
            let superior = tx.inserir(modelo::Nivel {
                nome: "Superior".into(),
                elevacao: 3000.0,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: Vec::new(),
            });
            tx.inserir(Cobertura {
                nivel: superior,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(6000.0, 0.0),
                    PontoPlanta::novo(6000.0, 4000.0),
                    PontoPlanta::novo(0.0, 4000.0),
                ],
                aguas: vec![
                    modelo::Agua {
                        aresta_baixa: (0, 1),
                        caimento: Some(30.0),
                    },
                    modelo::Agua {
                        aresta_baixa: (2, 3),
                        caimento: Some(30.0),
                    },
                ],
                beiral: 500.0,
                platibanda: None,
                material: None,
                acabamento: "Telha".into(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            Ok(())
        })
        .expect("projeto com a cobertura");
    let perfil = &ifc::perfis_de_fabrica()[0];
    let exp = ifc::exportar(&projeto, perfil, 1_765_000_000).expect("exportar");
    let c = converter_bytes(
        exp.arquivos["modelo.ifc"].clone(),
        &opcoes(true),
        &opcoes_conversao(),
    )
    .expect("converter");
    let previa = c.comparar(&projeto);
    assert_eq!(
        previa.entram.get(&TipoObjeto::Referencia),
        None,
        "a prévia manda as malhas das águas entrarem de novo"
    );
    projeto
        .transacao("reimportar", |tx| {
            c.aplicar_reimportacao(tx, &mut registrar_em_memoria)
                .map_err(erro)
        })
        .expect("reimportar");
    assert_eq!(
        projeto.malhas().iter().count(),
        0,
        "entrou malha de água ao lado da cobertura nativa"
    );
    assert_eq!(projeto.coberturas().iter().count(), 1);
}

/// Pavimento com um pilar de 2800 mm (GlobalId ...0300) com o perfil dado (o mesmo das sondas).
fn ifc_pilar(perfil: &str) -> String {
    cabecalho()
        + &format!(
            "#300=IFCCOLUMN('0000000000000000000300',$,'P1',$,$,#301,#302,$,.COLUMN.);\n\
#301=IFCLOCALPLACEMENT(#11,#303);\n#303=IFCAXIS2PLACEMENT3D(#304,$,$);\n#304=IFCCARTESIANPOINT((1000.,1000.,0.));\n\
#302=IFCPRODUCTDEFINITIONSHAPE($,$,(#305));\n#305=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#306));\n\
#306=IFCEXTRUDEDAREASOLID(#307,#7,#8,2800.);\n{perfil}\
#310=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000310',$,$,$,(#300),#10);\nENDSEC;\nEND-ISO-10303-21;\n"
        )
}

const PERFIL_I: &str = "#307=IFCISHAPEPROFILEDEF(.AREA.,$,#308,300.,300.,10.,15.,$,$,$,$,$);\n\
#308=IFCAXIS2PLACEMENT2D(#309,$);\n#309=IFCCARTESIANPOINT((0.,0.));\n";
const PERFIL_RETANGULAR: &str = "#307=IFCRECTANGLEPROFILEDEF(.AREA.,$,#308,300.,300.);\n\
#308=IFCAXIS2PLACEMENT2D(#309,$);\n#309=IFCCARTESIANPOINT((0.,0.));\n";

/// Um projeto com o pilar importado como malha (com o .glb dele), e o pilar do arquivo novo.
fn projeto_com_pilar_de_malha() -> (Projeto, Id<ObjetoMalha>) {
    let antigo = converter(ifc_pilar(PERFIL_I), true);
    assert_eq!(antigo.referencias.len(), 1);
    let id_malha = antigo.referencias[0].id;
    let mut projeto = Projeto::novo("obra");
    projeto
        .transacao("importar antigo", |tx| {
            antigo.aplicar(tx, &mut registrar_em_memoria).map_err(erro)
        })
        .unwrap();
    (projeto, id_malha)
}

/// S2 (revisão 2 do PR 135): outra malha, em quarentena, cita o mesmo .glb. A troca do pilar por
/// nativo não pode tirar o recurso dele: a reimportação não é recusada.
#[test]
fn glb_citado_por_malha_em_quarentena_nao_recusa_a_reimportacao() {
    let (mut projeto, id_malha) = projeto_com_pilar_de_malha();
    projeto
        .transacao("cópia em quarentena", |tx| {
            let mut m = tx.obter(id_malha).cloned().unwrap();
            m.nome = "cópia isolada".into();
            m.quarentena = Some(modelo::Quarentena {
                codigos: vec!["B01".into()],
            });
            tx.inserir(m);
            Ok(())
        })
        .expect("cópia em quarentena");
    let novo = converter(ifc_pilar(PERFIL_RETANGULAR), true);
    let r = projeto.transacao("reimportar", |tx| {
        novo.aplicar_reimportacao(tx, &mut registrar_em_memoria)
            .map_err(erro)
    });
    assert!(r.is_ok(), "reimportação recusada: {}", r.err().unwrap());
}

/// S2 (revisão 2 do PR 135): outra malha guarda o mesmo .glb como `recurso_original` (a Faxina ou a
/// quarentena fazem isso). A reimportação também não pode ser recusada.
#[test]
fn glb_citado_como_recurso_original_nao_recusa_a_reimportacao() {
    let (mut projeto, id_malha) = projeto_com_pilar_de_malha();
    projeto
        .transacao("malha com recurso original", |tx| {
            let original = tx.obter(id_malha).unwrap().recurso;
            let limpo = tx.inserir(registrar_em_memoria(b"glb limpo", "limpo.glb").unwrap());
            let mut m = tx.obter(id_malha).cloned().unwrap();
            m.nome = "outra".into();
            m.recurso = limpo;
            m.recurso_original = Some(original);
            tx.inserir(m);
            Ok(())
        })
        .expect("malha com recurso_original");
    let novo = converter(ifc_pilar(PERFIL_RETANGULAR), true);
    let r = projeto.transacao("reimportar", |tx| {
        novo.aplicar_reimportacao(tx, &mut registrar_em_memoria)
            .map_err(erro)
    });
    assert!(r.is_ok(), "reimportação recusada: {}", r.err().unwrap());
}

/// Um vão de `3 * k` blocos que preenchem a envolvente (três regiões fatiadas em eixos diferentes), a
/// pior forma para a checagem de cobertura por células (ver `formam_paralelepipedo`).
fn ifc_vao_fatiado(k: usize) -> String {
    let base = ifc_parede_com_porta("SINGLE_SWING_LEFT");
    let mut itens = Vec::new();
    let mut linhas = String::new();
    let mut n = 1000usize;
    let mut caixa = |cx: f64,
                     cy: f64,
                     dx: f64,
                     dy: f64,
                     z0: f64,
                     dz: f64,
                     linhas: &mut String|
     -> usize {
        let (sol, perf, ax2, pt2, ax3, pt3) = (n, n + 1, n + 2, n + 3, n + 4, n + 5);
        n += 6;
        linhas.push_str(&format!(
            "#{sol}=IFCEXTRUDEDAREASOLID(#{perf},#{ax3},#8,{dz:.4});\n#{perf}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{ax2},{dx:.4},{dy:.4});\n#{ax2}=IFCAXIS2PLACEMENT2D(#{pt2},$);\n#{pt2}=IFCCARTESIANPOINT(({cx:.4},{cy:.4}));\n#{ax3}=IFCAXIS2PLACEMENT3D(#{pt3},#8,#9);\n#{pt3}=IFCCARTESIANPOINT((0.,0.,{z0:.4}));\n"
        ));
        sol
    };
    let kf = k as f64;
    for i in 0..k {
        let f = i as f64;
        itens.push(caixa(
            1135.0,
            0.0,
            270.0,
            220.0,
            1050.0 * f / kf,
            1050.0 / kf,
            &mut linhas,
        ));
        let dy = 220.0 / kf;
        itens.push(caixa(
            1400.0,
            -110.0 + dy * (f + 0.5),
            260.0,
            dy,
            0.0,
            1050.0,
            &mut linhas,
        ));
        let dx = 270.0 / kf;
        itens.push(caixa(
            1530.0 + dx * (f + 0.5),
            0.0,
            dx,
            220.0,
            0.0,
            1050.0,
            &mut linhas,
        ));
    }
    let lista = itens
        .iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",");
    base.replace(
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34));",
        &format!("#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',({lista}));\n{linhas}"),
    )
}

/// S3 (revisão 2 do PR 135): o vão com 600 blocos (173 KB) levava 7,7 s em debug, e o custo cresce
/// com quase n^4. Acima do teto de itens por vão, ele vai para referência sem percorrer a cobertura
/// por células, e a conversão termina rápido.
#[test]
fn vao_com_600_blocos_vai_para_referencia_sem_custo_cubico() {
    let texto = ifc_vao_fatiado(200);
    let inicio = std::time::Instant::now();
    let c = converter(texto, false);
    let tempo = inicio.elapsed();
    assert!(
        c.aberturas.is_empty(),
        "o vão de 600 blocos não devia ser nativo"
    );
    assert!(
        tempo < std::time::Duration::from_secs(2),
        "converter o vão de 600 blocos levou {tempo:?}"
    );
}

/// S4 (revisão 2 do PR 135): a parede foi movida 1 m no arquivo novo e o vão virou L (malha). O projeto
/// fica com a parede nativa (sem duplicar), mas a prévia não a conta como mudança que se aplica (ela
/// fica como conflito, e `nada_a_aplicar` fica verdadeiro depois de aplicar), e o IR028 diz que a
/// geometria do arquivo foi descartada e qual objeto é.
#[test]
fn parede_movida_que_vira_malha_avisa_e_a_previa_converge() {
    let antes = converter(ifc_parede_com_porta("SINGLE_SWING_LEFT"), true);
    let id_parede = antes.paredes[0].0;
    let mut projeto = Projeto::novo("obra");
    projeto
        .transacao("importar", |tx| {
            antes.aplicar(tx, &mut registrar_em_memoria).map_err(erro)
        })
        .unwrap();
    let texto = ifc_parede_com_vao_em_l().replace(
        "#21=IFCLOCALPLACEMENT(#11,#7);",
        "#21=IFCLOCALPLACEMENT(#11,#200);\n#200=IFCAXIS2PLACEMENT3D(#201,#8,#9);\n#201=IFCCARTESIANPOINT((0.,1000.,0.));",
    );
    let depois = converter(texto, true);
    let previa = depois.comparar(&projeto);
    assert_eq!(
        previa.mudam.get(&TipoObjeto::Referencia),
        None,
        "a prévia conta como mudança a que não se aplica"
    );
    assert_eq!(
        previa.conflitos.get(&TipoObjeto::Referencia),
        Some(&1),
        "o conflito (malha onde o projeto tem nativo) não aparece na prévia"
    );
    let (resumo, _) = projeto
        .transacao("reimportar", |tx| {
            depois
                .aplicar_reimportacao(tx, &mut registrar_em_memoria)
                .map_err(erro)
        })
        .unwrap();
    let aviso = resumo
        .avisos
        .iter()
        .find(|a| a.codigo == "IR028")
        .expect("o IR028 sai quando a malha colide com o nativo");
    assert!(
        aviso.texto.contains("descartad"),
        "o IR028 não diz que a geometria do arquivo foi descartada: {}",
        aviso.texto
    );
    assert!(projeto.obter(id_parede).is_some(), "a parede nativa sumiu");
    assert!(
        depois.comparar(&projeto).nada_a_aplicar(),
        "depois de aplicar, a prévia ainda tem o que aplicar"
    );
}

/// Os Ids (UUID) de todos os objetos nativos de um projeto, de qualquer tipo.
fn ids_nativos(p: &Projeto) -> std::collections::HashSet<Uuid> {
    let mut ids = std::collections::HashSet::new();
    ids.extend(p.paredes().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.aberturas().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.pilares().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.vigas().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.lajes().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.coberturas().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.escadas().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.comodos().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.pisos().iter().map(|(id, _)| id.uuid()));
    ids.extend(p.forros().iter().map(|(id, _)| id.uuid()));
    ids
}

/// S5 (revisão 2 do PR 135): a ida e volta do exportador com escada e rampa do próprio Axiordos, no
/// projeto de exemplo (cômodos, pisos, forros, paredes e o resto). Nenhuma malha pode ter o Id de um
/// objeto nativo do projeto. Antes, `IfcStair` e `IfcRamp` voltavam também como malha de referência.
#[test]
fn ida_e_volta_com_escada_e_rampa_nao_duplica_nativo() {
    let (_, mut projeto, perfil, _) = exportar_exemplo(0);
    let mut niveis: Vec<(Id<modelo::Nivel>, f64)> = projeto
        .niveis()
        .iter()
        .map(|(id, n)| (id, n.elevacao))
        .collect();
    niveis.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (saida, chegada) = (niveis[0].0, niveis[niveis.len() - 1].0);
    projeto
        .transacao("escada e rampa", |tx| {
            tx.inserir(Escada {
                nivel_saida: saida,
                nivel_chegada: chegada,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(500.0, 1000.0),
                    fim: PontoPlanta::novo(3500.0, 1000.0),
                },
                largura: 1200.0,
                degraus: 16,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            tx.inserir(Escada {
                nivel_saida: saida,
                nivel_chegada: chegada,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(500.0, 3000.0),
                    fim: PontoPlanta::novo(3000.0, 3000.0),
                },
                largura: 1500.0,
                degraus: 2,
                tipo: TipoDeEscada::Rampa,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            Ok(())
        })
        .expect("escada e rampa");
    let exp = ifc::exportar(&projeto, &perfil, 1_765_000_000).expect("exportar");
    let c = converter_bytes(
        exp.arquivos["modelo.ifc"].clone(),
        &opcoes(true),
        &opcoes_conversao(),
    )
    .expect("converter");
    projeto
        .transacao("reimportar", |tx| {
            c.aplicar_reimportacao(tx, &mut registrar_em_memoria)
                .map_err(erro)
        })
        .expect("reimportar");
    let nativos = ids_nativos(&projeto);
    let duplicadas: Vec<String> = projeto
        .malhas()
        .iter()
        .filter(|(id, _)| nativos.contains(&id.uuid()))
        .map(|(_, m)| m.nome.clone())
        .collect();
    assert!(
        duplicadas.is_empty(),
        "objetos nativos que voltaram também como malha: {duplicadas:?}"
    );
}

/// A mesma porta de `ifc_parede_com_porta`, com um `IfcDoorType` (`#60`) de `OperationType` dado,
/// ligado ao elemento por um `IfcRelDefinesByType`.
fn ifc_porta_com_tipo(operacao_do_elemento: &str, operacao_do_tipo: &str) -> String {
    ifc_parede_com_porta(operacao_do_elemento).replace(
        "ENDSEC;\nEND-ISO-10303-21;",
        &format!(
            "#60=IFCDOORTYPE('0000000000000000000060',$,'Tipo',$,$,$,$,$,$,.DOOR.,.{operacao_do_tipo}.,$);\n\
#61=IFCRELDEFINESBYTYPE('0000000000000000000061',$,$,$,(#50),#60);\nENDSEC;\nEND-ISO-10303-21;"
        ),
    )
}

/// S6 (revisão 2 do PR 135): `DOUBLE_SWING_LEFT` e `DOUBLE_SWING_RIGHT` são porta de vai-e-vem de UMA
/// folha. Não podem virar porta de duas folhas (o leitor usava `starts_with("DOUBLE_")`).
#[test]
fn porta_vai_e_vem_do_ifc_nao_e_porta_de_duas_folhas() {
    for operacao in ["DOUBLE_SWING_LEFT", "DOUBLE_SWING_RIGHT"] {
        let c = converter(ifc_parede_com_porta(operacao), true);
        assert_eq!(c.aberturas.len(), 1, "{operacao}: a porta é nativa");
        let a: &Abertura = &c.aberturas[0].1;
        assert!(
            a.detalhe.as_ref().is_none_or(|d| d.folhas == 1),
            "{operacao} virou porta de {} folhas",
            a.detalhe.as_ref().map_or(0, |d| d.folhas)
        );
    }
}

/// S6 (revisão 2 do PR 135): com `OperationType` `NOTDEFINED` (ou `USERDEFINED`) no elemento, a
/// operação vem do tipo (`IfcDoorType`), como para o elemento sem valor. Antes o valor do elemento
/// ganhava, e a porta de correr do tipo saía sem detalhe, com arco de giro.
#[test]
fn porta_com_operacao_nao_definida_consulta_o_tipo() {
    for valor_do_elemento in ["NOTDEFINED", "USERDEFINED"] {
        let c = converter(
            ifc_porta_com_tipo(valor_do_elemento, "SLIDING_TO_LEFT"),
            true,
        );
        assert_eq!(
            c.aberturas.len(),
            1,
            "{valor_do_elemento}: a porta é nativa"
        );
        let a: &Abertura = &c.aberturas[0].1;
        let d = a.detalhe.as_ref().unwrap_or_else(|| {
            panic!("{valor_do_elemento}: a porta do tipo de correr saiu sem detalhe")
        });
        assert_eq!(
            (d.folha, d.folhas),
            (TipoDeFolha::Correr, 1),
            "{valor_do_elemento}: o tipo diz correr"
        );
    }
}

/// S7 (revisão 2 do PR 135): a porta de correr do projeto virou porta de giro no arquivo novo (com
/// dobradiça). Na reimportação, a folha é de giro, uma: o detalhe `Correr` do projeto não pode ficar,
/// porque a planta desenha a porta de correr e o sentido novo não aparece.
#[test]
fn porta_de_correr_que_virou_de_giro_atualiza_o_detalhe() {
    let antes = converter(ifc_parede_com_porta("SLIDING_TO_LEFT"), true);
    let id_abertura = antes.aberturas[0].0;
    let mut projeto = Projeto::novo("obra");
    projeto
        .transacao("importar", |tx| {
            antes.aplicar(tx, &mut registrar_em_memoria).map_err(erro)
        })
        .unwrap();
    let depois = converter(ifc_parede_com_porta("SINGLE_SWING_LEFT"), true);
    projeto
        .transacao("reimportar", |tx| {
            depois
                .aplicar_reimportacao(tx, &mut registrar_em_memoria)
                .map_err(erro)
        })
        .unwrap();
    let a = projeto
        .obter(id_abertura)
        .expect("a porta continua no projeto");
    assert!(a.sentido.is_some(), "a dobradiça nova não entrou");
    assert!(
        a.detalhe
            .as_ref()
            .is_none_or(|d| (d.folha, d.folhas) == (TipoDeFolha::Giro, 1)),
        "a porta de giro do arquivo ficou com o detalhe de correr do projeto: {:?}",
        a.detalhe
    );
}
