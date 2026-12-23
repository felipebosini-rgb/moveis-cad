//! Reimportação (etapa 2 do leitor de IFC): a comparação por Id (GlobalId) e a aplicação sobre um
//! projeto que já tem o arquivo. O que se confere: a prévia não muda o projeto; reimportar o mesmo
//! arquivo não cria objetos nem avisos; uma mudança do projeto volta ao que o arquivo diz; o que a
//! pessoa reagrupou (ambiente) e etiquetou fica; e o filtro de níveis mantém o que está ligado a eles.

mod comum;

use comum::{aplicar_e_validar, exportar_exemplo, opcoes};
use leitor_ifc::{Conversao, OpcoesConversao, TipoObjeto, converter_bytes};
use modelo::{
    Ambiente, Comodo, Fase, Id, Medida, MedidaTravada, Parede, PontoPlanta, Projeto, TipoMaterial,
};

/// Converte o IFC do exportador (perfil `indice`) e devolve a conversão com o projeto de origem.
fn converter_exemplo(indice: usize) -> (Conversao, Projeto) {
    let (ifc, projeto, _perfil, _exportacao) = exportar_exemplo(indice);
    let conversao = converter_bytes(
        ifc,
        &opcoes(false),
        &OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            ..OpcoesConversao::default()
        },
    )
    .expect("converter o IFC do exportador");
    (conversao, projeto)
}

