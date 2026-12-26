//! Testes de aceite Q6 (IFC): blocos em quarentena ficam fora da exportação IFC
//! e não entram na contagem de malhas omitidas como decoração ativa.

use ifc::{NOME_DO_IFC, exportar, perfis_de_fabrica};
use modelo::{Ambiente, ObjetoMalha, Projeto, Quarentena, Recurso, Transformacao};

#[test]
fn bloco_em_quarentena_fica_fora_do_ifc_e_da_contagem_de_malhas_ativas() {
    let mut p = Projeto::novo("Projeto IFC Q6");
    p.transacao("inserir bloco isolado", |tx| {
        let amb = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        let rec = tx.inserir(Recurso {
            hash: "0123456789abcdef".into(),
            extensao: "glb".into(),
            nome_original: "isolado.glb".into(),
        });
        tx.inserir(ObjetoMalha {
            credito: None,
            parametrico: None,
            ambiente: amb,
            recurso: rec,
            nome: "Bloco Isolado IFC".into(),
            posicao: Transformacao::identidade(),
            dicas: None,
            etiquetas: vec![],
            partes_ocultas: vec![],
            mm_por_unidade: None,
            impressoes_das_partes: vec![],
            quarentena: Some(Quarentena {
                codigos: vec!["B01".into()],
            }),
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

    let perfil = perfis_de_fabrica().remove(0);
    let saida = exportar(&p, &perfil, 1_700_000_000).expect("exportação IFC");
    let texto = String::from_utf8(saida.arquivos[NOME_DO_IFC].clone()).expect("IFC UTF-8");
    assert!(
        !saida.avisos.iter().any(|a| a.mensagem.contains("malha")),
        "bloco em quarentena não deve entrar como malha ativa omitida no IFC: {:?}",
        saida.avisos
    );
    assert!(
        !texto.contains("Bloco Isolado IFC"),
        "bloco em quarentena não deve aparecer no texto IFC"
    );
}
