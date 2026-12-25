//! Casos de arquitetura do leitor de IFC com arquivos pequenos gerados aqui (texto STEP): o
//! sentido de abertura das portas (portas de correr e duplas não viram folha com dobradiça), e as
//! lajes e coberturas (rebaixo, cobertura e a cobertura exportada pelo próprio Axiordos).

mod comum;

use comum::opcoes;
use leitor_ifc::{Conversao, ErroAplicacao, OpcoesConversao, TipoObjeto, converter_bytes};
use modelo::{Etiqueta, Projeto};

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
            // A porta abre para a referência: a esquerda do IFC é a direita de quem olha de lá.
            dobradica: modelo::LadoPorta::Direita,
            abre_para_referencia: true,
        })
    );
    assert!(!c.avisos.iter().any(|a| a.codigo == "IR006"));
}

/// Um vão de laje: o predefinido do `IfcOpeningElement` (`.RECESS.`, `.OPENING.`), o centro do
/// vão (mm, no plano da laje), a cota local em relação à laje (mm), a profundidade (mm) e o lado do
/// vão quadrado (mm).
struct VaoDeLaje {
    predefinido: &'static str,
    x: f64,
    y: f64,
    z_local: f64,
    profundidade: f64,
    lado: f64,
}

/// Uma laje de 5000 x 4000 x 120 mm, com a face de cima em 2800 mm (a base em 2680 mm), num
/// pavimento em 0, com os vãos `vaos` (`IfcRelVoidsElement`).
fn ifc_laje_com_vaos(vaos: &[VaoDeLaje]) -> String {
    let mut texto = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\n\
FILE_NAME('l.ifc','2026-12-10T00:00:00',('a'),('o'),'x','x','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#2),#3);\n\
#2=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);\n\
#3=IFCUNITASSIGNMENT((#5));\n#4=IFCAXIS2PLACEMENT3D(#6,$,$);\n\
#5=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#6=IFCCARTESIANPOINT((0.,0.,0.));\n\
#7=IFCAXIS2PLACEMENT3D(#6,#8,#9);\n#8=IFCDIRECTION((0.,0.,1.));\n#9=IFCDIRECTION((1.,0.,0.));\n\
#10=IFCBUILDINGSTOREY('0000000000000000000010',$,'Terreo',$,$,#11,$,$,.ELEMENT.,0.);\n\
#11=IFCLOCALPLACEMENT($,#7);\n\
#60=IFCSLAB('0000000000000000000060',$,'Laje 1',$,$,#61,#62,$,.FLOOR.);\n\
#61=IFCLOCALPLACEMENT(#11,#63);\n#63=IFCAXIS2PLACEMENT3D(#64,$,$);\n#64=IFCCARTESIANPOINT((0.,0.,2680.));\n\
#62=IFCPRODUCTDEFINITIONSHAPE($,$,(#65));\n\
#65=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#66));\n\
#66=IFCEXTRUDEDAREASOLID(#67,#7,#8,120.);\n\
#67=IFCRECTANGLEPROFILEDEF(.AREA.,$,#68,5000.,4000.);\n#68=IFCAXIS2PLACEMENT2D(#69,$);\n\
#69=IFCCARTESIANPOINT((2500.,2000.));\n\
#91=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000091',$,$,$,(#60),#10);\n",
    );
    for (i, v) in vaos.iter().enumerate() {
        let k = 100 + 10 * i;
        let rel = 9000 + i;
        texto.push_str(&format!(
            "#{k}=IFCOPENINGELEMENT('{k:022}',$,'Vao {i}',$,$,#{a},#{b},$,.{p}.);\n\
#{a}=IFCLOCALPLACEMENT(#61,#{c});\n#{c}=IFCAXIS2PLACEMENT3D(#{d},$,$);\n#{d}=IFCCARTESIANPOINT(({x:.1},{y:.1},{z:.1}));\n\
#{b}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{e}));\n\
#{e}=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#{f}));\n\
#{f}=IFCEXTRUDEDAREASOLID(#{g},#7,#8,{prof:.1});\n\
#{g}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{h},{lado:.1},{lado:.1});\n#{h}=IFCAXIS2PLACEMENT2D(#{j},$);\n\
#{j}=IFCCARTESIANPOINT((0.,0.));\n\
#{rel}=IFCRELVOIDSELEMENT('{rel:022}',$,$,$,#60,#{k});\n",
            a = k + 1,
            b = k + 2,
            c = k + 3,
            d = k + 4,
            e = k + 5,
            f = k + 6,
            g = k + 7,
            h = k + 8,
            j = k + 9,
            p = v.predefinido,
            x = v.x,
            y = v.y,
            z = v.z_local,
            prof = v.profundidade,
            lado = v.lado,
        ));
    }
    texto.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    texto
}

/// Um rebaixo (`.RECESS.`, 60 mm do topo da laje, que não atravessa a espessura) não vira furo
/// passante: a laje segue nativa, sem vão, e sai o aviso IR024. O rebaixo fica de fora (ignorado).
#[test]
fn rebaixo_nao_vira_furo_passante() {
    let c = converter_texto(ifc_laje_com_vaos(&[VaoDeLaje {
        predefinido: "RECESS",
        x: 1000.0,
        y: 1000.0,
        z_local: 60.0,
        profundidade: 60.0,
        lado: 800.0,
    }]));
    assert_eq!(c.lajes.len(), 1, "a laje segue nativa");
    assert!(
        c.lajes[0].1.aberturas.is_empty(),
        "o rebaixo não pode virar furo"
    );
    assert!(
        c.avisos.iter().any(|a| a.codigo == "IR024"),
        "{:?}",
        c.avisos
    );
    let cont = &c.relatorio.contagens["IFCOPENINGELEMENT"];
    assert_eq!((cont.nativos, cont.ignorados), (0, 1), "{cont:?}");
}

/// Vão que atravessa a espessura inteira da laje (com o rebaixo ao lado) continua furo passante,
/// e o rebaixo continua de fora.
#[test]
fn vao_que_atravessa_a_laje_vira_furo_e_o_rebaixo_fica_de_fora() {
    let c = converter_texto(ifc_laje_com_vaos(&[
        VaoDeLaje {
            predefinido: "OPENING",
            x: 3000.0,
            y: 2000.0,
            z_local: -80.0,
            profundidade: 300.0,
            lado: 800.0,
        },
        VaoDeLaje {
            predefinido: "RECESS",
            x: 1000.0,
            y: 1000.0,
            z_local: 60.0,
            profundidade: 60.0,
            lado: 800.0,
        },
    ]));
    assert_eq!(c.lajes.len(), 1);
    assert_eq!(c.lajes[0].1.aberturas.len(), 1, "só o vão passante");
    assert!(c.avisos.iter().any(|a| a.codigo == "IR024"));
}

/// `n` vãos passantes de 100 mm, em grade de 40 colunas, dentro da laje de 5 x 4 m.
fn vaos_passantes(n: usize) -> Vec<VaoDeLaje> {
    (0..n)
        .map(|i| VaoDeLaje {
            predefinido: "OPENING",
            x: 150.0 + (i % 40) as f64 * 120.0,
            y: 150.0 + (i / 40) as f64 * 120.0,
            z_local: -80.0,
            profundidade: 300.0,
            lado: 100.0,
        })
        .collect()
}

/// O teto de vãos por laje (256, `MAX_ABERTURAS_POR_LAJE`): no teto a laje segue nativa com os
/// vãos; com um a mais, a laje vai para referência (a validação do modelo recusaria o projeto).
#[test]
fn laje_com_vaos_demais_vai_para_referencia_e_no_teto_fica_nativa() {
    let no_teto = converter_texto(ifc_laje_com_vaos(&vaos_passantes(256)));
    assert_eq!(no_teto.lajes.len(), 1, "no teto, a laje é nativa");
    assert_eq!(no_teto.lajes[0].1.aberturas.len(), 256);

    let demais = converter_texto(ifc_laje_com_vaos(&vaos_passantes(257)));
    assert!(demais.lajes.is_empty(), "257 vãos: a laje não é nativa");
    assert!(
        demais
            .pendentes_de_referencia
            .iter()
            .any(|p| p.tipo_ifc == "IFCSLAB"),
        "a laje vai para referência"
    );
}

/// O pavimento de `ifc_laje_com_vaos` (sem vãos) com um pilar de 2800 mm, GlobalId `...0300`, no
/// ponto (1000, 1000), com o perfil `perfil` (entidades de perfil com os ids #307 a #309).
fn ifc_pavimento_com_pilar(perfil: &str) -> String {
    let base = ifc_laje_com_vaos(&[]);
    let corpo = base.trim_end_matches("ENDSEC;\nEND-ISO-10303-21;\n");
    format!(
        "{corpo}#300=IFCCOLUMN('0000000000000000000300',$,'P1',$,$,#301,#302,$,.COLUMN.);\n\
#301=IFCLOCALPLACEMENT(#11,#303);\n#303=IFCAXIS2PLACEMENT3D(#304,$,$);\n#304=IFCCARTESIANPOINT((1000.,1000.,0.));\n\
#302=IFCPRODUCTDEFINITIONSHAPE($,$,(#305));\n#305=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#306));\n\
#306=IFCEXTRUDEDAREASOLID(#307,#7,#8,2800.);\n{perfil}\
#310=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000310',$,$,$,(#300),#10);\nENDSEC;\nEND-ISO-10303-21;\n"
    )
}

const PERFIL_RETANGULAR: &str = "#307=IFCRECTANGLEPROFILEDEF(.AREA.,$,#308,300.,300.);\n\
#308=IFCAXIS2PLACEMENT2D(#309,$);\n#309=IFCCARTESIANPOINT((0.,0.));\n";
/// Perfil em I: o leitor não tem o pilar nativo com ele, então o pilar vai para malha de referência.
const PERFIL_I: &str = "#307=IFCISHAPEPROFILEDEF(.AREA.,$,#308,300.,300.,10.,15.,$,$,$,$,$);\n\
#308=IFCAXIS2PLACEMENT2D(#309,$);\n#309=IFCCARTESIANPOINT((0.,0.));\n";

fn erro_da_aplicacao(e: ErroAplicacao<std::convert::Infallible>) -> modelo::Erro {
    match e {
        ErroAplicacao::Modelo(m) => m,
        ErroAplicacao::Registro(nunca) => match nunca {},
    }
}

/// Um pilar que a importação antiga trouxe como malha de referência (com o Id do GlobalId) e que a
/// reimportação agora traz como pilar nativo: o pilar entra no lugar da malha. Não sobram duas
/// cópias (a validação passa, mas o elemento apareceria duas vezes no 3D e na exportação).
#[test]
fn pilar_que_era_malha_e_reimportado_troca_a_malha_sem_duplicar() {
    let antigo = converter_texto(ifc_pavimento_com_pilar(PERFIL_I));
    assert!(antigo.pilares.is_empty(), "o perfil em I não é nativo");
    assert_eq!(
        antigo.referencias.len(),
        1,
        "o pilar vai para malha de referência"
    );
    let id_da_malha = antigo.referencias[0].id;

    let mut projeto = Projeto::novo("obra");
    projeto
        .transacao("importar do jeito antigo", |tx| {
            antigo
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(erro_da_aplicacao)
        })
        .expect("importar o arquivo antigo");
    projeto
        .validar()
        .expect("o projeto antigo passa na validação");
    assert!(projeto.obter(id_da_malha).is_some());

    let novo = converter_texto(ifc_pavimento_com_pilar(PERFIL_RETANGULAR));
    assert_eq!(novo.pilares.len(), 1, "agora o pilar é nativo");
    let id_do_pilar = novo.pilares[0].0;
    assert_eq!(
        id_do_pilar.uuid(),
        id_da_malha.uuid(),
        "mesmo GlobalId, mesmo Id"
    );

    let previa = novo.comparar(&projeto);
    assert_eq!(previa.mudam.get(&TipoObjeto::Pilar), Some(&1), "{previa:?}");

    let (resumo, _) = projeto
        .transacao("reimportar", |tx| {
            novo.aplicar_reimportacao(tx, &mut |bytes, nome| {
                comum::registrar_em_memoria(bytes, nome)
            })
            .map_err(erro_da_aplicacao)
        })
        .expect("reimportar");
    projeto
        .validar()
        .expect("o projeto reimportado passa na validação");
    assert!(
        projeto.obter(id_do_pilar).is_some(),
        "o pilar nativo entrou"
    );
    assert!(projeto.obter(id_da_malha).is_none(), "a malha saiu");
    assert!(
        resumo.avisos.iter().any(|a| a.codigo == "IR025"),
        "{:?}",
        resumo.avisos
    );
    assert!(
        novo.comparar(&projeto).nada_a_aplicar(),
        "segunda reimportação não muda nada"
    );
}

/// O nome que a pessoa deu ao pilar sobrevive à reimportação do mesmo arquivo (e a prévia não mostra
/// o pilar como mudança por causa do nome).
#[test]
fn reimportacao_mantem_o_nome_renomeado_do_pilar() {
    let arquivo = converter_texto(ifc_pavimento_com_pilar(PERFIL_RETANGULAR));
    let id_do_pilar = arquivo.pilares[0].0;
    let mut projeto = Projeto::novo("obra");
    projeto
        .transacao("importar", |tx| {
            arquivo
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(erro_da_aplicacao)
        })
        .expect("importar");
    projeto
        .transacao("renomear o pilar", |tx| {
            tx.alterar(id_do_pilar, |p| p.nome = "Coluna do eixo 3".to_owned())
                .map(drop)
        })
        .expect("renomear");

    let de_novo = converter_texto(ifc_pavimento_com_pilar(PERFIL_RETANGULAR));
    let previa = de_novo.comparar(&projeto);
    assert_eq!(previa.mudam.get(&TipoObjeto::Pilar), None, "{previa:?}");
    projeto
        .transacao("reimportar", |tx| {
            de_novo
                .aplicar_reimportacao(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(erro_da_aplicacao)
        })
        .expect("reimportar");
    projeto
        .validar()
        .expect("o projeto reimportado passa na validação");
    assert_eq!(
        projeto.obter(id_do_pilar).map(|p| p.nome.as_str()),
        Some("Coluna do eixo 3")
    );
}

/// A porta de giro de `ifc_parede_com_porta`, com o vão em dois itens que formam um L (800 x 220 e
/// 400 x 220 mm, com alturas de 1050 e 500 mm) em vez de um bloco.
fn ifc_parede_com_vao_em_l() -> String {
    let base = ifc_parede_com_porta("SINGLE_SWING_LEFT");
    let antigo = "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34));";
    assert!(base.contains(antigo), "a fixture mudou");
    base.replace(
        antigo,
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34,#35));\n\
#35=IFCEXTRUDEDAREASOLID(#37,#7,#8,500.);\n#37=IFCRECTANGLEPROFILEDEF(.AREA.,$,#43,400.,220.);\n\
#43=IFCAXIS2PLACEMENT2D(#44,$);\n#44=IFCCARTESIANPOINT((2000.,0.));",
    )
}

/// Um vão com dois itens em L não é um bloco: a envolvente sairia maior que o vão. Não vira abertura
/// nativa (a parede vai para referência com o vão, IR018).
#[test]
fn vao_com_varios_itens_em_l_nao_vira_abertura_com_a_envolvente() {
    let c = converter_texto(ifc_parede_com_vao_em_l());
    assert!(
        c.aberturas.is_empty(),
        "a envolvente de um L não é o vão: {:?}",
        c.aberturas
            .iter()
            .map(|a| (a.1.largura, a.1.altura))
            .collect::<Vec<_>>()
    );
}

/// Laje de cobertura (`.ROOF.`) não é laje estrutural: não vira `Laje`, e vai como malha de referência
/// com o aviso IR027 (R2: a geometria não some). Só a ida e volta do Axiordos a deixa de fora, com o
/// projeto já tendo a cobertura (teste em `revisao_pr135.rs`).
#[test]
fn laje_de_cobertura_nao_vira_laje_mas_vira_malha_com_aviso() {
    let texto = ifc_laje_com_vaos(&[]).replace(".FLOOR.", ".ROOF.");
    let c = converter_texto(texto);
    assert!(c.lajes.is_empty(), "cobertura virou laje");
    assert_eq!(
        c.pendentes_de_referencia.len(),
        1,
        "a cobertura tem de virar malha de referência"
    );
    assert!(
        c.avisos.iter().any(|a| a.codigo == "IR027"),
        "{:?}",
        c.avisos
    );
}

/// Laje agregada a um `IfcRoof` (a cobertura de um IFC de terceiros) também não vira laje, mesmo com o
/// `PredefinedType` genérico: vai como malha de referência com o aviso IR027.
#[test]
fn laje_agregada_a_ifcroof_vai_como_malha_com_aviso() {
    let texto = ifc_laje_com_vaos(&[])
        .replace(".FLOOR.", ".NOTDEFINED.")
        .replace(
            "ENDSEC;\nEND-ISO-10303-21;\n",
            "#120=IFCROOF('0000000000000000000120',$,'Cobertura 1',$,$,#11,$,$,.FLAT_ROOF.);\n\
#121=IFCRELAGGREGATES('0000000000000000000121',$,$,$,#120,(#60));\nENDSEC;\nEND-ISO-10303-21;\n",
        );
    let c = converter_texto(texto);
    assert!(c.lajes.is_empty(), "a laje da cobertura virou laje");
    assert_eq!(
        c.pendentes_de_referencia.len(),
        1,
        "a laje da cobertura tem de virar malha de referência"
    );
    assert!(
        c.avisos.iter().any(|a| a.codigo == "IR027"),
        "{:?}",
        c.avisos
    );
}

/// R7 (I1, lado da malha): quando a malha trocada por pilar nativo tem nome e etiquetas dados pela
/// pessoa, eles passam ao pilar, e o .glb da malha não fica no projeto sem quem o cite. O aviso IR025
/// traz o nome do projeto, não o do arquivo.
#[test]
fn troca_de_malha_por_nativo_leva_nome_e_etiquetas_e_tira_o_glb() {
    let antigo = converter_texto(ifc_pavimento_com_pilar(PERFIL_I));
    let id_da_malha = antigo.referencias[0].id;
    let mut projeto = Projeto::novo("obra");
    projeto
        .transacao("importar do jeito antigo", |tx| {
            antigo
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(erro_da_aplicacao)
        })
        .expect("importar o arquivo antigo");
    assert_eq!(
        projeto.recursos().iter().count(),
        1,
        "a malha tem o seu .glb"
    );

    projeto
        .transacao("renomear a malha e etiquetar", |tx| {
            let etiqueta = tx.inserir(Etiqueta {
                nome: "Estrutura".into(),
                cor: [200, 0, 0],
                visivel: true,
            });
            let mut malha = tx.obter(id_da_malha).cloned().expect("a malha do pilar");
            malha.nome = "Pilar do eixo 3 (renomeado)".into();
            malha.etiquetas = vec![etiqueta];
            tx.substituir(id_da_malha, malha)
        })
        .expect("renomear a malha");

    let novo = converter_texto(ifc_pavimento_com_pilar(PERFIL_RETANGULAR));
    let id_do_pilar = novo.pilares[0].0;
    let (resumo, _) = projeto
        .transacao("reimportar", |tx| {
            novo.aplicar_reimportacao(tx, &mut |bytes, nome| {
                comum::registrar_em_memoria(bytes, nome)
            })
            .map_err(erro_da_aplicacao)
        })
        .expect("reimportar");

    let pilar = projeto.obter(id_do_pilar).expect("o pilar nativo entrou");
    assert_eq!(
        pilar.nome, "Pilar do eixo 3 (renomeado)",
        "o nome da pessoa se perdeu"
    );
    assert_eq!(
        pilar.etiquetas.len(),
        1,
        "as etiquetas da malha se perderam"
    );
    assert_eq!(
        projeto.obter(pilar.etiquetas[0]).map(|e| e.nome.as_str()),
        Some("Estrutura")
    );
    assert!(
        resumo.avisos.iter().any(
            |a| a.codigo == "IR025" && a.nome.as_deref() == Some("Pilar do eixo 3 (renomeado)")
        ),
        "{:?}",
        resumo.avisos
    );
    assert_eq!(
        projeto.recursos().iter().count(),
        0,
        "o .glb da malha trocada ficou sem dono no projeto"
    );
    projeto
        .validar()
        .expect("o projeto reimportado passa na validação");
}
