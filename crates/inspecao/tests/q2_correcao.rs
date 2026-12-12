//! Testes das correções automáticas seguras (Q2): cobertura por código, idempotência,
//! `muda_o_visual` e preservação da caixa envolvente (< 0,1 mm).

use std::io::Cursor;
use std::sync::Arc;

use image::{ImageFormat, ImageReader, RgbaImage};
use importador::candidatas::Triangulo;
use importador::cena::{Cena, CenaBruta, Eixo, Formato, Malha, Material, NoBruto, Textura, montar};
use importador::recursos::SemRecursos;
use importador::{Opcoes, ler_bytes};
use inspecao::sinteticos::gerar_colecao_padrao;
use inspecao::{Codigo, Correcao, RegrasDeInspecao, codigo_muda_o_visual, corrigir, inspecionar};

fn caixa_mundo_mm(cena: &Cena) -> Option<[f64; 6]> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut algum = false;
    let mm = cena.mm_por_unidade;
    for no in &cena.nos {
        let Some(m) = no.malha.and_then(|i| cena.malhas.get(i)) else {
            continue;
        };
        let mat = no.matriz_global;
        for tri in &m.triangulos {
            for p in &tri.posicoes {
                if !p.iter().all(|c| c.is_finite()) {
                    continue;
                }
                let x = (mat[0] * p[0] + mat[4] * p[1] + mat[8] * p[2] + mat[12]) * mm;
                let y = (mat[1] * p[0] + mat[5] * p[1] + mat[9] * p[2] + mat[13]) * mm;
                let z = (mat[2] * p[0] + mat[6] * p[1] + mat[10] * p[2] + mat[14]) * mm;
                if x.is_finite() && y.is_finite() && z.is_finite() {
                    min[0] = min[0].min(x);
                    min[1] = min[1].min(y);
                    min[2] = min[2].min(z);
                    max[0] = max[0].max(x);
                    max[1] = max[1].max(y);
                    max[2] = max[2].max(z);
                    algum = true;
                }
            }
        }
    }
    algum.then_some([min[0], min[1], min[2], max[0], max[1], max[2]])
}

#[test]
fn tabela_muda_o_visual_segue_decisao_do_felipe() {
    for c in [
        Codigo::B01,
        Codigo::B03,
        Codigo::B04,
        Codigo::B05,
        Codigo::B08,
        Codigo::B09,
        Codigo::B11,
    ] {
        assert!(
            codigo_muda_o_visual(c),
            "{c:?} deve marcar muda_o_visual=true"
        );
    }
    for c in [
        Codigo::B02,
        Codigo::B07,
        Codigo::B13,
        Codigo::B14,
        Codigo::B15,
    ] {
        assert!(
            !codigo_muda_o_visual(c),
            "{c:?} deve marcar muda_o_visual=false"
        );
    }
}

