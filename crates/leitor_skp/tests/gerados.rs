//! Arquivos .skp gerados pelo escritor da OpenSKP, lidos de volta. Os números abaixo são fixados: se
//! mudarem, ou a leitura ou a contagem mudou, e isso merece olhar.
//!
//! Também é o controle positivo do veio: uma chapa texturizada gerada com UV explícito tem de chegar
//! ao importador com UV e com veio deduzido, na direção do comprimento da chapa.

mod comum;

use std::time::Duration;

use comum::{gerar_chapa_texturizada, gerar_skp, opcoes_padrao, png_de_madeira};
use leitor_skp::{ler_arquivo, ler_bytes, ler_como_cena, ler_como_cena_pelo_glb};
use openskp::create::{
    DefinitionOptions, FaceOptions, InstanceOptions, LayerOptions, TextureMaterialOptions, create,
};

#[test]
fn le_de_volta_o_que_o_escritor_gravou() {
    let leitura = ler_bytes(gerar_skp(), &opcoes_padrao()).expect("leitura");
    let r = &leitura.relatorio;
    assert_eq!(r.definicoes, 2, "a raiz e a definição Caixa");
    assert_eq!(r.instancias, 2, "duas instâncias da Caixa na raiz");
    assert_eq!(
        r.triangulos, 8,
        "duas faces de 2 triângulos, cada uma com frente e verso"
    );
    assert_eq!(r.triangulos_verso, 4, "as cópias do verso");
    assert_eq!(
        r.triangulos_expandidos, 12,
        "a raiz (4) mais as duas instâncias da Caixa (2 x 4)"
    );
    assert!(
        r.classico,
        "o escritor da OpenSKP grava o formato clássico (v17)"
    );
    assert!(r.versao.starts_with("clássico"), "{}", r.versao);
    assert!(
        !r.versao.contains('{'),
        "a versão sai sem chaves: {}",
        r.versao
    );
    assert!(r.tempo_disco.is_none(), "ler_bytes não lê disco");
    assert!(r.tempo_conversao.is_none(), "ler_bytes não converte");
    assert!(r.avisos.is_empty());
}

#[test]
fn ler_como_cena_leva_o_modelo_ao_importador() {
    let saida = ler_como_cena(gerar_skp(), &opcoes_padrao()).expect("leitura e cena");
    let r = &saida.leitura.relatorio;
    assert_eq!(
        r.triangulos_importador, 4,
        "a malha do importador leva só a frente (4 triângulos); o verso (4) vai para os extras"
    );
    let verso_nos_extras: u64 = saida
        .cena
        .malhas
        .iter()
        .flat_map(|m| {
            m.extras
                .as_ref()
                .and_then(|e| e["skp"]["verso"].as_array())
                .cloned()
                .unwrap_or_default()
        })
        .map(|v| v["triangulos"].as_u64().unwrap_or(0))
        .sum();
    assert_eq!(
        verso_nos_extras, r.triangulos_verso,
        "o verso que sai dos extras é o da OpenSKP"
    );
    assert!(r.tempo_conversao.is_some(), "a conversão foi medida");
    assert!(!saida.cena.malhas.is_empty(), "o importador montou malhas");
}

