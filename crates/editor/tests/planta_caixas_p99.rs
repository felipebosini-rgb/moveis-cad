//! As caixas P99 da planta são calculadas uma vez por geração, não a cada quadro (R9 da revisão do
//! PR 136): o cálculo lê e desserializa os laudos dos blocos em quarentena.

use editor::planta::{OpcaoDeVista, QueMostrar};
use editor::{LaudoPendente, Sessao};
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Formato, Malha, Material as MaterialImportado, No};
use inspecao::{Laudo, ResumoDoLaudo, VERSAO_REGRAS_PADRAO};
use modelo::{
    Ambiente, ChaveDoLaudo, Id, ObjetoMalha, Projeto, Quarentena, Recurso, Transformacao,
};
use vista3d::ChaveCena;

const HASH: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn caixas_p99_nao_se_recalculam_a_cada_quadro_da_planta() {
    let mut s = Sessao::com_projeto(Projeto::novo("caixas P99"));
    for _ in 0..3 {
        s.planta_com(|_, _| ());
    }
    assert_eq!(
        s.caixas_p99_calculos(),
        1,
        "três quadros sem mudança = um cálculo"
    );
}

#[test]
fn caixas_p99_se_refazem_quando_a_planta_recebe_laudos_pendentes() {
    let mut s = Sessao::com_projeto(Projeto::novo("caixas P99"));
    s.planta_com(|_, _| ());
    assert_eq!(s.caixas_p99_calculos(), 1);
    // A chegada de laudos em segundo plano (cena importada e laudo pendente) muda o que as caixas leem,
    // sem subir a versão do projeto: a planta tem de perceber.
    s.receber_laudos_pendentes(Vec::new());
    s.planta_com(|_, _| ());
    assert_eq!(s.caixas_p99_calculos(), 2);
    s.planta_com(|_, _| ());
    assert_eq!(
        s.caixas_p99_calculos(),
        2,
        "sem nova chegada, não recalcula"
    );
}

/// Um bloco em quarentena (B01), sem laudo, com a cena importada: a planta o desenha com o cubo padrão.
fn sessao_com_bloco_em_quarentena() -> (Sessao, Id<ObjetoMalha>) {
    let mut p = Projeto::novo("caixas P99 na vista");
    let (rec, id) = p
        .transacao("bloco em quarentena", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                nivel: None,
                ordem: 0,
                etiquetas: vec![],
                codigo: 1,
            });
            let rec = tx.inserir(Recurso {
                hash: HASH.into(),
                extensao: "glb".into(),
                nome_original: "Abajur.glb".into(),
            });
            let id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Abajur".into(),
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
            Ok((rec, id))
        })
        .unwrap()
        .0;
    let mut s = Sessao::com_projeto(p);
    s.registrar_cena_importada(ChaveCena::nova(rec, None), cena_simples());
    (s, id)
}

/// Quantas vezes a vista gerada da planta foi refeita (ver `Planta::reconstrucoes_da_vista_gerada`).
fn reconstrucoes(s: &mut Sessao) -> u64 {
    s.planta_com(|p, _| p.reconstrucoes_da_vista_gerada())
}

/// A caixa P99 que a planta desenha para o bloco (a que a vista gerada recebe), se houver.
fn caixa_que_a_planta_desenha(s: &mut Sessao, id: Id<ObjetoMalha>) -> Option<[f64; 6]> {
    s.planta_com(|_, m| m.caixas_p99.get(&id).copied())
}

#[test]
fn chegada_da_caixa_p99_refaz_a_vista_gerada_da_planta() {
    // S6 (R9): a caixa P99 que chega (laudo pendente) refaz a vista gerada da planta, e o contorno que
    // a planta desenha é o da P99; sem chegada nova, o quadro seguinte não refaz a vista.
    let (mut s, id) = sessao_com_bloco_em_quarentena();
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
        p.mostrar(QueMostrar::Planta(cad2d::vistas::Escopo::Nivel(None)));
        p.enquadrar_tudo(m);
    });
    // Primeiro quadro: sem laudo, não há P99 e a vista gerada é feita uma vez.
    s.planta_com(|p, m| p.quadro(m));
    let primeiro = reconstrucoes(&mut s);
    assert!(primeiro >= 1, "a vista gerada foi feita");
    assert_eq!(caixa_que_a_planta_desenha(&mut s, id), None);
    s.planta_com(|p, m| p.quadro(m));
    assert_eq!(reconstrucoes(&mut s), primeiro, "sem mudança, não refaz");

    // Chega o laudo com a P99: 2000 mm de altura (Z para cima, a caixa é a da vista).
    let p99 = [-250.0, -250.0, 0.0, 250.0, 250.0, 2000.0];
    let laudo = Laudo {
        versao_das_regras: VERSAO_REGRAS_PADRAO,
        mm_por_unidade: 1.0,
        achados: vec![],
        resumo: ResumoDoLaudo {
            caixa_p99_mm: Some(p99),
            ..Default::default()
        },
    };
    s.receber_laudos_pendentes(vec![LaudoPendente {
        objeto: id,
        chave: ChaveDoLaudo {
            hash_recurso: HASH.into(),
            mm_por_unidade: 1.0,
            versao_regras: VERSAO_REGRAS_PADRAO,
        },
        laudo,
        codigos_novos: vec![],
        era_sem_laudo: true,
    }]);
    s.planta_com(|p, m| p.quadro(m));
    assert_eq!(
        reconstrucoes(&mut s),
        primeiro + 1,
        "a chegada da P99 refaz a vista gerada uma vez"
    );
    assert_eq!(caixa_que_a_planta_desenha(&mut s, id), Some(p99));
    s.planta_com(|p, m| p.quadro(m));
    assert_eq!(
        reconstrucoes(&mut s),
        primeiro + 1,
        "sem nova chegada, não refaz"
    );
}

fn identidade_4x4() -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn cena_simples() -> Cena {
    Cena {
        formato: Formato::Gltf,
        nos: vec![No {
            indice_origem: 0,
            nome: Some("Corpo".into()),
            pai: None,
            filhos: vec![],
            matriz_local: identidade_4x4(),
            matriz_global: identidade_4x4(),
            malha: Some(0),
            corpos: vec![],
            candidata: None,
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("M0".into()),
            triangulos: vec![Triangulo {
                posicoes: [[0.0, 0.0, 0.0], [300.0, 0.0, 0.0], [0.0, 300.0, 0.0]],
                material: Some(0),
                uvs: None,
                uv_para_veio: true,
            }],
            extras: None,
        }],
        materiais: vec![MaterialImportado {
            nome: Some("Base".into()),
            cor_base: [0.8, 0.8, 0.8, 1.0],
            opacidade: 1.0,
            vidro: false,
            textura_cor_base: None,
            extras: None,
        }],
        texturas: vec![],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        gerador: None,
        avisos: vec![],
        ocorrencias: vec![],
        medicao_incompleta: None,
        extras: None,
    }
}
