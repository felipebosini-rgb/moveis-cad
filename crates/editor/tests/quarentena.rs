//! Testes de aceite do Q4 na sessão: quarentena, laudos, exame em segundo plano,
//! operações transacionais com desfazer/refazer byte a byte e conferência de impressões.

use std::collections::BTreeMap;

use editor::{AvisoAoAbrir, ErroQuarentena, Sessao};
use importador::Acompanhamento;
use inspecao::{Achado, Codigo, Correcao, Gravidade, Laudo, RegrasDeInspecao, ResumoDoLaudo};
use modelo::{
    Ambiente, ChaveDoLaudo, Etiqueta, Id, ImpressaoDaParte, ObjetoMalha, ParteDaMalha, Projeto,
    Quarentena, Recurso, Transformacao,
};
use sha2::{Digest, Sha256};
use vista3d::{ChaveCena, VersaoDoRecurso};

/// OBJ simples com dois cubos separados (dois corpos no nó 0) para testar partes e impressões.
const OBJ_DOIS_CUBOS: &str = "\
o Cubos
v 0 0 0
v 100 0 0
v 100 100 0
v 0 100 0
v 0 0 100
v 100 0 100
v 100 100 100
v 0 100 100
f 1 2 3
f 1 3 4
f 5 7 6
f 5 8 7
f 1 5 6
f 1 6 2
f 2 6 7
f 2 7 3
f 3 7 8
f 3 8 4
f 4 8 5
f 4 5 1
v 300 0 0
v 400 0 0
v 400 100 0
v 300 100 0
v 300 0 100
v 400 0 100
v 400 100 100
v 300 100 100
f 9 10 11
f 9 11 12
f 13 15 14
f 13 16 15
f 9 13 14
f 9 14 10
f 10 14 15
f 10 15 11
f 11 15 16
f 11 16 12
f 12 16 13
f 12 13 9
";

/// OBJ diferente (um único cubo maior) para testar troca de recurso e limpeza de partes.
const OBJ_UM_CUBO_GRANDE: &str = "\
o CuboGrande
v 0 0 0
v 500 0 0
v 500 500 0
v 0 500 0
v 0 0 500
v 500 0 500
v 500 500 500
v 0 500 500
f 1 2 3
f 1 3 4
f 5 7 6
f 5 8 7
f 1 5 6
f 1 6 2
f 2 6 7
f 2 7 3
f 3 7 8
f 3 8 4
f 4 8 5
f 4 5 1
";

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn json_do_projeto(projeto: &Projeto) -> String {
    serde_json::to_string_pretty(projeto).expect("serializar projeto")
}

/// Monta um projeto com ambiente, etiqueta, um recurso OBJ de dois cubos e um `ObjetoMalha`.
fn projeto_com_bloco(
    bytes_obj: &[u8],
    configurar_bloco: impl FnOnce(&mut ObjetoMalha, Id<Recurso>, String),
) -> (
    Projeto,
    Id<ObjetoMalha>,
    Id<Recurso>,
    BTreeMap<String, Vec<u8>>,
) {
    let hash = sha256_hex(bytes_obj);
    let mut projeto = Projeto::novo("Teste Q4");
    let mut id_malha = Id::novo();
    let mut id_rec = Id::novo();

    projeto
        .transacao("Montar bloco", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let etq = tx.inserir(Etiqueta {
                nome: "Decoração".into(),
                cor: [120, 140, 160],
                visivel: true,
            });
            let rec = tx.inserir(Recurso {
                hash: hash.clone(),
                extensao: "obj".into(),
                nome_original: "bloco.obj".into(),
            });
            let mut bloco = ObjetoMalha {
                credito: None,
                parametrico: None,
                nome: "Cadeira".into(),
                ambiente: amb,
                posicao: Transformacao {
                    translacao: [120.0, 250.0, 0.0],
                    rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                },
                recurso: rec,
                dicas: None,
                etiquetas: vec![etq],
                mm_por_unidade: Some(1.0),
                partes_ocultas: vec![],
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            };
            configurar_bloco(&mut bloco, rec, hash.clone());
            id_malha = tx.inserir(bloco);
            id_rec = rec;
            Ok(())
        })
        .unwrap();

    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash}.obj"), bytes_obj.to_vec());
    (projeto, id_malha, id_rec, recursos)
}

