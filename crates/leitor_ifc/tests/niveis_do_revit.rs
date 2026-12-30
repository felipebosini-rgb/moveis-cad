//! `OpcoesDoRevit::pe_direito_na_faixa` e `criar_pavimento_que_falta`: o pé-direito que a distância entre pavimentos
//! não dá, e o arquivo sem pavimento nenhum. E o que a pessoa corrigiu não volta atrás ao trazer de novo.

mod comum;

use comum::aplicar_em_memoria;
use comum::eixo::{ParedeTeste, Uso, avisos, ifc_de_paredes, trocar};
use leitor_ifc::{
    AvisoIfc, Conversao, OpcoesConversao, OpcoesDoRevit, TipoObjeto, converter_bytes,
};
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, ETIQUETA_A_DEFINIR_PE_DIREITO, ETIQUETA_VEIO_DO_REVIT,
    Etiqueta, Fase, Forro, Id, Nivel, Ponto, PontoPlanta, Projeto, TipoDePonto,
};

const DE_CIMA: &str = "1PavimentoDeCima000001";
const MARCADO: [&str; 2] = [ETIQUETA_VEIO_DO_REVIT, ETIQUETA_A_DEFINIR_PE_DIREITO];
const DO_REVIT: [&str; 1] = [ETIQUETA_VEIO_DO_REVIT];

fn converter_com(ifc: &str, revit: OpcoesDoRevit) -> Conversao {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        revit,
        ..OpcoesConversao::default()
    };
    converter_bytes(ifc.as_bytes().to_vec(), &comum::opcoes(false), &oc).expect("converter")
}

fn do_revit(ifc: &str) -> Conversao {
    converter_com(ifc, OpcoesDoRevit::ligadas())
}

fn de_ifc(ifc: &str) -> Conversao {
    converter_com(ifc, OpcoesDoRevit::default())
}

fn aplicar(c: &Conversao) -> Projeto {
    let mut p = Projeto::novo("teste");
    p.transacao("importar", |tx| aplicar_em_memoria(c, tx))
        .expect("aplicar");
    p.validar().expect("projeto válido");
    p
}

