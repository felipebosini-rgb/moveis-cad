//! Faxina e quarentena (N2): a faxina nunca tira da quarentena um bloco (ou parte) isolado pelo
//! fusível do render (B19) ou à mão. O reexame e a versão limpa só acrescentam códigos e partes.

use std::collections::BTreeMap;

use editor::Sessao;
use editor::faxina::{ErroFaxina, executar_faxina};
use modelo::{
    Ambiente, Etiqueta, Id, ImpressaoDaParte, ObjetoMalha, ParteDaMalha, Projeto, Recurso,
    Transformacao,
};
use sha2::{Digest, Sha256};

fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// Sessão com um bloco OBJ (que a faxina converte para versão limpa GLB).
fn sessao_com_obj(obj: &str) -> (Sessao, Id<ObjetoMalha>) {
    let bytes = obj.as_bytes().to_vec();
    let hash = sha(&bytes);
    let mut projeto = Projeto::novo("Sonda");
    let mut id = Id::novo();
    projeto
        .transacao("m", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "A".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let _e = tx.inserir(Etiqueta {
                nome: "D".into(),
                visivel: true,
                cor: [1, 1, 1],
            });
            let rec = tx.inserir(Recurso {
                hash: hash.clone(),
                extensao: "obj".into(),
                nome_original: "b.obj".into(),
            });
            id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco".into(),
                posicao: Transformacao::translacao(500.0, 200.0, 0.0),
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
    let (s, _) = Sessao::de_arquivo(projeto, &recursos);
    (s, id)
}

const CUBO: &str = "o C\nv 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\nv 0 0 100\nv 100 0 100\nv 100 100 100\nv 0 100 100\nf 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 2 3 7\nf 2 7 6\nf 3 4 8\nf 3 8 7\nf 4 1 5\nf 4 5 8\n";

/// Bloco isolado pelo fusível do render (B19) continua isolado depois da Faxina (que gera versão
/// limpa porque o arquivo é OBJ).
#[test]
fn faxina_nao_tira_da_quarentena_bloco_isolado_pelo_fusivel() {
    let (mut s, id) = sessao_com_obj(CUBO);
    s.por_em_quarentena(id, vec!["B19".into()]).unwrap();
    executar_faxina(&mut s).expect("faxina");
    let q = s.projeto().obter(id).unwrap().quarentena.clone();
    let codigos = q.map(|q| q.codigos).unwrap_or_default();
    assert!(
        codigos.iter().any(|c| c == "B19"),
        "a faxina tirou da quarentena um bloco isolado pelo fusível (B19): {codigos:?}"
    );
}

/// Parte isolada à mão continua isolada depois da Faxina, mesmo com a versão limpa trocando o
/// recurso (a parte é remapeada pela impressão e segue em quarentena).
#[test]
fn faxina_nao_tira_da_quarentena_parte_isolada_a_mao() {
    let (mut s, id) = sessao_com_obj(CUBO);
    let parte = ParteDaMalha { no: 0, corpo: None };
    s.por_partes_em_quarentena(id, vec![parte]).unwrap();
    executar_faxina(&mut s).expect("faxina");
    let partes = s.projeto().obter(id).unwrap().partes_em_quarentena.clone();
    assert_eq!(
        partes.len(),
        1,
        "a faxina tirou da quarentena uma parte isolada à mão: {partes:?}"
    );
}

/// GLB com 3 nós: 0 = nó vazio (a versão limpa tira e compacta), 1 = cubo A, 2 = cubo B (2 m).
fn glb_no_vazio_e_dois_cubos() -> Vec<u8> {
    let (pos, idx) = inspecao::sinteticos::cubo_fechado(0.6, false);
    let mut bin = Vec::new();
    for p in &pos {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len();
    for &i in &idx {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let idx_len = bin.len() - pos_len;
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1,2]}}],"nodes":[{{"name":"NoVazio"}},{{"name":"CuboA","mesh":0}},{{"name":"CuboB","mesh":0,"translation":[2.0,0.0,0.0]}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{idx_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[0.6,0.6,0.6]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
        bin.len(),
        pos.len(),
        idx.len()
    );
    inspecao::sinteticos::montar_glb(&json, &bin)
}

/// Sessão com um bloco GLB já existente (sem conversão, porque a faxina só reescreve a versão
/// limpa quando há correção ou quando o arquivo não é GLB; aqui a versão limpa é gerada pelo B13).
fn sessao_com_glb(bytes: Vec<u8>) -> (Sessao, Id<ObjetoMalha>) {
    sessao_com_glb_isolando(bytes, Vec::new(), Vec::new())
}

/// Como [`sessao_com_glb`], com partes já isoladas e as impressões gravadas delas.
fn sessao_com_glb_isolando(
    bytes: Vec<u8>,
    partes_isoladas: Vec<ParteDaMalha>,
    impressoes: Vec<ImpressaoDaParte>,
) -> (Sessao, Id<ObjetoMalha>) {
    let hash = sha(&bytes);
    let mut projeto = Projeto::novo("Sonda");
    let mut id = Id::novo();
    projeto
        .transacao("m", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "A".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let _e = tx.inserir(Etiqueta {
                nome: "D".into(),
                visivel: true,
                cor: [1, 1, 1],
            });
            let rec = tx.inserir(Recurso {
                hash: hash.clone(),
                extensao: "glb".into(),
                nome_original: "b.glb".into(),
            });
            id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco".into(),
                posicao: Transformacao::translacao(500.0, 200.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: partes_isoladas.clone(),
                impressoes_das_partes_em_quarentena: impressoes.clone(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(())
        })
        .unwrap();
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash}.glb"), bytes);
    let (s, _) = Sessao::de_arquivo(projeto, &recursos);
    (s, id)
}

/// R1: a versão limpa compacta os nós (o B13 tira o nó vazio 0, e o cubo A passa a ser o nó 0).
/// A parte isolada tem de ir para o índice novo (0) e o índice antigo (1, agora o cubo B, sadio)
/// não pode ficar isolado.
#[test]
fn parte_remapeada_pela_compactacao_nao_isola_o_no_vizinho() {
    let (mut s, id) = sessao_com_glb(glb_no_vazio_e_dois_cubos());
    s.por_partes_em_quarentena(id, vec![ParteDaMalha { no: 1, corpo: None }])
        .unwrap();
    executar_faxina(&mut s).expect("faxina");
    let obj = s.projeto().obter(id).unwrap().clone();
    assert_eq!(
        obj.partes_em_quarentena,
        vec![ParteDaMalha { no: 0, corpo: None }],
        "a parte foi remapeada para o nó 0, sem manter o índice antigo 1 (cubo B, sadio)"
    );
}

/// R1 (recusa): uma parte isolada cuja impressão não confere com nenhum nó da versão limpa (aqui
/// uma impressão com 999 999 triângulos) não pode ficar no índice antigo, que pode ser outro nó.
/// A faxina recusa e não altera nada.
#[test]
fn parte_isolada_sem_correspondencia_recusa_a_faxina_sem_alterar_nada() {
    let parte = ParteDaMalha { no: 1, corpo: None };
    let fantasma = ImpressaoDaParte {
        parte,
        triangulos: 999_999,
        caixa: None,
    };
    let (mut s, id) =
        sessao_com_glb_isolando(glb_no_vazio_e_dois_cubos(), vec![parte], vec![fantasma]);
    let antes = s.projeto().obter(id).unwrap().clone();
    let r = executar_faxina(&mut s);
    assert!(
        matches!(r, Err(ErroFaxina::ParteIsoladaSemCorrespondencia { .. })),
        "esperava recusa, veio {r:?}"
    );
    let depois = s.projeto().obter(id).unwrap().clone();
    assert_eq!(antes.partes_em_quarentena, depois.partes_em_quarentena);
    assert_eq!(antes.recurso, depois.recurso);
}
