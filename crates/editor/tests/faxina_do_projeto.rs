//! Testes de aceite da etapa Q8b (Faxina do projeto).
//!
//! Verificam:
//! 1. Abrir projeto, rodar faxina, salvar, reabrir: `CenaVista` igual (sem os blocos isolados),
//!    zero recursos/materiais/laudos órfãos, laudos presentes.
//! 2. Cópia de segurança `<nome>.antes-da-faxina.axarq` abre igual ao original.
//! 3. Um único `desfazer()` desfaz a faxina inteira byte a byte (e `refazer()` reaplica).
//! 4. Bloco com parte oculta cuja impressão não confere após conversão para versão limpa: parte
//!    continua visível e entra em `relatorio.partes_que_nao_conferiram`.
//! 5. Cancelamento interrompe sem deixar alterações parciais no projeto.
//! 6. Estimativa prévia, regra de `recurso_original` somente quando `muda_o_visual`, respeito a
//!    `liberado_pela_pessoa` e laudo aditivo.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};
use editor::Sessao;
use editor::faxina::{
    ErroFaxina, caminho_copia_seguranca, estimar_faxina, executar_faxina,
    executar_faxina_acompanhada, executar_faxina_com_regras,
};
use importador::Acompanhamento;
use inspecao::{Achado, Codigo, Correcao, Gravidade, RegrasDeInspecao};
use modelo::{
    Ambiente, ChaveDoLaudo, Etiqueta, Id, ImpressaoDaParte, Material, Medida, ObjetoMalha,
    ParteDaMalha, Projeto, Recurso, TipoMaterial, Transformacao,
};
use sha2::{Digest, Sha256};
use vista3d::{ChaveCena, impressao_da_parte};

/// OBJ sadio com dois cubos separados (dois corpos no nó 0) para testar conversão para versão
/// limpa e partes ocultas.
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
f 1 3 2
f 1 4 3
f 5 6 7
f 5 7 8
f 1 2 6
f 1 6 5
f 2 3 7
f 2 7 6
f 3 4 8
f 3 8 7
f 4 1 5
f 4 5 8
v 300 0 0
v 400 0 0
v 400 100 0
v 300 100 0
v 300 0 100
v 400 0 100
v 400 100 100
v 300 100 100
f 9 11 10
f 9 12 11
f 13 14 15
f 13 15 16
f 9 10 14
f 9 14 13
f 10 11 15
f 10 15 14
f 11 12 16
f 11 16 15
f 12 9 13
f 12 13 16
";

/// OBJ com faces duplicadas (B03 -> correção automática que `muda_o_visual = true`).
const OBJ_COM_DUPLICATA_B03: &str = "\
o CuboDup
v 0 0 0
v 100 0 0
v 100 100 0
v 0 100 0
v 0 0 100
v 100 0 100
v 100 100 100
v 0 100 100
f 1 2 3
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

/// OBJ sem nenhum triângulo visível (B16 -> Bloqueante, quarentena).
const OBJ_VAZIO_B16: &str = "\
o Vazio
v 0 0 0
v 10 0 0
v 10 10 0
";

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn json_do_projeto(projeto: &Projeto) -> String {
    serde_json::to_string_pretty(projeto).expect("serializar projeto")
}

/// Pasta temporária única por teste.
fn pasta_temporaria(nome: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "axiordos-q8b-{nome}-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).expect("criar pasta temporária");
    dir
}

/// Entrega recursos e laudos da sessão para um `Documento` e salva em `caminho`.
fn salvar_sessao_em(sessao: &Sessao, caminho: &Path) {
    let mut doc = Documento::novo(sessao.projeto(), ConfigArquivo::padrao()).expect("doc novo");
    for (_, rec) in sessao.projeto().recursos().iter() {
        if let Some(arqs) = sessao.arquivos_dos_recursos().get(&rec.hash) {
            let bytes = arqs.conteudo_no_arquivo();
            doc.adicionar_recurso(bytes.into_owned(), &rec.extensao, &rec.nome_original)
                .expect("adicionar recurso");
        }
    }
    doc.definir_laudos(sessao.laudos().clone());
    doc.salvar_como(caminho, sessao.projeto())
        .expect("salvar como");
    doc.fechar().expect("fechar doc");
}

