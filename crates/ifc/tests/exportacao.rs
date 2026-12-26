//! Testes da exportação IFC com o projeto de exemplo (casa de dois níveis com cozinha).

mod comum;

use std::collections::BTreeSet;

use comum::*;
use ifc::{
    ErroIfc, ModoMoveis, PerfilIfc, bytes_do_guid, exportar, gravar_pasta, perfis_de_fabrica,
};
use modelo::{
    Agua, Cobertura, Comodo, Fase, LadoReferencia, Laje, Material, Movel, ObjetoMalha, PerfilPilar,
    Pilar, Projeto, Recurso, TipoAbertura, TipoMaterial, Transformacao, Viga,
};

const INSTANTE: i64 = 1_796_434_386;

fn perfil_completo() -> PerfilIfc {
    perfis_de_fabrica().remove(0)
}

fn exportar_texto(projeto: &Projeto, perfil: &PerfilIfc) -> (String, ifc::ExportacaoIfc) {
    let e = exportar(projeto, perfil, INSTANTE).expect("exportar");
    let texto = String::from_utf8(e.arquivos[ifc::NOME_DO_IFC].clone()).expect("ASCII");
    (texto, e)
}

/// O GlobalId (primeiro argumento) de cada entidade do tipo.
fn guids_de(step: &Step, tipo: &str) -> BTreeSet<String> {
    step.de_tipo(tipo)
        .map(|e| step.argumentos_de(e)[0].trim_matches('\'').to_owned())
        .collect()
}

#[test]
fn arquivo_completo_e_bem_formado_e_confere_com_as_contagens() {
    let projeto = projeto_completo();
    let (texto, e) = exportar_texto(&projeto, &perfil_completo());
    let step = Step::ler(&texto);
    step.conferir_estrutura();
    let c = &e.contagens;
    assert_eq!(step.contar("IFCPROJECT"), 1);
    assert_eq!(step.contar("IFCSITE"), 1);
    assert_eq!(step.contar("IFCBUILDING"), 1);
    // Dois níveis do projeto. As paredes sem nível da área de serviço são do nível mais baixo (T5),
    // então não há nível implícito.
    assert_eq!(c.niveis, 2);
    assert_eq!(step.contar("IFCBUILDINGSTOREY"), 2);
    assert_eq!(c.paredes, projeto.paredes().len());
    assert_eq!(step.contar("IFCWALL"), 9);
    assert_eq!(step.contar("IFCDOOR"), c.portas);
    assert_eq!(step.contar("IFCWINDOW"), c.janelas);
    assert_eq!((c.portas, c.janelas, c.vaos), (2, 3, 1));
    // Cada abertura tem o seu vazio, e cada vazio é ligado a uma parede.
    assert_eq!(
        step.contar("IFCOPENINGELEMENT"),
        c.portas + c.janelas + c.vaos
    );
    assert_eq!(
        step.contar("IFCRELVOIDSELEMENT"),
        step.contar("IFCOPENINGELEMENT")
    );
    assert_eq!(step.contar("IFCRELFILLSELEMENT"), c.portas + c.janelas);
    assert_eq!(step.contar("IFCSPACE"), c.comodos);
    assert_eq!(step.contar("IFCCOVERING"), c.pisos + c.forros);
    assert_eq!((c.pisos, c.forros), (4, 3));
    assert_eq!(step.contar("IFCFURNITURE"), c.moveis);
    assert_eq!(step.contar("IFCPLATE"), c.chapas);
    assert_eq!(c.chapas, projeto.chapas().len());
    assert_eq!(c.entidades, step.entidades.len());
    assert!(texto.contains("FILE_SCHEMA(('IFC4'));"));
    // Os avisos: só o forro de espessura zero. O ambiente sem nível não vai mais para um nível
    // implícito (T5: a parede dele é do nível mais baixo), então não há o aviso IF006.
    let codigos: Vec<&str> = e.avisos.iter().map(|a| a.codigo).collect();
    assert_eq!(codigos, vec!["IF004"], "{:?}", e.avisos);
}

#[test]
fn mesmo_projeto_perfil_e_instante_dao_os_mesmos_bytes() {
    let projeto = projeto_completo();
    let a = exportar(&projeto, &perfil_completo(), INSTANTE).unwrap();
    let b = exportar(&projeto, &perfil_completo(), INSTANTE).unwrap();
    assert_eq!(a.arquivos, b.arquivos);
    // Outro instante muda o cabeçalho e o histórico, e nada do resto.
    let c = exportar(&projeto, &perfil_completo(), INSTANTE + 86_400).unwrap();
    assert_ne!(a.arquivos[ifc::NOME_DO_IFC], c.arquivos[ifc::NOME_DO_IFC]);
    assert_eq!(a.contagens, c.contagens);
}

