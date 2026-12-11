//! Testes de aceite Q6 (Quantitativos): blocos em quarentena ficam fora dos
//! quadros, CSVs e resumo dos quantitativos.

use modelo::{Ambiente, ObjetoMalha, Projeto, Quarentena, Recurso, Transformacao};
use quantitativos::{NOME_DO_RESUMO, calcular, exportar, perfis_de_fabrica};

#[test]
fn bloco_em_quarentena_nao_entra_nos_quantitativos() {
    let mut base = Projeto::novo("Projeto Base Q6");
    let amb_base = base
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 1,
            }))
        })
        .unwrap()
        .0;

    let mut com_isolado = base.clone();
    com_isolado
        .transacao("inserir bloco isolado", |tx| {
            let rec = tx.inserir(Recurso {
                hash: "deadbeef00000001".into(),
                extensao: "glb".into(),
                nome_original: "isolado.glb".into(),
            });
            tx.inserir(ObjetoMalha {
                ambiente: amb_base,
                recurso: rec,
                nome: "Bloco Isolado Quantitativos".into(),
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
                laudo: None,
            });
            Ok(())
        })
        .unwrap();

    let perfil = perfis_de_fabrica().remove(0);
    let q_base = calcular(&base, &perfil);
    let q_com = calcular(&com_isolado, &perfil);

    assert_eq!(q_base.areas, q_com.areas);
    assert_eq!(q_base.paredes, q_com.paredes);
    assert_eq!(q_base.esquadrias, q_com.esquadrias);
    assert_eq!(q_base.acabamentos, q_com.acabamentos);
    assert_eq!(q_base.reforma, q_com.reforma);
    assert_eq!(q_base.avisos, q_com.avisos);

    let exp_base = exportar(&base, &perfil).expect("exportação base");
    let exp_com = exportar(&com_isolado, &perfil).expect("exportação com isolado");
    let resumo_base = String::from_utf8(exp_base.arquivos[NOME_DO_RESUMO].clone()).unwrap();
    let resumo_com = String::from_utf8(exp_com.arquivos[NOME_DO_RESUMO].clone()).unwrap();
    assert_eq!(resumo_base, resumo_com);
    assert!(!resumo_com.contains("Bloco Isolado Quantitativos"));
}