#[test]
fn idempotencia_e_caixa_igual_em_todos_os_sinteticos() {
    let regras = RegrasDeInspecao::padrao();
    let opcoes = Opcoes::default();
    let preservar_caixa = [
        "b02_degenerado.glb",
        "b03_duplicata_exata.glb",
        "b04_cubo_invertido.glb",
        "b05_matriz_espelho.glb",
        "b08_vidro_alfa03.glb",
        "b09_cor_fora_faixa.glb",
        "b13_lixo_interno.glb",
        "b14_luz_e_emissao.glb",
    ];
    let mut caixas_verificadas = 0usize;

    for bloco in gerar_colecao_padrao() {
        let formato = if bloco.nome_arquivo.ends_with(".glb") {
            Formato::Glb
        } else {
            Formato::Obj
        };
        let Ok(cena) = ler_bytes(formato, &bloco.bytes, &SemRecursos, &opcoes) else {
            continue;
        };
        let laudo1 = inspecionar(&cena, &regras);
        let (corrigida1, feitas1) = corrigir(&cena, &laudo1, &regras);
        let laudo2 = inspecionar(&corrigida1, &regras);

        // Nenhum achado Automatica deve sobrar após corrigir.
        let sobrou_auto: Vec<_> = laudo2
            .achados
            .iter()
            .filter(|a| a.correcao == Correcao::Automatica)
            .collect();
        assert!(
            sobrou_auto.is_empty(),
            "Bloco {} ainda teve achados automáticos após correção: {:?} (feitas: {:?})",
            bloco.nome_arquivo,
            sobrou_auto,
            feitas1
        );

        // Segunda passada de corrigir não muda nada.
        let (corrigida2, feitas2) = corrigir(&corrigida1, &laudo2, &regras);
        assert!(
            feitas2.is_empty(),
            "Bloco {} não foi idempotente: {:?}",
            bloco.nome_arquivo,
            feitas2
        );
        assert_eq!(
            corrigida1, corrigida2,
            "Cena mudou na 2a passada em {}",
            bloco.nome_arquivo
        );

        // Caixa envolvente muda < 0.1 mm para correções que preservam forma e posição.
        if preservar_caixa.contains(&bloco.nome_arquivo.as_str()) {
            caixas_verificadas += 1;
            let c1 = caixa_mundo_mm(&cena).unwrap();
            let c2 = caixa_mundo_mm(&corrigida1).unwrap();
            for i in 0..6 {
                assert!(
                    (c1[i] - c2[i]).abs() < 0.1,
                    "Caixa mudou em {} eixo {}: antes={} depois={}",
                    bloco.nome_arquivo,
                    i,
                    c1[i],
                    c2[i]
                );
            }
        }
    }
    assert_eq!(caixas_verificadas, preservar_caixa.len());
}

#[test]
fn b08_converte_para_vidro_sem_alterar_cor() {
    let bloco = gerar_colecao_padrao()
        .into_iter()
        .find(|b| b.nome_arquivo == "b08_vidro_alfa03.glb")
        .unwrap();
    let cena = ler_bytes(Formato::Glb, &bloco.bytes, &SemRecursos, &Opcoes::default()).unwrap();
    let cor_antes = cena.materiais[0].cor_base;
    let laudo = inspecionar(&cena, &RegrasDeInspecao::padrao());
    let (limpa, feitas) = corrigir(&cena, &laudo, &RegrasDeInspecao::padrao());
    assert!(limpa.materiais[0].vidro);
    assert_eq!(limpa.materiais[0].cor_base, cor_antes);
    assert!(
        feitas
            .iter()
            .any(|f| f.codigo == Codigo::B08 && f.muda_o_visual)
    );
}

#[test]
fn b11_redimensiona_textura_gigante_e_e_idempotente() {
    let mut regras = RegrasDeInspecao::padrao();
    regras.lado_max_px = 64;
    regras.lado_reduzido_px = 32;

    let img = RgbaImage::from_pixel(128, 64, image::Rgba([120, 150, 180, 255]));
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, ImageFormat::Png).unwrap();

    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos: vec![NoBruto {
            nome: Some("Quadro".into()),
            filhos: Vec::new(),
            matriz_local: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            malha: Some(0),
            extras: None,
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: None,
            triangulos: vec![Triangulo {
                posicoes: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                uvs: Some([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
                material: Some(0),
                uv_para_veio: true,
            }],
            extras: None,
        }],
        materiais: vec![Material {
            nome: Some("M".into()),
            cor_base: [1.0; 4],
            textura_cor_base: Some(0),
            opacidade: 1.0,
            vidro: false,
            extras: None,
        }],
        texturas: vec![Textura {
            nome: Some("T".into()),
            arquivo: None,
            bytes: Some(Arc::from(png.into_inner())),
        }],
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).unwrap();
    let laudo1 = inspecionar(&cena, &regras);
    let (limpa, feitas) = corrigir(&cena, &laudo1, &regras);
    assert!(
        feitas
            .iter()
            .any(|f| f.codigo == Codigo::B11 && f.muda_o_visual)
    );

    let bytes = limpa.texturas[0].bytes.as_ref().unwrap();
    let (w, h) = ImageReader::new(Cursor::new(bytes.as_ref()))
        .with_guessed_format()
        .unwrap()
        .into_dimensions()
        .unwrap();
    assert_eq!(w.max(h), 32);

    let laudo2 = inspecionar(&limpa, &regras);
    assert!(!laudo2.achados.iter().any(|a| a.codigo == Codigo::B11));
}