#[test]
fn globalid_vem_do_identificador_do_objeto_e_nao_muda_com_outras_edicoes() {
    let mut projeto = projeto_completo();
    let (texto, _) = exportar_texto(&projeto, &perfil_completo());
    let step = Step::ler(&texto);
    // O GlobalId da parede desfaz-se no UUID dela.
    let uuids: BTreeSet<[u8; 16]> = projeto
        .paredes()
        .ids()
        .map(|i| *i.uuid().as_bytes())
        .collect();
    let decodificados: BTreeSet<[u8; 16]> = guids_de(&step, "IFCWALL")
        .iter()
        .map(|g| bytes_do_guid(g).expect("GlobalId válido"))
        .collect();
    assert_eq!(decodificados, uuids);
    // Móveis e chapas também.
    let moveis: BTreeSet<[u8; 16]> = projeto
        .moveis()
        .ids()
        .map(|i| *i.uuid().as_bytes())
        .collect();
    let de_moveis: BTreeSet<[u8; 16]> = guids_de(&step, "IFCFURNITURE")
        .iter()
        .map(|g| bytes_do_guid(g).unwrap())
        .collect();
    assert_eq!(de_moveis, moveis);
    let todos_antes: BTreeSet<String> = step
        .entidades
        .iter()
        .filter(|e| {
            e.argumentos.as_bytes().get(23) == Some(&b'\'') && e.argumentos.starts_with('\'')
        })
        .map(|e| e.argumentos[1..23].to_owned())
        .collect();

    // Acrescentar uma parede não muda o GlobalId de nada do que já existia.
    let amb = projeto.ambientes().ids().next().unwrap();
    inserir(
        &mut projeto,
        parede(
            amb,
            (0.0, 5000.0),
            (3000.0, 5000.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Construir,
        ),
    );
    let (texto2, _) = exportar_texto(&projeto, &perfil_completo());
    let step2 = Step::ler(&texto2);
    step2.conferir_estrutura();
    let todos_depois: BTreeSet<String> = step2
        .entidades
        .iter()
        .filter(|e| {
            e.argumentos.as_bytes().get(23) == Some(&b'\'') && e.argumentos.starts_with('\'')
        })
        .map(|e| e.argumentos[1..23].to_owned())
        .collect();
    assert!(
        todos_antes.is_subset(&todos_depois),
        "mudaram: {:?}",
        todos_antes.difference(&todos_depois).collect::<Vec<_>>()
    );
    // A parede e os seus 3 conjuntos (estado, quantidades e Axiordos) com a relação de cada um.
    assert_eq!(todos_depois.len() - todos_antes.len(), 1 + 3 * 2);
}

/// Um GlobalId no formato do IFC: 22 caracteres do alfabeto, entre apóstrofos.
fn e_global_id(argumento: &str) -> bool {
    argumento.len() == 24
        && argumento.starts_with('\'')
        && argumento.ends_with('\'')
        && argumento[1..23]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
}

#[test]
fn vao_sem_folha_leva_o_globalid_da_abertura_e_nenhum_globalid_se_repete() {
    // O vão sem folha (`TipoAbertura::Vao`) é o próprio vazio: o `IfcOpeningElement` dele leva o
    // GlobalId da abertura (`guid_ifc`), e assim volta com o Id original. Vale para os dois perfis.
    let projeto = projeto_completo();
    let vaos: BTreeSet<String> = projeto
        .aberturas()
        .iter()
        .filter(|(_, a)| a.tipo == TipoAbertura::Vao)
        .map(|(id, _)| ifc::guid_ifc(*id.uuid().as_bytes()))
        .collect();
    assert!(!vaos.is_empty(), "o projeto de exemplo tem vão sem folha");
    for perfil in perfis_de_fabrica() {
        let (texto, _) = exportar_texto(&projeto, &perfil);
        let step = Step::ler(&texto);
        let guids_dos_vazios = guids_de(&step, "IFCOPENINGELEMENT");
        assert!(
            vaos.is_subset(&guids_dos_vazios),
            "{}: vão sem folha sem o GlobalId da abertura: {:?}",
            perfil.identificacao.nome,
            vaos.difference(&guids_dos_vazios).collect::<Vec<_>>()
        );
        // Nenhum GlobalId repetido no arquivo, entre todas as entidades que o trazem como primeiro
        // argumento (elementos, relações, conjuntos e o resto).
        let mut vistos: BTreeSet<String> = BTreeSet::new();
        for e in &step.entidades {
            let argumentos = step.argumentos_de(e);
            let Some(primeiro) = argumentos.first() else {
                continue;
            };
            if e_global_id(primeiro) {
                assert!(
                    vistos.insert(primeiro.clone()),
                    "{}: GlobalId repetido {primeiro} (#{} {})",
                    perfil.identificacao.nome,
                    e.numero,
                    e.tipo
                );
            }
        }
        assert!(
            vistos.len() > 100,
            "o arquivo tem os GlobalIds dos elementos"
        );
    }
}

#[test]
fn fase_vira_o_status_do_ifc() {
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil_completo());
    let step = Step::ler(&texto);
    let mut status = std::collections::BTreeMap::new();
    for e in step.de_tipo("IFCPROPERTYENUMERATEDVALUE") {
        *status.entry(e.argumentos.clone()).or_insert(0) += 1;
    }
    let conta = |valor: &str| {
        status
            .iter()
            .filter(|(k, _)| {
                k.starts_with("'Status',$,(IFCLABEL('") && k.contains(&format!("('{valor}')"))
            })
            .map(|(_, n)| n)
            .sum::<i32>()
    };
    // Um estado por parede (9), por porta e janela (5) e por cobertura (7).
    let total: i32 = status.values().sum();
    assert_eq!(total, 9 + 5 + 7);
    // A parede e o piso de cerâmica da sala são a demolir.
    assert_eq!(conta("DEMOLISH"), 2);
    // Novos: a parede em 45°, a porta nela, a janela norte, o piso de porcelanato e 2 forros.
    assert_eq!(conta("NEW"), 1 + 1 + 1 + 1 + 2);
    assert_eq!(conta("EXISTING"), total - 2 - 6);
}

#[test]
fn geometria_das_paredes_segue_o_lado_de_referencia_e_a_direcao() {
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil_completo());
    // Parede sul: centro, 8000 x 150, o centro do retângulo no eixo.
    assert!(
        texto.contains("IFCRECTANGLEPROFILEDEF(.AREA.,$,#"),
        "perfil retangular"
    );
    let step = Step::ler(&texto);
    let perfis: Vec<String> = step
        .de_tipo("IFCRECTANGLEPROFILEDEF")
        .map(|e| {
            let a = step.argumentos_de(e);
            // (centro) lido do eixo 2D do perfil.
            let eixo = step.entidade(&a[2]);
            let ponto = step.entidade(step.argumentos_de(eixo)[0].as_str());
            format!("{}|{}|{}", ponto.argumentos, a[3], a[4])
        })
        .collect();
    // Sul (centro): centro (4000, 0).
    assert!(
        perfis.contains(&"(4000.,0.)|8000.|150.".to_owned()),
        "{perfis:#?}"
    );
    // Leste (esquerdo, vai de (8000,0) a (8000,4000)): a parede cresce para a direita do
    // sentido de marcha, isto é, a espessura fica em y local negativo: centro (2000, -75).
    assert!(
        perfis.contains(&"(2000.,-75.)|4000.|150.".to_owned()),
        "{perfis:#?}"
    );
    // Norte (direito): centro (4000, +75).
    assert!(
        perfis.contains(&"(4000.,75.)|8000.|150.".to_owned()),
        "{perfis:#?}"
    );
    // A parede em 45°: comprimento 1414,2136, e a direção (0,70710678; 0,70710678).
    assert!(
        perfis.iter().any(|p| p.ends_with("|1414.2136|120.")),
        "{perfis:#?}"
    );
    assert!(texto.contains("IFCDIRECTION((0.707106781,0.707106781,0.))"));
}