/// Aplica a conversão como reimportação no `projeto` e valida o resultado.
fn reimportar(projeto: &mut Projeto, conversao: &Conversao) -> leitor_ifc::ResumoAplicacao {
    let (resumo, _) = projeto
        .transacao("reimportar IFC", |tx| {
            conversao
                .aplicar_reimportacao(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("reimportar numa transação");
    projeto
        .validar()
        .expect("o projeto reimportado passa na validação");
    resumo
}

fn total_de_objetos(conversao: &Conversao) -> usize {
    conversao.niveis.len()
        + conversao.ambientes.len()
        + conversao.comodos.len()
        + conversao.paredes.len()
        + conversao.aberturas.len()
        + conversao.pisos.len()
        + conversao.forros.len()
        + conversao.referencias.len()
}

#[test]
fn comparacao_com_projeto_vazio_so_tem_entradas_e_a_aplicacao_passa() {
    let (conversao, _) = converter_exemplo(0);
    let comparacao = conversao.comparar(&modelo::Projeto::novo("vazio"));
    assert_eq!(comparacao.total_mudam(), 0);
    assert_eq!(comparacao.mantidos, 0);
    assert_eq!(comparacao.total_entram(), total_de_objetos(&conversao));
    assert!(!comparacao.nada_a_aplicar());
    aplicar_e_validar("perfil 0", &conversao).expect("aplicar sobre o projeto vazio");
}

#[test]
fn reimportar_o_mesmo_arquivo_nao_muda_nem_duplica_nada() {
    let (conversao, _) = converter_exemplo(0);
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            conversao
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("primeira importação");
    let paredes_antes = projeto.paredes().len();
    let objetos_antes = projeto.niveis().len() + projeto.comodos().len() + projeto.malhas().len();

    let comparacao = conversao.comparar(&projeto);
    assert!(comparacao.nada_a_aplicar(), "{comparacao:?}");
    assert_eq!(comparacao.mantidos, total_de_objetos(&conversao));

    let resumo = reimportar(&mut projeto, &conversao);
    assert_eq!(resumo.atualizados, 0);
    assert_eq!(resumo.reatribuidos, 0);
    assert!(resumo.avisos.is_empty(), "nenhum IR012 na reimportação");
    assert_eq!(projeto.paredes().len(), paredes_antes);
    assert_eq!(
        projeto.niveis().len() + projeto.comodos().len() + projeto.malhas().len(),
        objetos_antes
    );
}

#[test]
fn mudanca_do_projeto_volta_ao_que_o_arquivo_diz_e_o_reagrupamento_fica() {
    let (conversao, _) = converter_exemplo(0);
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            conversao
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("primeira importação");

    // A pessoa cria outro ambiente e leva uma parede para ele; e muda a espessura de outra.
    let ids_paredes: Vec<Id<Parede>> = projeto.paredes().iter().map(|(id, _)| id).collect();
    let (parede_reagrupada, parede_editada) = (ids_paredes[0], ids_paredes[1]);
    let (novo_ambiente, _) = projeto
        .transacao("reagrupar", |tx| {
            let novo = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Reagrupado".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            tx.alterar(parede_reagrupada, |p| p.ambiente = novo)?;
            tx.alterar(parede_editada, |p| p.espessura += 37.0)?;
            Ok(novo)
        })
        .expect("editar o projeto");

    // O arquivo não mudou: só a parede editada aparece como mudança; a reagrupada fica igual.
    let comparacao = conversao.comparar(&projeto);
    assert_eq!(comparacao.total_entram(), 0);
    assert_eq!(comparacao.total_mudam(), 1, "{comparacao:?}");
    assert_eq!(comparacao.mudam.get(&TipoObjeto::Parede), Some(&1));

    let resumo = reimportar(&mut projeto, &conversao);
    assert_eq!(resumo.atualizados, 1);
    assert_eq!(resumo.reatribuidos, 0);
    // A parede editada volta ao valor do arquivo; a reagrupada continua no ambiente novo.
    let original = conversao
        .paredes
        .iter()
        .find(|(id, _)| *id == parede_editada)
        .map(|(_, p)| p.espessura)
        .expect("a parede está no arquivo");
    assert_eq!(
        projeto.paredes().obter(parede_editada).map(|p| p.espessura),
        Some(original)
    );
    assert_eq!(
        projeto
            .paredes()
            .obter(parede_reagrupada)
            .map(|p| p.ambiente),
        Some(novo_ambiente)
    );
}

#[test]
fn so_niveis_mantem_so_o_que_esta_nos_niveis_escolhidos() {
    let (conversao, _) = converter_exemplo(0);
    let Some((nivel, _)) = conversao.niveis.first() else {
        panic!("o exemplo tem pelo menos um nível");
    };
    let filtrada = conversao.so_niveis(&[*nivel]);
    assert_eq!(filtrada.niveis.len(), 1);
    let ambientes: Vec<Id<Ambiente>> = filtrada.ambientes.iter().map(|(id, _)| *id).collect();
    assert!(
        filtrada
            .paredes
            .iter()
            .all(|(_, p)| ambientes.contains(&p.ambiente))
    );
    assert!(filtrada.comodos.iter().all(|(_, c)| c.nivel == *nivel));
    assert!(filtrada.paredes.len() <= conversao.paredes.len());
    // O filtro, sozinho, fica válido na aplicação.
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            filtrada
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("aplicar o filtro");
    projeto.validar().expect("o filtro passa na validação");
}

/// O mesmo IFC com todos os números express somados a 1000 (o programa renumerou o arquivo): o
/// conteúdo é o mesmo, então a reimportação não pode criar nada novo.
fn renumerar(ifc: &[u8]) -> Vec<u8> {
    let texto = String::from_utf8(ifc.to_vec()).expect("IFC em texto");
    let mut saida = String::with_capacity(texto.len() + 1024);
    let mut digitos = String::new();
    let mut apos_hash = false;
    for c in texto.chars() {
        if apos_hash && c.is_ascii_digit() {
            digitos.push(c);
            continue;
        }
        if apos_hash {
            let n: u64 = digitos.parse().expect("número express");
            saida.push_str(&(n + 1000).to_string());
            digitos.clear();
            apos_hash = false;
        }
        if c == '#' {
            apos_hash = true;
            saida.push('#');
            continue;
        }
        saida.push(c);
    }
    saida.into_bytes()
}

#[test]
fn renumerar_o_arquivo_nao_cria_objetos_novos_na_reimportacao() {
    let (ifc, _, _, _) = exportar_exemplo(0);
    let original = converter_bytes(
        ifc.clone(),
        &opcoes(false),
        &OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            ..OpcoesConversao::default()
        },
    )
    .expect("converter o original");
    let renumerado = converter_bytes(
        renumerar(&ifc),
        &opcoes(false),
        &OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            ..OpcoesConversao::default()
        },
    )
    .expect("converter o renumerado");
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            original
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("primeira importação");
    let ambientes_antes = projeto.ambientes().len();
    let comparacao = renumerado.comparar(&projeto);
    assert_eq!(comparacao.total_entram(), 0, "{comparacao:?}");
    assert_eq!(comparacao.total_mudam(), 0, "{comparacao:?}");
    reimportar(&mut projeto, &renumerado);
    assert_eq!(projeto.ambientes().len(), ambientes_antes);
}

/// Monta um IFC4 mínimo com um pavimento (pé-direito via `Axiordos.PeDireito`), um cômodo, uma
/// parede e uma porta. `status_parede` e `status_porta` são opcionais (`Pset_*Common.Status`).
fn ifc_minimo_reimportacao(
    pe_direito_mm: f64,
    status_parede: Option<&str>,
    status_porta: Option<&str>,
) -> Vec<u8> {
    let mut extras = String::new();
    let mut next_id = 300u32;
    let mut add_status = |alvo: u32, pset_nome: &str, status: &str| {
        let prop_id = next_id;
        let pset_id = next_id + 1;
        let rel_id = next_id + 2;
        next_id += 3;
        extras.push_str(&format!(
            "#{prop_id}=IFCPROPERTYSINGLEVALUE('Status',$,IFCLABEL('{status}'),$);\n\
#{pset_id}=IFCPROPERTYSET('2Status{pset_id:015}',#2,'{pset_nome}',$,(#{prop_id}));\n\
#{rel_id}=IFCRELDEFINESBYPROPERTIES('3RelSt{rel_id:016}',#2,$,$,(#{alvo}),#{pset_id});\n"
        ));
    };
    if let Some(st) = status_parede {
        add_status(70, "Pset_WallCommon", st);
    }
    if let Some(st) = status_porta {
        add_status(90, "Pset_DoorCommon", st);
    }
    let texto = format!(
        "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');
FILE_NAME('teste.ifc','2026-01-01T00:00:00',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0Proj00000000000000001',#2,'Projeto',$,$,$,$,(#10),#15);
#2=IFCOWNERHISTORY(#3,#4,$,.NOCHANGE.,$,$,$,0);
#3=IFCPERSONANDORGANIZATION(#5,#6,$);
#4=IFCAPPLICATION(#6,'1','Teste','Teste');
#5=IFCPERSON($,'Teste',$,$,$,$,$,$);
#6=IFCORGANIZATION($,'Teste',$,$,$);
#10=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#11,$);
#11=IFCAXIS2PLACEMENT3D(#12,#13,#14);
#12=IFCCARTESIANPOINT((0.,0.,0.));
#13=IFCDIRECTION((0.,0.,1.));
#14=IFCDIRECTION((1.,0.,0.));
#15=IFCUNITASSIGNMENT((#20));
#20=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#30=IFCSITE('0Site00000000000000001',#2,'Site',$,$,#31,$,$,.ELEMENT.,$,$,$,$,$);
#31=IFCLOCALPLACEMENT($,#11);
#32=IFCBUILDING('0Bldg00000000000000001',#2,'Edificio',$,$,#33,$,$,.ELEMENT.,$,$,$);
#33=IFCLOCALPLACEMENT(#31,#11);
#34=IFCBUILDINGSTOREY('0Stor00000000000000001',#2,'Terreo',$,$,#35,$,$,.ELEMENT.,0.);
#35=IFCLOCALPLACEMENT(#33,#11);
#36=IFCRELAGGREGATES('0Agg000000000000000001',#2,$,$,#1,(#30));
#37=IFCRELAGGREGATES('0Agg000000000000000002',#2,$,$,#30,(#32));
#38=IFCRELAGGREGATES('0Agg000000000000000003',#2,$,$,#32,(#34));
#40=IFCPROPERTYSINGLEVALUE('PeDireito',$,IFCLENGTHMEASURE({pe_direito_mm:.1}),$);
#41=IFCPROPERTYSET('0PsetPe000000000000001',#2,'Axiordos',$,(#40));
#42=IFCRELDEFINESBYPROPERTIES('0RelPe0000000000000001',#2,$,$,(#34),#41);
#50=IFCSPACE('0Spac00000000000000001',#2,'Sala',$,$,#51,#52,'Sala',.ELEMENT.,.INTERNAL.,$);
#51=IFCLOCALPLACEMENT(#35,#11);
#52=IFCPRODUCTDEFINITIONSHAPE($,$,(#53));
#53=IFCSHAPEREPRESENTATION(#10,'Body','SweptSolid',(#54));
#54=IFCEXTRUDEDAREASOLID(#55,#11,#13,{pe_direito_mm:.1});
#55=IFCRECTANGLEPROFILEDEF(.AREA.,$,#56,4000.,3000.);
#56=IFCAXIS2PLACEMENT2D(#57,$);
#57=IFCCARTESIANPOINT((2000.,1500.));
#58=IFCRELAGGREGATES('0Agg000000000000000004',#2,$,$,#34,(#50));
#70=IFCWALLSTANDARDCASE('0Wall00000000000000001',#2,'Parede 1',$,$,#71,#72,$);
#71=IFCLOCALPLACEMENT(#35,#11);
#72=IFCPRODUCTDEFINITIONSHAPE($,$,(#73));
#73=IFCSHAPEREPRESENTATION(#10,'Body','SweptSolid',(#74));
#74=IFCEXTRUDEDAREASOLID(#75,#11,#13,2700.);
#75=IFCRECTANGLEPROFILEDEF(.AREA.,$,#76,4000.,200.);
#76=IFCAXIS2PLACEMENT2D(#77,$);
#77=IFCCARTESIANPOINT((2000.,0.));
#78=IFCRELCONTAINEDINSPATIALSTRUCTURE('0RelC00000000000000001',#2,$,$,(#70),#34);
#80=IFCOPENINGELEMENT('0Open00000000000000001',#2,'Vao 1',$,$,#81,#82,$);
#81=IFCLOCALPLACEMENT(#71,#85);
#85=IFCAXIS2PLACEMENT3D(#86,#13,#14);
#86=IFCCARTESIANPOINT((1500.,0.,0.));
#82=IFCPRODUCTDEFINITIONSHAPE($,$,(#83));
#83=IFCSHAPEREPRESENTATION(#10,'Body','SweptSolid',(#84));
#84=IFCEXTRUDEDAREASOLID(#87,#11,#13,2100.);
#87=IFCRECTANGLEPROFILEDEF(.AREA.,$,#88,800.,200.);
#88=IFCAXIS2PLACEMENT2D(#59,$);
#59=IFCCARTESIANPOINT((0.,0.));
#89=IFCRELVOIDSELEMENT('0Void00000000000000001',#2,$,$,#70,#80);
#90=IFCDOOR('0Door00000000000000001',#2,'Porta 1',$,$,#91,$,$,2100.,800.);
#91=IFCLOCALPLACEMENT(#81,#11);
#92=IFCRELFILLSELEMENT('0Fill00000000000000001',#2,$,$,#80,#90);
{extras}ENDSEC;
END-ISO-10303-21;
"
    );
    texto.into_bytes()
}

#[test]
fn reimportacao_sem_status_preserva_fase_do_projeto_e_com_status_atualiza() {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    };
    let sem_status = converter_bytes(
        ifc_minimo_reimportacao(2700.0, None, None),
        &opcoes(false),
        &oc,
    )
    .expect("converter IFC sem Status");
    assert_eq!(sem_status.paredes.len(), 1);
    assert_eq!(sem_status.aberturas.len(), 1);
    assert_eq!(sem_status.paredes[0].1.fase, Fase::Existente);
    assert_eq!(sem_status.aberturas[0].1.fase, Fase::Existente);

    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            sem_status
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("importação inicial");

    let id_parede = sem_status.paredes[0].0;
    let id_abertura = sem_status.aberturas[0].0;
    projeto
        .transacao("marcar fases no programa", |tx| {
            tx.alterar(id_parede, |p| p.fase = Fase::Demolir)?;
            tx.alterar(id_abertura, |a| a.fase = Fase::Construir)?;
            Ok(())
        })
        .expect("alterar fases no projeto");

    // Reimporta o mesmo IFC sem Status: a fase marcada no programa não pode ser sobrescrita.
    let comparacao = sem_status.comparar(&projeto);
    assert!(
        comparacao.nada_a_aplicar(),
        "arquivo sem Status não deve sobrescrever fase: {comparacao:?}"
    );
    let resumo = reimportar(&mut projeto, &sem_status);
    assert_eq!(resumo.atualizados, 0);
    assert_eq!(
        projeto.paredes().obter(id_parede).map(|p| p.fase),
        Some(Fase::Demolir)
    );
    assert_eq!(
        projeto.aberturas().obter(id_abertura).map(|a| a.fase),
        Some(Fase::Construir)
    );

    // Agora o IFC traz Status explícito: deve detectar mudança e atualizar no projeto.
    let com_status = converter_bytes(
        ifc_minimo_reimportacao(2700.0, Some("NEW"), Some("EXISTING")),
        &opcoes(false),
        &oc,
    )
    .expect("converter IFC com Status");
    let comparacao = com_status.comparar(&projeto);
    assert_eq!(comparacao.mudam.get(&TipoObjeto::Parede), Some(&1));
    assert_eq!(comparacao.mudam.get(&TipoObjeto::Abertura), Some(&1));

    let resumo = reimportar(&mut projeto, &com_status);
    assert_eq!(resumo.atualizados, 2);
    assert_eq!(
        projeto.paredes().obter(id_parede).map(|p| p.fase),
        Some(Fase::Construir)
    );
    assert_eq!(
        projeto.aberturas().obter(id_abertura).map(|a| a.fase),
        Some(Fase::Existente)
    );
}

#[test]
fn reimportacao_atualiza_pe_direito_do_ambiente_quando_pavimento_muda() {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    };
    let inicial = converter_bytes(
        ifc_minimo_reimportacao(2700.0, None, None),
        &opcoes(false),
        &oc,
    )
    .expect("converter IFC inicial");
    assert_eq!(inicial.niveis.len(), 1);
    assert_eq!(inicial.ambientes.len(), 2);

    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            inicial
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("importação inicial");

    // Renomeia um dos ambientes no projeto para confirmar que o nome continua preservado.
    let id_ambiente_sala = inicial.ambientes[0].0;
    projeto
        .transacao("renomear ambiente", |tx| {
            tx.alterar(id_ambiente_sala, |a| a.nome = "Sala Editada".into())
        })
        .expect("renomear ambiente");

    // Na nova versão do IFC, a altura do pavimento sobe para 3200 mm.
    let atualizado = converter_bytes(
        ifc_minimo_reimportacao(3200.0, None, None),
        &opcoes(false),
        &oc,
    )
    .expect("converter IFC atualizado");

    // Contrato (M8): o pé-direito do ambiente é do projeto (pode ter sido editado). O do pavimento
    // segue o arquivo; o do ambiente não muda, e a aplicação avisa (IR026).
    let comparacao = atualizado.comparar(&projeto);
    assert_eq!(comparacao.mudam.get(&TipoObjeto::Nivel), Some(&1));
    assert_eq!(comparacao.mudam.get(&TipoObjeto::Ambiente), None);

    let resumo = projeto
        .transacao("reimportar", |tx| {
            atualizado
                .aplicar_reimportacao(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("reimportar")
        .0;
    projeto
        .validar()
        .expect("o projeto reimportado passa na validação");
    assert!(
        resumo.avisos.iter().any(|a| a.codigo == "IR026"),
        "{:?}",
        resumo.avisos
    );
    let id_nivel = inicial.niveis[0].0;
    assert_eq!(
        projeto.niveis().obter(id_nivel).map(|n| n.pe_direito),
        Some(3200.0)
    );
    for (id, _) in &inicial.ambientes {
        assert_eq!(
            projeto.ambientes().obter(*id).map(|a| a.pe_direito),
            Some(2700.0)
        );
    }
    assert_eq!(
        projeto
            .ambientes()
            .obter(id_ambiente_sala)
            .map(|a| a.nome.as_str()),
        Some("Sala Editada")
    );
}

/// A reimportação parcial (só alguns níveis) não traz material que só os pisos e forros dos níveis
/// deixados de fora usavam.
#[test]
fn recorte_por_nivel_nao_traz_material_que_so_outro_nivel_usava() {
    let (c, _) = converter_exemplo(0);
    assert!(
        !c.materiais.is_empty(),
        "o exemplo tem materiais de piso ou forro"
    );
    let mut algum_recorte_perdeu_material = false;
    for (nivel, _) in &c.niveis {
        let recorte = c.so_niveis(&[*nivel]);
        for (material, _) in &recorte.materiais {
            let usado = recorte
                .pisos
                .iter()
                .any(|(_, p)| p.material == Some(*material))
                || recorte
                    .forros
                    .iter()
                    .any(|(_, f)| f.material == Some(*material));
            assert!(usado, "material {material} sem piso ou forro no recorte");
        }
        if recorte.materiais.len() < c.materiais.len() {
            algum_recorte_perdeu_material = true;
        }
    }
    assert!(
        algum_recorte_perdeu_material,
        "algum recorte deveria deixar de fora o material de outro nível"
    );
}

/// Um material do projeto com o mesmo nome que o do arquivo, mas de outro tipo (fita), não é o
/// do arquivo: o piso importado ganha o material de tipo `Outro`, não o da fita.
#[test]
fn material_do_arquivo_nao_casa_com_material_de_outro_tipo_no_projeto() {
    let (c, _) = converter_exemplo(0);
    let (material_id, material) = c.materiais[0].clone();
    let piso_id = c
        .pisos
        .iter()
        .find(|(_, p)| p.material == Some(material_id))
        .map(|(id, _)| *id)
        .expect("um piso usa o material");

    let mut projeto = Projeto::novo("teste");
    let mut do_projeto = material.clone();
    do_projeto.tipo = TipoMaterial::Fita {
        largura: Medida::de_mm(20.0).expect("medida"),
        espessura: Medida::de_mm(1.0).expect("medida"),
        combina_com: None,
    };
    let do_projeto_id = projeto
        .transacao("material do projeto", |tx| Ok(tx.inserir(do_projeto)))
        .expect("inserir o material do projeto")
        .0;

    projeto
        .transacao("importar", |tx| {
            c.aplicar(tx, &mut |bytes, nome| {
                comum::registrar_em_memoria(bytes, nome)
            })
            .map_err(|e| match e {
                leitor_ifc::ErroAplicacao::Modelo(m) => m,
                leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
            })
        })
        .expect("importar");
    projeto
        .validar()
        .expect("o projeto importado passa na validação");

    let destino = projeto
        .obter(piso_id)
        .and_then(|p| p.material)
        .expect("o piso ficou com material");
    assert_ne!(destino, do_projeto_id, "casou com a fita do projeto");
    assert!(
        matches!(
            projeto.obter(destino).map(|m| &m.tipo),
            Some(TipoMaterial::Outro)
        ),
        "o material do piso é o do arquivo (tipo Outro)"
    );
}

/// Projeto antigo: paredes gravadas sem nível. Uma parede sem nível vale o nível do seu ambiente (ou o
/// mais baixo, se o ambiente não tem nível). Reimportar o mesmo arquivo não a mostra como mudança de
/// nível, nem na prévia nem na aplicação, que não lhe dá nível.
#[test]
fn parede_sem_nivel_no_projeto_antigo_nao_conta_como_mudanca_de_nivel() {
    let (c, _) = converter_exemplo(0);
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            c.aplicar(tx, &mut |bytes, nome| {
                comum::registrar_em_memoria(bytes, nome)
            })
            .map_err(|e| match e {
                leitor_ifc::ErroAplicacao::Modelo(m) => m,
                leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
            })
        })
        .expect("importar");
    let paredes: Vec<Id<Parede>> = c.paredes.iter().map(|(id, _)| *id).collect();
    projeto
        .transacao("projeto antigo", |tx| {
            for id in &paredes {
                tx.alterar(*id, |p| p.nivel = None)?;
            }
            Ok(())
        })
        .expect("gravar as paredes sem nível");

    let comparacao = c.comparar(&projeto);
    assert_eq!(
        comparacao
            .mudam
            .get(&TipoObjeto::Parede)
            .copied()
            .unwrap_or(0),
        0,
        "{comparacao:?}"
    );

    projeto
        .transacao("reimportar", |tx| {
            c.aplicar_reimportacao(tx, &mut |bytes, nome| {
                comum::registrar_em_memoria(bytes, nome)
            })
            .map_err(|e| match e {
                leitor_ifc::ErroAplicacao::Modelo(m) => m,
                leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
            })
        })
        .expect("reimportar");
    assert!(
        paredes
            .iter()
            .all(|id| projeto.obter(*id).is_some_and(|p| p.nivel.is_none())),
        "a reimportação deu nível às paredes que o projeto antigo deixava sem nível"
    );
}

/// Importa a conversão num projeto vazio (a primeira importação, como a tela faz).
fn importar_no_projeto(conversao: &Conversao) -> Projeto {
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            conversao
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("primeira importação");
    projeto
}

/// Duas medidas conferidas na obra num cômodo do exemplo.
fn travas_de_teste() -> Vec<MedidaTravada> {
    vec![
        MedidaTravada {
            de: PontoPlanta::novo(0.0, 0.0),
            ate: PontoPlanta::novo(3000.0, 0.0),
        },
        MedidaTravada {
            de: PontoPlanta::novo(3000.0, 0.0),
            ate: PontoPlanta::novo(3000.0, 2500.0),
        },
    ]
}

/// O cômodo que o arquivo do exemplo traz, o primeiro.
fn primeiro_comodo(conversao: &Conversao) -> Id<Comodo> {
    conversao
        .comodos
        .first()
        .map(|(id, _)| *id)
        .expect("o exemplo tem pelo menos um cômodo")
}

/// Grava as medidas travadas do cômodo no projeto, como a tela faz ao conferir na obra.
fn conferir_na_obra(projeto: &mut Projeto, id: Id<Comodo>, travas: &[MedidaTravada]) {
    projeto
        .transacao("conferir na obra", |tx| {
            tx.alterar(id, |c| c.medidas_travadas = travas.to_vec())?;
            Ok(())
        })
        .expect("gravar as medidas travadas");
}

#[test]
fn reimportar_igual_mantem_as_medidas_travadas_e_conta_como_mantido() {
    let (conversao, _) = converter_exemplo(0);
    let mut projeto = importar_no_projeto(&conversao);
    let id = primeiro_comodo(&conversao);
    let travas = travas_de_teste();
    conferir_na_obra(&mut projeto, id, &travas);

    // O arquivo é o mesmo: o cômodo com as travas do projeto é igual, não é "muda".
    let comparacao = conversao.comparar(&projeto);
    assert!(comparacao.nada_a_aplicar(), "{comparacao:?}");
    assert_eq!(comparacao.total_mudam(), 0, "{comparacao:?}");
    assert_eq!(comparacao.mantidos, total_de_objetos(&conversao));

    reimportar(&mut projeto, &conversao);
    assert_eq!(
        projeto
            .comodos()
            .obter(id)
            .map(|c| c.medidas_travadas.clone()),
        Some(travas)
    );
}

#[test]
fn reimportar_com_contorno_alterado_no_arquivo_mantem_as_medidas_travadas() {
    let (mut conversao, _) = converter_exemplo(0);
    let mut projeto = importar_no_projeto(&conversao);
    let id = primeiro_comodo(&conversao);
    let travas = travas_de_teste();
    conferir_na_obra(&mut projeto, id, &travas);

    // O arquivo novo tem o cômodo deslocado 500 mm: o contorno muda, e a trava não é validada
    // contra ele (pode ficar vencida, e a tela mostra "conferir"). A trava do projeto fica.
    let contorno_novo: Vec<PontoPlanta> = {
        let (_, comodo) = conversao
            .comodos
            .iter_mut()
            .find(|(i, _)| *i == id)
            .expect("o cômodo está no arquivo");
        for ponto in comodo.contorno.iter_mut() {
            ponto.x += 500.0;
        }
        comodo.contorno.clone()
    };

    let comparacao = conversao.comparar(&projeto);
    assert_eq!(
        comparacao.mudam.get(&TipoObjeto::Comodo),
        Some(&1),
        "{comparacao:?}"
    );

    let resumo = reimportar(&mut projeto, &conversao);
    assert_eq!(resumo.atualizados, 1);
    let comodo = projeto
        .comodos()
        .obter(id)
        .expect("o cômodo continua no projeto");
    assert_eq!(comodo.contorno, contorno_novo, "o contorno vem do arquivo");
    assert_eq!(comodo.medidas_travadas, travas, "as travas são do projeto");
}
