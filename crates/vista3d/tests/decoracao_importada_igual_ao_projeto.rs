//! A montagem de material da miniatura (`cena_vista_de_importada`) e a da decoração do projeto
//! (`CenaVista::montar`) são cópias com a mesma regra. Este teste compara as duas no mesmo caso (um material
//! com cor e textura), para as duas não divergirem sem aviso.

use std::sync::Arc;

use image::ImageEncoder;

use importador::Formato;
use importador::candidatas::Triangulo;
use importador::cena::{Eixo, Malha, Material, No, Textura};
use modelo::{Ambiente, ObjetoMalha, Projeto, Recurso, Transformacao};
use vista3d::cena::cena_vista_de_importada;
use vista3d::{Aparencia, CenaVista, CenasImportadas, ChaveCena, ReferenciaObjeto};

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Uma PNG 4 x 4 opaca (a textura de cor do material).
fn textura_png() -> Vec<u8> {
    let imagem = image::RgbaImage::from_fn(4, 4, |x, y| {
        image::Rgba([(x * 60) as u8, (y * 60) as u8, 90, 255])
    });
    let mut saida = Vec::new();
    image::codecs::png::PngEncoder::new(&mut saida)
        .write_image(imagem.as_raw(), 4, 4, image::ExtendedColorType::Rgba8)
        .expect("PNG de teste");
    saida
}

/// Um triângulo no material 0 (com textura e cor), em metros (mm_por_unidade = 1000).
fn cena_importada() -> importador::Cena {
    let t = |p: [[f64; 3]; 3]| Triangulo {
        posicoes: p,
        uvs: Some([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
        uv_para_veio: true,
        material: Some(0),
    };
    importador::Cena {
        formato: Formato::Glb,
        nos: vec![No {
            indice_origem: 0,
            nome: Some("objeto".into()),
            pai: None,
            filhos: Vec::new(),
            matriz_local: IDENTIDADE,
            matriz_global: IDENTIDADE,
            malha: Some(0),
            extras: None,
            candidata: None,
            corpos: Vec::new(),
        }],
        raizes: vec![0],
        malhas: vec![Malha {
            nome: Some("malha".into()),
            triangulos: vec![t([[0.0, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.2, 0.0]])],
            extras: None,
        }],
        materiais: vec![Material {
            nome: Some("Madeira".into()),
            cor_base: [0.8, 0.4, 0.2, 1.0],
            textura_cor_base: Some(0),
            opacidade: 1.0,
            vidro: false,
            extras: None,
        }],
        texturas: vec![Textura {
            nome: Some("cor".into()),
            arquivo: None,
            bytes: Some(Arc::from(textura_png())),
        }],
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: Some("teste".to_owned()),
        extras: None,
        medicao_incompleta: None,
    }
}

/// Os campos que a montagem de material decide, de cada aparência com o nome dado.
fn resumo(cena: &CenaVista, nome: &str) -> (Vec<u8>, f32, f32, bool, f32) {
    let a: &Aparencia = cena
        .aparencias
        .iter()
        .find(|a| a.nome == nome)
        .unwrap_or_else(|| panic!("sem aparência \"{nome}\""));
    (
        a.cor_base.to_vec(),
        a.rugosidade,
        a.metalico,
        a.textura_cor.is_some(),
        a.transparencia,
    )
}

#[test]
fn miniatura_e_decoracao_do_projeto_decidem_o_material_do_mesmo_jeito() {
    let importada = cena_importada();

    // A miniatura: a montagem de um objeto importado sozinho.
    let sozinha = cena_vista_de_importada(&importada);
    let da_miniatura = resumo(&sozinha, "Madeira");

    // A decoração do projeto: o mesmo modelo como ObjetoMalha, montado com o projeto.
    let mut projeto = Projeto::novo("Teste");
    let recurso = projeto
        .transacao("decoracao", |tx| {
            let recurso = tx.inserir(Recurso {
                hash: "hash-madeira-teste".into(),
                extensao: "glb".into(),
                nome_original: "madeira.glb".into(),
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente,
                recurso,
                nome: "Madeira".into(),
                posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: Some(1000.0),
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(recurso)
        })
        .expect("projeto")
        .0;
    let mut cenas = CenasImportadas::new();
    cenas.insert(ChaveCena::nova(recurso, Some(1000.0)), Arc::new(importada));
    let montada = CenaVista::montar(&projeto, &cenas);
    let decoracao = montada
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { .. }))
        .expect("a decoração entra na cena do projeto");
    let aparencia = decoracao.malha.triangulos.first().and_then(|_| {
        let id = decoracao.malha.aparencias.first().copied().unwrap_or(0);
        montada.aparencias.get((id as usize).checked_sub(1)?)
    });
    let nome = aparencia.map_or("", |a| a.nome.as_str()).to_owned();
    assert!(!nome.is_empty(), "a decoração do projeto tem aparência");
    let do_projeto = resumo(&montada, &nome);

    assert_eq!(da_miniatura.0, do_projeto.0, "cor base");
    assert_eq!(da_miniatura.1, do_projeto.1, "rugosidade");
    assert_eq!(da_miniatura.2, do_projeto.2, "metálico");
    assert_eq!(da_miniatura.3, do_projeto.3, "textura de cor presente");
    assert_eq!(da_miniatura.4, do_projeto.4, "transparência");
    assert!(da_miniatura.3, "o caso do teste tem textura de cor");
}