#[test]
fn abertura_fica_no_trecho_e_na_altura_certos() {
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil_completo());
    let step = Step::ler(&texto);
    // Janela da parede sul: x 1500, largura 2000, altura 1500, peitoril 900.
    let janela = step
        .de_tipo("IFCWINDOW")
        .find(|e| e.argumentos.contains("1500.,2000.,"))
        .expect("janela da parede sul");
    let a = step.argumentos_de(janela);
    assert_eq!((a[8].as_str(), a[9].as_str()), ("1500.", "2000."));
    let colocacao = step.entidade(&a[5]);
    let eixo = step.entidade(&step.argumentos_de(colocacao)[1]);
    let origem = step.entidade(&step.argumentos_de(eixo)[0]);
    assert_eq!(origem.argumentos, "(1500.,0.,900.)");
    // O vazio tem a espessura inteira da parede; a folha, 40 mm.
    assert!(step.de_tipo("IFCRECTANGLEPROFILEDEF").any(|e| {
        let a = step.argumentos_de(e);
        a[3] == "2000." && a[4] == "150."
    }));
    assert!(step.de_tipo("IFCRECTANGLEPROFILEDEF").any(|e| {
        let a = step.argumentos_de(e);
        a[3] == "2000." && a[4] == "40."
    }));
}

#[test]
fn coberturas_ficam_abaixo_do_piso_acabado_e_acima_da_altura_do_forro() {
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil_completo());
    let step = Step::ler(&texto);
    let mut pisos = Vec::new();
    let mut forros = Vec::new();
    for e in step.de_tipo("IFCCOVERING") {
        let a = step.argumentos_de(e);
        let colocacao = step.entidade(&a[5]);
        let eixo = step.entidade(&step.argumentos_de(colocacao)[1]);
        let origem = step
            .entidade(&step.argumentos_de(eixo)[0])
            .argumentos
            .clone();
        let z: &str = origem
            .trim_matches(['(', ')'])
            .split(',')
            .next_back()
            .unwrap();
        match a[8].as_str() {
            ".FLOORING." => pisos.push((a[2].clone(), z.to_owned())),
            ".CEILING." => forros.push((a[2].clone(), z.to_owned(), a[6].clone())),
            outro => panic!("{outro}"),
        }
    }
    // Piso de 10 mm: base em -10; o de 12 mm (porcelanato), em -12; o de 5 mm, em -5.
    let zs: BTreeSet<&str> = pisos.iter().map(|(_, z)| z.as_str()).collect();
    assert_eq!(zs, BTreeSet::from(["-10.", "-12.", "-5."]));
    // Forros: a altura é a da face de baixo (2500, 2450); o de espessura zero não tem corpo.
    let zs: BTreeSet<&str> = forros.iter().map(|(_, z, _)| z.as_str()).collect();
    assert_eq!(zs, BTreeSet::from(["2450.", "2500."]));
    assert_eq!(forros.iter().filter(|(_, _, rep)| rep == "$").count(), 1);
}

/// B3: cada água da cobertura sai no IFC com o próprio plano inclinado (caimento de 30%), e não
/// como uma laje plana do contorno inteiro.
#[test]
fn cada_agua_da_cobertura_sai_no_seu_plano_inclinado() {
    let mut p = Projeto::novo("Cobertura IFC");
    let superior = inserir(&mut p, nivel("Superior", 1, 3000.0, 2800.0));
    inserir(
        &mut p,
        Cobertura {
            nivel: superior,
            contorno: retangulo(0.0, 0.0, 6000.0, 4000.0),
            aguas: vec![
                Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                },
                Agua {
                    aresta_baixa: (2, 3),
                    caimento: Some(30.0),
                },
            ],
            beiral: 0.0,
            platibanda: None,
            material: None,
            acabamento: "Telha".into(),
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        },
    );
    let (texto, _) = exportar_texto(&p, &perfil_completo());
    let step = Step::ler(&texto);

    // Eixo Z do plano de cada água (normal para cima), lido da colocação da laje de cobertura.
    let mut normais = Vec::new();
    for e in step.de_tipo("IFCSLAB") {
        let a = step.argumentos_de(e);
        if a[8] != ".ROOF." {
            continue;
        }
        let colocacao = step.entidade(&a[5]);
        let eixo = step.entidade(&step.argumentos_de(colocacao)[1]);
        let direcao_z = step.entidade(&step.argumentos_de(eixo)[1]);
        let v: Vec<f64> = direcao_z
            .argumentos
            .trim_matches(['(', ')'])
            .split(',')
            .map(|n| n.parse().expect("número"))
            .collect();
        normais.push(v);
    }
    assert_eq!(normais.len(), 2, "uma laje por água");
    // Caimento de 30%: a normal tem componente vertical 1/sqrt(1+0,3^2) e horizontal 0,3/sqrt(1+0,3^2).
    let s = (1.0_f64 + 0.09).sqrt();
    for n in &normais {
        assert!((n[2] - 1.0 / s).abs() < 1e-6, "normal {n:?} não é a de 30%");
        assert!((n[0].hypot(n[1]) - 0.3 / s).abs() < 1e-6, "normal {n:?}");
    }
    // As duas águas caem para lados opostos: as componentes horizontais se anulam.
    assert!((normais[0][0] + normais[1][0]).abs() < 1e-6);
    assert!((normais[0][1] + normais[1][1]).abs() < 1e-6);
}

