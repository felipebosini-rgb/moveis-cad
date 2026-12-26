//! Contrato 1a.2 (item 9): o projeto guarda a impressão digital do arquivo que a pessoa trouxe
//! (`arquivo_original`: nome, tamanho e SHA-256), nunca os bytes dele. O `recurso_original` só
//! existe no projeto antigo (até a v26), e continua igual ao que era.
//!
//! Cobre os 12 casos do item 9, cada um com um ou mais `#[test]`:
//! 1. importação de `.glb` sadio, `.obj` e `.glb` com correção visual;
//! 2. `.obj` com `.mtl`;
//! 3. salvar em `.axarq` e reabrir;
//! 4. projeto antigo com `.obj` cru: Corrigir e Faxina;
//! 5. projeto antigo com `recurso_original`: Corrigir, simplificar e Faxina;
//! 6. bloco `.glb` sem registro, corrigido ou simplificado;
//! 7. bloco importado com registro e depois simplificado;
//! 8. reimportação depois de salvar e reabrir;
//! 9. trocar por outro arquivo, e desfazer;
//! 10. eletrodoméstico paramétrico inserido e alterado;
//! 11. dois blocos no mesmo recurso, só um corrigido;
//! 12. limite por decoração não conta o original.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};
use editor::faxina::{EstimativaDaFaxina, estimar_faxina, executar_faxina};
use editor::{ComoEntra, LimitesDeDecoracao, NivelDeReducao, ResultadoCorrecaoBloco, Sessao};
use importador::recursos::{RecursosEmMemoria, SemRecursos};
use importador::{Acompanhamento, Formato, Opcoes};
use modelo::{
    Ambiente, ArquivoRecebido, Id, ObjetoMalha, ObjetoParametrico, PortasDaGeladeira, Projeto,
    Recurso, TipoParametrico, Transformacao,
};
use sha2::{Digest, Sha256};

/// Cubo de 400 mm (o OBJ é em milímetros, como nos outros testes de importação).
const CUBO_OBJ: &str = "o cubo\n\
v 0 0 0\nv 400 0 0\nv 400 400 0\nv 0 400 0\n\
v 0 0 400\nv 400 0 400\nv 400 400 400\nv 0 400 400\n\
f 1 3 2\nf 1 4 3\n\
f 5 6 7\nf 5 7 8\n\
f 1 2 6\nf 1 6 5\n\
f 2 3 7\nf 2 7 6\n\
f 3 4 8\nf 3 8 7\n\
f 4 1 5\nf 4 5 8\n";

/// O mesmo cubo com a face `f 1 3 2` repetida: face duplicada (B03), que muda o visual.
const CUBO_DUPLICADO_OBJ: &str = "o cubo\n\
v 0 0 0\nv 400 0 0\nv 400 400 0\nv 0 400 0\n\
v 0 0 400\nv 400 0 400\nv 400 400 400\nv 0 400 400\n\
f 1 3 2\nf 1 3 2\nf 1 4 3\n\
f 5 6 7\nf 5 7 8\n\
f 1 2 6\nf 1 6 5\n\
f 2 3 7\nf 2 7 6\n\
f 3 4 8\nf 3 8 7\n\
f 4 1 5\nf 4 5 8\n";

/// Esfera de raio 250 mm, densa o bastante para a simplificação ser aplicável.
fn esfera_obj(aneis: usize, setores: usize) -> String {
    let mut texto = String::from("o esfera\n");
    for i in 0..=aneis {
        let phi = std::f64::consts::PI * i as f64 / aneis as f64;
        for j in 0..setores {
            let theta = 2.0 * std::f64::consts::PI * j as f64 / setores as f64;
            texto += &format!(
                "v {:.6} {:.6} {:.6}\n",
                250.0 * phi.sin() * theta.cos(),
                250.0 * phi.sin() * theta.sin(),
                250.0 * phi.cos()
            );
        }
    }
    for i in 0..aneis {
        for j in 0..setores {
            let a = i * setores + j + 1;
            let b = i * setores + (j + 1) % setores + 1;
            let c = (i + 1) * setores + (j + 1) % setores + 1;
            let d = (i + 1) * setores + j + 1;
            texto += &format!("f {a} {b} {c}\nf {a} {c} {d}\n");
        }
    }
    texto
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn json(projeto: &Projeto) -> String {
    serde_json::to_string_pretty(projeto).expect("serializar projeto")
}

/// Lê um OBJ em milímetros e devolve o GLB limpo, como a importação faz.
fn glb_de(obj: &str) -> Vec<u8> {
    let cena = importador::ler_bytes(
        Formato::Obj,
        obj.as_bytes(),
        &SemRecursos,
        &Opcoes::default(),
    )
    .expect("ler obj");
    importador::escrita_glb::escrever_glb(&cena).expect("escrever glb")
}

/// Pasta temporária única por teste.
fn pasta_temporaria(nome: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "axiordos-1a2-{nome}-{}-{}",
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

/// Abre um `.axarq` do disco e devolve a sessão e o documento.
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

/// Confere o registro de um arquivo recebido: nome, tamanho e SHA-256 dos bytes entregues.
fn conferir_registro(registro: &ArquivoRecebido, nome: &str, bytes: &[u8]) {
    assert_eq!(registro.nome, nome, "nome do arquivo recebido");
    assert_eq!(
        registro.tamanho,
        bytes.len() as u64,
        "tamanho em bytes do arquivo recebido"
    );
    assert_eq!(registro.sha256.len(), 64, "SHA-256 tem 64 caracteres");
    assert!(
        registro
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "SHA-256 em hexadecimal minúsculo: {}",
        registro.sha256
    );
    assert_eq!(
        registro.sha256,
        sha256_hex(bytes),
        "SHA-256 dos bytes entregues"
    );
}

/// O primeiro bloco do projeto, com o objeto copiado.
fn unico_bloco(s: &Sessao) -> (Id<ObjetoMalha>, ObjetoMalha) {
    let (id, objeto) = s.projeto().malhas().iter().next().expect("um bloco");
    (id, objeto.clone())
}

/// Importa `bytes` como decoração e confirma; devolve o bloco criado.
fn importar_e_confirmar(
    s: &mut Sessao,
    bytes: &[u8],
    nome: &str,
) -> (Id<ObjetoMalha>, ObjetoMalha) {
    let imp = s
        .preparar_importacao(bytes, nome, &SemRecursos)
        .expect("preparar importação");
    s.confirmar_importacao(&imp, ComoEntra::Decoracao)
        .expect("confirmar importação");
    unico_bloco(s)
}

/// Bytes do GLB limpo que a importação de `obj` deixa em uso: o recurso do bloco, já sadio.
fn glb_sadio_em_uso(obj: &str) -> Vec<u8> {
    let bytes = glb_de(obj);
    let mut sessao = Sessao::nova();
    let (_, bloco) = importar_e_confirmar(&mut sessao, &bytes, "cubo_sadio.glb");
    let em_uso = sessao
        .projeto()
        .obter(bloco.recurso)
        .expect("recurso em uso")
        .clone();
    sessao.arquivos_dos_recursos()[&em_uso.hash]
        .conteudo_no_arquivo()
        .into_owned()
}

/// Um projeto como os antigos: o recurso principal (`ext_principal`), e opcionalmente o
/// `recurso_original` com o arquivo cru. Os bytes ficam na sessão, como ao abrir um `.axarq`.
struct Montagem {
    sessao: Sessao,
    objetos: Vec<Id<ObjetoMalha>>,
    principal: Id<Recurso>,
    original: Option<Id<Recurso>>,
}

fn projeto_com_blocos(
    principal: (&str, &[u8]),
    original: Option<(&str, &[u8])>,
    copias: usize,
) -> Montagem {
    projeto_com_blocos_com(principal, original, copias, None, true)
}

/// Como [`projeto_com_blocos`], com o `arquivo_original` que as malhas já têm (`registro_antigo`) e,
/// com `original_na_sessao` falso, sem os bytes do `recurso_original` na sessão.
fn projeto_com_blocos_com(
    principal: (&str, &[u8]),
    original: Option<(&str, &[u8])>,
    copias: usize,
    registro_antigo: Option<ArquivoRecebido>,
    original_na_sessao: bool,
) -> Montagem {
    let (ext_principal, bytes_principal) = principal;
    let hash_principal = sha256_hex(bytes_principal);
    let mut projeto = Projeto::novo("Projeto antigo");
    let mut objetos = Vec::with_capacity(copias);
    let mut id_principal = Id::novo();
    let mut id_original = None;
    projeto
        .transacao("Montar projeto antigo", |tx| {
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            id_principal = tx.inserir(Recurso {
                hash: hash_principal.clone(),
                extensao: ext_principal.into(),
                nome_original: format!("bloco.{ext_principal}"),
            });
            id_original = original.map(|(ext, bytes)| {
                tx.inserir(Recurso {
                    hash: sha256_hex(bytes),
                    extensao: ext.into(),
                    nome_original: format!("bloco_cru.{ext}"),
                })
            });
            for c in 0..copias {
                let id = tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso: id_principal,
                    nome: format!("Bloco {}", c + 1),
                    posicao: Transformacao::translacao(c as f64 * 600.0, 0.0, 0.0),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: id_original,
                    arquivo_original: registro_antigo.clone(),
                    laudo: None,
                });
                objetos.push(id);
            }
            Ok(())
        })
        .expect("montar projeto antigo");

    let mut recursos = BTreeMap::new();
    recursos.insert(
        format!("{hash_principal}.{ext_principal}"),
        bytes_principal.to_vec(),
    );
    if let Some((ext, bytes)) = original.filter(|_| original_na_sessao) {
        recursos.insert(format!("{}.{ext}", sha256_hex(bytes)), bytes.to_vec());
    }
    let (sessao, _avisos) = Sessao::de_arquivo(projeto, &recursos);
    Montagem {
        sessao,
        objetos,
        principal: id_principal,
        original: id_original,
    }
}