#[test]
fn chapa_texturizada_chega_ao_importador_com_uv_e_veio() {
    let saida = ler_como_cena(gerar_chapa_texturizada(), &opcoes_padrao()).expect("cena");
    let r = &saida.leitura.relatorio;
    assert_eq!(r.texturas, 1);
    assert_eq!(r.primitivas_texturizadas, 1);
    assert_eq!(
        r.triangulos_importador_com_uv, 4,
        "a frente das duas faces grandes (2 triângulos cada) chega com UV; o verso fica nos extras"
    );
    assert_eq!(r.chapas_candidatas, 1, "a chapa de 6 faces é uma candidata");
    assert_eq!(
        r.chapas_com_veio, 1,
        "e tem veio, porque as faces texturizadas dão a direção de U"
    );

    // O veio segue o comprimento da chapa (o eixo X do desenho, que é onde o UV cresce).
    let no = saida
        .cena
        .nos
        .iter()
        .find(|n| n.candidata.is_some())
        .expect("nó com a chapa");
    let candidata = no.candidata.as_ref().expect("candidata");
    let veio = candidata.veio.expect("veio");
    let produto: f64 = veio
        .direcao
        .iter()
        .zip(candidata.eixo_comprimento.iter())
        .map(|(a, b)| a * b)
        .sum();
    assert!(
        produto.abs() > 0.999,
        "o veio {:?} deveria seguir o comprimento {:?}",
        veio.direcao,
        candidata.eixo_comprimento
    );
    let comprimento = candidata.comprimento_mm.max(candidata.largura_mm);
    assert!(
        (comprimento - 609.6).abs() < 0.5,
        "24 polegadas = 609,6 mm, deu {comprimento}"
    );
    assert!(
        (candidata.espessura_mm - 19.05).abs() < 0.05,
        "0,75 polegada = 19,05 mm"
    );
}