#[test]
fn comodos_carregam_area_e_pe_direito_e_cobertura_aponta_para_o_comodo() {
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil_completo());
    let step = Step::ler(&texto);
    // Área líquida de cada cômodo em m²: Sala 20, Cozinha 12, Quarto 14.
    let areas: BTreeSet<String> = step
        .de_tipo("IFCQUANTITYAREA")
        .filter(|e| e.argumentos.starts_with("'NetFloorArea'"))
        .map(|e| step.argumentos_de(e)[3].clone())
        .collect();
    assert_eq!(
        areas,
        BTreeSet::from(["20.".to_owned(), "12.".to_owned(), "14.".to_owned()])
    );
    // Toda cobertura de cômodo aparece numa relação IfcRelCoversSpaces.
    let cobertas: usize = step
        .de_tipo("IFCRELCOVERSSPACES")
        .map(|e| step.argumentos_de(e)[5].matches('#').count())
        .sum();
    assert_eq!(cobertas, 7);
}

#[test]
fn nivel_implicito_so_existe_quando_alguem_precisa() {
    // T5: a parede sem nível da área de serviço é do nível mais baixo, então o projeto completo não
    // tem nível implícito.
    let projeto = projeto_completo();
    let (texto, _) = exportar_texto(&projeto, &perfil_completo());
    assert!(!texto.contains("'Sem n\\X2\\00ED\\X0\\vel (eleva\\X2\\00E700E3\\X0\\o 0)'"));

    // Sem o ambiente sem nível, não há nível implícito.
    let mut p = Projeto::novo("Só térreo");
    let n = inserir(&mut p, nivel("Térreo", 0, 0.0, 2700.0));
    let amb = inserir(&mut p, ambiente("Sala", 0, Some(n)));
    inserir(
        &mut p,
        parede(
            amb,
            (0.0, 0.0),
            (3000.0, 0.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Existente,
        ),
    );
    let (texto, e) = exportar_texto(&p, &perfil_completo());
    assert_eq!(e.contagens.niveis, 1);
    assert_eq!(Step::ler(&texto).contar("IFCBUILDINGSTOREY"), 1);

    // O nome do nível implícito vem do perfil. Um móvel num ambiente sem nível o cria (as paredes
    // sem nível não criam mais: T5).
    let mut p = Projeto::novo("Móvel sem nível");
    inserir(&mut p, nivel("Térreo", 0, 0.0, 2700.0));
    let amb = inserir(&mut p, ambiente("Depósito", 0, None));
    p.transacao("móvel", |tx| {
        Ok(tx.inserir_movel(Movel {
            proximo_numero_peca: 1,
            ambiente: amb,
            nome: "Estante".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        }))
    })
    .unwrap();
    let mut perfil = perfil_completo();
    perfil.nomes.nivel_implicito = "Fora de nível".into();
    let (texto, _) = exportar_texto(&p, &perfil);
    assert!(texto.contains("'Fora de n\\X2\\00ED\\X0\\vel'"));
}

#[test]
fn projeto_vazio_exporta_so_a_estrutura() {
    let p = Projeto::novo("Vazio");
    let (texto, e) = exportar_texto(&p, &perfil_completo());
    let step = Step::ler(&texto);
    step.conferir_estrutura();
    assert!(e.avisos.is_empty());
    assert_eq!(step.contar("IFCBUILDINGSTOREY"), 0);
    // Nada de relação com lista vazia.
    assert_eq!(step.contar("IFCRELCONTAINEDINSPATIALSTRUCTURE"), 0);
    assert!(!texto.contains("(),"), "lista vazia");
    assert_eq!(step.contar("IFCRELAGGREGATES"), 2);
}

#[test]
fn incluir_desligado_tira_o_tipo_do_arquivo() {
    let projeto = projeto_completo();
    let contar = |ajusta: &dyn Fn(&mut PerfilIfc), tipo: &str| {
        let mut perfil = perfil_completo();
        ajusta(&mut perfil);
        let (texto, _) = exportar_texto(&projeto, &perfil);
        let step = Step::ler(&texto);
        step.conferir_estrutura();
        step.contar(tipo)
    };
    assert_eq!(contar(&|p| p.incluir.paredes = false, "IFCWALL"), 0);
    // Sem paredes, não há onde abrir: nada de portas, janelas e vazios.
    assert_eq!(contar(&|p| p.incluir.paredes = false, "IFCDOOR"), 0);
    assert_eq!(
        contar(&|p| p.incluir.paredes = false, "IFCOPENINGELEMENT"),
        0
    );
    assert_eq!(
        contar(&|p| p.incluir.aberturas = false, "IFCOPENINGELEMENT"),
        0
    );
    assert_eq!(contar(&|p| p.incluir.aberturas = false, "IFCWALL"), 9);
    assert_eq!(contar(&|p| p.incluir.comodos = false, "IFCSPACE"), 0);
    // Sem cômodos, as coberturas ficam sem espaço.
    assert_eq!(
        contar(&|p| p.incluir.comodos = false, "IFCRELCOVERSSPACES"),
        0
    );
    assert_eq!(contar(&|p| p.incluir.comodos = false, "IFCCOVERING"), 7);
    assert_eq!(contar(&|p| p.incluir.pisos = false, "IFCCOVERING"), 3);
    assert_eq!(contar(&|p| p.incluir.forros = false, "IFCCOVERING"), 4);
    assert_eq!(contar(&|p| p.incluir.moveis = false, "IFCFURNITURE"), 0);
    assert_eq!(contar(&|p| p.incluir.moveis = false, "IFCPLATE"), 0);
}

#[test]
fn corpo_unico_nao_escreve_chapas_e_o_arquivo_encolhe() {
    let projeto = projeto_completo();
    let (completo, _) = exportar_texto(&projeto, &perfil_completo());
    let mut leve = perfil_completo();
    leve.moveis = ModoMoveis::CorpoUnico;
    let (texto, e) = exportar_texto(&projeto, &leve);
    let step = Step::ler(&texto);
    step.conferir_estrutura();
    assert_eq!(step.contar("IFCPLATE"), 0);
    assert_eq!(step.contar("IFCFURNITURE"), 2);
    // Todos os sólidos das chapas estão no corpo do móvel.
    let moveis_com_corpo = step
        .de_tipo("IFCFURNITURE")
        .filter(|e| step.argumentos_de(e)[6] != "$")
        .count();
    assert_eq!(moveis_com_corpo, 2);
    assert_eq!(e.contagens.chapas, 18);
    assert!(texto.len() < completo.len());
}

#[test]
fn materiais_com_cor_viram_estilo_e_cada_material_aparece_uma_vez() {
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil_completo());
    let step = Step::ler(&texto);
    // MDF branco 18 (com cor), MDF branco 6 (sem cor), MDF madeirado 18, porcelanato.
    let nomes: BTreeSet<String> = step
        .de_tipo("IFCMATERIAL")
        .map(|e| step.argumentos_de(e)[0].clone())
        .collect();
    assert_eq!(nomes.len(), step.contar("IFCMATERIAL"), "material repetido");
    assert!(step.contar("IFCSURFACESTYLE") >= 2);
    assert_eq!(step.contar("IFCSURFACESTYLE"), step.contar("IFCCOLOURRGB"));
    // Uma só relação de material por material.
    assert!(step.contar("IFCRELASSOCIATESMATERIAL") <= step.contar("IFCMATERIAL"));
}

