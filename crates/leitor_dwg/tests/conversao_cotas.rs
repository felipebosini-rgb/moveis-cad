//! Cotas (DIMENSION): os sete tipos com valores conhecidos, a medida sem o DIMLFAC, os ajustes
//! da cota (XDATA ACAD/DSTYLE) e o oráculo DWG x DXF (o mesmo desenho gravado nos dois formatos
//! deve dar o mesmo `Documento2D`).

mod comum;

use acadrust::entities::{
    AttachmentPointType, Dimension, DimensionAligned, DimensionAngular2Ln, DimensionAngular3Pt,
    DimensionArc, DimensionDiameter, DimensionLargeRadial, DimensionLinear, DimensionOrdinate,
    DimensionRadius, EntityType,
};
use acadrust::tables::DimStyle;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{BlockRecord, CadDocument, TableEntry};
use comum::comparar::{diferencas, filtrar_formas, sem_grupos_de_impressao};
use comum::{VERSOES, gravar_dwg, gravar_dxf, opcoes_de_teste};
use modelo::{Cota, Documento2D, Forma2D, TipoCota, Vetor3D};

const TOLERANCIA: f64 = 1e-9;

fn p(x: f64, y: f64, z: f64) -> Vector3 {
    Vector3::new(x, y, z)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < TOLERANCIA
}

fn ponto_igual(a: &Vetor3D, x: f64, y: f64, z: f64) -> bool {
    perto(a.x, x) && perto(a.y, y) && perto(a.z, z)
}

fn cotas(doc: &Documento2D) -> Vec<&Cota> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// Estilo de cota com DIMLFAC 2 e o bloco "SetaX" (para o ajuste por nome).
fn preparar_estilo_e_bloco(doc: &mut CadDocument) -> Handle {
    let mut estilo = DimStyle::new("Fator2");
    estilo.dimlfac = 2.0;
    estilo.set_handle(doc.allocate_handle());
    doc.dim_styles.add(estilo).expect("estilo de cota");

    let mut registro = BlockRecord::new("SetaX");
    let dono = doc.allocate_handle();
    registro.set_handle(dono);
    registro.block_entity_handle = doc.allocate_handle();
    registro.block_end_handle = doc.allocate_handle();
    doc.block_records.add(registro).expect("registro do bloco");
    dono
}

/// Os ajustes da cota: DIMLFAC 4 (144), DIMPOST (3), DIMTAD (77), estilo de texto (340), seta
/// cheia (341), seta "SetaX" (342) e um código sem suporte (999), que é descartado.
fn ajustes(doc: &CadDocument, bloco: Handle) -> ExtendedDataRecord {
    let padrao = doc
        .text_styles
        .get("Standard")
        .map_or(Handle::NULL, |s| s.handle());
    let mut r = ExtendedDataRecord::new("ACAD");
    for v in [
        XDataValue::String("DSTYLE".into()),
        XDataValue::ControlString("{".into()),
        XDataValue::Integer16(144),
        XDataValue::Real(4.0),
        XDataValue::Integer16(3),
        XDataValue::String("<> mm".into()),
        XDataValue::Integer16(77),
        XDataValue::Integer16(1),
        XDataValue::Integer16(340),
        XDataValue::Handle(padrao),
        XDataValue::Integer16(341),
        XDataValue::Handle(Handle::NULL),
        XDataValue::Integer16(342),
        XDataValue::Handle(bloco),
        XDataValue::Integer16(999),
        XDataValue::Integer16(7),
        XDataValue::ControlString("}".into()),
    ] {
        r.add_value(v);
    }
    r
}

