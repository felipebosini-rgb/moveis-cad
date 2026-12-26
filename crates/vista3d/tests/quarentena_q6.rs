//! Testes de aceite do Q6 no `vista3d`:
//! 1. Zero triângulos de bloco em quarentena em `CenaVista`, GPU e BVH; caixa laranja
//!    tracejada presente e selecionável como `ReferenciaObjeto::Decoracao`.
//! 2. Partes em quarentena omitidas da geometria com caixa laranja pequena pela impressão.
//! 3. Vidro B08 (`Material::vidro == true`) vira vidro transparente em `vista3d`, enquanto
//!    materiais sem `vidro` ficam opacos como antes.
//! 4. Projeto com bloco NaN + bloco ×1000 em quarentena produz imagem Realista fase A igual
//!    (diferença <= 1/255) e passes para render por IA sem os blocos em quarentena.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Formato, Malha, Material as MaterialImportado, No};
use modelo::{
    Ambiente, ImpressaoDaParte, ObjetoMalha, ParteDaMalha, Projeto, Quarentena, Recurso,
    Transformacao,
};
use vista3d::exportacao::PedidoExportacao;
use vista3d::realista::indireta::bvh::{OpcoesBvh, montar as montar_bvh};
use vista3d::realista::materiais::indices_opacos_e_vidro;
use vista3d::{
    COR_CAIXA_QUARENTENA, Caixa3, CameraVista, CenaVista, ChaveCena, OpcoesRealista,
    QualidadeRealista, Raio, ReferenciaObjeto, Renderizador, acertar_caixa_de_quarentena,
    caixas_de_quarentena, linhas_de_quarentena,
};

