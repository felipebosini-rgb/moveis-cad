//! Testes de aceite do Q6 em `cad2d`: contorno tracejado laranja na planta 2D para blocos
//! inteiros e partes em quarentena.

use std::collections::BTreeMap;

use cad2d::vistas::{Escopo, ParametrosVista, camadas, gerar_planta, gerar_planta_com_caixas_p99};
use modelo::{
    Ambiente, Forma2D, Id, ImpressaoDaParte, ObjetoMalha, ParteDaMalha, Projeto, Quarentena,
    Recurso, Transformacao,
};

fn projeto_com_blocos() -> (
    Projeto,
    Id<Ambiente>,
    Id<ObjetoMalha>,
    Id<ObjetoMalha>,
    Id<ObjetoMalha>,
) {
    let mut p = Projeto::novo("Planta Q6");
    let (amb, id_isolado, id_parcial, id_ativo) = p
        .transacao("criar ambiente e blocos", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                nivel: None,
                ordem: 0,
                etiquetas: vec![],
                codigo: 1,
            });
            let rec = tx.inserir(Recurso {
                hash: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                extensao: "glb".into(),
                nome_original: "bloco.glb".into(),
            });
            let id_isolado = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco Isolado".into(),
                posicao: Transformacao::translacao(1000.0, 2000.0, 0.0),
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
            let parte = ParteDaMalha { no: 0, corpo: None };
            let id_parcial = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco Parcial".into(),
                posicao: Transformacao::translacao(3000.0, 500.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![parte],
                impressoes_das_partes_em_quarentena: vec![ImpressaoDaParte {
                    parte,
                    triangulos: 4,
                    // 0..200 mm x 0..100 mm x 0..100 mm (em décimos de mm)
                    caixa: Some([0, 0, 0, 2000, 1000, 1000]),
                }],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            let id_ativo = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Bloco Saudável".into(),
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
            Ok((amb, id_isolado, id_parcial, id_ativo))
        })
        .unwrap()
        .0;
    (p, amb, id_isolado, id_parcial, id_ativo)
}

#[test]
fn planta_desenha_contorno_tracejado_laranja_para_bloco_e_parte_em_quarentena() {
    let (p, amb, id_isolado, _id_parcial, _id_ativo) = projeto_com_blocos();
    let params = ParametrosVista::default();

    // Com P99 informada para o bloco isolado: 600 × 400 mm em torno de (1000, 2000).
    let mut p99 = BTreeMap::new();
    p99.insert(id_isolado, [-300.0, -200.0, 0.0, 300.0, 200.0, 500.0]);
    let vista = gerar_planta_com_caixas_p99(&p, Escopo::Ambiente(amb), &params, &p99);

    // Camada AX-QUARENTENA é laranja (ACI 30) e tracejada ("DASHED").
    let camada_q = vista
        .documento
        .camadas
        .iter()
        .find(|c| c.nome == camadas::QUARENTENA)
        .expect("camada AX-QUARENTENA presente");
    assert_eq!(camada_q.cor, 30, "cor ACI 30 = laranja");
    assert_eq!(camada_q.tipo_linha, "DASHED");

    // Exatamente 2 contornos em AX-QUARENTENA (1 do bloco inteiro, 1 da parte; bloco ativo fica fora).
    let entidades_q: Vec<_> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUARENTENA)
        .collect();
    assert_eq!(entidades_q.len(), 2);
    for e in &entidades_q {
        match &e.forma {
            Forma2D::Polilinha(pl) => {
                assert!(
                    pl.fechada,
                    "contorno de quarentena deve ser polilinha fechada"
                );
                assert_eq!(pl.vertices.len(), 4);
            }
            outro => panic!("esperava Polilinha, obteve {outro:?}"),
        }
    }

    // Sem P99 informada, `gerar_planta` usa o cubo padrão de 300 mm de lado.
    let vista_padrao = gerar_planta(&p, Escopo::Ambiente(amb), &params);
    let entidades_padrao: Vec<_> = vista_padrao
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUARENTENA)
        .collect();
    assert_eq!(entidades_padrao.len(), 2);
}
