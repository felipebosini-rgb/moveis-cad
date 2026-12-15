//! Testes de aceite do Q8d no pacote `editor`: deduplicação de blocos idênticos de arquivos
//! diferentes na importação e funções utilitárias prontas para a Faxina (Q8b).

use editor::{
    ComoEntra, Sessao, buscar_recurso_por_impressao_de_geometria, deduplicar_recurso_por_geometria,
};
use importador::Opcoes;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, CenaBruta, Eixo, Formato, Malha, Material, NoBruto, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::{RecursosEmMemoria, SemRecursos};
use serde_json::json;
use vista3d::{ChaveCena, VersaoDoRecurso};

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0, //
];

fn triangulos_caixa(
    x0: f64,
    y0: f64,
    z0: f64,
    x1: f64,
    y1: f64,
    z1: f64,
    material: Option<usize>,
) -> Vec<Triangulo> {
    let v = [
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
    ];
    let faces = [
        [0, 3, 2],
        [0, 2, 1],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    faces
        .into_iter()
        .map(|[a, b, c]| Triangulo {
            posicoes: [v[a], v[b], v[c]],
            uvs: None,
            material,
            uv_para_veio: true,
        })
        .collect()
}

fn cena_cadeira_mm(deslocamento_vertice_mm: f64) -> Cena {
    let mut pernas = Vec::new();
    pernas.extend(triangulos_caixa(0.0, 0.0, 0.0, 40.0, 450.0, 40.0, Some(0)));
    pernas.extend(triangulos_caixa(
        410.0,
        0.0,
        0.0,
        450.0,
        450.0,
        40.0,
        Some(0),
    ));
    pernas.extend(triangulos_caixa(
        0.0,
        0.0,
        410.0,
        40.0,
        450.0,
        450.0,
        Some(0),
    ));
    pernas.extend(triangulos_caixa(
        410.0,
        0.0,
        410.0,
        450.0,
        450.0,
        450.0,
        Some(0),
    ));
    let assento = triangulos_caixa(0.0, 450.0, 0.0, 450.0, 480.0, 450.0, Some(1));
    let mut encosto = triangulos_caixa(0.0, 480.0, 0.0, 450.0, 900.0, 30.0, Some(1));
    if deslocamento_vertice_mm != 0.0 {
        for tri in &mut encosto {
            for p in &mut tri.posicoes {
                if (p[0] - 450.0).abs() < 1e-6
                    && (p[1] - 900.0).abs() < 1e-6
                    && (p[2] - 30.0).abs() < 1e-6
                {
                    p[0] += deslocamento_vertice_mm;
                }
            }
        }
    }

    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos: vec![
            NoBruto {
                nome: Some("Pernas".into()),
                filhos: vec![],
                matriz_local: IDENTIDADE,
                malha: Some(0),
                extras: Some(json!({ "etiqueta": "glb-pernas" })),
            },
            NoBruto {
                nome: Some("Assento".into()),
                filhos: vec![],
                matriz_local: IDENTIDADE,
                malha: Some(1),
                extras: None,
            },
            NoBruto {
                nome: Some("Encosto".into()),
                filhos: vec![],
                matriz_local: IDENTIDADE,
                malha: Some(2),
                extras: None,
            },
        ],
        raizes: vec![0, 1, 2],
        malhas: vec![
            Malha {
                nome: Some("MalhaPernas".into()),
                triangulos: pernas,
                extras: None,
            },
            Malha {
                nome: Some("MalhaAssento".into()),
                triangulos: assento,
                extras: None,
            },
            Malha {
                nome: Some("MalhaEncosto".into()),
                triangulos: encosto,
                extras: None,
            },
        ],
        materiais: vec![
            Material {
                nome: Some("Madeira".into()),
                cor_base: [0.35, 0.22, 0.12, 1.0],
                textura_cor_base: None,
                opacidade: 1.0,
                vidro: false,
                extras: None,
            },
            Material {
                nome: Some("Estofado".into()),
                cor_base: [0.82, 0.78, 0.70, 1.0],
                textura_cor_base: None,
                opacidade: 1.0,
                vidro: false,
                extras: None,
            },
        ],
        texturas: vec![],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: vec![],
        ocorrencias: vec![],
        gerador: Some("TesteEditor".into()),
        extras: None,
    };

    montar(bruta, &Opcoes::default()).expect("montar cadeira")
}