/// Traz de novo, e a segunda vez não muda nada. Devolve os avisos.
fn trazer(p: &mut Projeto, c: &Conversao) -> Vec<AvisoIfc> {
    let previa = c.comparar(p);
    let vez = |p: &mut Projeto| {
        p.transacao("reimportar", |tx| {
            c.aplicar_reimportacao(tx, &mut |b, n| comum::registrar_em_memoria(b, n))
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("reimportar")
        .0
    };
    let resumo = vez(p);
    assert_eq!(resumo.comparacao, previa);
    p.validar().expect("projeto válido");
    let depois = p.clone();
    assert!(c.comparar(p).nada_a_aplicar(), "{:?}", c.comparar(p));
    vez(p);
    assert_eq!(*p, depois, "a segunda vez não muda");
    resumo.avisos
}

fn reta() -> ParedeTeste {
    ParedeTeste::caixa(0.0, 4000.0, -100.0, 100.0).com_uso(Uso::NaParede("AXIS2"))
}

fn texto(paredes: &[ParedeTeste]) -> String {
    String::from_utf8(ifc_de_paredes(paredes)).expect("texto")
}

/// Uma parede no térreo, em zero, e um pavimento em cima, a `distancia` mm.
fn dois_pavimentos(distancia: f64) -> String {
    trocar(
        texto(&[reta()]),
        "#10=IFCBUILDINGSTOREY(",
        &format!(
            "#900=IFCCARTESIANPOINT((0.,0.,{distancia:.3}));\n#901=IFCAXIS2PLACEMENT3D(#900,$,$);\n\
#902=IFCLOCALPLACEMENT($,#901);\n\
#903=IFCBUILDINGSTOREY('{DE_CIMA}',$,'De cima',$,$,#902,$,$,.ELEMENT.,{distancia:.3});\n#10=IFCBUILDINGSTOREY("
        ),
    )
}

/// Com um cômodo de `altura` mm no térreo.
fn com_comodo(ifc: String, altura: f64) -> String {
    trocar(
        ifc,
        "#11=IFCRELCONTAINED",
        &format!(
            "#803=IFCCARTESIANPOINT((0.,0.));\n#804=IFCCARTESIANPOINT((3000.,0.));\n\
#805=IFCCARTESIANPOINT((3000.,4000.));\n#806=IFCCARTESIANPOINT((0.,4000.));\n\
#807=IFCPOLYLINE((#803,#804,#805,#806,#803));\n#808=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#807);\n\
#809=IFCEXTRUDEDAREASOLID(#808,#5,#7,{altura:.3});\n#810=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#809));\n\
#811=IFCPRODUCTDEFINITIONSHAPE($,$,(#810));\n\
#812=IFCSPACE('1ComodoDeTeste00000001',$,'101',$,$,#9,#811,'Sala',.ELEMENT.,.SPACE.,$);\n\
#813=IFCRELAGGREGATES('1RelDoComodo0000000001',$,$,$,#10,(#812));\n#11=IFCRELCONTAINED"
        ),
    )
}

/// O `Axiordos.PeDireito` do térreo, para pôr no lugar de "#11=IFCRELCONTAINED".
fn pe_direito_gravado(pe: f64) -> String {
    format!(
        "#920=IFCPROPERTYSINGLEVALUE('PeDireito',$,IFCLENGTHMEASURE({pe:.3}),$);\n\
#921=IFCPROPERTYSET('1ConjuntoDeTeste000001',$,'Axiordos',$,(#920));\n\
#922=IFCRELDEFINESBYPROPERTIES('1RelDoConjunto00000001',$,$,$,(#10),#921);\n#11=IFCRELCONTAINED"
    )
}

/// As paredes, sem pavimento nenhum, cada uma com a base em `cotas[i]` mm.
fn sem_pavimento(cotas: &[f64]) -> String {
    let paredes: Vec<_> = cotas
        .iter()
        .enumerate()
        .map(|(i, _)| reta().em(0.0, 3000.0 * i as f64, 0.0))
        .collect();
    let mut linhas: Vec<String> = Vec::new();
    for linha in texto(&paredes).lines() {
        if linha.contains("=IFCBUILDINGSTOREY(") || linha.contains("=IFCRELCONTAINED") {
            continue;
        }
        let mut linha = linha.to_owned();
        for (i, z) in cotas.iter().enumerate() {
            if linha.starts_with(&format!("#{}=IFCCARTESIANPOINT(", 1000 * (i + 1) + 1)) {
                linha = linha.replace(",0.));", &format!(",{z:.3}));"));
            }
        }
        linhas.push(linha);
    }
    linhas.join("\n") + "\n"
}

fn nomes(p: &Projeto, etiquetas: &[Id<Etiqueta>]) -> Vec<String> {
    etiquetas
        .iter()
        .map(|e| p.obter(*e).expect("etiqueta").nome.clone())
        .collect()
}

fn terreo(p: &Projeto) -> (Id<Nivel>, &Nivel) {
    p.niveis()
        .iter()
        .find(|(_, n)| n.nome == "Terreo")
        .expect("térreo")
}

/// Pé-direito e marcas do térreo e do ambiente das paredes dele.
fn do_terreo(p: &Projeto) -> [(f64, Vec<String>); 2] {
    let (id, n) = terreo(p);
    let (_, a) = p
        .ambientes()
        .iter()
        .find(|(_, a)| a.nivel == Some(id) && a.nome.starts_with("Importado"))
        .expect("ambiente");
    [
        (n.pe_direito, nomes(p, &n.etiquetas)),
        (a.pe_direito, nomes(p, &a.etiquetas)),
    ]
}

fn par(pe: f64, marcas: &[&str]) -> [(f64, Vec<String>); 2] {
    let marcas: Vec<String> = marcas.iter().map(|m| m.to_string()).collect();
    [(pe, marcas.clone()), (pe, marcas)]
}

/// Os textos do `IR026` sobre o objeto `nome`.
fn ir026(avisos: &[AvisoIfc], nome: &str) -> Vec<String> {
    avisos
        .iter()
        .filter(|a| a.codigo == "IR026" && a.nome.as_deref() == Some(nome))
        .map(|a| a.texto.clone())
        .collect()
}

/// O que o editor faz ao salvar o nível: o valor vai para o nível e os ambientes marcados, e a marca sai.
fn corrigir(p: &mut Projeto, pe: f64) {
    let nivel = terreo(p).0;
    let marca = p
        .etiquetas()
        .iter()
        .find(|(_, e)| e.nome == ETIQUETA_A_DEFINIR_PE_DIREITO)
        .map(|(id, _)| id);
    let ambientes: Vec<Id<Ambiente>> = p
        .ambientes()
        .iter()
        .filter(|(_, a)| a.nivel == Some(nivel))
        .map(|(id, _)| id)
        .collect();
    p.transacao("corrigir", |tx| {
        tx.alterar(nivel, |n| {
            n.pe_direito = pe;
            n.etiquetas.retain(|e| Some(*e) != marca);
        })?;
        for a in ambientes {
            tx.alterar(a, |a| {
                a.pe_direito = pe;
                a.etiquetas.retain(|e| Some(*e) != marca);
            })?;
        }
        Ok(())
    })
    .expect("corrigir");
}

// ------------------------------------------------------------------------- pé-direito

#[test]
fn a_distancia_so_vale_de_dois_a_seis_metros() {
    for (distancia, vale) in [
        (300.0, false),
        (1999.0, false),
        (1999.8, false),
        (2000.0, true),
        (3000.0, true),
        (6000.0, true),
        (6000.2, false),
        (6001.0, false),
        (45000.0, false),
    ] {
        let ifc = dois_pavimentos(distancia);
        let c = do_revit(&ifc);
        assert_eq!(avisos(&c, "IR036"), usize::from(!vale), "{distancia}");
        let p = aplicar(&c);
        if vale {
            assert_eq!(do_terreo(&p), par(distancia, &DO_REVIT), "{distancia}");
        } else {
            assert_eq!(do_terreo(&p), par(2800.0, &MARCADO), "{distancia}");
        }

        // Sem a opção, vale a distância que for, sem marca nem aviso.
        let c = de_ifc(&ifc);
        assert_eq!(avisos(&c, "IR036"), 0);
        assert!(c.pes_direitos_a_definir.is_empty());
        assert_eq!(do_terreo(&aplicar(&c)), par(distancia, &[]));
    }
}

/// O último pavimento não tem distância: já levava 2.800 mm, com o `IR003`. Com a opção, leva também a marca.
#[test]
fn o_ultimo_pavimento_tambem_fica_a_definir() {
    let ifc = dois_pavimentos(3000.0);
    for (c, marcas) in [(do_revit(&ifc), &MARCADO[..]), (de_ifc(&ifc), &[])] {
        assert_eq!((avisos(&c, "IR003"), avisos(&c, "IR036")), (1, 0));
        let p = aplicar(&c);
        let (_, n) = p
            .niveis()
            .iter()
            .find(|(_, n)| n.nome == "De cima")
            .expect("de cima");
        assert_eq!(n.pe_direito, 2800.0);
        assert_eq!(nomes(&p, &n.etiquetas), marcas);
    }
}

/// `Axiordos.PeDireito` é o valor do arquivo, não uma conta: vale fora da faixa.
#[test]
fn o_pe_direito_gravado_no_arquivo_vale_fora_da_faixa() {
    let ifc = trocar(
        dois_pavimentos(300.0),
        "#11=IFCRELCONTAINED",
        &pe_direito_gravado(1900.0),
    );
    let c = do_revit(&ifc);
    assert_eq!(avisos(&c, "IR036"), 0);
    assert_eq!(do_terreo(&aplicar(&c)), par(1900.0, &DO_REVIT));
}

/// A altura do cômodo vem do arquivo. Com o pé-direito do pavimento presumido, ela vale no cômodo e no ambiente
/// dele, também quando é igual aos 2.800 mm: corrigir o pavimento não a muda.
#[test]
fn o_comodo_guarda_a_altura_dele_quando_a_do_pavimento_e_presumida() {
    for (altura, do_ambiente, marcas) in [
        (2600.0, 2600.0, &DO_REVIT[..]),
        (2800.0, 2800.0, &DO_REVIT[..]),
        // Altura que também não é plausível: fica no cômodo, como sempre, e o ambiente fica a definir.
        (300.0, 2800.0, &MARCADO[..]),
    ] {
        let p = aplicar(&do_revit(&com_comodo(dois_pavimentos(300.0), altura)));
        let (_, comodo): (Id<Comodo>, _) = p.comodos().iter().next().expect("cômodo");
        assert_eq!(comodo.pe_direito, Some(altura));
        let a = p.obter(comodo.ambiente.expect("ambiente")).expect("sala");
        assert_eq!(a.pe_direito, do_ambiente, "{altura}");
        assert_eq!(nomes(&p, &a.etiquetas), marcas, "{altura}");
    }
}

#[test]
fn trazer_de_novo_nao_desfaz_a_correcao_nem_repoe_a_marca() {
    // 300 mm não servem, e 6.500 são a distância: a pessoa pode dizer que é isso mesmo.
    for (distancia, corrigido) in [(300.0, 3100.0), (6500.0, 6500.0), (300.0, 2800.0)] {
        let c = do_revit(&dois_pavimentos(distancia));
        let mut p = aplicar(&c);
        assert_eq!(do_terreo(&p), par(2800.0, &MARCADO));
        assert!(trazer(&mut p, &c).is_empty());
        assert_eq!(do_terreo(&p), par(2800.0, &MARCADO), "sem corrigir, fica");

        corrigir(&mut p, corrigido);
        let avisos = trazer(&mut p, &c);
        assert_eq!(do_terreo(&p), par(corrigido, &DO_REVIT));
        assert!(avisos.is_empty(), "o presumido não discorda: {avisos:?}");
    }
}

/// O pé-direito que serve: segue o arquivo novo se ninguém mexeu, e fica se a pessoa corrigiu.
#[test]
fn o_pe_direito_do_arquivo_novo_entra_se_ninguem_corrigiu() {
    let mut p = aplicar(&do_revit(&dois_pavimentos(3000.0)));
    trazer(&mut p, &do_revit(&dois_pavimentos(3200.0)));
    assert_eq!(terreo(&p).1.pe_direito, 3200.0);

    corrigir(&mut p, 2700.0);
    let avisos = trazer(&mut p, &do_revit(&dois_pavimentos(3400.0)));
    assert_eq!(terreo(&p).1.pe_direito, 2700.0);
    let do_nivel = |a: &&AvisoIfc| a.codigo == "IR026" && a.nome.as_deref() == Some("Terreo");
    assert_eq!(avisos.iter().filter(do_nivel).count(), 1, "{avisos:?}");
}

/// O arquivo novo traz uma distância que serve no lugar da que não servia: a marca pendente sai com o valor
/// presumido, e o que a pessoa já tinha dito fica.
#[test]
fn a_distancia_que_passa_a_servir_resolve_a_marca() {
    let mut p = aplicar(&do_revit(&dois_pavimentos(300.0)));
    let novo = do_revit(&dois_pavimentos(3000.0));
    trazer(&mut p, &novo);
    assert_eq!(do_terreo(&p), par(3000.0, &DO_REVIT));

    let mut p = aplicar(&do_revit(&dois_pavimentos(300.0)));
    corrigir(&mut p, 2800.0);
    trazer(&mut p, &novo);
    assert_eq!(do_terreo(&p), par(2800.0, &DO_REVIT), "confirmado fica");
}

/// Importado sem as regras (o IFC que o Revit exportou) e depois do `.rvt`: a distância absurda vira 2.800 mm a
/// definir. O valor que a pessoa pôs, não.
#[test]
fn importado_sem_a_opcao_e_depois_com_ela() {
    let ifc = dois_pavimentos(300.0);
    let c = do_revit(&ifc);
    let mut p = aplicar(&de_ifc(&ifc));
    assert_eq!(do_terreo(&p), par(300.0, &[]));
    trazer(&mut p, &c);
    assert_eq!(do_terreo(&p), par(2800.0, &MARCADO));
    // E dali em diante é da pessoa, mesmo que ela volte à distância.
    corrigir(&mut p, 300.0);
    trazer(&mut p, &c);
    assert_eq!(do_terreo(&p), par(300.0, &DO_REVIT));

    let mut p = aplicar(&de_ifc(&ifc));
    corrigir(&mut p, 3100.0);
    trazer(&mut p, &c);
    assert_eq!(do_terreo(&p), par(3100.0, &[]));
}

/// Importado do IFC, corrigido pela pessoa para um valor também plausível, e depois trazido do `.rvt`: fica o dela.
/// Sem correção, segue o arquivo, também no último pavimento, que não tinha distância.
#[test]
fn a_correcao_no_projeto_que_veio_de_ifc_fica_ao_trazer_o_rvt() {
    let mut p = aplicar(&de_ifc(&dois_pavimentos(3000.0)));
    corrigir(&mut p, 2700.0);
    for distancia in [3000.0, 3200.0] {
        let avisos = trazer(&mut p, &do_revit(&dois_pavimentos(distancia)));
        assert_eq!(terreo(&p).1.pe_direito, 2700.0, "{distancia}");
        let do_nivel = |a: &&AvisoIfc| a.codigo == "IR026" && a.nome.as_deref() == Some("Terreo");
        assert_eq!(avisos.iter().filter(do_nivel).count(), 1, "{avisos:?}");
    }

    let mut p = aplicar(&de_ifc(&dois_pavimentos(3000.0)));
    trazer(&mut p, &do_revit(&dois_pavimentos(3200.0)));
    assert_eq!(terreo(&p).1.pe_direito, 3200.0);

    // Só o térreo no IFC: 2.800 mm. O `.rvt` traz o de cima, logo ou depois de uma versão que só tinha o térreo, em
    // outra cota.
    let um = texto(&[reta()]);
    let mut subiu = do_revit(&um);
    subiu.niveis[0].1.elevacao = 50.0;
    for no_meio in [None, Some(subiu)] {
        let mut p = aplicar(&de_ifc(&um));
        assert_eq!(terreo(&p).1.pe_direito, 2800.0);
        if let Some(c) = no_meio {
            trazer(&mut p, &c);
            assert_eq!(terreo(&p).1.elevacao, 50.0);
            assert_eq!(do_terreo(&p), par(2800.0, &MARCADO), "ninguém confirmou");
        }
        trazer(&mut p, &do_revit(&dois_pavimentos(3000.0)));
        assert_eq!(terreo(&p).1.pe_direito, 3000.0);
    }
    let mut p = aplicar(&de_ifc(&um));
    corrigir(&mut p, 2700.0);
    trazer(&mut p, &do_revit(&dois_pavimentos(3000.0)));
    assert_eq!(terreo(&p).1.pe_direito, 2700.0);
}

/// Os 2.800 mm são também o valor que a conversão dá ao último pavimento. No que não é o último no projeto, foi a
/// pessoa que os digitou: ficam, sem a marca, mesmo que no arquivo novo o de cima falte ou venha com outro GlobalId.
#[test]
fn os_2800_que_a_pessoa_digitou_fora_do_ultimo_pavimento_ficam() {
    let so_o_terreo = texto(&[reta()]);
    let com_valor = trocar(
        so_o_terreo.clone(),
        "#11=IFCRELCONTAINED",
        &pe_direito_gravado(3200.0),
    );
    let outro_de_cima = trocar(dois_pavimentos(3200.0), DE_CIMA, "1OutroPavimento0000001");
    for (caso, ifc, difere) in [
        ("só o térreo", so_o_terreo, false),
        ("só o térreo, com o valor", com_valor, true),
        ("o de cima com outro GlobalId", outro_de_cima, true),
    ] {
        let mut p = aplicar(&de_ifc(&dois_pavimentos(3000.0)));
        corrigir(&mut p, 2800.0);
        let avisos = trazer(&mut p, &do_revit(&ifc));
        assert_eq!(do_terreo(&p), par(2800.0, &[]), "{caso}");
        let esperado: &[&str] = if difere {
            &["pé-direito do arquivo (3200 mm) difere do projeto (2800 mm): mantido o do projeto"]
        } else {
            &[] // 2.800 dos dois lados: não há o que dizer.
        };
        assert_eq!(ir026(&avisos, "Terreo"), esperado, "{caso}");
    }
}

/// O pavimento que já existia e muda de pé-direito com o arquivo do Revit sai no `IR026`, com o antes e o depois. O
/// IFC comum continua calado.
#[test]
fn o_pavimento_que_segue_o_arquivo_do_revit_diz_o_antes_e_o_depois() {
    let seguiu = |antes: &str, depois: &str| {
        vec![format!(
            "o pé-direito do pavimento era {antes} mm e passou a {depois} mm, como no arquivo"
        )]
    };
    type Converter = fn(&str) -> Conversao;
    let casos: [(Converter, f64, f64, Vec<String>); 6] = [
        (do_revit, 3000.0, 3200.0, seguiu("3000", "3200")),
        (de_ifc, 3000.0, 3200.0, seguiu("3000", "3200")),
        (do_revit, 3000.0, 3000.4, seguiu("3000", "3000.4")),
        (do_revit, 3000.0, 3000.0, vec![]),
        // Estava a definir, e a distância passou a servir.
        (do_revit, 300.0, 3000.0, seguiu("2800", "3000")),
        // A distância que não serve, importada sem a regra.
        (
            de_ifc,
            300.0,
            300.0,
            vec!["o pé-direito do pavimento era 300 mm e passou a 2800 mm, a definir".into()],
        ),
    ];
    for (primeiro, antes, depois, esperado) in casos {
        let mut p = aplicar(&primeiro(&dois_pavimentos(antes)));
        let avisos = trazer(&mut p, &do_revit(&dois_pavimentos(depois)));
        assert_eq!(ir026(&avisos, "Terreo"), esperado, "{antes} {depois}");
    }

    let mut p = aplicar(&de_ifc(&dois_pavimentos(3000.0)));
    let avisos = trazer(&mut p, &de_ifc(&dois_pavimentos(3200.0)));
    assert_eq!(terreo(&p).1.pe_direito, 3200.0);
    assert!(ir026(&avisos, "Terreo").is_empty(), "{avisos:?}");
}

/// A pessoa baixou o pé-direito, e o arquivo novo traz um forro que só cabe no dele: o cômodo fica com a altura do
/// arquivo, em vez de o projeto recusar a importação inteira.
#[test]
fn o_forro_que_nao_cabe_no_pe_direito_corrigido_nao_derruba_a_importacao() {
    let ifc = com_comodo(dois_pavimentos(3000.0), 3000.0);
    let mut c = do_revit(&ifc);
    let mut p = aplicar(&c);
    let comodo = c.comodos[0].0;
    assert_eq!(c.comodos[0].1.pe_direito, None, "usa o do pavimento");
    corrigir(&mut p, 2700.0);
    let mut forro = |altura: f64| {
        c.forros = vec![(
            Id::de_uuid(modelo::Uuid::from_u128(altura as u128)),
            Forro {
                comodo,
                material: None,
                altura,
                espessura: 20.0,
                acabamento: String::new(),
                contorno: None,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            },
        )];
        trazer(&mut p, &c);
        p.obter(comodo).expect("cômodo").pe_direito
    };
    assert_eq!(forro(2600.0), None);
    assert_eq!(forro(2900.0), Some(3000.0));
}

/// A pessoa põe o forro da Sala em 2.900 + 50, e o arquivo novo o leva para um Quarto que o projeto ainda não tem, com
/// pé-direito próprio de 2.400. O topo de 2.950 não cabe nele: o forro fica com a altura e a espessura do arquivo
/// (2.300 + 20), com `IR039`, e a importação não é recusada. Antes da correção, o cômodo novo não disparava a exceção.
#[test]
fn o_forro_que_vai_para_um_comodo_novo_mais_baixo_nao_derruba_a_importacao() {
    let quarto: Id<Comodo> = Id::de_uuid(modelo::Uuid::from_u128(9));
    let forro: Id<Forro> = Id::de_uuid(modelo::Uuid::from_u128(8));
    let sala = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0)).comodos[0].0;
    // O projeto só tem a Sala, com o forro em 2.300 + 20.
    let mut antes = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0));
    antes.forros = vec![(
        forro,
        Forro {
            altura: 2300.0,
            espessura: 20.0,
            ..forro_da_pessoa(sala)
        },
    )];
    let mut p = aplicar(&antes);
    p.transacao("a pessoa", |tx| {
        tx.alterar(forro, |f| {
            f.altura = 2900.0;
            f.espessura = 50.0;
        })
    })
    .expect("a pessoa");
    // O arquivo novo traz a Sala e o Quarto (Id novo, com pé-direito de 2.400), e o forro no Quarto, em 2.300 + 20.
    let mut c = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0));
    let base = c.comodos[0].1.clone();
    c.comodos.push((
        quarto,
        Comodo {
            nome: "Quarto".into(),
            ambiente: None,
            pe_direito: Some(2400.0),
            ..base
        },
    ));
    c.forros = vec![(
        forro,
        Forro {
            altura: 2300.0,
            espessura: 20.0,
            ..forro_da_pessoa(quarto)
        },
    )];
    assert_eq!(c.comparar(&p).recusa, None);
    let avisos = trazer(&mut p, &c);
    let do_forro = p.forros().obter(forro).expect("forro");
    assert_eq!(
        (do_forro.comodo, do_forro.altura, do_forro.espessura),
        (quarto, 2300.0, 20.0)
    );
    let ir039: Vec<&str> = avisos
        .iter()
        .filter(|a| a.codigo == "IR039")
        .map(|a| a.texto.as_str())
        .collect();
    assert_eq!(
        ir039,
        [
            "o forro do projeto (altura 2900 mm, espessura 50 mm) não cabe no cômodo em que o arquivo o pôs: ficaram a altura e a espessura do arquivo (2300 mm e 20 mm)"
        ]
    );
}