fn identidade_4x4() -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn cena_duas_partes(vidro_na_parte_0: bool) -> Cena {
    Cena {
        formato: Formato::Gltf,
        nos: vec![
            No {
                indice_origem: 0,
                nome: Some("Vidro".into()),
                pai: None,
                filhos: vec![],
                matriz_local: identidade_4x4(),
                matriz_global: identidade_4x4(),
                malha: Some(0),
                corpos: vec![],
                candidata: None,
                extras: None,
            },
            No {
                indice_origem: 1,
                nome: Some("Corpo".into()),
                pai: None,
                filhos: vec![],
                matriz_local: identidade_4x4(),
                matriz_global: identidade_4x4(),
                malha: Some(1),
                corpos: vec![],
                candidata: None,
                extras: None,
            },
        ],
        raizes: vec![0, 1],
        malhas: vec![
            Malha {
                nome: Some("M_vidro".into()),
                triangulos: vec![Triangulo {
                    posicoes: [[0.0, 0.0, 0.0], [400.0, 0.0, 0.0], [0.0, 400.0, 0.0]],
                    material: Some(0),
                    uvs: None,
                    uv_para_veio: true,
                }],
                extras: None,
            },
            Malha {
                nome: Some("M_corpo".into()),
                triangulos: vec![Triangulo {
                    posicoes: [[500.0, 0.0, 0.0], [800.0, 0.0, 0.0], [500.0, 300.0, 0.0]],
                    material: Some(1),
                    uvs: None,
                    uv_para_veio: true,
                }],
                extras: None,
            },
        ],
        materiais: vec![
            MaterialImportado {
                nome: Some("MatVidro".into()),
                cor_base: [0.85, 0.92, 0.95, 1.0],
                opacidade: 0.25,
                vidro: vidro_na_parte_0,
                textura_cor_base: None,
                extras: None,
            },
            MaterialImportado {
                nome: Some("MatOpaco".into()),
                cor_base: [0.7, 0.5, 0.3, 1.0],
                opacidade: 1.0,
                vidro: false,
                textura_cor_base: None,
                extras: None,
            },
        ],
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

fn cena_com_nan() -> Cena {
    let mut c = cena_duas_partes(false);
    c.malhas[0].triangulos[0].posicoes[0] = [f64::NAN, f64::INFINITY, 0.0];
    c
}

fn cena_x1000() -> Cena {
    let mut c = cena_duas_partes(false);
    for m in &mut c.malhas {
        for t in &mut m.triangulos {
            for p in &mut t.posicoes {
                p[0] *= 1000.0;
                p[1] *= 1000.0;
                p[2] *= 1000.0;
            }
        }
    }
    c
}

fn projeto_minimo() -> (Projeto, modelo::Id<Ambiente>) {
    let mut p = Projeto::novo("Teste Q6");
    let amb = p
        .transacao("criar ambiente", |tx| {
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
    (p, amb)
}

#[test]
fn bloco_em_quarentena_zero_triangulos_em_cena_bvh_e_caixa_laranja_selecionavel() {
    let (mut p, amb) = projeto_minimo();
    let (rec, id_bloco) = p
        .transacao("inserir bloco em quarentena", |tx| {
            let rec = tx.inserir(Recurso {
                hash: "1111111111111111111111111111111111111111111111111111111111111111".into(),
                extensao: "glb".into(),
                nome_original: "hostil.glb".into(),
            });
            let id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Sofá Isolado".into(),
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
            Ok((rec, id))
        })
        .unwrap()
        .0;

    let mut importadas = BTreeMap::new();
    importadas.insert(
        ChaveCena::nova(rec, None),
        Arc::new(cena_duas_partes(false)),
    );
    let mut cache_tex = HashMap::new();

    let cena = CenaVista::montar_com_cache(
        &p,
        &importadas,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &mut cache_tex,
    );
    // Nenhum objeto/triângulo de decoração isolada entra na CenaVista.
    let tris_decoracao: usize = cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { .. }))
        .map(|o| o.malha.triangulos.len())
        .sum();
    assert_eq!(
        tris_decoracao, 0,
        "bloco em quarentena não pode ter triângulos na CenaVista"
    );

    // BVH da luz indireta também não recebe nenhum triângulo do bloco isolado.
    let bvh = montar_bvh(&cena, None, &OpcoesBvh::default()).expect("BVH válida");
    assert_eq!(bvh.triangulos.len(), 0);

    // Caixa laranja tracejada com P99 explícita do laudo e selecionável como Decoracao.
    let caixas = caixas_de_quarentena(&p, |id| {
        (id == id_bloco).then_some([0.0, 0.0, 0.0, 800.0, 600.0, 900.0])
    });
    assert_eq!(caixas.len(), 1);
    assert_eq!(
        caixas[0].referencia,
        ReferenciaObjeto::Decoracao { malha: id_bloco }
    );
    assert!(caixas[0].parte.is_none());
    assert_eq!(caixas[0].caixa.min, [1000.0, 2000.0, 0.0]);
    assert_eq!(caixas[0].caixa.max, [1800.0, 2600.0, 900.0]);

    let linhas = linhas_de_quarentena(&caixas);
    assert!(!linhas.is_empty());
    assert!(linhas.iter().all(|l| l.cor == COR_CAIXA_QUARENTENA));

    // Raio apontando para o centro da caixa acerta e devolve ReferenciaObjeto::Decoracao { malha }.
    let raio = Raio {
        origem: [1400.0, 2300.0, 3000.0],
        direcao: [0.0, 0.0, -1.0],
    };
    let acertou = acertar_caixa_de_quarentena(raio, &caixas);
    assert_eq!(
        acertou,
        Some(ReferenciaObjeto::Decoracao { malha: id_bloco })
    );
}

#[test]
fn partes_em_quarentena_omitidas_com_caixa_laranja_da_impressao() {
    let (mut p, amb) = projeto_minimo();
    let parte_isolada = ParteDaMalha { no: 0, corpo: None };
    let (rec, id_bloco) = p
        .transacao("inserir bloco com parte em quarentena", |tx| {
            let rec = tx.inserir(Recurso {
                hash: "2222222222222222222222222222222222222222222222222222222222222222".into(),
                extensao: "glb".into(),
                nome_original: "parcial.glb".into(),
            });
            let id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Aparador Parcial".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![parte_isolada],
                impressoes_das_partes_em_quarentena: vec![ImpressaoDaParte {
                    parte: parte_isolada,
                    triangulos: 1,
                    caixa: Some([0, 0, 0, 4000, 4000, 100]),
                }],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok((rec, id))
        })
        .unwrap()
        .0;

    let mut importadas = BTreeMap::new();
    importadas.insert(
        ChaveCena::nova(rec, None),
        Arc::new(cena_duas_partes(false)),
    );
    let mut cache_tex = HashMap::new();

    let cena = CenaVista::montar_com_cache(
        &p,
        &importadas,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &mut cache_tex,
    );
    // Apenas a parte saudável (1 triângulo em x=500..800) entra; a parte isolada fica de fora.
    let tris_decoracao: usize = cena
        .objetos
        .iter()
        .filter(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: id_bloco })
        .map(|o| o.malha.triangulos.len())
        .sum();
    assert_eq!(tris_decoracao, 1);

    // Caixa laranja pequena pela impressão (0..400 mm em X/Y, 0..10 mm em Z).
    let caixas = caixas_de_quarentena(&p, |_| None);
    assert_eq!(caixas.len(), 1);
    assert_eq!(caixas[0].parte, Some(parte_isolada));
    assert_eq!(
        caixas[0].caixa,
        Caixa3 {
            min: [0.0, 0.0, 0.0],
            max: [400.0, 400.0, 10.0],
        }
    );
}

#[test]
fn vidro_b08_vira_vidro_transparente_e_sem_vidro_fica_igual() {
    let (mut p, amb) = projeto_minimo();
    let (rec_vidro, id_vidro) = p
        .transacao("inserir bloco com vidro B08", |tx| {
            let rec = tx.inserir(Recurso {
                hash: "3333333333333333333333333333333333333333333333333333333333333333".into(),
                extensao: "glb".into(),
                nome_original: "mesa_vidro.glb".into(),
            });
            let id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Mesa de Vidro".into(),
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
            Ok((rec, id))
        })
        .unwrap()
        .0;

    let mut importadas = BTreeMap::new();
    importadas.insert(
        ChaveCena::nova(rec_vidro, None),
        Arc::new(cena_duas_partes(true)),
    );
    let mut cache_tex = HashMap::new();

    let cena = CenaVista::montar_com_cache(
        &p,
        &importadas,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &mut cache_tex,
    );
    let total_tris: usize = cena
        .objetos
        .iter()
        .filter(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: id_vidro })
        .map(|o| o.malha.triangulos.len())
        .sum();
    assert_eq!(total_tris, 2, "deve conter o triângulo de vidro e o opaco");

    assert!(
        cena.aparencias.iter().any(|a| a.transparencia >= 0.70),
        "material com vidro: true deve gerar aparência transparente em vista3d"
    );
    assert!(
        cena.aparencias.iter().any(|a| a.transparencia == 0.0),
        "material sem vidro deve permanecer opaco"
    );

    // O pipeline do Realista separa o triângulo de vidro do triângulo opaco.
    let (opacos, vidros) = indices_opacos_e_vidro(&cena);
    assert!(
        !opacos.is_empty(),
        "material sem vidro deve ficar na lista de opacos"
    );
    assert!(
        !vidros.is_empty(),
        "vidro B08 deve entrar no passe de vidro do Realista"
    );
}

