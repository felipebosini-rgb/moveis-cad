//! Faxina e quarentena (N2): a faxina nunca tira da quarentena um bloco (ou parte) isolado pelo
//! fusível do render (B19) ou à mão. O reexame e a versão limpa só acrescentam códigos e partes.

use std::collections::BTreeMap;

use editor::Sessao;
use editor::faxina::executar_faxina;
use modelo::{Ambiente, Etiqueta, Id, ObjetoMalha, ParteDaMalha, Projeto, Recurso, Transformacao};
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