/// Dois forros da Sala, que o arquivo leva para o Quarto novo de pé-direito 2.400: o que cabe (topo de 2.150, o do projeto)
/// fica com a altura e a espessura do projeto, e o que não cabe (topo de 2.950) fica com as do arquivo, com `IR039` só para ele.
#[test]
fn o_forro_que_cabe_fica_e_o_que_nao_cabe_vai_com_o_arquivo_no_mesmo_comodo_novo() {
    let quarto: Id<Comodo> = Id::de_uuid(modelo::Uuid::from_u128(9));
    let cabe: Id<Forro> = Id::de_uuid(modelo::Uuid::from_u128(10));
    let nao_cabe: Id<Forro> = Id::de_uuid(modelo::Uuid::from_u128(8));
    let sala = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0)).comodos[0].0;
    // O projeto só tem a Sala, com os dois forros em 2.000 + 20 e 2.300 + 20.
    let mut antes = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0));
    antes.forros = vec![
        (
            cabe,
            Forro {
                altura: 2000.0,
                espessura: 20.0,
                ..forro_da_pessoa(sala)
            },
        ),
        (
            nao_cabe,
            Forro {
                altura: 2300.0,
                espessura: 20.0,
                ..forro_da_pessoa(sala)
            },
        ),
    ];
    let mut p = aplicar(&antes);
    p.transacao("a pessoa", |tx| {
        tx.alterar(cabe, |f| {
            f.altura = 2100.0;
            f.espessura = 50.0;
        })?;
        tx.alterar(nao_cabe, |f| {
            f.altura = 2900.0;
            f.espessura = 50.0;
        })
    })
    .expect("a pessoa");
    // O arquivo novo traz a Sala e o Quarto (Id novo, com pé-direito de 2.400), e os dois forros no Quarto.
    let mut c = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0));
    let base = c.comodos[0].1.clone();
    c.comodos.push((
        quarto,
        Comodo {
            nome: "Quarto".into(),
            ambiente: None,
            pe_direito: Some(2400.0),
            ..base
        },
    ));
    c.forros = vec![
        (
            cabe,
            Forro {
                altura: 2000.0,
                espessura: 20.0,
                ..forro_da_pessoa(quarto)
            },
        ),
        (
            nao_cabe,
            Forro {
                altura: 2300.0,
                espessura: 20.0,
                ..forro_da_pessoa(quarto)
            },
        ),
    ];
    assert_eq!(c.comparar(&p).recusa, None);
    let avisos = trazer(&mut p, &c);
    let do_cabe = p.forros().obter(cabe).expect("forro");
    assert_eq!(
        (do_cabe.comodo, do_cabe.altura, do_cabe.espessura),
        (quarto, 2100.0, 50.0)
    );
    let do_nao_cabe = p.forros().obter(nao_cabe).expect("forro");
    assert_eq!(
        (
            do_nao_cabe.comodo,
            do_nao_cabe.altura,
            do_nao_cabe.espessura
        ),
        (quarto, 2300.0, 20.0)
    );
    let ir039: Vec<&str> = avisos
        .iter()
        .filter(|a| a.codigo == "IR039")
        .map(|a| a.texto.as_str())
        .collect();
    assert_eq!(
        ir039,
        [
            "o forro do projeto (altura 2900 mm, espessura 50 mm) não cabe no cômodo em que o arquivo o pôs: ficaram a altura e a espessura do arquivo (2300 mm e 20 mm)"
        ]
    );
}