#[test]
fn teste_aceite_3_laudo_citado_ausente_no_zip_abre_sem_erro_e_entra_em_laudos_pendentes() {
    let bytes = OBJ_DOIS_CUBOS.as_bytes();
    let (projeto, id_malha, _, recursos) = projeto_com_bloco(bytes, |bloco, _, hash| {
        bloco.laudo = Some(ChaveDoLaudo {
            hash_recurso: hash,
            mm_por_unidade: 1.0,
            versao_regras: inspecao::VERSAO_REGRAS_PADRAO,
        });
    });
    let json_antes = json_do_projeto(&projeto);

    // Abre passando mapa de laudos VAZIO (simula laudo citado ausente no ZIP).
    let (mut sessao, avisos) = Sessao::de_arquivo_com_laudos(projeto, &recursos, &BTreeMap::new());
    assert!(
        avisos.is_empty(),
        "não deve gerar aviso de erro ao abrir: {avisos:?}"
    );
    assert_eq!(
        sessao.objetos_para_reexaminar(inspecao::VERSAO_REGRAS_PADRAO),
        vec![id_malha]
    );

    // Roda exame em segundo plano (thread real com Acompanhamento) e entrega à sessão.
    let acomp = Acompanhamento::default();
    let tarefa = sessao.iniciar_exame_em_segundo_plano(RegrasDeInspecao::padrao(), acomp);
    let pendentes = tarefa.aguardar().expect("exame não foi cancelado");
    sessao.receber_laudos_pendentes(pendentes);

    // Objeto aparece em laudos_pendentes() sem alterar o projeto nem o histórico.
    assert!(sessao.laudos_pendentes().contains_key(&id_malha));
    let pendente = &sessao.laudos_pendentes()[&id_malha];
    assert!(pendente.era_sem_laudo);
    assert_eq!(pendente.chave.versao_regras, inspecao::VERSAO_REGRAS_PADRAO);
    assert_eq!(json_do_projeto(sessao.projeto()), json_antes);
    assert!(!sessao.pode_desfazer());
}

#[test]
fn reexame_com_versao_de_regras_nova_so_acrescenta_achados_e_nao_altera_projeto() {
    let bytes = OBJ_DOIS_CUBOS.as_bytes();
    let hash = sha256_hex(bytes);
    let chave_v1 = ChaveDoLaudo {
        hash_recurso: hash.clone(),
        mm_por_unidade: 1.0,
        versao_regras: 1,
    };
    let laudo_v1 = Laudo {
        versao_das_regras: 1,
        mm_por_unidade: 1.0,
        achados: vec![Achado {
            codigo: Codigo::B03,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: 2,
            medida: None,
            correcao: Correcao::Automatica,
            dados_extras: None,
        }],
        resumo: ResumoDoLaudo {
            atencao: 1,
            triangulos: 24,
            ..ResumoDoLaudo::default()
        },
    };
    let mut laudos = BTreeMap::new();
    laudos.insert(
        chave_v1.nome_arquivo(),
        serde_json::to_vec_pretty(&laudo_v1).unwrap(),
    );

    let (projeto, id_malha, _, recursos) = projeto_com_bloco(bytes, |bloco, _, _| {
        bloco.laudo = Some(chave_v1.clone());
        bloco.liberado_pela_pessoa = true;
    });
    let json_antes = json_do_projeto(&projeto);

    let (mut sessao, avisos) = Sessao::de_arquivo_com_laudos(projeto, &recursos, &laudos);
    assert!(avisos.is_empty());

    // Com versão 1, não precisa reexaminar.
    assert!(sessao.objetos_para_reexaminar(1).is_empty());

    // Com versão 2 e limite de triângulos menor (para disparar B12), reexamina.
    let mut regras_v2 = RegrasDeInspecao::padrao();
    regras_v2.versao = 2;
    regras_v2.triangulos_max = 10;

    let n = sessao
        .examinar_pendentes_com_regras(&regras_v2, &Acompanhamento::default())
        .unwrap();
    assert_eq!(n, 1);

    let pendente = &sessao.laudos_pendentes()[&id_malha];
    assert!(!pendente.era_sem_laudo);
    assert_eq!(pendente.chave.versao_regras, 2);
    // Preserva o achado antigo (B03) e acrescenta o novo (B12).
    assert!(
        pendente
            .laudo
            .achados
            .iter()
            .any(|a| a.codigo == Codigo::B03)
    );
    assert!(
        pendente
            .laudo
            .achados
            .iter()
            .any(|a| a.codigo == Codigo::B12)
    );
    assert!(pendente.codigos_novos.contains(&"B12".to_string()));
    assert!(!pendente.codigos_novos.contains(&"B03".to_string()));

    // Projeto não muda (bloco continua liberado, sem voltar à quarentena) e histórico intacto.
    assert_eq!(json_do_projeto(sessao.projeto()), json_antes);
    assert!(
        sessao
            .projeto()
            .obter(id_malha)
            .unwrap()
            .liberado_pela_pessoa
    );
    assert!(
        sessao
            .projeto()
            .obter(id_malha)
            .unwrap()
            .quarentena
            .is_none()
    );
    assert!(!sessao.pode_desfazer());
}