/// Com `AXIORDOS_EXIGIR_GPU=1` (CI com GPU) a falta de adaptador é falha, não aviso.
fn exigir_gpu() -> bool {
    exigir_gpu_pelo_valor(std::env::var("AXIORDOS_EXIGIR_GPU").ok().as_deref())
}

fn exigir_gpu_pelo_valor(valor: Option<&str>) -> bool {
    valor.is_some_and(|v| !v.is_empty() && v != "0")
}

#[test]
fn exigir_gpu_so_vale_com_valor_diferente_de_vazio_e_zero() {
    assert!(!exigir_gpu_pelo_valor(None));
    assert!(!exigir_gpu_pelo_valor(Some("")));
    assert!(!exigir_gpu_pelo_valor(Some("0")));
    assert!(exigir_gpu_pelo_valor(Some("1")));
}

#[test]
fn realista_fase_a_e_passes_ia_iguais_com_bloco_nan_e_x1000_em_quarentena() {
    let instancia = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Some(adaptador) =
        pollster::block_on(instancia.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()
    else {
        assert!(
            !exigir_gpu(),
            "sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um"
        );
        eprintln!(
            "aviso: nenhum adaptador Vulkan/lavapipe disponível neste ambiente; pulando GPU."
        );
        return;
    };
    let (device, queue) = pollster::block_on(adaptador.request_device(&wgpu::DeviceDescriptor {
        label: Some("teste-q6"),
        required_features: wgpu::Features::empty(),
        required_limits: adaptador.limits(),
        ..Default::default()
    }))
    .expect("abrir device GPU");

    let (mut base, amb_id) = projeto_minimo();
    let rec_bom = base
        .transacao("bloco saudável de referência", |tx| {
            let rec = tx.inserir(Recurso {
                hash: "0000000000000000000000000000000000000000000000000000000000000001".into(),
                extensao: "glb".into(),
                nome_original: "referencia.glb".into(),
            });
            tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb_id,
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
            Ok(rec)
        })
        .unwrap()
        .0;

    let mut com_quarentena = base.clone();
    let (rec_nan, rec_x1000, id_nan, id_x1000) = com_quarentena
        .transacao("inserir blocos NaN e x1000 em quarentena", |tx| {
            let r1 = tx.inserir(Recurso {
                hash: "4444444444444444444444444444444444444444444444444444444444444444".into(),
                extensao: "glb".into(),
                nome_original: "nan.glb".into(),
            });
            let r2 = tx.inserir(Recurso {
                hash: "5555555555555555555555555555555555555555555555555555555555555555".into(),
                extensao: "glb".into(),
                nome_original: "x1000.glb".into(),
            });
            let id1 = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb_id,
                recurso: r1,
                nome: "Bloco NaN".into(),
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
            let id2 = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb_id,
                recurso: r2,
                nome: "Bloco x1000".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: Some(Quarentena {
                    codigos: vec!["B02".into()],
                }),
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok((r1, r2, id1, id2))
        })
        .unwrap()
        .0;

    let mut importadas_base = BTreeMap::new();
    importadas_base.insert(
        ChaveCena::nova(rec_bom, None),
        Arc::new(cena_duas_partes(false)),
    );

    let mut importadas_quar = importadas_base.clone();
    importadas_quar.insert(ChaveCena::nova(rec_nan, None), Arc::new(cena_com_nan()));
    importadas_quar.insert(ChaveCena::nova(rec_x1000, None), Arc::new(cena_x1000()));

    let mut cache_base = HashMap::new();
    let cena_base = Arc::new(CenaVista::montar_com_cache(
        &base,
        &importadas_base,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &mut cache_base,
    ));
    let mut cache_quar = HashMap::new();
    let cena_quar = Arc::new(CenaVista::montar_com_cache(
        &com_quarentena,
        &importadas_quar,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &mut cache_quar,
    ));

    // Nenhum dos blocos em quarentena entra na CenaVista.
    assert!(!cena_quar.objetos.iter().any(|o| matches!(
        o.referencia,
        ReferenciaObjeto::Decoracao { malha } if malha == id_nan || malha == id_x1000
    )));

    let cam = CameraVista {
        alvo: [400.0, 200.0, 0.0],
        olho: [400.0, -1400.0, 900.0],
        ..CameraVista::default()
    };
    let opcoes = OpcoesRealista {
        qualidade: QualidadeRealista {
            fxaa: false,
            lado_textura: 128,
            ..QualidadeRealista::navegacao()
        },
        ..OpcoesRealista::default()
    };

    let mut rend = Renderizador::novo(&device, &queue);
    let pedido = PedidoExportacao::nova(128, 96, &opcoes).com_passes();

    rend.definir_cena(Arc::clone(&cena_base), cam.alvo);
    let img_base = rend
        .exportar_imagem(&cam, &pedido, None)
        .expect("render base");

    rend.definir_cena(Arc::clone(&cena_quar), cam.alvo);
    let img_quar = rend
        .exportar_imagem(&cam, &pedido, None)
        .expect("render com quarentena");

    assert_eq!(img_base.cor.len(), img_quar.cor.len());
    let diff_max = img_base
        .cor
        .iter()
        .zip(img_quar.cor.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        diff_max <= 1,
        "imagem Realista fase A diferiu em {diff_max}/255 com blocos NaN + x1000 em quarentena"
    );

    // Passes do render por IA também idênticos.
    let p_base = img_base.passes.as_ref().expect("passes base");
    let p_quar = img_quar.passes.as_ref().expect("passes com quarentena");
    assert_eq!(p_base.ids, p_quar.ids);
    assert_eq!(p_base.mascara, p_quar.mascara);
}