/// Abre um `.axarq` do disco e devolve `(Sessao, Documento)`.
fn abrir_sessao_de(caminho: &Path) -> (Sessao, Documento) {
    let aberto = match Documento::abrir(caminho, ConfigArquivo::padrao()).expect("abrir") {
        Abertura::Aberto(a) => a,
        _ => panic!("esperava Abertura::Aberto"),
    };
    let (sessao, _avisos) = Sessao::de_arquivo_com_laudos(
        aberto.projeto,
        aberto.documento.recursos(),
        aberto.documento.laudos(),
    );
    (sessao, aberto.documento)
}

/// Conta o total de triângulos desenhados na `CenaVista` excluindo blocos que estão em quarentena
/// inteira.
fn assinatura_da_cena_visivel(sessao: &mut Sessao) -> (usize, usize) {
    let cena = sessao.cena_da_obra();
    let total_objetos = cena.objetos.len();
    let total_triangulos: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
    (total_objetos, total_triangulos)
}

/// Monta um projeto rico para os testes da faxina:
/// - 1 bloco antigo sadio (OBJ sem laudo)
/// - 1 bloco antigo com B03 (faces duplicadas -> `muda_o_visual = true`)
/// - 1 recurso órfão (não citado por nenhum bloco nem material)
/// - 1 material órfão (não citado por nenhuma chapa, móvel, piso ou forro)
/// - 1 laudo órfão na sessão
fn montar_sessao_suja() -> (Sessao, Id<ObjetoMalha>, Id<ObjetoMalha>) {
    let bytes_sadio = OBJ_DOIS_CUBOS.as_bytes().to_vec();
    let hash_sadio = sha256_hex(&bytes_sadio);

    let bytes_dup = OBJ_COM_DUPLICATA_B03.as_bytes().to_vec();
    let hash_dup = sha256_hex(&bytes_dup);

    let bytes_orfao = b"conteudo de recurso orfao que deve sumir na faxina".to_vec();
    let hash_orfao = sha256_hex(&bytes_orfao);

    let mut projeto = Projeto::novo("Cozinha Faxina Q8b");
    let mut id_sadio = Id::novo();
    let mut id_dup = Id::novo();

    projeto
        .transacao("Montar projeto sujo", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let etiq = tx.inserir(Etiqueta {
                nome: "Decoração".into(),
                visivel: true,
                cor: [120, 120, 120],
            });
            let rec_sadio = tx.inserir(Recurso {
                hash: hash_sadio.clone(),
                extensao: "obj".into(),
                nome_original: "cubos_sadios.obj".into(),
            });
            let rec_dup = tx.inserir(Recurso {
                hash: hash_dup.clone(),
                extensao: "obj".into(),
                nome_original: "cubo_dup.obj".into(),
            });
            // Recurso órfão (sem citação)
            let _rec_orfao = tx.inserir(Recurso {
                hash: hash_orfao.clone(),
                extensao: "obj".into(),
                nome_original: "sobra_orfa.obj".into(),
            });
            // Material órfão (sem citação)
            let _mat_orfao = tx.inserir(Material {
                nome: "MDF Órfão".into(),
                codigo: "MDF-ORFAO".into(),
                revisao: 1,
                tipo: TipoMaterial::Chapa {
                    espessura: Medida::de_mm(18.0).unwrap(),
                    comprimento: Medida::de_mm(2750.0).unwrap(),
                    largura: Medida::de_mm(1850.0).unwrap(),
                    refilo: Medida::de_mm(10.0).unwrap(),
                    tem_veio: false,
                },
                cor: Some([200, 200, 200]),
                textura: None,
                aparencia: None,
                codigos_externos: BTreeMap::new(),
            });

            id_sadio = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec_sadio,
                nome: "Cubos Sadios".into(),
                posicao: Transformacao::translacao(500.0, 200.0, 0.0),
                dicas: None,
                etiquetas: vec![etiq],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            id_dup = tx.inserir(ObjetoMalha {
                // O bloco duplicado leva crédito do acervo: a faxina muda a malha dele e o crédito diz isso.
                credito: Some(modelo::CreditoDoObjeto {
                    titulo: "Cubo original".into(),
                    autor: "Maria de Teste".into(),
                    url: "https://exemplo.org/cubo".into(),
                    licenca: "CC-BY-4.0".into(),
                    alterado: "malha sem mudança; cor ajustada".into(),
                    fonte: "Exemplo".into(),
                    aviso: None,
                }),
                parametrico: None,
                ambiente: amb,
                recurso: rec_dup,
                nome: "Cubo Duplicado".into(),
                posicao: Transformacao::translacao(1500.0, 200.0, 0.0),
                dicas: None,
                etiquetas: vec![etiq],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(())
        })
        .expect("transação inicial");

    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash_sadio}.obj"), bytes_sadio);
    recursos.insert(format!("{hash_dup}.obj"), bytes_dup);
    recursos.insert(format!("{hash_orfao}.obj"), bytes_orfao);

    let mut laudos = BTreeMap::new();
    let chave_orfa = ChaveDoLaudo {
        hash_recurso: "a".repeat(64),
        mm_por_unidade: 1000.0,
        versao_regras: 1,
    };
    laudos.insert(chave_orfa.nome_arquivo(), b"{}".to_vec());

    let (sessao, _avisos) = Sessao::de_arquivo_com_laudos(projeto, &recursos, &laudos);
    (sessao, id_sadio, id_dup)
}