#[test]
fn teste_aceite_5_desfazer_e_refazer_byte_a_byte_de_todas_as_operacoes_de_quarentena() {
    let bytes1 = OBJ_DOIS_CUBOS.as_bytes();
    let bytes2 = OBJ_UM_CUBO_GRANDE.as_bytes();
    let hash2 = sha256_hex(bytes2);

    let (mut projeto, id_malha, _id_rec1, recursos) = projeto_com_bloco(bytes1, |_, _, _| {});
    // Adiciona o segundo recurso na tabela de recursos para testar `trocar_recurso`.
    let mut id_rec2 = Id::novo();
    projeto
        .transacao("Adicionar recurso limpo", |tx| {
            id_rec2 = tx.inserir(Recurso {
                hash: hash2.clone(),
                extensao: "obj".into(),
                nome_original: "limpo.obj".into(),
            });
            Ok(())
        })
        .unwrap();

    let (mut sessao, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty());

    // Carrega a cena do segundo recurso na sessão para conferir a limpeza de partes.
    let cena2 = importador::ler_bytes(
        importador::Formato::Obj,
        bytes2,
        &importador::recursos::RecursosEmMemoria::novo(),
        &importador::Opcoes {
            mm_por_unidade_padrao: 1.0,
            ..Default::default()
        },
    )
    .unwrap();
    sessao.registrar_cena_importada(ChaveCena::nova(id_rec2, Some(1.0)), cena2);

    // 1) por_em_quarentena
    let antes_1 = json_do_projeto(sessao.projeto());
    sessao
        .por_em_quarentena(id_malha, vec!["B12".into(), "B01".into(), "B01".into()])
        .unwrap();
    let depois_1 = json_do_projeto(sessao.projeto());
    assert_eq!(
        sessao.projeto().obter(id_malha).unwrap().quarentena,
        Some(Quarentena {
            codigos: vec!["B01".into(), "B12".into()]
        })
    );
    assert!(sessao.desfazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), antes_1);
    assert!(sessao.refazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), depois_1);

    // Recusa códigos vazios sem alterar nada.
    assert!(matches!(
        sessao.por_em_quarentena(id_malha, vec![]),
        Err(ErroQuarentena::CodigosVazios)
    ));

    // 2) por_partes_em_quarentena
    let antes_2 = json_do_projeto(sessao.projeto());
    let parte0 = ParteDaMalha {
        no: 0,
        corpo: Some(0),
    };
    let parte1 = ParteDaMalha {
        no: 0,
        corpo: Some(1),
    };
    sessao
        .por_partes_em_quarentena(id_malha, vec![parte1, parte0, parte0])
        .unwrap();
    let depois_2 = json_do_projeto(sessao.projeto());
    let obj = sessao.projeto().obter(id_malha).unwrap();
    assert_eq!(obj.partes_em_quarentena, vec![parte0, parte1]);
    assert_eq!(obj.impressoes_das_partes_em_quarentena.len(), 2);
    assert!(sessao.desfazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), antes_2);
    assert!(sessao.refazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), depois_2);

    // 3) tirar_da_quarentena
    let antes_3 = json_do_projeto(sessao.projeto());
    sessao.tirar_da_quarentena(id_malha).unwrap();
    let depois_3 = json_do_projeto(sessao.projeto());
    let obj = sessao.projeto().obter(id_malha).unwrap();
    assert!(obj.quarentena.is_none());
    assert!(obj.partes_em_quarentena.is_empty());
    assert!(obj.impressoes_das_partes_em_quarentena.is_empty());
    assert!(!obj.liberado_pela_pessoa);
    assert!(sessao.desfazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), antes_3);
    assert!(sessao.refazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), depois_3);

    // Coloca novamente em quarentena para testar `liberar`.
    sessao
        .por_em_quarentena(id_malha, vec!["B06".into()])
        .unwrap();

    // 4) liberar
    let antes_4 = json_do_projeto(sessao.projeto());
    sessao.liberar(id_malha).unwrap();
    let depois_4 = json_do_projeto(sessao.projeto());
    let obj = sessao.projeto().obter(id_malha).unwrap();
    assert!(obj.liberado_pela_pessoa);
    assert!(obj.quarentena.is_none());
    assert!(sessao.desfazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), antes_4);
    assert!(sessao.refazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), depois_4);

    // Põe partes em quarentena para testar que `trocar_recurso` limpa as que não conferem.
    sessao
        .por_partes_em_quarentena(id_malha, vec![parte0, parte1])
        .unwrap();

    // 5) trocar_recurso
    let antes_5 = json_do_projeto(sessao.projeto());
    let obj_antes = sessao.projeto().obter(id_malha).unwrap().clone();
    let nova_chave = ChaveDoLaudo {
        hash_recurso: hash2,
        mm_por_unidade: 1.0,
        versao_regras: 1,
    };
    sessao
        .trocar_recurso(id_malha, id_rec2, Some(nova_chave.clone()))
        .unwrap();
    let depois_5 = json_do_projeto(sessao.projeto());
    let obj_depois = sessao.projeto().obter(id_malha).unwrap();
    assert_eq!(obj_depois.recurso, id_rec2);
    assert_eq!(obj_depois.laudo, Some(nova_chave));
    // Mantém posição, nome, ambiente e etiquetas.
    assert_eq!(obj_depois.posicao, obj_antes.posicao);
    assert_eq!(obj_depois.nome, obj_antes.nome);
    assert_eq!(obj_depois.ambiente, obj_antes.ambiente);
    assert_eq!(obj_depois.etiquetas, obj_antes.etiquetas);
    // Partes cujas impressões não conferem com o cubo grande foram limpas.
    assert!(obj_depois.partes_em_quarentena.is_empty());
    assert!(obj_depois.impressoes_das_partes_em_quarentena.is_empty());
    // Desfazer e refazer voltam byte a byte (inclusive restaurando o recurso anterior).
    assert!(sessao.desfazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), antes_5);
    assert!(sessao.refazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), depois_5);
}