/// O forro do arquivo, de 2.640 + 100 mm (topo em 2.740), não tira o pé-direito que a pessoa corrigiu: ela põe o forro
/// em 2.500 + 50, o pavimento em 2.700 e o cômodo em 2.600. Trazer de novo deixa o forro em 2.500 + 50, sem `IR026` por
/// não caber.
#[test]
fn o_forro_do_projeto_nao_tira_o_pe_direito_que_a_pessoa_corrigiu() {
    let mut c = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0));
    let comodo = c.comodos[0].0;
    let forro: Id<Forro> = Id::de_uuid(modelo::Uuid::from_u128(7));
    c.forros = vec![(
        forro,
        Forro {
            altura: 2640.0,
            espessura: 100.0,
            ..forro_da_pessoa(comodo)
        },
    )];
    let mut p = aplicar(&c);
    p.transacao("a pessoa", |tx| {
        tx.alterar(forro, |f| {
            f.altura = 2500.0;
            f.espessura = 50.0;
        })
    })
    .expect("a pessoa");
    corrigir(&mut p, 2700.0);
    p.transacao("a pessoa", |tx| {
        tx.alterar(comodo, |c| c.pe_direito = Some(2600.0))
    })
    .expect("o cômodo");
    let avisos = trazer(&mut p, &c);
    let do_forro = p.forros().obter(forro).expect("forro");
    assert_eq!((do_forro.altura, do_forro.espessura), (2500.0, 50.0));
    assert_eq!(terreo(&p).1.pe_direito, 2700.0);
    assert_eq!(p.obter(comodo).expect("cômodo").pe_direito, None);
    assert!(
        !avisos
            .iter()
            .any(|a| a.codigo == "IR026" && a.texto.contains("não cabe")),
        "{avisos:?}"
    );
}