fn exportar_obj_e_mtl(cena: &Cena, ruido_mm: f64, fator_escala: f64) -> (Vec<u8>, Vec<u8>) {
    let mut mtl = String::from("# MTL alternativo\n");
    for (i, mat) in cena.materiais.iter().enumerate() {
        mtl.push_str(&format!(
            "newmtl material_obj_{i}\nKd {:.6} {:.6} {:.6}\nd {:.6}\n",
            mat.cor_base[0], mat.cor_base[1], mat.cor_base[2], mat.opacidade
        ));
    }

    let mut obj = String::from("# OBJ exportado por outro programa\nmtllib cadeira.mtl\n");
    let mut prox = 1usize;
    for (ordem, no) in cena.nos.iter().rev().enumerate() {
        let Some(m) = no.malha else { continue };
        obj.push_str(&format!("o grupo_{ordem}\n"));
        for (ti, tri) in cena.malhas[m].triangulos.iter().rev().enumerate() {
            if let Some(mat_idx) = tri.material {
                obj.push_str(&format!("usemtl material_obj_{mat_idx}\n"));
            }
            let shift = ti % 3;
            for k in 0..3 {
                let p = tri.posicoes[(k + shift) % 3];
                obj.push_str(&format!(
                    "v {:.6} {:.6} {:.6}\n",
                    (p[0] + ruido_mm) * fator_escala,
                    (p[1] - ruido_mm) * fator_escala,
                    (p[2] + ruido_mm) * fator_escala
                ));
            }
            obj.push_str(&format!("f {} {} {}\n", prox, prox + 1, prox + 2));
            prox += 3;
        }
    }

    (obj.into_bytes(), mtl.into_bytes())
}

#[test]
fn mesma_cadeira_em_glb_e_obj_vira_um_unico_recurso_compartilhado() {
    let cadeira = cena_cadeira_mm(0.0);
    let glb_bytes = escrever_glb(&cadeira).expect("escrever GLB");
    let (obj_bytes, mtl_bytes) = exportar_obj_e_mtl(&cadeira, 0.0, 1.0);
    assert_ne!(glb_bytes, obj_bytes);

    let mut sessao = Sessao::nova();

    // 1. Importa o GLB.
    let id_glb = sessao
        .importar_decoracao(&glb_bytes, "cadeira_a.glb", &SemRecursos)
        .expect("importar GLB");
    assert_eq!(sessao.projeto().recursos().len(), 1);
    assert_eq!(sessao.arquivos_dos_recursos().len(), 1);

    // 2. Importa o OBJ com a mesma geometria (bytes, nomes e ordem diferentes).
    let recursos_obj = RecursosEmMemoria::novo().com("cadeira.mtl", mtl_bytes);
    let id_obj = sessao
        .importar_decoracao(&obj_bytes, "cadeira_b.obj", &recursos_obj)
        .expect("importar OBJ");

    // Deve haver 2 ObjetoMalha apontando para 1 único Recurso, sem gravar recurso duplicado.
    assert_eq!(sessao.projeto().malhas().len(), 2);
    assert_eq!(sessao.projeto().recursos().len(), 1);
    assert_eq!(sessao.arquivos_dos_recursos().len(), 1);

    let m_glb = sessao.projeto().obter(id_glb).unwrap();
    let m_obj = sessao.projeto().obter(id_obj).unwrap();
    assert_eq!(m_glb.recurso, m_obj.recurso);
    assert_eq!(m_glb.mm_por_unidade, m_obj.mm_por_unidade);

    // Desfazer a segunda importação remove só o segundo objeto e mantém o recurso compartilhado.
    assert!(sessao.desfazer().is_some());
    assert_eq!(sessao.projeto().malhas().len(), 1);
    assert_eq!(sessao.projeto().recursos().len(), 1);
    assert!(sessao.projeto().obter(id_glb).is_some());
    assert!(sessao.projeto().obter(id_obj).is_none());
}

#[test]
fn obj_em_metros_seguido_de_glb_reutiliza_recurso_e_preserva_unidade() {
    let cadeira = cena_cadeira_mm(0.0);
    let glb_bytes = escrever_glb(&cadeira).expect("escrever GLB");
    // OBJ exportado em metros (1 unidade = 1000 mm).
    let (obj_bytes, mtl_bytes) = exportar_obj_e_mtl(&cadeira, 0.0, 0.001);

    let mut sessao = Sessao::nova();

    let recursos_obj = RecursosEmMemoria::novo().com("cadeira.mtl", mtl_bytes);
    let mut imp_obj = sessao
        .preparar_importacao(&obj_bytes, "cadeira_metros.obj", &recursos_obj)
        .expect("preparar OBJ");
    imp_obj
        .definir_unidade(1000.0)
        .expect("definir unidade em metros");
    let res_obj = sessao
        .confirmar_importacao(&imp_obj, ComoEntra::Decoracao)
        .expect("confirmar OBJ");
    let id_obj = res_obj.decoracao.unwrap();

    // Agora importa o GLB equivalente.
    let id_glb = sessao
        .importar_decoracao(&glb_bytes, "cadeira.glb", &SemRecursos)
        .expect("importar GLB");

    assert_eq!(sessao.projeto().recursos().len(), 1);
    let m_obj = sessao.projeto().obter(id_obj).unwrap();
    let m_glb = sessao.projeto().obter(id_glb).unwrap();
    assert_eq!(m_obj.recurso, m_glb.recurso);
    // Com Q3, a versão limpa gravada no projeto é sempre `.glb` (unidade em metros já declarada
    // no formato), logo `m_obj.mm_por_unidade` é `None`; o segundo objeto herda exatamente a
    // mesma sobrescrita de unidade do recurso existente para preservar a escala na reabertura.
    assert_eq!(m_glb.mm_por_unidade, m_obj.mm_por_unidade);
}