#[test]
fn teste_aceite_6_impressao_de_parte_em_quarentena_que_nao_confere_continua_isolada_e_gera_aviso() {
    let bytes = OBJ_DOIS_CUBOS.as_bytes();
    let parte0 = ParteDaMalha {
        no: 0,
        corpo: Some(0),
    };
    let impressao_errada = ImpressaoDaParte {
        parte: parte0,
        triangulos: 9999,
        caixa: Some([0, 0, 0, 10, 10, 10]),
    };

    let (projeto, id_malha, _, recursos) = projeto_com_bloco(bytes, |bloco, _, _| {
        bloco.partes_em_quarentena = vec![parte0];
        bloco.impressoes_das_partes_em_quarentena = vec![impressao_errada];
    });

    let (mut sessao, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert_eq!(
        avisos,
        vec![AvisoAoAbrir::PartesEmQuarentenaNaoConferem {
            nome: "Cadeira".into(),
            quantidade: 1,
        }]
    );

    // Confere diretamente via vista3d que a parte continua isolada (12 triângulos em vez de 24).
    let cena_vista = sessao.cena();
    let obj_vista = cena_vista
        .objetos
        .iter()
        .find(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha: id_malha })
        .expect("decoração na cena");
    assert_eq!(
        obj_vista.malha.triangulos.len(),
        12,
        "a parte em quarentena com impressão divergente deve continuar isolada"
    );
    assert_eq!(
        sessao
            .projeto()
            .obter(id_malha)
            .unwrap()
            .partes_em_quarentena,
        vec![parte0]
    );
}

#[test]
fn parte_simultaneamente_oculta_e_em_quarentena_prevalece_quarentena_com_aviso() {
    let bytes = OBJ_DOIS_CUBOS.as_bytes();
    let parte0 = ParteDaMalha {
        no: 0,
        corpo: Some(0),
    };
    let (projeto, _, _, recursos) = projeto_com_bloco(bytes, |bloco, _, _| {
        bloco.partes_ocultas = vec![parte0];
        bloco.partes_em_quarentena = vec![parte0];
    });

    let (_sessao, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert_eq!(
        avisos,
        vec![AvisoAoAbrir::PartesOcultasEEmQuarentena {
            nome: "Cadeira".into(),
            quantidade: 1,
        }]
    );
}

#[test]
fn chave_cena_distingue_versao_limpa_e_original() {
    let r = Id::<Recurso>::novo();
    let limpa = ChaveCena::nova(r, Some(1.0));
    let original = ChaveCena::com_versao(r, Some(1.0), VersaoDoRecurso::Original);
    assert_ne!(limpa, original);
    assert_eq!(limpa.versao(), VersaoDoRecurso::Limpo);
    assert_eq!(original.versao(), VersaoDoRecurso::Original);
}