#[test]
fn aceite_1_e_2_faxina_salva_reabre_cena_igual_sem_orfaos_e_copia_seguranca_igual_ao_original() {
    let dir = pasta_temporaria("aceite12");
    let caminho_proj = dir.join("cozinha.axarq");
    let caminho_copia = caminho_copia_seguranca(&caminho_proj);
    assert_eq!(
        caminho_copia,
        dir.join("cozinha.antes-da-faxina.axarq"),
        "nome da cópia de segurança deve ser <nome>.antes-da-faxina.axarq"
    );

    let (sessao_inicial, id_sadio, id_dup) = montar_sessao_suja();
    let json_original = json_do_projeto(sessao_inicial.projeto());
    salvar_sessao_em(&sessao_inicial, &caminho_proj);

    // 1. Reabre o projeto original do disco
    let (mut sessao, mut doc) = abrir_sessao_de(&caminho_proj);
    assert_eq!(json_do_projeto(sessao.projeto()), json_original);

    // Estimativa prévia coerente
    let est = estimar_faxina(&sessao);
    assert_eq!(est.blocos_para_reexaminar, 2);
    assert_eq!(est.blocos_sem_versao_limpa, 2);
    assert_eq!(est.recursos_orfaos, 1);
    assert_eq!(est.materiais_orfaos, 1);
    assert!(est.economia_estimada_bytes > 0);

    // Assinatura da cena visível antes (contando apenas o bloco sadio que não teve duplicata
    // removida — o bloco com duplicata tinha 1 triângulo duplicado que B03 remove!).
    let cena_antes = sessao.cena_da_obra();
    let tris_sadio_antes: usize = cena_antes
        .objetos
        .iter()
        .filter(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha: id_sadio })
        .map(|o| o.malha.triangulos.len())
        .sum();
    let caixa_sadio_antes = cena_antes
        .objetos
        .iter()
        .find(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha: id_sadio })
        .expect("bloco sadio na cena")
        .caixa;

    // 2. Passo 5a: grava a cópia de segurança `<nome>.antes-da-faxina.axarq` antes da faxina
    doc.definir_laudos(sessao.laudos().clone());
    doc.gravar_copia(&caminho_copia, sessao.projeto())
        .expect("gravar cópia de segurança");

    // 3. Executa a faxina
    let relatorio = executar_faxina(&mut sessao).expect("executar faxina");
    assert_eq!(relatorio.blocos_corrigidos, 2);
    assert_eq!(relatorio.blocos_isolados, 0);
    assert!(relatorio.partes_que_nao_conferiram.is_empty());
    assert_eq!(relatorio.materiais_removidos, 1);
    assert!(
        relatorio.recursos_removidos >= 2,
        "deve remover o recurso órfão e o .obj antigo do bloco sadio (sem muda_o_visual)"
    );

    // Nenhum bloco guarda recurso_original mais. Quem trocou o .obj cru pelo .glb guarda o
    // registro (nome, tamanho e SHA-256) do .obj, que é o arquivo que a pessoa trouxe:
    // - bloco sadio (só conversão, sem mudança de visual): registro do .obj sadio
    // - bloco com B03 (muda_o_visual = true): registro do .obj com duplicata
    let obj_sadio = sessao.projeto().obter(id_sadio).expect("obj sadio");
    assert_eq!(
        sessao.projeto().obter(obj_sadio.recurso).unwrap().extensao,
        "glb"
    );
    assert!(obj_sadio.recurso_original.is_none());
    let reg_sadio = obj_sadio
        .arquivo_original
        .as_ref()
        .expect("o .obj cru do bloco sadio fica registrado");
    assert_eq!(reg_sadio.nome, "cubos_sadios.obj");
    assert_eq!(reg_sadio.tamanho, OBJ_DOIS_CUBOS.len() as u64);
    assert_eq!(reg_sadio.sha256, sha256_hex(OBJ_DOIS_CUBOS.as_bytes()));
    assert!(obj_sadio.laudo.is_some());

    let obj_dup = sessao.projeto().obter(id_dup).expect("obj dup");
    assert_eq!(
        sessao.projeto().obter(obj_dup.recurso).unwrap().extensao,
        "glb"
    );
    assert!(
        obj_dup.recurso_original.is_none(),
        "B03 muda o visual, mas não grava recurso_original: grava o registro do arquivo"
    );
    let reg_dup = obj_dup
        .arquivo_original
        .as_ref()
        .expect("B03 muda o visual: o registro do .obj com duplicata fica");
    assert_eq!(reg_dup.nome, "cubo_dup.obj");
    assert_eq!(reg_dup.tamanho, OBJ_COM_DUPLICATA_B03.len() as u64);
    assert_eq!(reg_dup.sha256, sha256_hex(OBJ_COM_DUPLICATA_B03.as_bytes()));
    assert!(obj_dup.laudo.is_some());

    // 4. Salva o projeto limpo em disco e fecha o documento
    for (_, rec) in sessao.projeto().recursos().iter() {
        if let Some(arqs) = sessao.arquivos_dos_recursos().get(&rec.hash) {
            let bytes = arqs.conteudo_no_arquivo();
            doc.adicionar_recurso(bytes.into_owned(), &rec.extensao, &rec.nome_original)
                .expect("entregar recurso limpo");
        }
    }
    doc.definir_laudos(sessao.laudos().clone());
    doc.salvar(sessao.projeto()).expect("salvar projeto limpo");
    doc.fechar().expect("fechar doc");

    // 5. Reabre o projeto limpo e verifica: CenaVista igual, zero órfãos, laudos presentes
    let (mut sessao_reaberta, doc_reaberto) = abrir_sessao_de(&caminho_proj);

    // Zero materiais órfãos
    assert_eq!(sessao_reaberta.projeto().materiais().len(), 0);
    // Zero recursos órfãos (todos os recursos na tabela são citados por alguma malha)
    let citados: BTreeSet<_> = sessao_reaberta
        .projeto()
        .malhas()
        .iter()
        .flat_map(|(_, m)| std::iter::once(m.recurso).chain(m.recurso_original))
        .collect();
    assert_eq!(
        sessao_reaberta.projeto().recursos().len(),
        citados.len(),
        "não deve sobrar nenhum recurso órfão"
    );
    // Zero laudos órfãos e todos os laudos presentes
    let laudos_citados: BTreeSet<String> = sessao_reaberta
        .projeto()
        .malhas()
        .iter()
        .map(|(_, m)| m.laudo.as_ref().expect("laudo presente").nome_arquivo())
        .collect();
    let laudos_no_arquivo: BTreeSet<String> = doc_reaberto.laudos().keys().cloned().collect();
    assert_eq!(laudos_no_arquivo, laudos_citados);

    // CenaVista igual para o bloco sadio após conversão GLB + salvar + reabrir
    let cena_depois = sessao_reaberta.cena_da_obra();
    let tris_sadio_depois: usize = cena_depois
        .objetos
        .iter()
        .filter(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha: id_sadio })
        .map(|o| o.malha.triangulos.len())
        .sum();
    let caixa_sadio_depois = cena_depois
        .objetos
        .iter()
        .find(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha: id_sadio })
        .expect("bloco sadio na cena reaberta")
        .caixa;
    assert_eq!(tris_sadio_antes, tris_sadio_depois);
    for eixo in 0..3 {
        assert!((caixa_sadio_antes.min[eixo] - caixa_sadio_depois.min[eixo]).abs() < 0.1);
        assert!((caixa_sadio_antes.max[eixo] - caixa_sadio_depois.max[eixo]).abs() < 0.1);
    }
    doc_reaberto.fechar().expect("fechar reaberto");

    // 6. Aceite 2: Cópia de segurança `<nome>.antes-da-faxina.axarq` abre igual ao original!
    let (sessao_copia, doc_copia) = abrir_sessao_de(&caminho_copia);
    assert_eq!(
        json_do_projeto(sessao_copia.projeto()),
        json_original,
        "cópia de segurança deve abrir igual ao projeto original"
    );
    doc_copia.fechar().expect("fechar cópia");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aceite_3_um_unico_desfazer_desfaz_a_faxina_inteira_byte_a_byte() {
    let (mut sessao, _id_sadio, _id_dup) = montar_sessao_suja();
    let json_antes = json_do_projeto(sessao.projeto());
    let assinatura_antes = assinatura_da_cena_visivel(&mut sessao);

    let relatorio = executar_faxina(&mut sessao).expect("faxina");
    assert!(relatorio.blocos_corrigidos > 0);
    let json_depois = json_do_projeto(sessao.projeto());
    assert_ne!(json_antes, json_depois, "faxina deve alterar o projeto");

    // Um único desfazer() desfaz TUDO byte a byte!
    let passo = sessao.desfazer().expect("deve haver passo da faxina");
    assert!(passo.contains("Faxina"), "nome do passo: {passo}");
    assert!(
        !sessao.pode_desfazer(),
        "a faxina inteira deve estar em uma única transação"
    );
    assert_eq!(
        json_do_projeto(sessao.projeto()),
        json_antes,
        "um único desfazer() deve restaurar o projeto byte a byte"
    );
    assert_eq!(assinatura_da_cena_visivel(&mut sessao), assinatura_antes);

    // Refazer reaplica exatamente o estado pós-faxina
    assert!(sessao.refazer().is_some());
    assert_eq!(json_do_projeto(sessao.projeto()), json_depois);
}