#[test]
fn duas_cadeiras_diferindo_por_0_1_mm_viram_dois_recursos_distintos() {
    let cadeira_a = cena_cadeira_mm(0.0);
    let cadeira_b = cena_cadeira_mm(0.1);
    let glb_a = escrever_glb(&cadeira_a).expect("escrever GLB A");
    let glb_b = escrever_glb(&cadeira_b).expect("escrever GLB B");

    let mut sessao = Sessao::nova();
    let id_a = sessao
        .importar_decoracao(&glb_a, "cadeira_a.glb", &SemRecursos)
        .expect("importar A");
    let id_b = sessao
        .importar_decoracao(&glb_b, "cadeira_b.glb", &SemRecursos)
        .expect("importar B");

    assert_eq!(sessao.projeto().malhas().len(), 2);
    assert_eq!(sessao.projeto().recursos().len(), 2);
    assert_eq!(sessao.arquivos_dos_recursos().len(), 2);

    let m_a = sessao.projeto().obter(id_a).unwrap();
    let m_b = sessao.projeto().obter(id_b).unwrap();
    assert_ne!(m_a.recurso, m_b.recurso);
}

#[test]
fn ruido_de_0_001_mm_deduplica_para_um_recurso_e_utilitarias_ignoram_original() {
    let cadeira = cena_cadeira_mm(0.0);
    let glb_bytes = escrever_glb(&cadeira).expect("escrever GLB");
    let (obj_ruido, mtl_bytes) = exportar_obj_e_mtl(&cadeira, 0.001, 1.0);

    let mut sessao = Sessao::nova();
    let id_glb = sessao
        .importar_decoracao(&glb_bytes, "cadeira.glb", &SemRecursos)
        .expect("importar GLB");
    let recurso_glb = sessao.projeto().obter(id_glb).unwrap().recurso;

    let recursos_obj = RecursosEmMemoria::novo().com("cadeira.mtl", mtl_bytes);
    let id_obj = sessao
        .importar_decoracao(&obj_ruido, "cadeira_ruido.obj", &recursos_obj)
        .expect("importar OBJ com ruído");

    assert_eq!(sessao.projeto().recursos().len(), 1);
    assert_eq!(sessao.projeto().obter(id_obj).unwrap().recurso, recurso_glb);

    // Funções utilitárias públicas (para Q8b): encontram pela impressão e pela cena.
    let impressao = inspecao::impressao_de_geometria(&cadeira);
    assert_eq!(
        buscar_recurso_por_impressao_de_geometria(
            sessao.projeto(),
            sessao.cenas_importadas(),
            &impressao
        ),
        Some((recurso_glb, None))
    );
    assert_eq!(
        deduplicar_recurso_por_geometria(sessao.projeto(), sessao.cenas_importadas(), &cadeira),
        Some((recurso_glb, None))
    );
    assert_eq!(
        sessao.buscar_recurso_por_impressao_de_geometria(&impressao),
        Some((recurso_glb, None))
    );
    assert_eq!(
        sessao.deduplicar_recurso_por_geometria(&cadeira),
        Some((recurso_glb, None))
    );

    // Após desfazer todas as importações, o recurso não está mais no projeto e não é devolvido.
    assert!(sessao.desfazer().is_some());
    assert!(sessao.desfazer().is_some());
    assert_eq!(sessao.projeto().recursos().len(), 0);
    assert_eq!(sessao.deduplicar_recurso_por_geometria(&cadeira), None);

    // Uma cena registrada apenas como `VersaoDoRecurso::Original` nunca é usada na deduplicação.
    let mut sessao2 = Sessao::nova();
    let id_outra = sessao2
        .importar_decoracao(
            &escrever_glb(&cena_cadeira_mm(5.0)).expect("outra"),
            "outra.glb",
            &SemRecursos,
        )
        .expect("importar outra");
    let rec_outra = sessao2.projeto().obter(id_outra).unwrap().recurso;
    sessao2.registrar_cena_importada(
        ChaveCena::com_versao(rec_outra, None, VersaoDoRecurso::Original),
        cadeira.clone(),
    );
    assert_eq!(sessao2.deduplicar_recurso_por_geometria(&cadeira), None);
}

