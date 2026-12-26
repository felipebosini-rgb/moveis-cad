//! Faxina segura (A5 e M7 da revisão PR 106, vista 3D e telas).
//!
//! A5: o plano calculado num instantâneo só é aplicado se o projeto está na mesma versão; se
//! alguém editou (ou desfez, ou refez) durante o cálculo, a faxina recusa e não altera nada.
//! M7: a cópia de segurança nunca sobrescreve a cópia de uma faxina anterior.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use editor::Sessao;
use editor::faxina::{
    ErroFaxina, aplicar_plano_faxina, calcular_plano_faxina, caminho_copia_seguranca,
    caminho_copia_seguranca_livre, preparar_snapshot_faxina,
};
use importador::Acompanhamento;
use inspecao::RegrasDeInspecao;
use modelo::{Ambiente, Etiqueta, Id, ObjetoMalha, Projeto, Recurso, Transformacao};
use sha2::{Digest, Sha256};

const CUBO: &str = "o C\nv 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\nv 0 0 100\nv 100 0 100\nv 100 100 100\nv 0 100 100\nf 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 2 3 7\nf 2 7 6\nf 3 4 8\nf 3 8 7\nf 4 1 5\nf 4 5 8\n";

fn sessao_com_obj() -> (Sessao, Id<ObjetoMalha>) {
    let bytes = CUBO.as_bytes().to_vec();
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect();
    let mut projeto = Projeto::novo("Sessao segura");
    let mut id = Id::novo();
    projeto
        .transacao("montar", |tx| {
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

/// Plano calculado sobre um instantâneo não é aplicado depois que o projeto mudou.
#[test]
fn plano_calculado_em_versao_antiga_nao_e_aplicado() {
    let (mut sessao, id) = sessao_com_obj();
    let snapshot = preparar_snapshot_faxina(&sessao, RegrasDeInspecao::padrao()).expect("snapshot");
    let plano = calcular_plano_faxina(snapshot, &Acompanhamento::default()).expect("plano");

    // Edição enquanto o cálculo (em segundo plano) estaria rodando.
    sessao
        .por_em_quarentena(id, vec!["B19".into()])
        .expect("edição do usuário");
    let recursos_antes = sessao.projeto().recursos().len();

    let r = aplicar_plano_faxina(&mut sessao, plano);
    assert!(
        matches!(r, Err(ErroFaxina::ProjetoMudou)),
        "a faxina devia recusar um plano de versão antiga: {:?}",
        r.as_ref().map(|_| ())
    );
    let obj = sessao.projeto().obter(id).expect("bloco");
    assert!(
        obj.quarentena.is_some(),
        "a edição feita durante o cálculo foi sobrescrita"
    );
    assert_eq!(
        sessao.projeto().recursos().len(),
        recursos_antes,
        "a faxina recusada não pode ter alterado recursos"
    );
}

/// Sem edição no meio, o plano é aplicado normalmente.
#[test]
fn plano_da_versao_atual_e_aplicado() {
    let (mut sessao, id) = sessao_com_obj();
    let snapshot = preparar_snapshot_faxina(&sessao, RegrasDeInspecao::padrao()).expect("snapshot");
    let plano = calcular_plano_faxina(snapshot, &Acompanhamento::default()).expect("plano");
    let r = aplicar_plano_faxina(&mut sessao, plano);
    assert!(r.is_ok(), "{:?}", r.as_ref().err().map(|e| e.to_string()));
    let rec = sessao
        .projeto()
        .obter(sessao.projeto().obter(id).unwrap().recurso)
        .unwrap();
    assert_eq!(
        rec.extensao, "glb",
        "o bloco OBJ devia virar versão limpa GLB"
    );
}

fn pasta_temporaria(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("faxina-segura-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).expect("pasta temporária");
    p
}

/// A segunda faxina não sobrescreve a cópia de segurança da primeira.
#[test]
fn copia_de_seguranca_nao_sobrescreve_copia_anterior() {
    let pasta = pasta_temporaria("copia");
    let original = pasta.join("obra.axarq");
    std::fs::write(&original, b"projeto").unwrap();

    let primeira = caminho_copia_seguranca_livre(&original);
    assert_eq!(primeira, caminho_copia_seguranca(&original));
    std::fs::write(&primeira, b"copia da primeira faxina").unwrap();

    let segunda = caminho_copia_seguranca_livre(&original);
    assert_ne!(segunda, primeira, "a cópia anterior seria sobrescrita");
    std::fs::write(&segunda, b"copia da segunda faxina").unwrap();

    let terceira = caminho_copia_seguranca_livre(&original);
    assert_ne!(terceira, primeira);
    assert_ne!(terceira, segunda);
    assert_eq!(
        std::fs::read(Path::new(&primeira)).unwrap(),
        b"copia da primeira faxina",
        "a cópia da primeira faxina foi alterada"
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

/// R2: um plano calculado para o projeto A não é aplicado no projeto B. Os dois estão na mesma
/// versão (o contador começa em 0 em toda sessão), então só a identidade da sessão os separa.
#[test]
fn plano_de_outro_projeto_nao_e_aplicado_mesmo_na_mesma_versao() {
    let (sessao_a, _) = sessao_com_obj();
    let snapshot =
        preparar_snapshot_faxina(&sessao_a, RegrasDeInspecao::padrao()).expect("snapshot");
    let plano = calcular_plano_faxina(snapshot, &Acompanhamento::default()).expect("plano");

    // Projeto B, recém-aberto, com um material sem uso que a faxina removeria se aplicasse o plano.
    let mut b = Projeto::novo("Outro");
    b.transacao("mat", |tx| {
        tx.inserir(modelo::Material {
            nome: "Reserva".into(),
            codigo: "R".into(),
            revisao: 1,
            tipo: modelo::TipoMaterial::Outro,
            cor: Some([1, 2, 3]),
            textura: None,
            aparencia: None,
            codigos_externos: BTreeMap::new(),
        });
        Ok(())
    })
    .expect("material");
    let (mut sessao_b, _) = Sessao::de_arquivo(b, &BTreeMap::new());
    let materiais_antes = sessao_b.projeto().materiais().len();

    let r = aplicar_plano_faxina(&mut sessao_b, plano);
    assert!(
        matches!(r, Err(ErroFaxina::ProjetoMudou)),
        "o plano do projeto A foi aplicado no projeto B: {:?}",
        r.as_ref().map(|_| ())
    );
    assert_eq!(sessao_b.projeto().materiais().len(), materiais_antes);
}