#[test]
fn arquivo_em_disco_da_o_mesmo_relatorio_que_os_bytes() {
    let pasta = std::env::temp_dir().join(format!("leitor_skp_gerados_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("caixa.skp");
    std::fs::write(&caminho, gerar_skp()).expect("gravar o .skp");

    let do_disco = ler_arquivo(&caminho, &opcoes_padrao()).expect("leitura do disco");
    let dos_bytes = ler_bytes(gerar_skp(), &opcoes_padrao()).expect("leitura dos bytes");
    assert!(
        do_disco.relatorio.tempo_disco.is_some(),
        "o tempo do disco foi medido"
    );
    let (a, b) = (&do_disco.relatorio, &dos_bytes.relatorio);
    assert_eq!(a.definicoes, b.definicoes);
    assert_eq!(a.instancias, b.instancias);
    assert_eq!(a.triangulos, b.triangulos);
    assert_eq!(a.tamanho_arquivo, b.tamanho_arquivo);

    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn tempos_sao_de_leitura_e_nao_zero() {
    let leitura = ler_bytes(gerar_skp(), &opcoes_padrao()).expect("leitura");
    assert!(leitura.relatorio.tempo_leitura < Duration::from_secs(10));
    assert!(leitura.relatorio.tempo_leitura > Duration::ZERO);
}

/// Um .skp com etiqueta oculta, atributo dinâmico numa instância e uma instância oculta: a conversão
/// direta tem de levar tudo aos extras, e o que está oculto **entra** na cena, marcado.
#[test]
fn etiqueta_oculta_atributo_dinamico_e_oculto_chegam_aos_extras() {
    let mut b = create();
    let etiqueta = b
        .add_layer(
            "Acabamento",
            &LayerOptions {
                hidden: true,
                ..LayerOptions::default()
            },
        )
        .expect("etiqueta");
    let mut definicao = b
        .add_component_definition("Painel", &DefinitionOptions::default())
        .expect("definição");
    definicao
        .add_face(
            &[
                [0.0, 0.0, 0.0],
                [50.0, 0.0, 0.0],
                [50.0, 50.0, 0.0],
                [0.0, 50.0, 0.0],
            ],
            &FaceOptions::default(),
        )
        .expect("face da definição");
    let handle = definicao.close().expect("fechar a definição");
    let mut dinamicos = std::collections::BTreeMap::new();
    dinamicos.insert(
        "LenX".to_string(),
        openskp::model::AttributeValue::String("600".into()),
    );
    b.add_instance(
        handle,
        &InstanceOptions {
            name: Some("Lateral".into()),
            translation: [200.0, 0.0, 0.0],
            layer: Some(etiqueta),
            attribute_dict_name: "dynamic_attributes".into(),
            attributes: dinamicos,
            ..Default::default()
        },
    )
    .expect("instância na etiqueta oculta");
    b.add_instance(
        handle,
        &InstanceOptions {
            name: Some("Escondida".into()),
            translation: [400.0, 0.0, 0.0],
            hidden: true,
            ..Default::default()
        },
    )
    .expect("instância oculta");
    let bytes = b.to_bytes().expect("bytes do .skp");

    let saida = ler_como_cena(bytes, &opcoes_padrao()).expect("leitura e cena");
    let achado = |nome: &str| {
        saida
            .cena
            .nos
            .iter()
            .find(|n| n.nome.as_deref() == Some(nome))
            .unwrap_or_else(|| panic!("o nó {nome} tem de estar na cena"))
    };

    let lateral = achado("Lateral");
    assert!(
        lateral.malha.is_some(),
        "a instância na etiqueta oculta entra com a malha"
    );
    let skp = &lateral.extras.as_ref().expect("extras")["skp"];
    assert_eq!(skp["etiqueta"], "Acabamento");
    assert_eq!(skp["etiqueta_oculta"], true);
    assert_eq!(skp["atributos_dinamicos"]["LenX"], "600");

    let escondida = achado("Escondida");
    assert!(escondida.malha.is_some(), "o oculto entra na cena");
    assert_eq!(
        escondida.extras.as_ref().expect("extras")["skp"]["oculto"],
        true
    );

    assert!(
        saida
            .cena
            .avisos
            .iter()
            .any(|a| a.contains("1 instância(s) oculta(s)")),
        "{:?}",
        saida.cena.avisos
    );
    assert!(
        saida
            .cena
            .avisos
            .iter()
            .any(|a| a.contains("1 instância(s) em etiqueta(s) oculta(s)")),
        "{:?}",
        saida.cena.avisos
    );
}

/// Como as faces grandes (topo e base) de uma chapa componente recebem a pintura própria.
#[derive(Clone, Copy)]
enum FrenteGrande {
    /// Sem material próprio: herdam a pintura da instância.
    Herdada,
    /// Material próprio "Madeira" (mesmo nome do herdado), com a projeção padrão da OpenSKP.
    PropriaPadrao,
    /// Material próprio "Madeira", com o UV girado 90° (o veio corre na largura da chapa).
    PropriaGirada,
}

/// Uma chapa de 24 x 12 x 0,75 polegadas feita de componente. A instância leva ou não a pintura
/// "Madeira" (que as faces sem material próprio herdam), e as faces grandes levam o que `frente` diz.
/// As laterais nunca têm material próprio. Só a frente é pintada: o material de verso com UV confunde
/// o veio do caminho GLB (ver o teste `faces_proprias_giradas_...`), e não é o caso que se quer testar.
fn gerar_chapa_componente(pintada: bool, frente: FrenteGrande) -> Vec<u8> {
    let mut b = create();
    let madeira = b
        .add_texture_material_bytes(
            "Madeira",
            &png_de_madeira(),
            &TextureMaterialOptions::default(),
        )
        .expect("textura de madeira");
    let (c, l, e) = (24.0, 12.0, 0.75);
    let topo = [[0.0, 0.0, e], [c, 0.0, e], [c, l, e], [0.0, l, e]];
    let base = [[0.0, 0.0, 0.0], [c, 0.0, 0.0], [c, l, 0.0], [0.0, l, 0.0]];
    let laterais = [
        [[0.0, 0.0, 0.0], [c, 0.0, 0.0], [c, 0.0, e], [0.0, 0.0, e]],
        [[c, 0.0, 0.0], [c, l, 0.0], [c, l, e], [c, 0.0, e]],
        [[c, l, 0.0], [0.0, l, 0.0], [0.0, l, e], [c, l, e]],
        [[0.0, l, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, e], [0.0, l, e]],
    ];
    let mut definicao = b
        .add_component_definition("Chapa", &DefinitionOptions::default())
        .expect("definição");
    for quad in [topo, base] {
        let (material, uv) = match frente {
            FrenteGrande::Herdada => (None, None),
            FrenteGrande::PropriaPadrao => (Some(madeira), None),
            // U cresce ao longo de Y e V ao longo de X: o veio corre na largura (12 polegadas).
            FrenteGrande::PropriaGirada => (
                Some(madeira),
                Some(vec![
                    (quad[0], [0.0, 0.0]),
                    (quad[3], [1.0, 0.0]),
                    (quad[1], [0.0, 1.0]),
                ]),
            ),
        };
        definicao
            .add_face(
                &quad,
                &FaceOptions {
                    material,
                    front_uv: uv,
                    ..Default::default()
                },
            )
            .expect("face grande");
    }
    for lateral in laterais {
        definicao
            .add_face(&lateral, &FaceOptions::default())
            .expect("face lateral");
    }
    let handle = definicao.close().expect("fechar a definição");
    b.add_instance(
        handle,
        &InstanceOptions {
            name: Some("Chapa".into()),
            material: pintada.then_some(madeira),
            ..Default::default()
        },
    )
    .expect("instância da chapa");
    b.to_bytes().expect("bytes da chapa")
}

/// A direção do veio e o eixo do comprimento da primeira chapa da cena (ambos no espaço do importador).
fn veio_e_comprimento(cena: &importador::Cena) -> (Option<[f64; 3]>, [f64; 3]) {
    let no = cena
        .nos
        .iter()
        .find(|n| n.candidata.is_some())
        .expect("nó com a chapa");
    let candidata = no.candidata.as_ref().expect("candidata");
    (
        candidata.veio.map(|v| v.direcao),
        candidata.eixo_comprimento,
    )
}

fn produto(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// Teste de regressão do veio herdado: a chapa sem material próprio, numa instância pintada, não pode
/// deduzir veio. Se a chave do recurso deixar de carregar o material herdado (`variant_key`), a face
/// volta a ter UV e este teste quebra, em vez de a comparação dos fixtures passar em silêncio.
#[test]
fn faces_sem_material_numa_instancia_pintada_nao_tem_veio() {
    let saida = ler_como_cena(
        gerar_chapa_componente(true, FrenteGrande::Herdada),
        &opcoes_padrao(),
    )
    .expect("leitura e cena");
    let r = &saida.leitura.relatorio;
    assert_eq!(saida.cena.malhas.len(), 1, "uma malha: a chapa componente");
    let skp = &saida.cena.malhas[0]
        .extras
        .as_ref()
        .expect("extras da malha")["skp"];
    assert_eq!(
        skp["material_herdado"], true,
        "a chave do recurso tem o material herdado"
    );
    assert_eq!(skp["veio_nao_confiavel"], true);
    assert_eq!(
        r.triangulos_importador_com_uv, r.triangulos_importador,
        "os triângulos herdados mantêm UV para desenhar a textura na vista 3D"
    );
    assert!(
        saida.cena.malhas[0]
            .triangulos
            .iter()
            .all(|t| !t.uv_para_veio),
        "mas nenhum triângulo herdado com projeção padrão vale para o veio"
    );
    assert_eq!(r.chapas_candidatas, 1, "a chapa é uma candidata");
    assert_eq!(r.chapas_com_veio, 0, "e sai sem veio");
    assert!(
        saida
            .cena
            .avisos
            .iter()
            .any(|a| a.contains("malha(s) com faces de pintura herdada")),
        "{:?}",
        saida.cena.avisos
    );
}

/// O caso do veio herdado que a regra antiga perdia: a instância está pintada "Madeira" e as faces
/// grandes têm "Madeira" própria, com o UV girado. A regra por triângulo mantém esse UV, e o veio sai
/// na largura da chapa (perpendicular ao comprimento), que é a direção que o UV girado dá.
///
/// Com a instância pintada, o caminho GLB **não** dá veio nessa chapa: as laterais herdadas levam UV
/// padrão no mesmo conjunto, e o GLB não resolve a direção. Por isso só se afirma a igualdade com o GLB
/// quando o GLB dá veio (e então tem de ser o mesmo); a igualdade de fato está em
/// `faces_proprias_giradas_sem_pintura_da_instancia_dao_o_mesmo_veio_que_o_glb`.
#[test]
fn faces_proprias_giradas_com_o_nome_do_herdado_dao_veio_na_largura() {
    let bytes = gerar_chapa_componente(true, FrenteGrande::PropriaGirada);
    let direto = ler_como_cena(bytes.clone(), &opcoes_padrao()).expect("leitura direta");
    let glb = ler_como_cena_pelo_glb(bytes, &opcoes_padrao()).expect("leitura pelo GLB");

    let (veio_direto, comprimento) = veio_e_comprimento(&direto.cena);
    let veio_direto = veio_direto.expect("o veio existe: as faces giradas mantêm o UV");
    assert!(
        produto(veio_direto, comprimento).abs() < 0.001,
        "o veio gira 90°: corre na largura, perpendicular a {comprimento:?}, deu {veio_direto:?}"
    );
    assert_eq!(direto.leitura.relatorio.chapas_com_veio, 1);
    let (veio_glb, _) = veio_e_comprimento(&glb.cena);
    if let Some(veio_glb) = veio_glb {
        assert!(
            produto(veio_direto, veio_glb).abs() > 0.9998,
            "quando o GLB dá veio, o direto dá o mesmo: direto {veio_direto:?}, GLB {veio_glb:?}"
        );
    }
    // As laterais são herdadas e não têm UV: a malha segue marcada (o veio da chapa vem das faces).
    let skp = &direto.cena.malhas[0].extras.as_ref().expect("extras")["skp"];
    assert_eq!(skp["veio_nao_confiavel"], true);
}

/// Mesma chapa, com a face própria girada, mas a instância sem pintura: aqui o GLB dá veio, e o veio
/// direto tem de ser o mesmo (com as duas grandezas em módulo, como no resto dos testes de veio).
#[test]
fn faces_proprias_giradas_sem_pintura_da_instancia_dao_o_mesmo_veio_que_o_glb() {
    let bytes = gerar_chapa_componente(false, FrenteGrande::PropriaGirada);
    let direto = ler_como_cena(bytes.clone(), &opcoes_padrao()).expect("leitura direta");
    let glb = ler_como_cena_pelo_glb(bytes, &opcoes_padrao()).expect("leitura pelo GLB");
    let (veio_direto, _) = veio_e_comprimento(&direto.cena);
    let (veio_glb, _) = veio_e_comprimento(&glb.cena);
    let veio_direto = veio_direto.expect("veio direto");
    let veio_glb = veio_glb.expect("veio do GLB");
    assert!(
        produto(veio_direto, veio_glb).abs() > 0.9998,
        "direto {veio_direto:?} e GLB {veio_glb:?} diferem"
    );
    assert_eq!(
        direto.leitura.relatorio.chapas_com_veio,
        glb.leitura.relatorio.chapas_com_veio
    );
}

/// O caso residual, aceito: a face própria de mesmo nome com o UV igual ao padrão sai junto com o
/// herdado (a direção seria a mesma, então não há como separar). O GLB dá o veio.
#[test]
fn faces_proprias_com_uv_padrao_do_mesmo_nome_perdem_o_veio() {
    let bytes = gerar_chapa_componente(true, FrenteGrande::PropriaPadrao);
    let direto = ler_como_cena(bytes.clone(), &opcoes_padrao()).expect("leitura direta");
    let glb = ler_como_cena_pelo_glb(bytes, &opcoes_padrao()).expect("leitura pelo GLB");
    assert_eq!(
        direto.leitura.relatorio.chapas_com_veio, 0,
        "caso residual: UV padrão do mesmo nome sai"
    );
    assert_eq!(
        glb.leitura.relatorio.chapas_com_veio, 1,
        "o GLB tem o veio que as faces próprias dão"
    );
    let skp = &direto.cena.malhas[0].extras.as_ref().expect("extras")["skp"];
    assert_eq!(skp["veio_nao_confiavel"], true);
}

#[test]
fn material_cinza_de_srgb_meio_aparece_como_128_no_importador() {
    // Um material cinza 128 (sRGB) numa chapa: a cena do importador tem de guardar o mesmo sRGB
    // (0,5), e o consumidor que multiplica por 255 vê 128.
    let mut b = create();
    let cinza = b
        .add_material("Cinza", [128u8, 128, 128], None)
        .expect("material cinza");
    let (c, l, e) = (24.0, 12.0, 0.75);
    let topo = [[0.0, 0.0, e], [c, 0.0, e], [c, l, e], [0.0, l, e]];
    let base = [[0.0, 0.0, 0.0], [c, 0.0, 0.0], [c, l, 0.0], [0.0, l, 0.0]];
    for quad in [topo, base] {
        b.add_face(
            &quad,
            &FaceOptions {
                material: Some(cinza),
                back_material: Some(cinza),
                ..Default::default()
            },
        )
        .expect("face cinza");
    }
    let bytes = b.to_bytes().expect("bytes do modelo");
    let lido = leitor_skp::ler_como_cena(bytes, &comum::opcoes_padrao()).expect("lê o modelo");
    let cor = lido
        .cena
        .materiais
        .iter()
        .find(|m| m.nome.as_deref() == Some("Cinza"))
        .expect("o material cinza chega à cena")
        .cor_base;
    for canal in &cor[..3] {
        assert!(
            ((canal * 255.0).round() - 128.0).abs() <= 1.0,
            "canal {canal}"
        );
    }
}

#[test]
fn chapa_com_frente_sem_pintura_e_verso_pintado_leva_o_material_do_verso() {
    // Revisão da etapa 2 (M4): uma chapa de duas faces grandes, frente sem pintura e verso pintado.
    // A OpenSKP emite os triângulos de verso; o gêmeo da frente leva o material do verso, e a
    // chapa medida tem de sair com "Madeira" (e não sem material).
    let mut b = create();
    let madeira = b
        .add_material("Madeira", [200u8, 150, 90], None)
        .expect("material madeira");
    let (c, l, e) = (600.0, 400.0, 18.0);
    let topo = [[0.0, 0.0, e], [c, 0.0, e], [c, l, e], [0.0, l, e]];
    let base = [[0.0, 0.0, 0.0], [c, 0.0, 0.0], [c, l, 0.0], [0.0, l, 0.0]];
    // As quatro laterais fecham a caixa fina: sem elas não há chapa a medir.
    let lados = [
        [[0.0, 0.0, 0.0], [0.0, l, 0.0], [0.0, l, e], [0.0, 0.0, e]],
        [[c, 0.0, 0.0], [c, l, 0.0], [c, l, e], [c, 0.0, e]],
        [[0.0, 0.0, 0.0], [c, 0.0, 0.0], [c, 0.0, e], [0.0, 0.0, e]],
        [[0.0, l, 0.0], [c, l, 0.0], [c, l, e], [0.0, l, e]],
    ];
    for quad in [topo, base].into_iter().chain(lados) {
        b.add_face(
            &quad,
            &FaceOptions {
                material: None,
                back_material: Some(madeira),
                ..Default::default()
            },
        )
        .expect("face com verso pintado");
    }
    let bytes = b.to_bytes().expect("bytes do modelo");
    let lido = leitor_skp::ler_como_cena(bytes, &comum::opcoes_padrao()).expect("lê o modelo");

    assert!(
        lido.cena
            .avisos
            .iter()
            .any(|a| a.contains("pintados só no verso")),
        "avisos: {:?}",
        lido.cena.avisos
    );
    let candidatas: Vec<_> = lido.cena.nos.iter().filter_map(|n| n.candidata).collect();
    assert_eq!(candidatas.len(), 1, "a chapa tem de ser medida");
    let indice = candidatas[0]
        .material
        .expect("a chapa tem de sair com material, o do verso");
    assert_eq!(lido.cena.materiais[indice].nome.as_deref(), Some("Madeira"));
}