/// O forro que a pessoa digita em 2.700 + 50 não volta ao pé-direito de antes: o arquivo novo baixa o pavimento para
/// 2.600, e o forro fica com o que ela digitou. O cômodo ganha o pé-direito de antes, 3.000, com `IR026`.
#[test]
fn o_forro_digitado_que_deixa_de_caber_mantem_o_pe_direito_de_antes() {
    let forro: Id<Forro> = Id::de_uuid(modelo::Uuid::from_u128(7));
    let com = |distancia: f64| {
        let mut c = do_revit(&com_comodo(dois_pavimentos(distancia), distancia));
        let comodo = c.comodos[0].0;
        c.forros = vec![(
            forro,
            Forro {
                altura: 2400.0,
                espessura: 20.0,
                ..forro_da_pessoa(comodo)
            },
        )];
        c
    };
    let c = com(3000.0);
    let comodo = c.comodos[0].0;
    let mut p = aplicar(&c);
    p.transacao("a pessoa", |tx| {
        tx.alterar(forro, |f| {
            f.altura = 2700.0;
            f.espessura = 50.0;
        })
    })
    .expect("a pessoa");
    let avisos = trazer(&mut p, &com(2600.0));
    let do_forro = p.forros().obter(forro).expect("forro");
    assert_eq!((do_forro.altura, do_forro.espessura), (2700.0, 50.0));
    assert_eq!(p.obter(comodo).expect("cômodo").pe_direito, Some(3000.0));
    assert!(!ir026(&avisos, "Sala").is_empty(), "{avisos:?}");
}