/// N9b: a impressão de geometria de cada malha é calculada uma vez, e não a cada consulta. Depois
/// das importações, consultar a busca por geometria de novo não cresce o cache: ele já tem a
/// impressão de cada malha limpa.
#[test]
fn impressao_de_geometria_e_guardada_por_malha_e_nao_recalculada() {
    let glb_a = escrever_glb(&cena_cadeira_mm(0.0)).expect("escrever GLB A");
    let glb_b = escrever_glb(&cena_cadeira_mm(0.1)).expect("escrever GLB B");

    let mut sessao = Sessao::nova();
    sessao
        .importar_decoracao(&glb_a, "cadeira_a.glb", &SemRecursos)
        .expect("importar A");
    sessao
        .importar_decoracao(&glb_b, "cadeira_b.glb", &SemRecursos)
        .expect("importar B");

    // Uma impressão que não existe no projeto: a busca percorre todas as malhas limpas.
    let nenhuma = "0".repeat(64);
    assert!(
        sessao
            .buscar_recurso_por_impressao_de_geometria(&nenhuma)
            .is_none()
    );
    let guardadas = sessao.impressoes_de_geometria_em_cache();
    assert_eq!(guardadas, 2, "uma impressão por malha limpa");
    let calculos = sessao.impressoes_de_geometria_calculadas();
    assert_eq!(calculos, 2, "a primeira busca calcula uma por malha");

    for _ in 0..3 {
        assert!(
            sessao
                .buscar_recurso_por_impressao_de_geometria(&nenhuma)
                .is_none()
        );
    }
    assert_eq!(
        sessao.impressoes_de_geometria_em_cache(),
        guardadas,
        "a consulta repetida duplicou impressões"
    );
    assert_eq!(
        sessao.impressoes_de_geometria_calculadas(),
        calculos,
        "a consulta repetida recalculou impressões já guardadas"
    );
}

/// Aquecer o cache de impressões (feito na abertura, em segundo plano) calcula cada malha limpa uma
/// vez; a busca depois não calcula nenhuma de novo.
#[test]
fn aquecer_o_cache_de_impressoes_calcula_cada_malha_uma_vez() {
    let glb_a = escrever_glb(&cena_cadeira_mm(0.0)).expect("escrever GLB A");
    let glb_b = escrever_glb(&cena_cadeira_mm(0.1)).expect("escrever GLB B");
    let mut sessao = Sessao::nova();
    sessao
        .importar_decoracao(&glb_a, "cadeira_a.glb", &SemRecursos)
        .expect("importar A");
    sessao
        .importar_decoracao(&glb_b, "cadeira_b.glb", &SemRecursos)
        .expect("importar B");
    // A importação de B já calculou a de A (a busca por geometria); aquecer completa as duas.
    sessao.aquecer_impressoes_de_geometria();
    assert_eq!(
        sessao.impressoes_de_geometria_calculadas(),
        2,
        "uma por malha"
    );

    let nenhuma = "0".repeat(64);
    for _ in 0..3 {
        assert!(
            sessao
                .buscar_recurso_por_impressao_de_geometria(&nenhuma)
                .is_none()
        );
    }
    assert_eq!(
        sessao.impressoes_de_geometria_calculadas(),
        2,
        "a busca recalculou impressões já guardadas"
    );
}

/// A impressão de uma importação é calculada uma vez e guardada: pedir de novo devolve o mesmo
/// texto (o mesmo espaço de memória), e ele é o da cena da importação.
#[test]
fn a_impressao_da_importacao_e_guardada_e_bate_com_a_da_cena() {
    let glb = escrever_glb(&cena_cadeira_mm(0.0)).expect("escrever GLB");
    let mut sessao = Sessao::nova();
    let importacao = sessao
        .preparar_importacao(&glb, "cadeira.glb", &SemRecursos)
        .expect("preparar");

    let primeira = importacao.impressao_de_geometria();
    let segunda = importacao.impressao_de_geometria();
    assert!(
        std::ptr::eq(primeira.as_ptr(), segunda.as_ptr()),
        "a impressão foi recalculada"
    );
    assert_eq!(
        primeira,
        inspecao::impressao_de_geometria(importacao.cena())
    );
}