#[test]
fn texto_com_acento_apostrofo_e_contrabarra_sai_em_ascii_e_o_arquivo_continua_bem_formado() {
    let mut p = projeto_completo();
    let amb = p.ambientes().ids().next().unwrap();
    let (m, _) = p
        .transacao("movel", |tx| {
            Ok(tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente: amb,
                nome: "Armário d'água \\ ção — 😀".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            }))
        })
        .unwrap();
    let _ = m;
    let (texto, e) = exportar_texto(&p, &perfil_completo());
    Step::ler(&texto).conferir_estrutura();
    assert!(
        texto.contains(
            "'Arm\\X2\\00E1\\X0\\rio d''\\X2\\00E1\\X0\\gua \\\\ \\X2\\00E700E3\\X0\\o \\X2\\2014\\X0\\ \\X4\\0001F600\\X0\\'"
        ),
        "nome do móvel escapado"
    );
    // Móvel livre sem chapas: avisa e escreve sem corpo.
    assert!(e.avisos.iter().any(|a| a.codigo == "IF010"));
}

#[test]
fn avisos_de_parede_e_abertura_que_nao_cabem() {
    let mut p = Projeto::novo("Avisos");
    let n = inserir(&mut p, nivel("Térreo", 0, 0.0, 2700.0));
    let amb = inserir(&mut p, ambiente("Sala", 0, Some(n)));
    let c = LadoReferencia::Centro;
    let curta = inserir(
        &mut p,
        parede(
            amb,
            (0.0, 0.0),
            (2000.0, 0.0),
            150.0,
            2700.0,
            c,
            Fase::Existente,
        ),
    );
    // A parede de comprimento zero não pode ser criada pelo usuário (R2 do PR 139): cria-se a
    // válida e, depois dos vãos, zera-se a ponta final, como num arquivo antigo.
    let zero = inserir(
        &mut p,
        parede(
            amb,
            (5000.0, 0.0),
            (5000.0, 1000.0),
            150.0,
            2700.0,
            c,
            Fase::Existente,
        ),
    );
    // Passa do fim da parede: largura cortada (IF003).
    inserir(
        &mut p,
        abertura(
            curta,
            TipoAbertura::Porta,
            1500.0,
            (800.0, 2100.0, 0.0),
            Fase::Existente,
        ),
    );
    // Altura passa do alto da parede: cortada (IF003).
    inserir(
        &mut p,
        abertura(
            curta,
            TipoAbertura::Janela,
            100.0,
            (500.0, 2000.0, 1000.0),
            Fase::Existente,
        ),
    );
    // Começa depois do fim: fica de fora (IF002).
    inserir(
        &mut p,
        abertura(
            curta,
            TipoAbertura::Vao,
            2500.0,
            (800.0, 2100.0, 0.0),
            Fase::Existente,
        ),
    );
    // Parede sem corpo: a parede avisa (IF001) e a abertura nela fica de fora (IF002).
    inserir(
        &mut p,
        abertura(
            zero,
            TipoAbertura::Porta,
            0.0,
            (800.0, 2100.0, 0.0),
            Fase::Existente,
        ),
    );
    let p = com_parede_de_comprimento_zero(&p, (5000.0, 0.0));
    let (texto, e) = exportar_texto(&p, &perfil_completo());
    Step::ler(&texto).conferir_estrutura();
    let codigos: Vec<&str> = e.avisos.iter().map(|a| a.codigo).collect();
    assert_eq!(
        codigos.iter().filter(|c| **c == "IF001").count(),
        1,
        "{:?}",
        e.avisos
    );
    assert_eq!(
        codigos.iter().filter(|c| **c == "IF002").count(),
        2,
        "{:?}",
        e.avisos
    );
    assert_eq!(
        codigos.iter().filter(|c| **c == "IF003").count(),
        2,
        "{:?}",
        e.avisos
    );
    assert_eq!(
        (e.contagens.portas, e.contagens.janelas, e.contagens.vaos),
        (1, 1, 0)
    );
    let step = Step::ler(&texto);
    // A porta cortada ficou com 500 mm (de 1500 a 2000).
    let porta = step.de_tipo("IFCDOOR").next().unwrap();
    assert_eq!(step.argumentos_de(porta)[9], "500.");
    // A janela cortada tem 1700 mm de altura (1000 a 2700).
    let janela = step.de_tipo("IFCWINDOW").next().unwrap();
    assert_eq!(step.argumentos_de(janela)[8], "1700.");
}

#[test]
fn malhas_e_ferragens_ficam_de_fora_e_o_resumo_diz() {
    let mut p = projeto_completo();
    let amb = p.ambientes().ids().next().unwrap();
    p.transacao("malha", |tx| {
        let recurso = tx.inserir(Recurso {
            hash: "0".repeat(64),
            extensao: "glb".into(),
            nome_original: "sofa.glb".into(),
        });
        tx.inserir(ObjetoMalha {
            credito: None,
            parametrico: None,
            ambiente: amb,
            recurso,
            nome: "Sofá".into(),
            posicao: Transformacao::identidade(),
            dicas: None,
            etiquetas: vec![],
            partes_ocultas: vec![],
            mm_por_unidade: None,
            impressoes_das_partes: vec![],
            quarentena: None,
            partes_em_quarentena: Vec::new(),
            impressoes_das_partes_em_quarentena: Vec::new(),
            liberado_pela_pessoa: false,
            recurso_original: None,
            arquivo_original: None,
            laudo: None,
        });
        Ok(())
    })
    .unwrap();
    let (_, e) = exportar_texto(&p, &perfil_completo());
    assert_eq!(e.contagens.malhas_omitidas, 1);
    assert!(e.avisos.iter().any(|a| a.codigo == "IF005"));
    let resumo = String::from_utf8(e.arquivos[ifc::NOME_DO_RESUMO].clone()).unwrap();
    assert!(resumo.contains("Objetos de malha omitidos: 1"));
    assert!(resumo.contains("IF005"));
    assert!(resumo.contains(&format!("SHA-256 de {}: ", ifc::NOME_DO_IFC)));
}