/// O arquivo leva o forro da Sala para o Quarto (um cômodo igual, com o Id 9). (a) Se cabe no Quarto, fica o que a pessoa
/// digitou, e a Sala não ganha pé-direito próprio. (b) Se não cabe no pé-direito que o Quarto tem no projeto e no arquivo,
/// ficam a altura e a espessura do arquivo, com `IR039`, sem recusa, e trazer de novo não muda nada. (c) Se só o pé-direito
/// do arquivo é baixo, o Quarto volta ao de antes do projeto, com `IR026`.
#[test]
fn o_forro_que_o_arquivo_leva_para_outro_comodo() {
    let quarto: Id<Comodo> = Id::de_uuid(modelo::Uuid::from_u128(9));
    let forro: Id<Forro> = Id::de_uuid(modelo::Uuid::from_u128(8));
    let sala = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0)).comodos[0].0;
    // A conversão com a Sala e um Quarto igual (com `pe_quarto` no arquivo), e o forro no cômodo `no`.
    let com = |no: Id<Comodo>, altura: f64, espessura: f64, pe_quarto: Option<f64>| {
        let mut c = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0));
        let base = c.comodos[0].1.clone();
        c.comodos.push((
            quarto,
            Comodo {
                nome: "Quarto".into(),
                ambiente: None,
                pe_direito: pe_quarto,
                ..base
            },
        ));
        c.forros = vec![(
            forro,
            Forro {
                altura,
                espessura,
                ..forro_da_pessoa(no)
            },
        )];
        c
    };
    let digitar_forro = |p: &mut Projeto, altura: f64, espessura: f64| {
        p.transacao("a pessoa", |tx| {
            tx.alterar(forro, |f| {
                f.altura = altura;
                f.espessura = espessura;
            })
        })
        .expect("a pessoa");
    };

    // (a) Cabe no Quarto, que tem o pé-direito do pavimento: fica o que a pessoa digitou.
    let mut p = aplicar(&com(sala, 2300.0, 20.0, None));
    digitar_forro(&mut p, 2500.0, 50.0);
    let avisos = trazer(&mut p, &com(quarto, 2300.0, 20.0, None));
    let do_forro = p.forros().obter(forro).expect("forro");
    assert_eq!(
        (do_forro.comodo, do_forro.altura, do_forro.espessura),
        (quarto, 2500.0, 50.0)
    );
    assert_eq!(p.obter(sala).expect("sala").pe_direito, None);
    assert_eq!(p.obter(quarto).expect("quarto").pe_direito, None);
    assert!(
        ir026(&avisos, "Sala").is_empty() && ir026(&avisos, "Quarto").is_empty(),
        "{avisos:?}"
    );

    // (b) Não cabe: o Quarto tem 2.400 no arquivo e no projeto, e o topo do forro é 2.950.
    let mut p = aplicar(&com(sala, 2300.0, 20.0, Some(2400.0)));
    digitar_forro(&mut p, 2900.0, 50.0);
    let c = com(quarto, 2300.0, 20.0, Some(2400.0));
    assert_eq!(c.comparar(&p).recusa, None);
    let avisos = trazer(&mut p, &c);
    let do_forro = p.forros().obter(forro).expect("forro");
    assert_eq!(
        (do_forro.comodo, do_forro.altura, do_forro.espessura),
        (quarto, 2300.0, 20.0)
    );
    let ir039: Vec<&str> = avisos
        .iter()
        .filter(|a| a.codigo == "IR039")
        .map(|a| a.texto.as_str())
        .collect();
    assert_eq!(
        ir039,
        [
            "o forro do projeto (altura 2900 mm, espessura 50 mm) não cabe no cômodo em que o arquivo o pôs: ficaram a altura e a espessura do arquivo (2300 mm e 20 mm)"
        ]
    );
    assert!(
        !avisos
            .iter()
            .any(|a| a.codigo == "IR038" && a.texto.contains("do forro")),
        "{avisos:?}"
    );
    assert!(c.comparar(&p).nada_a_aplicar(), "{:?}", c.comparar(&p));

    // (c) O Quarto baixa no arquivo para 2.600 (no projeto era 3.000), e o forro digitado, 2.700 + 50, cabe no de antes.
    let mut p = aplicar(&com(sala, 2300.0, 20.0, None));
    digitar_forro(&mut p, 2700.0, 50.0);
    let c = com(quarto, 2300.0, 20.0, Some(2600.0));
    assert_eq!(c.comparar(&p).recusa, None);
    let avisos = trazer(&mut p, &c);
    let do_forro = p.forros().obter(forro).expect("forro");
    assert_eq!(
        (do_forro.comodo, do_forro.altura, do_forro.espessura),
        (quarto, 2700.0, 50.0)
    );
    assert_eq!(p.obter(quarto).expect("quarto").pe_direito, Some(3000.0));
    assert!(!ir026(&avisos, "Quarto").is_empty(), "{avisos:?}");

    // (d) A Sala também baixa no arquivo, para 2.600. O forro da pessoa, 2.700 + 50, vai para o Quarto, que tem 2.800 no
    // arquivo e nele cabe: a Sala fica com 2.600, sem pé-direito próprio, e sem `IR026` de "não cabe", porque o topo que
    // ela perdeu não conta nela.
    let mut p = aplicar(&com(sala, 2700.0, 50.0, None));
    let mut c = do_revit(&com_comodo(dois_pavimentos(2600.0), 2600.0));
    let base = c.comodos[0].1.clone();
    c.comodos.push((
        quarto,
        Comodo {
            nome: "Quarto".into(),
            ambiente: None,
            pe_direito: Some(2800.0),
            ..base
        },
    ));
    c.forros = vec![(
        forro,
        Forro {
            altura: 2700.0,
            espessura: 50.0,
            ..forro_da_pessoa(quarto)
        },
    )];
    assert_eq!(c.comparar(&p).recusa, None);
    let avisos = trazer(&mut p, &c);
    let do_forro = p.forros().obter(forro).expect("forro");
    assert_eq!(
        (do_forro.comodo, do_forro.altura, do_forro.espessura),
        (quarto, 2700.0, 50.0)
    );
    assert_eq!(terreo(&p).1.pe_direito, 2600.0);
    assert_eq!(p.obter(sala).expect("sala").pe_direito, None);
    assert!(
        ir026(&avisos, "Sala")
            .iter()
            .all(|t| !t.contains("não cabe")),
        "{avisos:?}"
    );
}