#[test]
fn aceite_4_parte_oculta_cuja_impressao_nao_confere_continua_visivel_e_entra_no_relatorio() {
    let bytes = OBJ_DOIS_CUBOS.as_bytes().to_vec();
    let hash = sha256_hex(&bytes);

    // Primeiro lê a cena para obter a impressão real do corpo 0.
    let mut projeto_tmp = Projeto::novo("Tmp");
    let mut id_rec = Id::novo();
    let mut id_malha = Id::novo();
    projeto_tmp
        .transacao("Montar", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            id_rec = tx.inserir(Recurso {
                hash: hash.clone(),
                extensao: "obj".into(),
                nome_original: "dois_cubos.obj".into(),
            });
            id_malha = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: id_rec,
                nome: "Dois Cubos".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(())
        })
        .unwrap();

    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash}.obj"), bytes);

    let (sessao_tmp, _) = Sessao::de_arquivo(projeto_tmp.clone(), &recursos);
    let cena_tmp = sessao_tmp
        .cenas_importadas()
        .get(&ChaveCena::nova(id_rec, None))
        .expect("cena lida");

    let parte_valida = ParteDaMalha {
        no: 0,
        corpo: Some(0),
    };
    let imp_valida = impressao_da_parte(cena_tmp, parte_valida).expect("impressão do corpo 0");

    let parte_invalida = ParteDaMalha {
        no: 0,
        corpo: Some(1),
    };
    // Impressão propositalmente divergente (999 triângulos) para simular parte que não confere.
    let imp_invalida = ImpressaoDaParte {
        parte: parte_invalida,
        triangulos: 999,
        caixa: Some([0, 0, 0, 10, 10, 10]),
    };

    // Grava as duas partes como ocultas no projeto pré-quarentena (sem laudo, extensão .obj).
    projeto_tmp
        .transacao("Ocultar duas partes", |tx| {
            tx.alterar(id_malha, |m| {
                m.partes_ocultas = vec![parte_valida, parte_invalida];
                m.impressoes_das_partes = vec![imp_valida.clone(), imp_invalida.clone()];
            })
        })
        .unwrap();

    let (mut sessao, _) = Sessao::de_arquivo(projeto_tmp, &recursos);

    let relatorio = executar_faxina(&mut sessao).expect("faxina");

    // Parte inválida deve sair de partes_ocultas (continua visível) e entrar no relatório!
    assert_eq!(relatorio.partes_que_nao_conferiram.len(), 1);
    assert_eq!(relatorio.partes_que_nao_conferiram[0].objeto, id_malha);
    assert_eq!(relatorio.partes_que_nao_conferiram[0].parte, parte_invalida);
    assert_eq!(
        relatorio.partes_que_nao_conferiram[0].nome_bloco,
        "Dois Cubos"
    );

    let obj = sessao.projeto().obter(id_malha).unwrap();
    assert_eq!(
        obj.partes_ocultas,
        vec![parte_valida],
        "parte válida continua oculta; parte inválida voltou a ficar visível"
    );

    // Na CenaVista, o cubo 1 (parte_invalida) está visível (12 triângulos); cubo 0 está oculto.
    let cena = sessao.cena_da_obra();
    let tris: usize = cena
        .objetos
        .iter()
        .filter(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha: id_malha })
        .map(|o| o.malha.triangulos.len())
        .sum();
    assert_eq!(tris, 12, "apenas o corpo 1 (visível) deve ser desenhado");
}