/// Um desenho com uma cota de cada tipo, com valores conhecidos. As medidas de arquivo são
/// escritas como o AutoCAD escreve (já multiplicadas pelo DIMLFAC, nas cotas com fator).
fn documento_de_cotas(versao: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(versao);
    let bloco = preparar_estilo_e_bloco(&mut doc);

    // 0: linear, estilo com DIMLFAC 2 (o 42 do arquivo é o dobro), girada, texto próprio.
    let mut linear = DimensionLinear::new(p(10.0, 20.0, 0.0), p(110.0, 70.0, 0.0));
    linear.definition_point = p(110.0, 50.0, 0.0);
    linear.rotation = std::f64::consts::FRAC_PI_2;
    linear.base.style_name = "Fator2".into();
    linear.base.text_middle_point = p(60.0, 52.0, 0.0);
    linear.base.set_text_override(Some("<> mm".into()));
    linear.base.text_rotation = 30.0_f64.to_radians();
    if versao >= DxfVersion::AC1015 {
        // O DWG de R13 e R14 não guarda o ponto de ligação do texto.
        linear.base.attachment_point = AttachmentPointType::TopLeft;
    }
    linear.base.text_user_positioned = true;
    // Projeção em Y (rotação de 90 graus) = 50; com o DIMLFAC 2 do estilo, o arquivo traz 100.
    linear.base.actual_measurement = 100.0;
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Linear(linear))))
        .expect("linear");

    // 1: alinhada, com ajuste da cota (DIMLFAC 4 vale mais que o do estilo).
    let mut alinhada = DimensionAligned::new(p(0.0, 0.0, 0.0), p(30.0, 40.0, 0.0));
    alinhada.definition_point = p(24.0, 52.0, 0.0);
    alinhada.base.text_middle_point = p(12.0, 26.0, 0.0);
    // Distância 50; com o DIMLFAC 4 do ajuste da cota, o arquivo traz 200.
    alinhada.base.actual_measurement = 200.0;
    let registro = ajustes(&doc, bloco);
    alinhada.base.common.extended_data.add_record(registro);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Aligned(
        alinhada,
    ))))
    .expect("alinhada");

    // 2: raio, com estilo de fator 2: a medida não é dividida (só linear e alinhada são).
    let mut raio = DimensionRadius::new(p(5.0, 5.0, 0.0), p(15.0, 5.0, 0.0));
    raio.leader_length = 2.5;
    raio.base.style_name = "Fator2".into();
    raio.base.text_middle_point = p(18.0, 6.0, 0.0);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Radius(raio))))
        .expect("raio");

    // 3: diâmetro.
    let mut diametro = DimensionDiameter::new(p(0.0, 0.0, 0.0), p(20.0, 0.0, 0.0));
    diametro.leader_length = 1.5;
    diametro.base.text_middle_point = p(10.0, 3.0, 0.0);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Diameter(
        diametro,
    ))))
    .expect("diâmetro");

    // 4: angular de 2 linhas (o 42 é o ângulo em radianos).
    let mut angular2 =
        DimensionAngular2Ln::new(p(0.0, 0.0, 0.0), p(10.0, 0.0, 0.0), p(0.0, 10.0, 0.0));
    angular2.definition_point = p(0.0, 12.0, 0.0);
    angular2.dimension_arc = p(6.0, 6.0, 0.0);
    angular2.base.text_middle_point = p(5.0, 5.0, 0.0);
    angular2.first_point = p(2.0, 0.0, 0.0);
    angular2.second_point = p(10.0, 0.0, 0.0);
    angular2.angle_vertex = p(0.0, 3.0, 0.0);
    angular2.base.actual_measurement = std::f64::consts::FRAC_PI_2;
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Angular2Ln(
        angular2,
    ))))
    .expect("angular 2 linhas");

    // 5: angular de 3 pontos.
    let mut angular3 =
        DimensionAngular3Pt::new(p(0.0, 0.0, 0.0), p(10.0, 0.0, 0.0), p(0.0, 10.0, 0.0));
    angular3.definition_point = p(6.0, 6.0, 0.0);
    angular3.base.text_middle_point = p(5.0, 5.0, 0.0);
    angular3.first_point = p(10.0, 0.0, 0.0);
    angular3.second_point = p(0.0, 10.0, 0.0);
    angular3.angle_vertex = p(0.0, 0.0, 0.0);
    angular3.base.actual_measurement = std::f64::consts::FRAC_PI_2;
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Angular3Pt(
        angular3,
    ))))
    .expect("angular 3 pontos");

    // 6: ordenada em X.
    let mut ordenada = DimensionOrdinate::x_ordinate(p(40.0, 15.0, 0.0), p(40.0, 30.0, 0.0));
    ordenada.base.text_middle_point = p(40.0, 32.0, 0.0);
    ordenada.refresh_measurement();
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Ordinate(
        ordenada,
    ))))
    .expect("ordenada");

    doc
}