/// O forro da pessoa, com o topo em 2.800 mm.
fn forro_da_pessoa(comodo: Id<Comodo>) -> Forro {
    Forro {
        comodo,
        material: None,
        altura: 2780.0,
        espessura: 20.0,
        acabamento: String::new(),
        contorno: None,
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

/// A luz de teto da pessoa, a 2.750 mm.
fn luz_da_pessoa(comodo: Id<Comodo>, ponto: PontoPlanta) -> Ponto {
    Ponto {
        tipo: TipoDePonto::LuzDeTeto,
        apoio: ApoioDoPonto::Forro { comodo, ponto },
        altura: Some(2750.0),
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

/// O pavimento baixou no arquivo novo, e o forro que a pessoa desenhou não cabe mais: o cômodo dele fica com a altura
/// de antes, com aviso, em vez de o projeto recusar a importação inteira. Vale para todo IFC, e também para o cômodo
/// que o arquivo não tem.
#[test]
fn o_forro_da_pessoa_que_deixa_de_caber_nao_derruba_a_importacao() {
    for converter in [de_ifc as fn(&str) -> Conversao, do_revit] {
        let com = |distancia: f64| converter(&com_comodo(dois_pavimentos(distancia), distancia));
        let mut p = aplicar(&com(3000.0));
        let do_arquivo = p.comodos().iter().next().expect("cômodo").0;
        let da_pessoa = p
            .transacao("cômodo da pessoa", |tx| {
                let mut c = tx.obter(do_arquivo).expect("cômodo").clone();
                assert_eq!(c.pe_direito, None);
                c.nome = "Da pessoa".into();
                Ok(tx.inserir(c))
            })
            .expect("cômodo da pessoa")
            .0;
        // O forro num, só a luz no outro: o modelo confere os dois.
        p.transacao("da pessoa", |tx| {
            let canto = tx.obter(da_pessoa).expect("cômodo").contorno[0];
            tx.inserir(forro_da_pessoa(do_arquivo));
            tx.inserir(luz_da_pessoa(da_pessoa, canto));
            Ok(())
        })
        .expect("da pessoa");
        let altura = |p: &Projeto, id: Id<Comodo>| p.obter(id).expect("cômodo").pe_direito;

        // Cabe: nada muda no cômodo.
        trazer(&mut p, &com(2800.0));
        assert_eq!(terreo(&p).1.pe_direito, 2800.0);
        assert_eq!([do_arquivo, da_pessoa].map(|id| altura(&p, id)), [None; 2]);

        let c = com(2600.0);
        assert_eq!(c.comparar(&p).mudam.get(&TipoObjeto::Comodo), Some(&2));
        let avisos = trazer(&mut p, &c);
        assert_eq!(terreo(&p).1.pe_direito, 2600.0);
        let esperado = [Some(2800.0); 2];
        assert_eq!([do_arquivo, da_pessoa].map(|id| altura(&p, id)), esperado);
        let ir026 = |nome: &str| {
            let do_comodo = |a: &&AvisoIfc| {
                a.codigo == "IR026"
                    && a.nome.as_deref() == Some(nome)
                    && a.texto.contains("não cabe")
            };
            avisos.iter().filter(do_comodo).count()
        };
        assert_eq!((ir026("Sala"), ir026("Da pessoa")), (1, 1), "{avisos:?}");

        // O pavimento volta a subir: o cômodo do arquivo o segue de novo, e o que o arquivo não traz fica com o próprio.
        trazer(&mut p, &com(3000.0));
        assert_eq!(terreo(&p).1.pe_direito, 3000.0);
        let esperado = [None, Some(2800.0)];
        assert_eq!([do_arquivo, da_pessoa].map(|id| altura(&p, id)), esperado);
    }
}

/// Dois pés-direitos servem, o do arquivo e o próprio que a pessoa deu ao cômodo: fica o menor.
#[test]
fn o_comodo_em_que_o_forro_nao_cabe_fica_com_o_menor_pe_direito_que_serve() {
    let c = do_revit(&com_comodo(dois_pavimentos(3000.0), 3000.0));
    let comodo = c.comodos[0].0;
    let mut p = aplicar(&c);
    corrigir(&mut p, 2700.0);
    p.transacao("da pessoa", |tx| {
        tx.alterar(comodo, |c| c.pe_direito = Some(3100.0))?;
        tx.inserir(Forro {
            altura: 2880.0, // Topo em 2.900 mm.
            ..forro_da_pessoa(comodo)
        });
        Ok(())
    })
    .expect("da pessoa");
    let avisos = trazer(&mut p, &c);
    assert_eq!(terreo(&p).1.pe_direito, 2700.0);
    assert_eq!(p.obter(comodo).expect("cômodo").pe_direito, Some(3000.0));
    // O ambiente do cômodo tem o mesmo nome, e o pé-direito dele, corrigido, também sai no `IR026`.
    assert_eq!(
        ir026(&avisos, "Sala").last().map(String::as_str),
        Some(
            "o forro ou um ponto do cômodo não cabe no pé-direito de 2700 mm: o cômodo ficou com 3000 mm"
        )
    );
}

/// O ponto apoiado no piso também tem altura, e tem de caber como o do forro.
#[test]
fn o_ponto_apoiado_no_piso_tambem_tem_de_caber() {
    let com = |distancia: f64| do_revit(&com_comodo(dois_pavimentos(distancia), distancia));
    let c = com(3000.0);
    let comodo = c.comodos[0].0;
    let mut p = aplicar(&c);
    p.transacao("da pessoa", |tx| {
        let ponto = tx.obter(comodo).expect("cômodo").contorno[0];
        tx.inserir(Ponto {
            apoio: ApoioDoPonto::Piso { comodo, ponto },
            ..luz_da_pessoa(comodo, ponto)
        });
        Ok(())
    })
    .expect("da pessoa");
    // Cabe nos 2.800, e não nos 2.600.
    for (distancia, esperado) in [(2800.0, None), (2600.0, Some(2800.0))] {
        trazer(&mut p, &com(distancia));
        assert_eq!(terreo(&p).1.pe_direito, distancia);
        assert_eq!(p.obter(comodo).expect("cômodo").pe_direito, esperado);
    }
}

/// No IFC comum nada muda: o nível segue o arquivo, e o ambiente fica com o do projeto, com o aviso.
#[test]
fn no_ifc_comum_o_nivel_continua_seguindo_o_arquivo() {
    let mut p = aplicar(&de_ifc(&dois_pavimentos(3000.0)));
    corrigir(&mut p, 2700.0);
    let avisos = trazer(&mut p, &de_ifc(&dois_pavimentos(1500.0)));
    let [(nivel, _), (ambiente, _)] = do_terreo(&p);
    assert_eq!((nivel, ambiente), (1500.0, 2700.0));
    assert_eq!(avisos.iter().filter(|a| a.codigo == "IR026").count(), 1);
}

#[test]
fn escolher_niveis_deixa_so_os_pes_direitos_deles() {
    let c = do_revit(&dois_pavimentos(300.0));
    // Os dois pavimentos e o ambiente das paredes do térreo.
    assert_eq!(c.pes_direitos_a_definir.len(), 3);
    let de_cima: Vec<_> = c
        .niveis
        .iter()
        .filter(|(_, n)| n.nome == "De cima")
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(c.so_niveis(&de_cima).pes_direitos_a_definir.len(), 1);
    assert!(c.so_niveis(&[]).pes_direitos_a_definir.is_empty());
}

// ---------------------------------------------------------------- arquivo sem pavimento

#[test]
fn sem_pavimento_as_paredes_so_entram_nativas_com_o_criado() {
    let ifc = sem_pavimento(&[-1200.0, -1200.0, 1500.0]);
    let c = de_ifc(&ifc);
    assert_eq!((c.niveis.len(), c.paredes.len()), (0, 0));
    assert_eq!((c.pavimento_criado, avisos(&c, "IR037")), (None, 0));

    let c = do_revit(&ifc);
    assert_eq!((c.niveis.len(), c.paredes.len()), (1, 2));
    assert_eq!(c.pavimento_criado, Some(c.niveis[0].0));
    let nivel = &c.niveis[0].1;
    assert_eq!((nivel.elevacao, nivel.pe_direito), (-1200.0, 2800.0));
    let aviso = c.avisos.iter().find(|a| a.codigo == "IR037");
    let texto = &aviso.expect("IR037").texto;
    assert!(
        texto.contains("-1200 mm") && texto.contains("2 de 3"),
        "{texto}"
    );
    let p = aplicar(&c);
    let (_, n) = p.niveis().iter().next().expect("nível");
    assert_eq!(nomes(&p, &n.etiquetas), MARCADO);
    assert_eq!(c.referencias.len(), 1, "a de outra altura vai em malha");
}

#[test]
fn com_pavimento_no_arquivo_nao_se_cria_outro() {
    let c = do_revit(&dois_pavimentos(3000.0));
    assert_eq!((c.niveis.len(), avisos(&c, "IR037")), (2, 0));
    assert_eq!(c.pavimento_criado, None);
}

/// O pavimento criado tem sempre o mesmo Id no mesmo arquivo, e outro em outro arquivo.
#[test]
fn trazer_de_novo_nao_cria_outro_pavimento() {
    let c = do_revit(&sem_pavimento(&[500.0]));
    let mut p = aplicar(&c);
    let id = p.niveis().iter().next().expect("nível").0;
    p.transacao("editar", |tx| {
        tx.alterar(id, |n| {
            n.nome = "Térreo".into();
            n.pe_direito = 3000.0;
            n.etiquetas.pop();
        })
    })
    .expect("editar");
    trazer(&mut p, &c);
    assert_eq!(p.niveis().len(), 1);
    // A parede desceu: o pavimento vai junto, e o nome e o pé-direito que a pessoa deu ficam.
    trazer(&mut p, &do_revit(&sem_pavimento(&[200.0])));
    let (_, n) = p.niveis().iter().next().expect("nível");
    assert_eq!((n.nome.as_str(), n.pe_direito), ("Térreo", 3000.0));
    assert_eq!((n.elevacao, p.niveis().len()), (200.0, 1));
    assert_eq!(p.paredes().len(), 1);

    let outro = sem_pavimento(&[500.0]).replace("0YvctVUKr0kugbFTf53O9L", "0YvctVUKr0kugbFTf53O9M");
    assert_ne!(do_revit(&outro).pavimento_criado, Some(id));
}

/// O que é contido no prédio, ou solto no arquivo, é do pavimento criado; e o prédio não muda o Id dele.
#[test]
fn o_que_esta_no_predio_entra_no_pavimento_criado() {
    let solto = sem_pavimento(&[0.0, 0.0]);
    let no_predio = trocar(
        solto.clone(),
        "ENDSEC;\nEND-ISO",
        "#950=IFCBUILDING('1PredioDeTeste00000001',$,'P',$,$,#9,$,$,.ELEMENT.,$,$,$);\n\
#951=IFCRELCONTAINEDINSPATIALSTRUCTURE('1RelDoPredio0000000001',$,$,$,(#1000),#950);\nENDSEC;\nEND-ISO",
    );
    let (a, b) = (do_revit(&solto), do_revit(&no_predio));
    assert_eq!((a.paredes.len(), b.paredes.len()), (2, 2));
    assert_eq!(a.pavimento_criado, b.pavimento_criado);
}

/// Uma parede perdida muito abaixo leva o pavimento junto, e o aviso mostra. Não há regra para adivinhar.
#[test]
fn a_parede_perdida_leva_o_pavimento_mas_aparece_no_aviso() {
    let c = do_revit(&sem_pavimento(&[-50000.0, 0.0, 0.0, 0.0]));
    assert_eq!((c.paredes.len(), c.referencias.len()), (1, 3));
    let aviso = c.avisos.iter().find(|a| a.codigo == "IR037");
    let texto = &aviso.expect("IR037").texto;
    assert!(
        texto.contains("-50000 mm") && texto.contains("1 de 4"),
        "{texto}"
    );
}

/// Sem parede: a base do elemento mais baixo, aqui uma malha. Sem nada que se meça: zero.
#[test]
fn sem_parede_vale_a_base_dos_outros_e_sem_nada_o_zero() {
    let malha = "#960=IFCCARTESIANPOINTLIST3D(((0.,0.,-700.),(1000.,0.,-700.),(0.,1000.,-700.),(0.,0.,300.)));\n\
#961=IFCTRIANGULATEDFACESET(#960,$,.T.,((1,3,2),(1,2,4),(2,3,4),(3,1,4)),$);\n\
#962=IFCSHAPEREPRESENTATION(#3,'Body','Tessellation',(#961));\n#963=IFCPRODUCTDEFINITIONSHAPE($,$,(#962));\n\
#964=IFCBUILDINGELEMENTPROXY('1ObjetoDeTeste00000001',$,'O',$,$,#9,#963,$,$);\nENDSEC;\nEND-ISO";
    let ifc = trocar(sem_pavimento(&[]), "ENDSEC;\nEND-ISO", malha);
    let c = do_revit(&ifc);
    assert_eq!(c.niveis[0].1.elevacao, -700.0);
    let p = aplicar(&c);
    let (_, m) = p.malhas().iter().next().expect("malha");
    assert_eq!(
        p.obter(m.ambiente).expect("ambiente").nivel,
        c.pavimento_criado
    );

    let c = do_revit(&sem_pavimento(&[]));
    assert_eq!((c.niveis.len(), c.niveis[0].1.elevacao), (1, 0.0));
    aplicar(&c);
}

/// O projeto que tem as paredes em malha, de antes de o pavimento ser criado: elas trocam no lugar.
#[test]
fn importado_sem_pavimento_e_depois_com_ele() {
    let ifc = sem_pavimento(&[500.0, 500.0]);
    let mut p = aplicar(&de_ifc(&ifc));
    assert_eq!((p.paredes().len(), p.malhas().len()), (0, 2));
    let c = do_revit(&ifc);
    let previa = c.comparar(&p);
    assert_eq!(previa.mudam.get(&TipoObjeto::Parede), Some(&2));
    trazer(&mut p, &c);
    assert_eq!((p.paredes().len(), p.malhas().len()), (2, 0));
    let (_, n) = p.niveis().iter().next().expect("nível");
    assert_eq!(n.elevacao, 500.0);
}