#[test]
fn aceite_5_cancelamento_interrompe_sem_deixar_alteracoes_parciais() {
    let (mut sessao, _id_sadio, _id_dup) = montar_sessao_suja();
    let json_antes = json_do_projeto(sessao.projeto());
    let versao_antes = sessao.versao_do_projeto();
    let laudos_antes = sessao.laudos().clone();

    let acomp = Acompanhamento::default();
    acomp.cancelar();

    let res = executar_faxina_acompanhada(&mut sessao, &acomp);
    assert!(
        matches!(res, Err(ErroFaxina::Cancelada)),
        "esperava Err(ErroFaxina::Cancelada), veio {res:?}"
    );
    assert_eq!(json_do_projeto(sessao.projeto()), json_antes);
    assert_eq!(sessao.versao_do_projeto(), versao_antes);
    assert_eq!(sessao.laudos(), &laudos_antes);
    assert!(!sessao.pode_desfazer());
}

#[test]
fn respeita_liberado_pela_pessoa_e_isola_bloco_bloqueante() {
    let bytes_vazio = OBJ_VAZIO_B16.as_bytes().to_vec();
    let hash = sha256_hex(&bytes_vazio);

    let mut projeto = Projeto::novo("Quarentena Faxina");
    let mut id_bloqueado = Id::novo();
    let mut id_liberado = Id::novo();
    projeto
        .transacao("Montar dois vazios", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let rec = tx.inserir(Recurso {
                hash: hash.clone(),
                extensao: "obj".into(),
                nome_original: "vazio.obj".into(),
            });
            id_bloqueado = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco Vazio".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            id_liberado = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco Liberado".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: true,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(())
        })
        .unwrap();

    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash}.obj"), bytes_vazio);

    let (mut sessao, _) = Sessao::de_arquivo(projeto, &recursos);
    let relatorio = executar_faxina(&mut sessao).expect("faxina");

    assert_eq!(relatorio.blocos_isolados, 1);
    let bloq = sessao.projeto().obter(id_bloqueado).unwrap();
    assert!(
        bloq.quarentena
            .as_ref()
            .is_some_and(|q| q.codigos.contains(&"B16".to_owned())),
        "bloco vazio sem liberação deve ser isolado com B16"
    );
    let lib = sessao.projeto().obter(id_liberado).unwrap();
    assert!(
        lib.quarentena.is_none() && lib.liberado_pela_pessoa,
        "bloco liberado pela pessoa nunca volta à quarentena"
    );
}