#[test]
fn cada_tipo_de_cota_tem_os_campos_certos() {
    let doc = documento_de_cotas(DxfVersion::AC1032);
    let conv = leitor_dwg::converter(&doc);
    let lista = cotas(&conv.documento);
    assert_eq!(lista.len(), 7, "avisos: {:?}", conv.avisos);

    // Linear: o 42 (100) já traz o DIMLFAC 2 do estilo; o documento guarda 50.
    let c = lista[0];
    assert_eq!(c.tipo, TipoCota::Linear);
    assert_eq!(c.estilo, "Fator2");
    assert_eq!(c.texto, "<> mm");
    assert!(ponto_igual(&c.ponto_definicao, 110.0, 50.0, 0.0));
    assert!(ponto_igual(&c.ponto_texto, 60.0, 52.0, 0.0));
    assert!(ponto_igual(&c.ponto13, 10.0, 20.0, 0.0));
    assert!(ponto_igual(&c.ponto14, 110.0, 70.0, 0.0));
    assert!(perto(c.medida, 50.0), "medida {}", c.medida);
    assert!(perto(c.rotacao, 90.0), "rotação {}", c.rotacao);
    assert!(perto(c.rotacao_texto, 30.0));
    assert_eq!(c.anexo, 1);
    assert!(c.texto_movido);
    assert!(!c.ordenada_em_x);
    assert!(c.ajustes.is_empty());

    // Alinhada: o ajuste da cota (DIMLFAC 4) vale mais que o estilo (Standard, fator 1).
    let c = lista[1];
    assert_eq!(c.tipo, TipoCota::Alinhada);
    assert_eq!(c.estilo, "Standard");
    assert_eq!(c.texto, "");
    assert!(ponto_igual(&c.ponto_definicao, 24.0, 52.0, 0.0));
    assert!(ponto_igual(&c.ponto13, 0.0, 0.0, 0.0));
    assert!(ponto_igual(&c.ponto14, 30.0, 40.0, 0.0));
    assert!(perto(c.medida, 50.0), "medida {}", c.medida);
    assert!(perto(c.rotacao, 0.0));
    assert_eq!(c.anexo, 5);
    assert!(!c.texto_movido);
    assert_eq!(c.ajuste(144), Some("4.0"));
    assert_eq!(c.ajuste(3), Some("<> mm"));
    assert_eq!(c.ajuste(77), Some("1"));
    assert_eq!(c.ajuste(340), Some("Standard"));
    assert_eq!(c.ajuste(341), Some(""));
    assert_eq!(c.ajuste(342), Some("SetaX"));
    assert_eq!(c.ajuste(999), None);
    assert_eq!(c.ajustes.len(), 6);
    assert!(
        conv.avisos
            .iter()
            .any(|a| a.starts_with("Ajuste de cota não lido")),
        "avisos: {:?}",
        conv.avisos
    );

    // Raio: grupo 10 = centro, 15 = ponto no círculo; sem divisão pelo fator.
    let c = lista[2];
    assert_eq!(c.tipo, TipoCota::Raio);
    assert!(ponto_igual(&c.ponto_definicao, 5.0, 5.0, 0.0));
    assert!(ponto_igual(&c.ponto15, 15.0, 5.0, 0.0));
    assert!(ponto_igual(&c.ponto_texto, 18.0, 6.0, 0.0));
    assert!(perto(c.comprimento_guia, 2.5));
    assert!(perto(c.medida, 10.0), "medida {}", c.medida);

    // Diâmetro: grupo 10 = ponto de definição (o oposto), 15 = o primeiro ponto.
    let c = lista[3];
    assert_eq!(c.tipo, TipoCota::Diametro);
    assert!(ponto_igual(&c.ponto_definicao, 20.0, 0.0, 0.0));
    assert!(ponto_igual(&c.ponto15, 0.0, 0.0, 0.0));
    assert!(perto(c.comprimento_guia, 1.5));
    assert!(perto(c.medida, 20.0));

    // Angular de 2 linhas.
    let c = lista[4];
    assert_eq!(c.tipo, TipoCota::Angular2Linhas);
    assert!(ponto_igual(&c.ponto_definicao, 0.0, 12.0, 0.0));
    assert!(ponto_igual(&c.ponto13, 2.0, 0.0, 0.0));
    assert!(ponto_igual(&c.ponto14, 10.0, 0.0, 0.0));
    assert!(ponto_igual(&c.ponto15, 0.0, 3.0, 0.0));
    assert!(ponto_igual(&c.ponto16, 6.0, 6.0, 0.0));
    assert!(perto(c.medida, std::f64::consts::FRAC_PI_2), "{}", c.medida);

    // Angular de 3 pontos.
    let c = lista[5];
    assert_eq!(c.tipo, TipoCota::Angular3Pontos);
    assert!(ponto_igual(&c.ponto_definicao, 6.0, 6.0, 0.0));
    assert!(ponto_igual(&c.ponto13, 10.0, 0.0, 0.0));
    assert!(ponto_igual(&c.ponto14, 0.0, 10.0, 0.0));
    assert!(ponto_igual(&c.ponto15, 0.0, 0.0, 0.0));
    assert!(perto(c.medida, std::f64::consts::FRAC_PI_2), "{}", c.medida);

    // Ordenada em X: 13 = o ponto, 14 = a ponta da guia.
    let c = lista[6];
    assert_eq!(c.tipo, TipoCota::Ordenada);
    assert!(c.ordenada_em_x);
    assert!(ponto_igual(&c.ponto13, 40.0, 15.0, 0.0));
    assert!(ponto_igual(&c.ponto14, 40.0, 30.0, 0.0));
    assert!(perto(c.medida, 40.0), "medida {}", c.medida);
}

