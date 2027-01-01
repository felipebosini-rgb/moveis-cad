//! A referência do arquiteto (a malha de uma remessa) fica fora do IFC: não conta como malha omitida,
//! não gera o aviso de decoração e não muda o arquivo. A decoração comum continua contada.
//!
//! Os dois projetos saem do mesmo: a referência é inserida num clone, então os ids são os mesmos e o
//! arquivo tem que sair igual byte a byte.

use ifc::{NOME_DO_IFC, exportar, perfis_de_fabrica};
use modelo::{
    Ambiente, ArquivoRecebido, Id, ObjetoMalha, Projeto, Recurso, Remessa, Transformacao, Vetor3D,
};

const INSTANTE: i64 = 1_700_000_000;

/// Um projeto com um ambiente e uma decoração comum (um objeto de malha).
fn projeto_com_decoracao_comum() -> Projeto {
    let mut p = Projeto::novo("Referência no IFC");
    p.transacao("ambiente e decoração comum", |tx| {
        let amb = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        let rec = tx.inserir(Recurso {
            hash: "1111111111111111".into(),
            extensao: "glb".into(),
            nome_original: "decoracao.glb".into(),
        });
        tx.inserir(malha("Decoração Comum IFC", amb, rec, false));
        Ok(())
    })
    .unwrap();
    p
}

/// Um clone do projeto com a referência do arquiteto (uma remessa e a malha dela), na mesma sala.
/// `em_quarentena` põe o bloco inteiro em quarentena, como um bloco que deu erro.
fn com_referencia(base: &Projeto, em_quarentena: bool) -> Projeto {
    let mut p = base.clone();
    p.transacao("referência do arquiteto", |tx| {
        let amb = tx.inserir(Ambiente {
            nome: "Sala da referência".into(),
            pe_direito: 2800.0,
            ordem: 1,
            nivel: None,
            etiquetas: vec![],
            codigo: 2,
        });
        let rec = tx.inserir(Recurso {
            hash: "2222222222222222".into(),
            extensao: "glb".into(),
            nome_original: "arquiteto.glb".into(),
        });
        let indice = tx.inserir(Recurso {
            hash: "3333333333333333".into(),
            extensao: "json".into(),
            nome_original: "indice-de-blocos.json".into(),
        });
        let malha_ref = tx.inserir(malha("Referência do arquiteto", amb, rec, em_quarentena));
        tx.inserir(Remessa {
            arquivo: ArquivoRecebido {
                nome: "arquiteto.obj".into(),
                tamanho: 120,
                sha256: "a".repeat(64),
            },
            data: "2026-12-30".into(),
            de_quem: "Escritório Exemplo".into(),
            observacao: String::new(),
            substitui: None,
            malha: Some(malha_ref),
            deslocamento: Vetor3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            encaixe: None,
            travada: false,
            indice,
            quantidade_de_blocos: 1,
            blocos_da_marcenaria: vec![0],
        });
        Ok(())
    })
    .unwrap();
    p
}

fn malha(
    nome: &str,
    ambiente: Id<Ambiente>,
    recurso: Id<Recurso>,
    em_quarentena: bool,
) -> ObjetoMalha {
    ObjetoMalha {
        credito: None,
        parametrico: None,
        ambiente,
        recurso,
        nome: nome.into(),
        posicao: Transformacao::identidade(),
        dicas: None,
        etiquetas: vec![],
        partes_ocultas: vec![],
        mm_por_unidade: None,
        impressoes_das_partes: vec![],
        quarentena: em_quarentena.then(|| modelo::Quarentena {
            codigos: vec!["B01".into()],
        }),
        partes_em_quarentena: vec![],
        impressoes_das_partes_em_quarentena: vec![],
        liberado_pela_pessoa: false,
        recurso_original: None,
        arquivo_original: None,
        laudo: None,
    }
}

fn exportar_texto(p: &Projeto) -> (Vec<u8>, usize, Vec<String>) {
    let perfil = perfis_de_fabrica().remove(0);
    let saida = exportar(p, &perfil, INSTANTE).expect("exportação IFC");
    (
        saida.arquivos[NOME_DO_IFC].clone(),
        saida.contagens.malhas_omitidas,
        saida.avisos.iter().map(|a| a.mensagem.clone()).collect(),
    )
}

#[test]
fn so_a_referencia_nao_conta_e_nao_gera_aviso() {
    let mut p = Projeto::novo("Só a referência");
    p = com_referencia(&p, false);
    let (_, contagem, avisos) = exportar_texto(&p);
    assert_eq!(contagem, 0, "a referência não é decoração do projeto");
    assert!(
        !avisos.iter().any(|m| m.contains("decoração importada")),
        "sem aviso de malha omitida: {avisos:?}"
    );
}

#[test]
fn referencia_nao_muda_o_ifc_e_a_decoracao_comum_continua_contada() {
    let base = projeto_com_decoracao_comum();
    let com_ref = com_referencia(&base, false);
    let (ifc_base, contagem_base, avisos_base) = exportar_texto(&base);
    let (ifc_ref, contagem_ref, avisos_ref) = exportar_texto(&com_ref);

    assert_eq!(contagem_base, 1, "a decoração comum conta");
    assert_eq!(contagem_ref, 1, "a referência não soma");
    assert_eq!(avisos_ref, avisos_base);
    assert!(
        avisos_ref
            .iter()
            .any(|m| m.contains("1 objeto(s) de malha")),
        "o aviso da decoração comum continua: {avisos_ref:?}"
    );
    assert_eq!(ifc_base, ifc_ref, "o IFC sai igual byte a byte");
}

#[test]
fn referencia_em_quarentena_tambem_fica_fora_do_ifc() {
    let base = projeto_com_decoracao_comum();
    let com_ref = com_referencia(&base, true);
    let (ifc_base, _, _) = exportar_texto(&base);
    let (ifc_ref, contagem_ref, _) = exportar_texto(&com_ref);
    assert_eq!(contagem_ref, 1);
    assert_eq!(ifc_base, ifc_ref);
}