#[test]
fn perfil_invalido_nunca_gera_arquivo_parcial() {
    let mut perfil = perfil_completo();
    perfil.espessura_da_folha_mm = -1.0;
    let r = exportar(&projeto_completo(), &perfil, INSTANTE);
    assert!(
        matches!(r, Err(ErroIfc::PerfilInvalido(ref e)) if e.len() == 1),
        "{r:?}"
    );
}

#[test]
fn nomes_do_perfil_trocam_os_marcadores() {
    let mut perfil = perfil_completo();
    perfil.nomes.parede = "Alvenaria {ambiente} #{n}".into();
    perfil.nomes.piso = "{acabamento} em {comodo}".into();
    perfil.nomes.edificio = Some("Residência".into());
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil);
    assert!(texto.contains("'Alvenaria Superior #") || texto.contains("'Alvenaria T"));
    assert!(texto.contains("Porcelanato 80x80 em Sala"));
    assert!(texto.contains("IFCBUILDING('"));
    assert!(texto.contains("'Resid\\X2\\00EA\\X0\\ncia'"));
}

#[test]
fn gravar_pasta_cria_dois_arquivos_e_nunca_sobrescreve() {
    let projeto = projeto_completo();
    let perfil = perfil_completo();
    let e = exportar(&projeto, &perfil, INSTANTE).unwrap();
    let pai = std::env::temp_dir().join(format!("axiordos-ifc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pai);
    let a = gravar_pasta(&pai, "Casa: Silva?", &perfil, &e).unwrap();
    let b = gravar_pasta(&pai, "Casa: Silva?", &perfil, &e).unwrap();
    assert_ne!(a, b);
    assert!(b.to_string_lossy().ends_with("-2"));
    for pasta in [&a, &b] {
        assert_eq!(
            std::fs::read(pasta.join(ifc::NOME_DO_IFC)).unwrap(),
            e.arquivos[ifc::NOME_DO_IFC]
        );
        assert!(pasta.join(ifc::NOME_DO_RESUMO).is_file());
    }
    let nome = a.file_name().unwrap().to_string_lossy().into_owned();
    assert!(nome.starts_with("Casa_ Silva_-ifc-"), "{nome}");
    assert!(nome.ends_with("-2026-12-05"), "{nome}");
    let _ = std::fs::remove_dir_all(&pai);
}

#[test]
fn objeto_com_medida_enorme_sai_de_fora_com_aviso_e_o_resto_sai() {
    let mut p = Projeto::novo("Longe");
    let n = inserir(&mut p, nivel("Térreo", 0, 0.0, 2700.0));
    let amb = inserir(&mut p, ambiente("Sala", 0, Some(n)));
    let c = LadoReferencia::Centro;
    let normal = inserir(
        &mut p,
        parede(
            amb,
            (0.0, 0.0),
            (3000.0, 0.0),
            150.0,
            2700.0,
            c,
            Fase::Existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            normal,
            TipoAbertura::Porta,
            500.0,
            (800.0, 2100.0, 0.0),
            Fase::Existente,
        ),
    );
    // O modelo só limita a coordenada de contorno; parede, abertura e móvel aceitam qualquer finito.
    inserir(
        &mut p,
        parede(
            amb,
            (1e16, 0.0),
            (1e16 + 1000.0, 0.0),
            150.0,
            2700.0,
            c,
            Fase::Existente,
        ),
    );
    inserir(
        &mut p,
        parede(
            amb,
            (0.0, 1000.0),
            (3000.0, 1000.0),
            1e200,
            1e200,
            c,
            Fase::Existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            normal,
            TipoAbertura::Janela,
            1500.0,
            (1e300, 1000.0, 900.0),
            Fase::Existente,
        ),
    );
    p.transacao("móvel longe", |tx| {
        tx.inserir_movel(Movel {
            proximo_numero_peca: 1,
            ambiente: amb,
            nome: "Longe".into(),
            posicao: Transformacao::translacao(5e15, 0.0, 0.0),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        });
        Ok(())
    })
    .expect("o modelo aceita");
    let (texto, e) = exportar_texto(&p, &perfil_completo());
    Step::ler(&texto).conferir_estrutura();
    let codigos: Vec<&str> = e.avisos.iter().map(|a| a.codigo).collect();
    assert_eq!(
        codigos.iter().filter(|c| **c == "IF011").count(),
        4,
        "{:?}",
        e.avisos
    );
    assert!(e.avisos.iter().any(|a| a.mensagem.starts_with("Parede ")));
    assert_eq!(e.contagens.paredes, 1);
    assert_eq!(e.contagens.portas, 1);
    assert_eq!(e.contagens.moveis, 0);
}

#[test]
fn nivel_com_elevacao_enorme_falha_dizendo_qual() {
    let mut p = Projeto::novo("Longe");
    inserir(&mut p, nivel("Cobertura", 0, 2e15, 2700.0));
    let r = exportar(&p, &perfil_completo(), INSTANTE);
    match r {
        Err(ErroIfc::ForaDaFaixa { objeto, .. }) => {
            assert!(objeto.contains("Cobertura"), "{objeto}")
        }
        outro => panic!("{outro:?}"),
    }
}

#[test]
fn abertura_ou_comodo_minusculos_nao_geram_medida_zero() {
    let mut p = Projeto::novo("Minúsculos");
    let n = inserir(&mut p, nivel("Térreo", 0, 0.0, 2700.0));
    let amb = inserir(&mut p, ambiente("Sala", 0, Some(n)));
    let c = LadoReferencia::Centro;
    let w = inserir(
        &mut p,
        parede(
            amb,
            (0.0, 0.0),
            (3000.0, 0.0),
            150.0,
            2700.0,
            c,
            Fase::Existente,
        ),
    );
    // Encostada no fim da parede (sobram 0,00004 mm) e estreita demais.
    inserir(
        &mut p,
        abertura(
            w,
            TipoAbertura::Porta,
            2999.99996,
            (800.0, 2100.0, 0.0),
            Fase::Existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            w,
            TipoAbertura::Janela,
            1000.0,
            (0.00004, 1000.0, 900.0),
            Fase::Existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            w,
            TipoAbertura::Vao,
            1500.0,
            (800.0, 0.00004, 0.0),
            Fase::Existente,
        ),
    );
    let sala = Comodo {
        pe_direito: Some(0.00004),
        ..comodo("Sala", n, Some(amb), retangulo(0.0, 0.0, 3000.0, 3000.0))
    };
    inserir(&mut p, sala);
    let (texto, e) = exportar_texto(&p, &perfil_completo());
    let step = Step::ler(&texto);
    step.conferir_estrutura();
    let codigos: Vec<&str> = e.avisos.iter().map(|a| a.codigo).collect();
    assert_eq!(
        codigos,
        vec!["IF002", "IF002", "IF002", "IF012"],
        "{:?}",
        e.avisos
    );
    assert_eq!(
        (e.contagens.portas, e.contagens.janelas, e.contagens.vaos),
        (0, 0, 0)
    );
    assert_eq!(step.contar("IFCOPENINGELEMENT"), 0);
    // O cômodo sai sem corpo, mas sai.
    assert_eq!(step.contar("IFCSPACE"), 1);
    // Nenhuma medida zero escrita onde o esquema exige comprimento positivo.
    for e in step.de_tipo("IFCEXTRUDEDAREASOLID") {
        let a = step.argumentos_de(e);
        assert_ne!(a[3], "0.", "{}", e.argumentos);
    }
}

#[test]
fn nome_do_comodo_vai_em_name_e_long_name_e_o_perfil_muda_o_curto() {
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil_completo());
    let step = Step::ler(&texto);
    let nomes: BTreeSet<(String, String)> = step
        .de_tipo("IFCSPACE")
        .map(|e| {
            let a = step.argumentos_de(e);
            (a[2].clone(), a[7].clone())
        })
        .collect();
    assert_eq!(
        nomes,
        BTreeSet::from([
            ("'Sala'".to_owned(), "'Sala'".to_owned()),
            ("'Cozinha'".to_owned(), "'Cozinha'".to_owned()),
            ("'Quarto'".to_owned(), "'Quarto'".to_owned()),
        ])
    );
    let mut perfil = perfil_completo();
    perfil.nomes.comodo = "{n}".into();
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil);
    let step = Step::ler(&texto);
    let curtos: BTreeSet<String> = step
        .de_tipo("IFCSPACE")
        .map(|e| step.argumentos_de(e)[2].clone())
        .collect();
    assert_eq!(
        curtos,
        BTreeSet::from(["'1'".to_owned(), "'2'".to_owned(), "'3'".to_owned()])
    );
}