/// Simplifica o recurso (50%) e aplica; devolve o recurso novo.
fn simplificar_recurso(s: &mut Sessao, recurso: Id<Recurso>) -> Id<Recurso> {
    let tarefa = s
        .iniciar_previa_simplificacao_do_recurso(
            recurso,
            NivelDeReducao::Media50,
            Acompanhamento::default(),
        )
        .expect("iniciar prévia");
    let previa = tarefa.aguardar().expect("prévia concluída");
    assert!(previa.pode_aplicar(), "a prévia tem de poder ser aplicada");
    s.aplicar_simplificacao_do_recurso(recurso, &previa)
        .expect("aplicar simplificação")
        .novo_recurso
}

// ---------------------------------------------------------------------------------------------
// Caso 1: importação de .glb sadio, .obj e .glb com correção visual.
// ---------------------------------------------------------------------------------------------

#[test]
fn importar_glb_sadio_obj_e_glb_com_correcao_gravam_so_a_impressao_digital() {
    let casos: Vec<(&str, Vec<u8>, bool)> = vec![
        ("cubo_sadio.glb", glb_de(CUBO_OBJ), false),
        ("cubo.obj", CUBO_OBJ.as_bytes().to_vec(), false),
        ("cubo_duplicado.glb", glb_de(CUBO_DUPLICADO_OBJ), true),
    ];
    for (nome, bytes, com_correcao) in casos {
        let mut s = Sessao::nova();
        let imp = s
            .preparar_importacao(&bytes, nome, &SemRecursos)
            .expect("preparar");
        assert_eq!(imp.correcao_mudou_o_visual(), com_correcao, "{nome}");
        s.confirmar_importacao(&imp, ComoEntra::Decoracao)
            .expect("confirmar");

        let (_, objeto) = unico_bloco(&s);
        assert_eq!(
            objeto.recurso_original, None,
            "{nome}: sem recurso_original"
        );
        let registro = objeto
            .arquivo_original
            .as_ref()
            .unwrap_or_else(|| panic!("{nome}: arquivo_original gravado"));
        conferir_registro(registro, nome, &bytes);

        // O original (quando difere do limpo) não está na tabela nem nos bytes da sessão.
        let hash_original = sha256_hex(&bytes);
        let recurso_limpo = s.projeto().obter(objeto.recurso).expect("recurso limpo");
        if recurso_limpo.hash != hash_original {
            assert!(
                s.projeto()
                    .recursos()
                    .iter()
                    .all(|(_, r)| r.hash != hash_original),
                "{nome}: nenhum recurso da tabela tem o hash do original"
            );
            assert!(
                !s.arquivos_dos_recursos().contains_key(&hash_original),
                "{nome}: nenhum arquivo da sessão tem o hash do original"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Caso 2: .obj com .mtl.
// ---------------------------------------------------------------------------------------------

#[test]
fn obj_com_mtl_registra_so_o_tamanho_e_o_sha_do_obj() {
    let obj = format!("mtllib cubo.mtl\nusemtl madeira\n{CUBO_OBJ}");
    let mtl = b"newmtl madeira\nKd 0.8 0.5 0.3\n".to_vec();
    let recursos = RecursosEmMemoria::novo().com("cubo.mtl", mtl.clone());
    let mut s = Sessao::nova();
    let imp = s
        .preparar_importacao(obj.as_bytes(), "cubo.obj", &recursos)
        .expect("preparar com mtl");
    s.confirmar_importacao(&imp, ComoEntra::Decoracao)
        .expect("confirmar");

    let (_, objeto) = unico_bloco(&s);
    let registro = objeto.arquivo_original.expect("arquivo_original gravado");
    conferir_registro(&registro, "cubo.obj", obj.as_bytes());
    assert_ne!(
        registro.sha256,
        sha256_hex(&mtl),
        "o .mtl não entra no registro"
    );
}

// ---------------------------------------------------------------------------------------------
// Caso 3: salvar em .axarq e reabrir.
// ---------------------------------------------------------------------------------------------

#[test]
fn salvar_e_reabrir_mantem_o_registro_e_nenhuma_entrada_de_recursos_tem_o_original() {
    let bytes = glb_de(CUBO_DUPLICADO_OBJ);
    let mut s = Sessao::nova();
    let (_, objeto) = importar_e_confirmar(&mut s, &bytes, "cubo_duplicado.glb");
    let antes = objeto.arquivo_original.clone().expect("registro antes");

    let dir = pasta_temporaria("salvar");
    let caminho = dir.join("bloco.axarq");
    salvar_sessao_em(&s, &caminho);
    let (reaberta, doc) = abrir_sessao_de(&caminho);

    let (_, reaberto) = unico_bloco(&reaberta);
    assert_eq!(
        reaberto.arquivo_original,
        Some(antes),
        "o registro volta igual ao reabrir"
    );

    let hash_original = sha256_hex(&bytes);
    for (nome, conteudo) in doc.recursos() {
        assert!(
            !nome.contains(&hash_original),
            "nenhuma entrada de recursos/ leva o nome do original: {nome}"
        );
        assert_ne!(
            sha256_hex(conteudo),
            hash_original,
            "nenhuma entrada de recursos/ tem os bytes do original"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// Caso 4: projeto como os antigos, com .obj cru (sem laudo): Corrigir e Faxina.
// ---------------------------------------------------------------------------------------------

#[test]
fn corrigir_bloco_antigo_grava_o_registro_do_obj_tira_o_obj_e_um_desfazer_devolve() {
    let m = projeto_com_blocos(("obj", CUBO_DUPLICADO_OBJ.as_bytes()), None, 1);
    let mut s = m.sessao;
    let id = m.objetos[0];
    let antes = json(s.projeto());

    let res = s.corrigir_bloco(id).expect("corrigir");
    assert!(
        matches!(res, ResultadoCorrecaoBloco::Corrigido { .. }),
        "{res:?}"
    );
    let depois = json(s.projeto());
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    assert_eq!(objeto.recurso_original, None);
    let registro = objeto.arquivo_original.clone().expect("registro do .obj");
    conferir_registro(&registro, "bloco.obj", CUBO_DUPLICADO_OBJ.as_bytes());
    assert_ne!(objeto.recurso, m.principal, "o bloco trocou de recurso");
    assert!(
        !s.projeto().recursos().contem(m.principal),
        "o .obj cru sai da tabela"
    );

    assert!(s.desfazer().is_some());
    assert!(!s.pode_desfazer(), "a correção é um único desfazer");
    assert_eq!(
        json(s.projeto()),
        antes,
        "um desfazer devolve o projeto igual"
    );
    assert!(s.refazer().is_some());
    assert_eq!(json(s.projeto()), depois, "refazer reaplica a correção");
}

#[test]
fn faxina_de_bloco_antigo_grava_o_registro_do_obj_tira_o_obj_e_um_desfazer_devolve() {
    let m = projeto_com_blocos(("obj", CUBO_DUPLICADO_OBJ.as_bytes()), None, 1);
    let mut s = m.sessao;
    let id = m.objetos[0];
    let antes = json(s.projeto());

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert!(relatorio.blocos_corrigidos > 0, "a faxina corrige o bloco");
    let depois = json(s.projeto());
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    assert_eq!(objeto.recurso_original, None);
    let registro = objeto.arquivo_original.clone().expect("registro do .obj");
    conferir_registro(&registro, "bloco.obj", CUBO_DUPLICADO_OBJ.as_bytes());
    assert_ne!(objeto.recurso, m.principal, "o bloco trocou de recurso");
    assert!(
        !s.projeto().recursos().contem(m.principal),
        "o .obj cru sai da tabela"
    );

    assert!(s.desfazer().is_some());
    assert!(!s.pode_desfazer(), "a faxina inteira é um único desfazer");
    assert_eq!(
        json(s.projeto()),
        antes,
        "um desfazer devolve o projeto igual"
    );
    assert!(s.refazer().is_some());
    assert_eq!(json(s.projeto()), depois, "refazer reaplica a faxina");
}

// ---------------------------------------------------------------------------------------------
// Caso 5: projeto antigo com recurso_original guardado.
// ---------------------------------------------------------------------------------------------

/// Confere que o `recurso_original` do bloco continua o mesmo, com os bytes na sessão.
fn conferir_recurso_original_mantido(
    s: &Sessao,
    objeto: &ObjetoMalha,
    original: Id<Recurso>,
    bytes: &[u8],
) {
    assert_eq!(
        objeto.recurso_original,
        Some(original),
        "mesmo recurso_original"
    );
    assert_eq!(objeto.arquivo_original, None, "arquivo_original segue None");
    let rec = s
        .projeto()
        .obter(original)
        .expect("recurso original na tabela");
    assert_eq!(rec.hash, sha256_hex(bytes));
    let arquivos = s
        .arquivos_dos_recursos()
        .get(&rec.hash)
        .expect("bytes do original na sessão");
    assert_eq!(arquivos.conteudo_no_arquivo().as_ref(), bytes);
}

#[test]
fn projeto_antigo_com_recurso_original_mantem_o_original_ao_corrigir() {
    let original = CUBO_OBJ.as_bytes();
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos(("glb", &limpo), Some(("obj", original)), 1);
    let mut s = m.sessao;
    let id = m.objetos[0];

    let res = s.corrigir_bloco(id).expect("corrigir");
    assert!(
        matches!(res, ResultadoCorrecaoBloco::Corrigido { .. }),
        "{res:?}"
    );
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    assert_ne!(
        objeto.recurso, m.principal,
        "a correção trocou o recurso limpo"
    );
    conferir_recurso_original_mantido(&s, &objeto, m.original.expect("original"), original);
}

#[test]
fn projeto_antigo_com_recurso_original_mantem_o_original_ao_simplificar() {
    let original = esfera_obj(20, 40);
    let limpo = glb_de(&esfera_obj(20, 40));
    let m = projeto_com_blocos(("glb", &limpo), Some(("obj", original.as_bytes())), 1);
    let mut s = m.sessao;
    let id = m.objetos[0];

    let novo = simplificar_recurso(&mut s, m.principal);
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    assert_eq!(objeto.recurso, novo, "o bloco usa o recurso simplificado");
    conferir_recurso_original_mantido(
        &s,
        &objeto,
        m.original.expect("original"),
        original.as_bytes(),
    );
}

#[test]
fn projeto_antigo_com_recurso_original_tira_o_original_na_faxina_e_um_desfazer_devolve() {
    let original = CUBO_OBJ.as_bytes();
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos(("glb", &limpo), Some(("obj", original)), 1);
    let mut s = m.sessao;
    let id = m.objetos[0];
    let id_original = m.original.expect("original");
    let antes = json(s.projeto());

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert!(relatorio.blocos_corrigidos > 0, "a faxina corrige o bloco");
    let depois = json(s.projeto());
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    assert_eq!(objeto.recurso_original, None, "a ligação ao original sai");
    let registro = objeto
        .arquivo_original
        .clone()
        .expect("registro do original");
    conferir_registro(&registro, "bloco_cru.obj", original);
    assert!(
        !s.projeto().recursos().contem(id_original),
        "o original sai da tabela"
    );
    assert_eq!(relatorio.originais_removidos, 1);

    assert!(s.desfazer().is_some());
    assert!(!s.pode_desfazer(), "a faxina inteira é um único desfazer");
    assert_eq!(
        json(s.projeto()),
        antes,
        "um desfazer devolve o projeto igual"
    );
    assert!(s.refazer().is_some());
    assert_eq!(json(s.projeto()), depois, "refazer reaplica a faxina");
}

#[test]
fn duas_copias_citando_o_mesmo_original_ganham_o_registro_e_o_peso_conta_uma_vez() {
    let original = CUBO_OBJ.as_bytes();
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos(("glb", &limpo), Some(("obj", original)), 2);
    let mut s = m.sessao;

    let peso = s.peso_do_projeto();
    assert_eq!(peso.originais_guardados, 1, "um original, com duas cópias");
    assert_eq!(
        peso.bytes_originais,
        original.len() as u64,
        "bytes contados uma vez"
    );

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert_eq!(relatorio.originais_removidos, 1);
    for id in &m.objetos {
        let objeto = s.projeto().obter(*id).expect("bloco").clone();
        assert_eq!(objeto.recurso_original, None, "a ligação sai em cada cópia");
        let registro = objeto
            .arquivo_original
            .clone()
            .expect("registro do original");
        conferir_registro(&registro, "bloco_cru.obj", original);
    }
}

#[test]
fn malha_antiga_com_registro_e_original_mantem_o_registro_que_ja_tinha() {
    let original = CUBO_OBJ.as_bytes();
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let antigo = ArquivoRecebido::novo("antigo.obj", 10, "ab".repeat(32));
    let m = projeto_com_blocos_com(
        ("glb", &limpo),
        Some(("obj", original)),
        1,
        Some(antigo.clone()),
        true,
    );
    let mut s = m.sessao;
    let id = m.objetos[0];

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert_eq!(relatorio.originais_removidos, 1);
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    assert_eq!(objeto.recurso_original, None);
    assert_eq!(
        objeto.arquivo_original,
        Some(antigo),
        "o registro que existia fica"
    );
}

/// Projeto com dois blocos: o `A` usa o GLB limpo e tem o `cru` como `recurso_original`; o `B` usa
/// o próprio `cru` como `recurso`, então o original também é recurso de outro bloco.
fn projeto_com_original_usado_por_outro_bloco(
    limpo: &[u8],
    cru: &[u8],
) -> (Sessao, Id<ObjetoMalha>, Id<ObjetoMalha>, Id<Recurso>) {
    let mut projeto = Projeto::novo("Projeto antigo");
    let mut id_cru = Id::novo();
    let mut ids: Vec<Id<ObjetoMalha>> = Vec::new();
    projeto
        .transacao("Montar projeto antigo", |tx| {
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let id_limpo = tx.inserir(Recurso {
                hash: sha256_hex(limpo),
                extensao: "glb".into(),
                nome_original: "bloco.glb".into(),
            });
            id_cru = tx.inserir(Recurso {
                hash: sha256_hex(cru),
                extensao: "glb".into(),
                nome_original: "bloco_cru.glb".into(),
            });
            let blocos = [
                (id_limpo, Some(id_cru), "Bloco 1", 0.0),
                (id_cru, None, "Bloco 2", 600.0),
            ];
            for (recurso, original, nome, x) in blocos {
                ids.push(tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: nome.into(),
                    posicao: Transformacao::translacao(x, 0.0, 0.0),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: original,
                    arquivo_original: None,
                    laudo: None,
                }));
            }
            Ok(())
        })
        .expect("montar projeto antigo");

    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{}.glb", sha256_hex(limpo)), limpo.to_vec());
    recursos.insert(format!("{}.glb", sha256_hex(cru)), cru.to_vec());
    let (sessao, _avisos) = Sessao::de_arquivo(projeto, &recursos);
    (sessao, ids[0], ids[1], id_cru)
}

#[test]
fn original_que_tambem_e_recurso_de_outro_bloco_nao_conta_e_fica_na_tabela() {
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    // O recurso do bloco B é um .glb já limpo e sadio: a Faxina o reescreve com os mesmos bytes.
    let cru = glb_sadio_em_uso(CUBO_OBJ);
    let (mut s, a, b, id_cru) = projeto_com_original_usado_por_outro_bloco(&limpo, &cru);
    assert_eq!(
        s.peso_do_projeto().originais_guardados,
        0,
        "o recurso é de outro bloco: não conta"
    );
    assert_eq!(s.peso_do_projeto().bytes_originais, 0);

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert_eq!(relatorio.originais_removidos, 0);
    let objeto_a = s.projeto().obter(a).expect("bloco A").clone();
    assert_eq!(objeto_a.recurso_original, None, "a ligação some");
    let registro = objeto_a
        .arquivo_original
        .clone()
        .expect("registro do original");
    conferir_registro(&registro, "bloco_cru.glb", &cru);
    let objeto_b = s.projeto().obter(b).expect("bloco B").clone();
    assert_eq!(objeto_b.recurso, id_cru, "o bloco B continua no recurso");
    assert!(
        s.projeto().recursos().contem(id_cru),
        "o recurso fica na tabela"
    );
}

#[test]
fn original_obj_que_e_recurso_de_outro_bloco_sai_da_tabela_e_os_dois_blocos_guardam_o_registro() {
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let cru = CUBO_OBJ.as_bytes();
    let hash_cru = sha256_hex(cru);
    let mut projeto = Projeto::novo("Projeto antigo");
    let mut ids: Vec<Id<ObjetoMalha>> = Vec::new();
    let mut id_cru = Id::novo();
    projeto
        .transacao("Montar projeto antigo", |tx| {
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let id_limpo = tx.inserir(Recurso {
                hash: sha256_hex(&limpo),
                extensao: "glb".into(),
                nome_original: "bloco.glb".into(),
            });
            id_cru = tx.inserir(Recurso {
                hash: hash_cru.clone(),
                extensao: "obj".into(),
                nome_original: "bloco_cru.obj".into(),
            });
            let blocos = [
                (id_limpo, Some(id_cru), "Bloco A", 0.0),
                (id_cru, None, "Bloco B", 600.0),
            ];
            for (recurso, original, nome, x) in blocos {
                ids.push(tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: nome.into(),
                    posicao: Transformacao::translacao(x, 0.0, 0.0),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: original,
                    arquivo_original: None,
                    laudo: None,
                }));
            }
            Ok(())
        })
        .expect("montar projeto antigo");
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{}.glb", sha256_hex(&limpo)), limpo.clone());
    recursos.insert(format!("{hash_cru}.obj"), cru.to_vec());
    let (mut s, _avisos) = Sessao::de_arquivo(projeto, &recursos);
    let (a, b) = (ids[0], ids[1]);

    assert_eq!(
        s.peso_do_projeto().originais_guardados,
        0,
        "o recurso é de outro bloco: não conta"
    );
    assert_eq!(s.peso_do_projeto().bytes_originais, 0);
    let estimativa = estimar_faxina(&s);
    assert_eq!(estimativa.originais_guardados, 0);
    assert_eq!(estimativa.bytes_originais, 0);

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert_eq!(relatorio.originais_removidos, 0);
    assert_eq!(
        relatorio.recursos_removidos, 2,
        "saem o recurso .obj e o .glb antigo de A"
    );
    assert!(
        !s.projeto().recursos().contem(id_cru),
        "o .obj sai da tabela"
    );

    let objeto_a = s.projeto().obter(a).expect("bloco A").clone();
    assert_eq!(objeto_a.recurso_original, None, "a ligação some");
    conferir_registro(
        objeto_a.arquivo_original.as_ref().expect("registro de A"),
        "bloco_cru.obj",
        cru,
    );
    let objeto_b = s.projeto().obter(b).expect("bloco B").clone();
    conferir_registro(
        objeto_b.arquivo_original.as_ref().expect("registro de B"),
        "bloco_cru.obj",
        cru,
    );
}

#[test]
fn original_sem_bytes_na_sessao_nao_muda_a_malha_nem_conta_no_peso() {
    let original = CUBO_OBJ.as_bytes();
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos_com(("glb", &limpo), Some(("obj", original)), 1, None, false);
    let mut s = m.sessao;
    let id = m.objetos[0];
    let id_original = m.original.expect("original");
    assert_eq!(s.peso_do_projeto().originais_guardados, 0);
    assert_eq!(s.peso_do_projeto().bytes_originais, 0);

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert_eq!(relatorio.originais_removidos, 0);
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    assert_eq!(objeto.recurso_original, Some(id_original), "a ligação fica");
    assert_eq!(objeto.arquivo_original, None, "sem bytes, sem registro");
    assert!(
        s.projeto().recursos().contem(id_original),
        "o original fica na tabela"
    );
}

#[test]
fn bloco_sem_cena_carregada_mantem_o_original_e_a_ligacao() {
    let original = CUBO_OBJ.as_bytes();
    let m = projeto_com_blocos(("glb", &b"lixo"[..]), Some(("obj", original)), 1);
    let mut s = m.sessao;
    let id = m.objetos[0];
    let id_original = m.original.expect("original");

    let estimativa = estimar_faxina(&s);
    assert_eq!(estimativa.originais_mantidos, 1, "a versão em uso não abre");
    assert_eq!(estimativa.originais_guardados, 0);
    assert!(
        estimativa
            .linhas_resumo()
            .contains(&"Manter 1 original: a versão em uso do bloco não foi aberta".to_owned()),
        "{:?}",
        estimativa.linhas_resumo()
    );
    assert_eq!(
        s.peso_do_projeto().originais_guardados,
        0,
        "não conta no peso"
    );
    assert_eq!(s.peso_do_projeto().bytes_originais, 0);

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert_eq!(relatorio.originais_removidos, 0);
    assert_eq!(relatorio.originais_mantidos, 1);
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    assert_eq!(
        objeto.recurso, m.principal,
        "o recurso ilegível fica como está"
    );
    assert_eq!(objeto.recurso_original, Some(id_original), "a ligação fica");
    assert_eq!(objeto.arquivo_original, None, "sem cena, sem registro");
    assert!(
        s.projeto().recursos().contem(id_original),
        "o original fica na tabela"
    );
}

#[test]
fn faxina_salva_e_reabre_sem_o_original_e_o_registro_volta() {
    let original = CUBO_OBJ.as_bytes();
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos(("glb", &limpo), Some(("obj", original)), 1);
    let mut s = m.sessao;
    let id = m.objetos[0];
    executar_faxina(&mut s).expect("faxina");
    let registro = s
        .projeto()
        .obter(id)
        .expect("bloco")
        .arquivo_original
        .clone()
        .expect("registro");

    let dir = pasta_temporaria("faxina-salvar");
    let caminho = dir.join("bloco.axarq");
    salvar_sessao_em(&s, &caminho);
    let (reaberta, doc) = abrir_sessao_de(&caminho);

    let (_, reaberto) = unico_bloco(&reaberta);
    assert_eq!(
        reaberto.arquivo_original,
        Some(registro),
        "o registro volta"
    );
    let hash_original = sha256_hex(original);
    for (nome, conteudo) in doc.recursos() {
        assert!(
            !nome.contains(&hash_original),
            "nenhuma entrada de recursos/ leva o nome do original: {nome}"
        );
        assert_ne!(
            sha256_hex(conteudo),
            hash_original,
            "nenhuma entrada de recursos/ tem os bytes do original"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn estimativa_conta_os_originais_e_o_resumo_sai_no_singular_e_no_plural() {
    let original = vec![b'x'; 4_404_019];
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos(("glb", &limpo), Some(("obj", original.as_slice())), 1);
    let s = m.sessao;

    let est = estimar_faxina(&s);
    assert_eq!(est.originais_guardados, 1);
    assert_eq!(est.bytes_originais, original.len() as u64);
    assert!(est.tem_trabalho());
    assert!(
        est.linhas_resumo()
            .contains(&"Tirar 1 original guardado (cerca de 4,2 MB)".to_owned()),
        "{:?}",
        est.linhas_resumo()
    );
    assert!(
        est.bytes_atuais - est.bytes_depois_estimado >= est.bytes_originais,
        "a economia cobre os originais"
    );
    assert!(est.bytes_depois_estimado < est.bytes_atuais);

    let mut peso_de_tres = s.peso_do_projeto();
    peso_de_tres.originais_guardados = 3;
    peso_de_tres.bytes_originais = 12_582_912;
    assert_eq!(
        peso_de_tres.texto_originais().as_deref(),
        Some(
            "3 arquivos originais guardados: cerca de 12,0 MB. O programa não usa mais; a Faxina tira."
        )
    );
    let de_tres = EstimativaDaFaxina {
        originais_guardados: 3,
        bytes_originais: 12_582_912,
        originais_mantidos: 0,
        ..est.clone()
    };
    assert!(
        de_tres
            .linhas_resumo()
            .contains(&"Tirar 3 originais guardados (cerca de 12,0 MB)".to_owned()),
        "{:?}",
        de_tres.linhas_resumo()
    );
}

#[test]
fn projeto_sem_originais_nao_tem_texto_nem_linha_de_tirar() {
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos(("glb", &limpo), None, 1);
    let s = m.sessao;

    assert_eq!(s.peso_do_projeto().texto_originais(), None);
    let est = estimar_faxina(&s);
    assert_eq!(est.originais_guardados, 0);
    assert!(
        !est.linhas_resumo().iter().any(|l| l.starts_with("Tirar")),
        "{:?}",
        est.linhas_resumo()
    );
}

// ---------------------------------------------------------------------------------------------
// Caso 6: bloco .glb sem registro (nem recurso_original), corrigido ou simplificado.
// ---------------------------------------------------------------------------------------------

#[test]
fn bloco_glb_sem_registro_corrigido_fica_com_arquivo_original_none() {
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos(("glb", &limpo), None, 1);
    let mut s = m.sessao;
    let id = m.objetos[0];

    let res = s.corrigir_bloco(id).expect("corrigir");
    assert!(
        matches!(res, ResultadoCorrecaoBloco::Corrigido { .. }),
        "{res:?}"
    );
    let objeto = s.projeto().obter(id).expect("bloco");
    assert_eq!(objeto.arquivo_original, None, "nunca o nosso .glb");
    assert_eq!(objeto.recurso_original, None);
}

#[test]
fn bloco_glb_sem_registro_simplificado_fica_com_arquivo_original_none() {
    let limpo = glb_de(&esfera_obj(20, 40));
    let m = projeto_com_blocos(("glb", &limpo), None, 1);
    let mut s = m.sessao;
    let id = m.objetos[0];

    let novo = simplificar_recurso(&mut s, m.principal);
    let objeto = s.projeto().obter(id).expect("bloco");
    assert_eq!(objeto.recurso, novo, "o bloco usa o recurso simplificado");
    assert_eq!(objeto.arquivo_original, None, "nunca o nosso .glb");
    assert_eq!(objeto.recurso_original, None);
}

// ---------------------------------------------------------------------------------------------
// Caso 7: bloco importado com registro e depois simplificado.
// ---------------------------------------------------------------------------------------------

#[test]
fn bloco_importado_com_registro_e_simplificado_guarda_o_registro_da_importacao() {
    let esfera = esfera_obj(20, 40);
    let mut s = Sessao::nova();
    let (id, antes) = importar_e_confirmar(&mut s, esfera.as_bytes(), "esfera.obj");
    let registro = antes
        .arquivo_original
        .clone()
        .expect("registro da importação");
    conferir_registro(&registro, "esfera.obj", esfera.as_bytes());

    let novo = simplificar_recurso(&mut s, antes.recurso);
    let depois = s.projeto().obter(id).expect("bloco").clone();
    assert_eq!(depois.recurso, novo, "o bloco usa o recurso simplificado");
    assert_eq!(
        depois.arquivo_original,
        Some(registro),
        "o registro é o da importação"
    );
}

// ---------------------------------------------------------------------------------------------
// Caso 8: reimportação. A memória não reaproveita bloco com correção visual.
// ---------------------------------------------------------------------------------------------

#[test]
fn reimportar_com_correcao_visual_depois_de_salvar_e_reabrir_refaz_a_leitura() {
    let bytes = glb_de(CUBO_DUPLICADO_OBJ);
    let mut s = Sessao::nova();
    importar_e_confirmar(&mut s, &bytes, "cubo_duplicado.glb");

    let dir = pasta_temporaria("reimportar");
    let caminho = dir.join("bloco.axarq");
    salvar_sessao_em(&s, &caminho);
    let (mut reaberta, _doc) = abrir_sessao_de(&caminho);

    let imp = reaberta
        .preparar_importacao(&bytes, "cubo_duplicado_copia.glb", &SemRecursos)
        .expect("reimportar");
    assert!(
        !imp.reaproveitado(),
        "bloco com correção visual não entra na memória de reimportação"
    );

    // A chave da memória é o SHA-256 do arquivo em uso: só trazer de novo a própria versão limpa a
    // alcançaria. Ela é examinada como arquivo novo, sem herdar o laudo do bloco corrigido.
    let (_, bloco) = reaberta.projeto().malhas().iter().next().expect("bloco");
    let hash_limpo = reaberta
        .projeto()
        .obter(bloco.recurso)
        .expect("versão limpa")
        .hash
        .clone();
    let versao_limpa = reaberta.arquivos_dos_recursos()[&hash_limpo]
        .conteudo_no_arquivo()
        .into_owned();
    let imp = reaberta
        .preparar_importacao(&versao_limpa, "versao_limpa.glb", &SemRecursos)
        .expect("importar a versão limpa");
    assert!(
        !imp.reaproveitado(),
        "a versão limpa de um bloco corrigido também é examinada de novo"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn glb_sadio_ja_limpo_e_reaproveitado_na_reimportacao() {
    // Primeira sessão: importa o .glb sadio e guarda os bytes da versão limpa, a que fica em uso.
    let bytes = glb_de(CUBO_OBJ);
    let mut primeira = Sessao::nova();
    let (_, bloco_sadio) = importar_e_confirmar(&mut primeira, &bytes, "cubo_sadio.glb");
    let em_uso_sadio = primeira
        .projeto()
        .obter(bloco_sadio.recurso)
        .expect("recurso limpo")
        .clone();
    let limpo = primeira.arquivos_dos_recursos()[&em_uso_sadio.hash]
        .conteudo_no_arquivo()
        .into_owned();

    // Sessão nova: importa esses bytes limpos. O registro do arquivo recebido tem o SHA-256 deles,
    // que tem de ser o do recurso em uso (a limpeza não pode mudar os bytes de um .glb já limpo).
    let mut segunda = Sessao::nova();
    let (_, bloco) = importar_e_confirmar(&mut segunda, &limpo, "cubo_limpo.glb");
    let em_uso = segunda
        .projeto()
        .obter(bloco.recurso)
        .expect("recurso em uso")
        .clone();
    let tamanho_em_uso = segunda.arquivos_dos_recursos()[&em_uso.hash]
        .conteudo_no_arquivo()
        .len();
    let registro = bloco
        .arquivo_original
        .clone()
        .expect("registro da importação");
    assert_eq!(
        registro.sha256, em_uso.hash,
        "recebido: SHA-256 {} e {} bytes; em uso: SHA-256 {} e {} bytes",
        registro.sha256, registro.tamanho, em_uso.hash, tamanho_em_uso
    );

    // Salva, reabre e importa os mesmos bytes: o bloco limpo entra na memória de reimportação.
    let dir = pasta_temporaria("glb-sadio-limpo");
    let caminho = dir.join("cubo.axarq");
    salvar_sessao_em(&segunda, &caminho);
    let (mut reaberta, _doc) = abrir_sessao_de(&caminho);
    let imp = reaberta
        .preparar_importacao(&limpo, "cubo_limpo_copia.glb", &SemRecursos)
        .expect("reimportar");
    assert!(
        imp.reaproveitado(),
        "o .glb sadio já limpo é reaproveitado depois de salvar e reabrir"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// Caso 9: trocar por outro arquivo; desfazer devolve o antigo.
// ---------------------------------------------------------------------------------------------

#[test]
fn trocar_por_outro_arquivo_grava_o_registro_novo_e_desfazer_devolve_o_antigo() {
    let antigo = CUBO_OBJ.as_bytes();
    let novo = CUBO_DUPLICADO_OBJ.as_bytes();
    let mut s = Sessao::nova();
    let (id, bloco_antigo) = importar_e_confirmar(&mut s, antigo, "antigo.obj");
    let registro_antigo = bloco_antigo
        .arquivo_original
        .clone()
        .expect("registro antigo");

    let imp_novo = s
        .preparar_importacao(novo, "novo.obj", &SemRecursos)
        .expect("preparar o arquivo novo");
    s.trocar_por_arquivo_importado(id, &imp_novo, ComoEntra::Decoracao)
        .expect("trocar");

    let trocado = s.projeto().obter(id).expect("bloco trocado").clone();
    conferir_registro(
        trocado.arquivo_original.as_ref().expect("registro novo"),
        "novo.obj",
        novo,
    );

    assert!(s.desfazer().is_some());
    let desfeito = s.projeto().obter(id).expect("bloco desfeito").clone();
    assert_eq!(
        desfeito.arquivo_original,
        Some(registro_antigo),
        "desfazer devolve o registro do arquivo antigo"
    );
}

/// Trocar um bloco antigo (`.glb` limpo + `.obj` original, cada um na sua entrada da tabela) tira da
/// tabela os dois recursos que só ele citava; desfazer a troca devolve o bloco e os dois.
#[test]
fn trocar_bloco_antigo_tira_o_limpo_e_o_original_da_tabela_e_desfazer_devolve() {
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let original = CUBO_OBJ.as_bytes();
    let m = projeto_com_blocos(("glb", &limpo), Some(("obj", original)), 1);
    let mut s = m.sessao;
    let id = m.objetos[0];
    let original_id = m.original.expect("recurso original");
    let hash_limpo = sha256_hex(&limpo);
    let hash_original = sha256_hex(original);
    let antes = json(s.projeto());
    let bloco_antes = s.projeto().obter(id).expect("bloco").clone();

    let novo = glb_de(CUBO_OBJ);
    let imp = s
        .preparar_importacao(&novo, "cubo_novo.glb", &SemRecursos)
        .expect("preparar o arquivo novo");
    s.trocar_por_arquivo_importado(id, &imp, ComoEntra::Decoracao)
        .expect("trocar");

    let trocado = s.projeto().obter(id).expect("bloco trocado").clone();
    assert_eq!(
        trocado.recurso_original, None,
        "o bloco novo não tem original"
    );
    assert!(
        s.projeto().recursos().contem(trocado.recurso),
        "o recurso novo está na tabela"
    );
    assert!(
        !s.projeto().recursos().contem(m.principal),
        "o .glb limpo antigo sai da tabela"
    );
    assert!(
        !s.projeto().recursos().contem(original_id),
        "o .obj original antigo sai da tabela"
    );

    // A troca são dois passos, como sempre foi: a troca e a importação do bloco novo.
    assert!(s.desfazer().is_some());
    assert_eq!(*s.projeto().obter(id).expect("bloco"), bloco_antes);
    assert!(
        s.projeto().recursos().contem(m.principal),
        "o desfazer devolve o .glb limpo"
    );
    assert!(
        s.projeto().recursos().contem(original_id),
        "o desfazer devolve o .obj original"
    );
    assert!(s.desfazer().is_some());
    assert!(!s.pode_desfazer());
    assert_eq!(json(s.projeto()), antes, "o projeto volta igual");
    assert!(s.arquivos_dos_recursos().contains_key(&hash_limpo));
    assert!(s.arquivos_dos_recursos().contains_key(&hash_original));
}

/// Outra cópia que ainda cita o mesmo original (e o mesmo limpo) impede que eles saiam da tabela.
#[test]
fn trocar_bloco_antigo_mantem_o_original_que_outra_copia_cita() {
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let original = CUBO_OBJ.as_bytes();
    let m = projeto_com_blocos(("glb", &limpo), Some(("obj", original)), 2);
    let mut s = m.sessao;
    let (primeiro, segundo) = (m.objetos[0], m.objetos[1]);
    let original_id = m.original.expect("recurso original");

    let novo = glb_de(CUBO_OBJ);
    let imp = s
        .preparar_importacao(&novo, "cubo_novo.glb", &SemRecursos)
        .expect("preparar o arquivo novo");
    s.trocar_por_arquivo_importado(primeiro, &imp, ComoEntra::Decoracao)
        .expect("trocar o primeiro");

    let outra = s.projeto().obter(segundo).expect("a outra cópia").clone();
    assert_eq!(
        outra.recurso_original,
        Some(original_id),
        "a outra cópia ainda cita o original"
    );
    assert!(
        s.projeto().recursos().contem(original_id),
        "o original citado pela outra cópia fica na tabela"
    );
    assert!(
        s.projeto().recursos().contem(m.principal),
        "o limpo citado pela outra cópia fica na tabela"
    );
}

// ---------------------------------------------------------------------------------------------
// Caso 10: eletrodoméstico paramétrico inserido e alterado.
// ---------------------------------------------------------------------------------------------

#[test]
fn eletrodomestico_parametrico_inserido_e_alterado_fica_com_arquivo_original_none() {
    let receita = objetos::padrao(&TipoParametrico::Geladeira {
        portas: PortasDaGeladeira::Duplex,
    });
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_parametrico(receita, None)
        .expect("inserir");
    assert_eq!(
        s.projeto().obter(id).expect("eletro").arquivo_original,
        None,
        "malha gerada pelo programa não tem arquivo recebido"
    );

    let mais_funda = ObjetoParametrico {
        medida_mm: [700.0, 900.0, 1850.0],
        ..receita
    };
    s.alterar_objeto_parametrico(id, mais_funda)
        .expect("alterar");
    let objeto = s.projeto().obter(id).expect("eletro alterado");
    assert_eq!(objeto.arquivo_original, None);
    assert_eq!(objeto.recurso_original, None);
}

// ---------------------------------------------------------------------------------------------
// Caso 11: dois blocos com o mesmo recurso, só um corrigido.
// ---------------------------------------------------------------------------------------------

#[test]
fn dois_blocos_no_mesmo_recurso_corrigir_um_deixa_o_recurso_anterior_na_tabela() {
    let m = projeto_com_blocos(("obj", CUBO_DUPLICADO_OBJ.as_bytes()), None, 2);
    let mut s = m.sessao;
    let (primeiro, segundo) = (m.objetos[0], m.objetos[1]);

    let res = s.corrigir_bloco(primeiro).expect("corrigir o primeiro");
    assert!(
        matches!(res, ResultadoCorrecaoBloco::Corrigido { .. }),
        "{res:?}"
    );
    assert_ne!(
        s.projeto().obter(primeiro).expect("primeiro").recurso,
        m.principal,
        "o primeiro trocou de recurso"
    );
    assert_eq!(
        s.projeto().obter(segundo).expect("segundo").recurso,
        m.principal,
        "o segundo continua no recurso anterior"
    );
    assert!(
        s.projeto().recursos().contem(m.principal),
        "o recurso anterior fica na tabela enquanto outro bloco o cita"
    );
}

// ---------------------------------------------------------------------------------------------
// Caso 12: o limite por decoração não conta o original.
// ---------------------------------------------------------------------------------------------

#[test]
fn limite_por_decoracao_nao_conta_o_original_quando_so_a_versao_limpa_cabe() {
    // Comentários no OBJ: o original fica bem maior que a versão limpa.
    let original = format!(
        "{CUBO_DUPLICADO_OBJ}{}",
        "# enfeite do arquivo original\n".repeat(1000)
    );
    let original = original.as_bytes();

    // Mede a versão limpa sem limite.
    let mut medir = Sessao::nova();
    let (_, bloco) = importar_e_confirmar(&mut medir, original, "cubo_grande.obj");
    let tamanho_limpo = medir
        .arquivos_dos_recursos()
        .get(&medir.projeto().obter(bloco.recurso).expect("recurso").hash)
        .expect("bytes da versão limpa")
        .conteudo_no_arquivo()
        .len() as u64;
    let limite = tamanho_limpo + 16;
    assert!(
        original.len() as u64 > limite,
        "o original tem de passar do limite para o teste provar algo"
    );

    let mut s = Sessao::nova();
    s.definir_limites_de_decoracao(Some(LimitesDeDecoracao {
        por_decoracao: limite,
        total: limite,
    }));
    let imp = s
        .preparar_importacao(original, "cubo_grande.obj", &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao(&imp, ComoEntra::Decoracao)
        .expect("a versão limpa cabe no limite: a importação passa");
    assert_eq!(s.projeto().malhas().len(), 1);
}

#[test]
fn duas_malhas_com_o_mesmo_original_uma_com_cena_e_outra_sem_ganha_so_a_primeira() {
    let original = CUBO_OBJ.as_bytes();
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let ilegivel: &[u8] = b"lixo";
    let mut projeto = Projeto::novo("Projeto antigo");
    let mut objetos = Vec::new();
    let mut id_original = None;
    projeto
        .transacao("Montar projeto antigo", |tx| {
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let original_id = tx.inserir(Recurso {
                hash: sha256_hex(original),
                extensao: "obj".into(),
                nome_original: "bloco_cru.obj".into(),
            });
            id_original = Some(original_id);
            let recurso_limpo = tx.inserir(Recurso {
                hash: sha256_hex(&limpo),
                extensao: "glb".into(),
                nome_original: "bloco.glb".into(),
            });
            let recurso_ilegivel = tx.inserir(Recurso {
                hash: sha256_hex(ilegivel),
                extensao: "glb".into(),
                nome_original: "ruim.glb".into(),
            });
            for (c, recurso) in [recurso_limpo, recurso_ilegivel].into_iter().enumerate() {
                let id = tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: format!("Bloco {}", c + 1),
                    posicao: Transformacao::translacao(c as f64 * 600.0, 0.0, 0.0),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: None,
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: Some(original_id),
                    arquivo_original: None,
                    laudo: None,
                });
                objetos.push(id);
            }
            Ok(())
        })
        .expect("montar projeto antigo");
    let id_original = id_original.expect("original");
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{}.glb", sha256_hex(&limpo)), limpo.clone());
    recursos.insert(format!("{}.glb", sha256_hex(ilegivel)), ilegivel.to_vec());
    recursos.insert(format!("{}.obj", sha256_hex(original)), original.to_vec());
    let (mut s, _avisos) = Sessao::de_arquivo(projeto, &recursos);
    let (a, b) = (objetos[0], objetos[1]);

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert_eq!(
        relatorio.originais_removidos, 0,
        "o original fica para a malha sem cena"
    );
    let objeto_a = s.projeto().obter(a).expect("bloco A").clone();
    assert_eq!(
        objeto_a.recurso_original, None,
        "a malha com cena perde a ligação"
    );
    let registro = objeto_a
        .arquivo_original
        .clone()
        .expect("registro do original");
    conferir_registro(&registro, "bloco_cru.obj", original);
    let objeto_b = s.projeto().obter(b).expect("bloco B").clone();
    assert_eq!(
        objeto_b.recurso_original,
        Some(id_original),
        "a malha sem cena mantém a ligação"
    );
    assert_eq!(objeto_b.arquivo_original, None);
    assert!(
        s.projeto().recursos().contem(id_original),
        "o original fica na tabela"
    );
}

#[test]
fn original_empacotado_grava_o_registro_do_obj_e_conta_o_tamanho_do_pacote() {
    let obj = CUBO_OBJ.as_bytes();
    let mut externos = BTreeMap::new();
    externos.insert(
        "bloco_cru.mtl".to_owned(),
        b"newmtl Madeira\nKd 0.5 0.3 0.1\n".to_vec(),
    );
    let pacote = editor::recurso_arquivo::empacotar("bloco_cru.obj", obj, &externos);
    let limpo = glb_de(CUBO_DUPLICADO_OBJ);
    let m = projeto_com_blocos(("glb", &limpo), Some(("axmod", pacote.as_slice())), 1);
    let mut s = m.sessao;
    let id = m.objetos[0];
    assert_eq!(
        s.peso_do_projeto().bytes_originais,
        pacote.len() as u64,
        "o pacote inteiro é o que ocupa"
    );

    let relatorio = executar_faxina(&mut s).expect("faxina");
    assert_eq!(relatorio.originais_removidos, 1);
    let objeto = s.projeto().obter(id).expect("bloco").clone();
    let registro = objeto
        .arquivo_original
        .clone()
        .expect("registro do original");
    conferir_registro(&registro, "bloco_cru.obj", obj);
}

#[test]
fn estimativa_conta_os_blocos_que_ainda_usam_o_arquivo_cru() {
    let obj = projeto_com_blocos(("obj", CUBO_OBJ.as_bytes()), None, 2);
    assert_eq!(estimar_faxina(&obj.sessao).blocos_com_arquivo_cru, 2);
    let glb = projeto_com_blocos(("glb", &glb_de(CUBO_OBJ)), None, 2);
    assert_eq!(estimar_faxina(&glb.sessao).blocos_com_arquivo_cru, 0);
}
