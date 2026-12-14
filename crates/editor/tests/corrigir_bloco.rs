//! Botão "Corrigir" do painel (N3): o B07 (recentrar) compensa a posição do bloco no objeto, para
//! que ele não saia do lugar no mundo, e a unidade do recurso novo fica certa.

use std::collections::BTreeMap;

use editor::Sessao;
use modelo::{Ambiente, Etiqueta, Id, ObjetoMalha, Projeto, Recurso, Transformacao};
use sha2::{Digest, Sha256};

fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn sessao_com_obj(obj: &str) -> (Sessao, Id<ObjetoMalha>) {
    sessao_com_obj_em(obj, None)
}

fn sessao_com_obj_em(obj: &str, mm_por_unidade: Option<f64>) -> (Sessao, Id<ObjetoMalha>) {
    let bytes = obj.as_bytes().to_vec();
    let hash = sha(&bytes);
    let mut projeto = Projeto::novo("Corrigir");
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
            tx.inserir(Etiqueta {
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
                mm_por_unidade,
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

/// Cubo de 100 mm a 20 km da origem (em X): o B07 recentra a malha.
fn cubo_longe_da_origem() -> String {
    let mut obj = String::from("o C\n");
    let x0 = 20_000_000.0;
    for v in [
        [0., 0., 0.],
        [100., 0., 0.],
        [100., 100., 0.],
        [0., 100., 0.],
        [0., 0., 100.],
        [100., 0., 100.],
        [100., 100., 100.],
        [0., 100., 100.],
    ] {
        obj.push_str(&format!("v {} {} {}\n", v[0] + x0, v[1], v[2]));
    }
    for f in [
        "1 3 2", "1 4 3", "5 6 7", "5 7 8", "1 2 6", "1 6 5", "2 3 7", "2 7 6", "3 4 8", "3 8 7",
        "4 1 5", "4 5 8",
    ] {
        obj.push_str(&format!("f {f}\n"));
    }
    obj
}

/// Mínimo da caixa do bloco no mundo (depois da posição do objeto).
fn minimo_no_mundo(s: &mut Sessao, id: Id<ObjetoMalha>) -> [f64; 3] {
    let c = s.cena_da_obra();
    let o = c
        .objetos
        .iter()
        .find(|o| o.referencia == vista3d::ReferenciaObjeto::Decoracao { malha: id })
        .expect("bloco na cena");
    let mut mn = [f64::INFINITY; 3];
    for p in &o.malha.posicoes {
        for k in 0..3 {
            mn[k] = mn[k].min(p[k]);
        }
    }
    mn
}

#[test]
fn corrigir_bloco_b07_nao_tira_o_bloco_do_lugar() {
    let (mut s, id) = sessao_com_obj(&cubo_longe_da_origem());
    let antes = minimo_no_mundo(&mut s, id);
    s.corrigir_bloco(id).expect("corrigir");
    let depois = minimo_no_mundo(&mut s, id);
    for k in 0..3 {
        assert!(
            (antes[k] - depois[k]).abs() < 0.01,
            "o bloco saiu do lugar ao Corrigir (B07 sem compensar a posição): antes={antes:?} depois={depois:?}"
        );
    }
}

#[test]
fn corrigir_bloco_acerta_a_unidade_do_recurso_novo() {
    // OBJ em centímetros (10 mm por unidade): a versão limpa é em metros.
    let (mut s, id) = sessao_com_obj_em(&cubo_longe_da_origem(), Some(10.0));
    s.corrigir_bloco(id).expect("corrigir");
    let obj = s.projeto().obter(id).expect("bloco").clone();
    let rec = s.projeto().obter(obj.recurso).expect("recurso");
    assert_eq!(rec.extensao, "glb", "a versão limpa é GLB");
    assert_eq!(
        obj.mm_por_unidade, None,
        "a versão limpa é GLB em metros: a unidade antiga do OBJ não pode ficar no bloco"
    );
}