#[test]
fn laudo_novo_so_acrescenta_achados_quando_reexamina_versao_limpa() {
    // Roda uma primeira faxina para gerar versão limpa GLB de um bloco sadio.
    let (mut sessao, id_sadio, _id_dup) = montar_sessao_suja();
    executar_faxina(&mut sessao).expect("primeira faxina");

    // Injeta um achado histórico antigo no laudo gravado do bloco sadio (versão de regras 1)
    // e reexamina com regras mais novas (versão 2): o achado antigo deve ser preservado!
    let chave_antiga = sessao
        .projeto()
        .obter(id_sadio)
        .unwrap()
        .laudo
        .clone()
        .expect("chave do laudo");
    let mut laudo_antigo = sessao.laudo_do_objeto(id_sadio).expect("laudo existente");
    laudo_antigo.achados.push(Achado {
        codigo: Codigo::B10,
        gravidade: Gravidade::Atencao,
        parte: None,
        quantidade: 1,
        medida: None,
        correcao: Correcao::Nenhuma,
        dados_extras: None,
    });
    laudo_antigo.resumo.atencao += 1;
    sessao
        .registrar_laudo(&chave_antiga, &laudo_antigo)
        .expect("registrar laudo antigo");

    let mut regras_v2 = RegrasDeInspecao::padrao();
    regras_v2.versao = inspecao::VERSAO_REGRAS_PADRAO + 1;
    executar_faxina_com_regras(&mut sessao, &regras_v2, &Acompanhamento::default())
        .expect("segunda faxina v2");

    let laudo_novo = sessao.laudo_do_objeto(id_sadio).expect("laudo v2");
    assert_eq!(laudo_novo.versao_das_regras, regras_v2.versao);
    assert!(
        laudo_novo.achados.iter().any(|a| a.codigo == Codigo::B10),
        "reexame aditivo deve preservar achados anteriores do laudo"
    );
}

#[test]
fn faxina_que_troca_a_malha_soma_partes_removidas_no_credito_e_desfazer_devolve() {
    let (mut sessao, _id_sadio, id_dup) = montar_sessao_suja();
    let alterado = |s: &Sessao| {
        s.projeto()
            .obter(id_dup)
            .and_then(|o| o.credito.as_ref().map(|c| c.alterado.clone()))
    };
    let relatorio = executar_faxina(&mut sessao).expect("faxina");
    assert!(relatorio.blocos_corrigidos > 0);
    assert_eq!(
        alterado(&sessao).as_deref(),
        Some("cor ajustada; partes removidas no Axiordos Arq"),
        "a faxina trocou a malha do bloco duplicado: o crédito diz isso uma vez"
    );
    sessao.desfazer().expect("desfaz a faxina");
    assert_eq!(
        alterado(&sessao).as_deref(),
        Some("malha sem mudança; cor ajustada"),
        "desfazer a faxina devolve o texto do licenciador"
    );
}