#[test]
fn cota_de_arco_e_radial_grande_nao_sao_convertidas_e_viram_aviso() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Arc(
        DimensionArc::default(),
    ))))
    .expect("cota de arco");
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::LargeRadial(
        DimensionLargeRadial::default(),
    ))))
    .expect("radial grande");
    let conv = leitor_dwg::converter(&doc);
    assert!(cotas(&conv.documento).is_empty());
    assert!(conv.documento.modelo.is_empty());
    let aviso = conv
        .avisos
        .iter()
        .find(|a| a.starts_with("Entidades do DWG não convertidas"))
        .expect("aviso das entidades não convertidas");
    assert!(aviso.contains("ARC_DIMENSION: 1"), "{aviso}");
    assert!(aviso.contains("LARGE_RADIAL_DIMENSION: 1"), "{aviso}");
}

#[test]
fn estilo_vazio_vira_standard_e_ordenada_em_y_nao_marca_o_bit() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut y = DimensionOrdinate::y_ordinate(p(40.0, 15.0, 0.0), p(60.0, 15.0, 0.0));
    y.base.style_name.clear();
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Ordinate(y))))
        .expect("ordenada");
    let conv = leitor_dwg::converter(&doc);
    let lista = cotas(&conv.documento);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].estilo, "Standard");
    assert!(!lista[0].ordenada_em_x);
    assert!(perto(lista[0].medida, 15.0), "medida {}", lista[0].medida);
}

#[test]
fn oraculo_das_cotas_dwg_x_dxf_em_todas_as_versoes() {
    let mut todas = Vec::new();
    for (versao, codigo, nome) in VERSOES {
        let doc = documento_de_cotas(*versao);
        let dwg = gravar_dwg(&doc).expect("gravar dwg");
        let dxf = gravar_dxf(&doc).expect("gravar dxf");
        let desenho = leitor_dwg::ler_desenho_bytes(dwg, &opcoes_de_teste()).expect("ler dwg");
        let lido = cad2d::ler_dxf(&dxf).expect("ler dxf");
        let mut a = serde_json::to_value(&desenho.documento).expect("json do dwg");
        let mut b = serde_json::to_value(&lido.documento).expect("json do dxf");
        filtrar_formas(&mut a, &["cota"]);
        filtrar_formas(&mut b, &["cota"]);
        sem_grupos_de_impressao(&mut a);
        sem_grupos_de_impressao(&mut b);
        for d in diferencas(&a, &b, &[]) {
            todas.push(format!("[{codigo} {nome}] {d}"));
        }
    }
    assert!(todas.is_empty(), "diferenças:\n{}", todas.join("\n"));
}