#[test]
fn texto_do_projeto_nao_e_trocado_de_novo_e_vazio_e_descricao_vem_do_perfil() {
    let mut p = Projeto::novo("Marcadores");
    p.transacao("cliente", |tx| {
        tx.alterar_meta(|m| m.cliente = Some("Silva {n}".into()));
        Ok(())
    })
    .unwrap();
    let n = inserir(&mut p, nivel("Térreo", 0, 0.0, 2700.0));
    let amb = inserir(&mut p, ambiente("Sala {n} {comodo}", 0, Some(n)));
    let w = inserir(
        &mut p,
        parede(
            amb,
            (0.0, 0.0),
            (3000.0, 0.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            w,
            TipoAbertura::Vao,
            500.0,
            (800.0, 2100.0, 0.0),
            Fase::Existente,
        ),
    );
    let mut perfil = perfil_completo();
    perfil.nomes.parede = "P{n} ({ambiente})".into();
    perfil.nomes.vazio = "Abertura em {objeto}".into();
    let (texto, _) = exportar_texto(&p, &perfil);
    assert!(texto.contains("'P1 (Sala {n} {comodo})'"), "{texto}");
    // A descrição do projeto usa {cliente}, e o texto do cliente também não é trocado de novo.
    assert!(texto.contains("'Cliente: Silva {n}'"));
    assert!(
        texto.contains("'Abertura em V"),
        "o nome do vazio vem do perfil"
    );
    assert!(
        !texto.contains("'V\\X2\\00E3\\X0\\o de V"),
        "sem 'Vão de Vão'"
    );
}

#[test]
fn corpo_unico_associa_os_materiais_ao_movel() {
    let mut perfil = perfil_completo();
    perfil.moveis = ModoMoveis::CorpoUnico;
    let (texto, _) = exportar_texto(&projeto_completo(), &perfil);
    let step = Step::ler(&texto);
    step.conferir_estrutura();
    // Um conjunto de constituintes por móvel, com os materiais das chapas (3 no balcão e no aéreo).
    assert_eq!(step.contar("IFCMATERIALCONSTITUENTSET"), 2);
    assert!(step.contar("IFCMATERIALCONSTITUENT") >= 4);
    let furniture: BTreeSet<String> = step
        .de_tipo("IFCFURNITURE")
        .map(|e| format!("#{}", e.numero))
        .collect();
    let associados: BTreeSet<String> = step
        .de_tipo("IFCRELASSOCIATESMATERIAL")
        .filter(|e| step.entidade(&step.argumentos_de(e)[5]).tipo == "IFCMATERIALCONSTITUENTSET")
        .flat_map(|e| {
            step.argumentos_de(e)[4]
                .trim_matches(['(', ')'])
                .split(',')
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(associados, furniture);
}

#[test]
fn nivel_implicito_sem_niveis_no_projeto_nao_avisa() {
    let mut p = Projeto::novo("Sem níveis");
    let amb = inserir(&mut p, ambiente("Sala", 0, None));
    inserir(
        &mut p,
        parede(
            amb,
            (0.0, 0.0),
            (3000.0, 0.0),
            150.0,
            2700.0,
            LadoReferencia::Centro,
            Fase::Existente,
        ),
    );
    let (_, e) = exportar_texto(&p, &perfil_completo());
    assert!(e.avisos.is_empty(), "{:?}", e.avisos);
    assert_eq!(e.contagens.niveis, 1);
}

#[test]
fn gravar_pasta_limita_o_nome_e_recusa_nome_de_arquivo_com_caminho() {
    let projeto = projeto_completo();
    let perfil = perfil_completo();
    let mut e = exportar(&projeto, &perfil, INSTANTE).unwrap();
    let pai = std::env::temp_dir().join(format!("axiordos-ifc-longo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pai);
    let obra = "Residência com um nome extraordinariamente longo para o cliente";
    let mut perfil_longo = perfil.clone();
    perfil_longo.identificacao.nome = "Perfil de coordenação com nome também muito comprido".into();
    let pasta = gravar_pasta(&pai, obra, &perfil_longo, &e).unwrap();
    let nome = pasta.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        nome.chars().count() <= 110,
        "{} caracteres: {nome}",
        nome.chars().count()
    );
    // Uma chave com caminho não grava nada fora da pasta.
    e.arquivos.insert("../fugiu.txt".into(), b"x".to_vec());
    let r = gravar_pasta(&pai, "Obra", &perfil, &e);
    assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
    assert!(!pai.join("fugiu.txt").exists());
    assert!(!pai.parent().unwrap().join("fugiu.txt").exists());
    let _ = std::fs::remove_dir_all(&pai);
}

/// Confere o arquivo com o IfcOpenShell (precisa de python3 com `ifcopenshell` e `pytest`):
/// `PYTHON=/caminho/do/python cargo test -p ifc -- --ignored externo` (sem `PYTHON`, usa `python3`).
#[test]
#[ignore = "precisa de python3 com ifcopenshell e pytest"]
fn externo_ifcopenshell_valida_os_dois_perfis() {
    let pasta = std::env::temp_dir().join(format!("axiordos-ifc-externo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).unwrap();
    let projeto = projeto_completo();
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ferramentas/validar_ifc.py");
    for (i, perfil) in perfis_de_fabrica().into_iter().enumerate() {
        let e = exportar(&projeto, &perfil, INSTANTE).unwrap();
        let caminho = pasta.join(format!("modelo-{i}.ifc"));
        std::fs::write(&caminho, &e.arquivos[ifc::NOME_DO_IFC]).unwrap();
        let esperado = pasta.join(format!("esperado-{i}.json"));
        std::fs::write(
            &esperado,
            comum::esperado(&projeto, perfil.moveis == ModoMoveis::Partes).to_string(),
        )
        .unwrap();
        let saida = std::process::Command::new(
            std::env::var("PYTHON").unwrap_or_else(|_| "python3".to_owned()),
        )
        .arg("-I")
        .arg(&script)
        .arg(&caminho)
        .arg(&esperado)
        .output()
        .expect("python3");
        let texto = String::from_utf8_lossy(&saida.stdout);
        assert!(
            saida.status.success(),
            "{texto}\n{}",
            String::from_utf8_lossy(&saida.stderr)
        );
        assert!(texto.contains("OK: sem problemas."), "{texto}");
        // Os objetos do modelo com volume ou caixa esperados foram todos conferidos.
        assert!(texto.contains("conferidos contra o modelo: "), "{texto}");
    }
    if std::env::var_os("AXIORDOS_IFC_MANTER").is_none() {
        let _ = std::fs::remove_dir_all(&pasta);
    }
}

/// Pilar, viga e laje com material: cada um aparece numa relação de material no IFC, com o mesmo
/// IfcMaterial, e nenhum fica sem material.
#[test]
fn pilar_viga_e_laje_levam_o_material_ao_ifc() {
    let mut p = Projeto::novo("Material da estrutura IFC");
    let terreo = inserir(&mut p, nivel("Térreo", 0, 0.0, 2800.0));
    let concreto = inserir(
        &mut p,
        Material {
            nome: "Concreto".into(),
            codigo: "CONC".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Outro,
            cor: Some([128, 128, 128]),
            textura: None,
            aparencia: None,
        },
    );
    inserir(
        &mut p,
        Pilar {
            nome: "P1".into(),
            nivel: terreo,
            ambiente: None,
            material: Some(concreto),
            perfil: PerfilPilar::Circular {
                centro: ponto(500.0, 500.0),
                raio: 100.0,
            },
            elevacao_base: 0.0,
            altura: 2800.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        },
    );
    inserir(
        &mut p,
        Viga {
            nome: "V1".into(),
            nivel: terreo,
            ambiente: None,
            material: Some(concreto),
            inicio: ponto(0.0, 0.0),
            fim: ponto(4000.0, 0.0),
            largura: 150.0,
            altura: 300.0,
            elevacao_base: 2500.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        },
    );
    inserir(
        &mut p,
        Laje {
            nome: "L1".into(),
            nivel: terreo,
            ambiente: None,
            material: Some(concreto),
            contorno: retangulo(0.0, 0.0, 4000.0, 3000.0),
            aberturas: Vec::new(),
            elevacao_topo: 0.0,
            espessura: 150.0,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        },
    );
    let (texto, _) = exportar_texto(&p, &perfil_completo());
    let step = Step::ler(&texto);
    step.conferir_estrutura();

    let objetos: BTreeSet<String> = ["IFCCOLUMN", "IFCBEAM", "IFCSLAB"]
        .iter()
        .flat_map(|tipo| step.de_tipo(tipo))
        .map(|e| format!("#{}", e.numero))
        .collect();
    assert_eq!(objetos.len(), 3, "pilar, viga e laje no arquivo");
    let associados: BTreeSet<String> = step
        .de_tipo("IFCRELASSOCIATESMATERIAL")
        .flat_map(|e| {
            step.argumentos_de(e)[4]
                .trim_matches(['(', ')'])
                .split(',')
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        associados, objetos,
        "pilar, viga e laje sem material no IFC"
    );
}
