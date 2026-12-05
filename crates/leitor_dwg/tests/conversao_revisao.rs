//! Casos da revisão do PR 26: número inválido nunca chega ao documento, medida da ordenada com
//! DIMLFAC, contorno de janela por posição e conversão em tempo quase linear. Tudo sintético.

mod comum;

use std::time::Instant;

use acadrust::entities::{
    Dimension, DimensionAligned, DimensionOrdinate, EntityType, Line, LwPolyline, Viewport,
};
use acadrust::objects::{
    AssocDimensionAssociation, AssocDimensionReference, AssociativeData, AssociativeObject,
    ObjectType,
};
use acadrust::tables::{DimStyle, Layer};
use acadrust::types::{Color, DxfVersion, Vector2, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{BlockRecord, CadDocument, TableEntry};
use comum::comparar::{diferencas, sem_grupos_de_impressao};
use comum::{gravar_dwg, gravar_dxf, opcoes_de_teste};
use modelo::{Cota, Forma2D};

fn p(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

fn primeira_cota(d: &modelo::Documento2D) -> Cota {
    d.modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c.clone()),
            _ => None,
        })
        .expect("cota convertida")
}

#[test]
fn ponto_base_de_bloco_nao_finito_vira_origem_com_aviso() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut registro = BlockRecord::new("Ruim");
    registro.set_handle(doc.allocate_handle());
    registro.block_entity_handle = doc.allocate_handle();
    registro.block_end_handle = doc.allocate_handle();
    registro.base_point = Vector3::new(f64::NAN, 0.0, 0.0);
    doc.block_records.add(registro).expect("bloco");
    let c = leitor_dwg::converter(&doc);
    assert!(c.documento.primeiro_numero_invalido().is_none());
    let bloco = c
        .documento
        .blocos
        .iter()
        .find(|b| b.nome == "Ruim")
        .expect("bloco");
    assert_eq!(bloco.ponto_base.x, 0.0);
    assert!(
        c.avisos.iter().any(|a| a.contains("ponto base")),
        "{:?}",
        c.avisos
    );
    serde_json::to_string(&c.documento).expect("o documento convertido serializa");
}

#[test]
fn ajuste_de_cota_nao_finito_e_descartado_com_aviso() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut cota = DimensionAligned::new(p(0.0, 0.0), p(50.0, 0.0));
    cota.base.actual_measurement = 50.0;
    let mut r = ExtendedDataRecord::new("ACAD");
    for v in [
        XDataValue::String("DSTYLE".into()),
        XDataValue::ControlString("{".into()),
        XDataValue::Integer16(144),
        XDataValue::Real(f64::NAN),
        XDataValue::Integer16(41),
        XDataValue::Real(f64::INFINITY),
        XDataValue::ControlString("}".into()),
    ] {
        r.add_value(v);
    }
    cota.base.common.extended_data.add_record(r);
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Aligned(cota))))
        .expect("cota");
    let c = leitor_dwg::converter(&doc);
    let k = primeira_cota(&c.documento);
    assert_eq!(k.ajuste(144), None);
    assert_eq!(k.ajuste(41), None);
    assert!(
        c.avisos.iter().any(|a| a.contains("Ajuste de cota")),
        "{:?}",
        c.avisos
    );
    assert!(c.documento.primeiro_numero_invalido().is_none());
}

#[test]
fn ligacao_de_cota_nao_finita_deixa_a_ponta_solta() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let l1 = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 0.0, 5.0, 0.0,
        )))
        .expect("linha");
    let mut cota = DimensionAligned::new(p(0.0, 0.0), p(5.0, 0.0));
    cota.definition_point = p(5.0, 3.0);
    let hc = doc
        .add_entity(EntityType::Dimension(Box::new(Dimension::Aligned(cota))))
        .expect("cota");
    let mut objeto = AssociativeObject::new("DIMASSOC", "AcDbDimAssoc");
    objeto.handle = doc.allocate_handle();
    objeto.data = AssociativeData::DimensionAssociation(AssocDimensionAssociation {
        associativity: 1,
        trans_space: false,
        rotated_type: 0,
        dimension: hc,
        references: [
            vec![AssocDimensionReference {
                class_name: "AcDbOsnapPointRef".into(),
                osnap_type: 1,
                xrefs: vec![l1],
                osnap_distance: f64::NAN,
                osnap_point: Vector3::new(f64::INFINITY, 0.0, 0.0),
                ..AssocDimensionReference::default()
            }],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ],
    });
    doc.objects
        .insert(objeto.handle, ObjectType::Associative(objeto));
    let c = leitor_dwg::converter(&doc);
    assert!(c.documento.primeiro_numero_invalido().is_none());
    assert!(
        c.avisos.iter().any(|a| a.contains("ficaram soltas")),
        "{:?}",
        c.avisos
    );
}

/// A `acadrust` 0.6.9 recalcula a medida da ordenada ao ler o DWG (sem o DIMLFAC); a conversão
/// devolve o valor que o AutoCAD guarda (geometria x fator).
#[test]
fn ordenada_com_dimlfac_guarda_a_medida_com_o_fator() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut estilo = DimStyle::new("Escala10");
    estilo.dimlfac = 10.0;
    estilo.set_handle(doc.allocate_handle());
    doc.dim_styles.add(estilo).expect("estilo");
    let mut o = DimensionOrdinate::x_ordinate(p(40.0, 15.0), p(40.0, 30.0));
    o.base.style_name = "Escala10".into();
    o.base.text_middle_point = p(40.0, 32.0);
    o.base.actual_measurement = 400.0;
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Ordinate(o))))
        .expect("ordenada");
    let dwg = gravar_dwg(&doc).expect("dwg");
    let leitura = leitor_dwg::ler_bytes(dwg, &opcoes_de_teste()).expect("ler");
    let conv = leitor_dwg::converter(&leitura.documento);
    let medida = primeira_cota(&conv.documento).medida;
    assert!((medida - 400.0).abs() < 1e-9, "medida {medida}");
}

/// Janela recortada por uma polilinha da folha, com camada congelada: o alvo do contorno (o
/// oráculo troca os Ids por "#") é a polilinha certa, e não a isca, no DWG e no DXF.
#[test]
fn janela_recortada_aponta_para_o_contorno_certo() {
    for versao in [DxfVersion::AC1015, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(versao);
        let mut camada = Layer::new("Mobiliario");
        camada.color = Color::Index(2);
        camada.set_handle(doc.allocate_handle());
        doc.layers.add(camada).expect("camada");
        let h_camada = doc
            .layers
            .get("Mobiliario")
            .map(|l| l.handle())
            .expect("handle");
        doc.add_layout("Prancha").expect("layout");
        let isca = LwPolyline::from_points(vec![Vector2::new(0.0, 0.0), Vector2::new(1.0, 1.0)]);
        doc.add_entity_to_layout(EntityType::LwPolyline(isca), "Prancha")
            .expect("isca");
        let mut pl = LwPolyline::from_points(vec![
            Vector2::new(10.0, 10.0),
            Vector2::new(90.0, 10.0),
            Vector2::new(50.0, 70.0),
        ]);
        pl.is_closed = true;
        let h_pl = doc
            .add_entity_to_layout(EntityType::LwPolyline(pl), "Prancha")
            .expect("polilinha");
        let mut vp = Viewport::new();
        vp.center = Vector3::new(50.0, 40.0, 0.0);
        vp.width = 80.0;
        vp.height = 60.0;
        vp.id = 2;
        vp.view_height = 100.0;
        vp.clip_boundary_handle = h_pl;
        vp.status.non_rectangular_clipping = true;
        vp.frozen_layers = vec![h_camada];
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(vp)), "Prancha")
            .expect("janela");
        let dwg = gravar_dwg(&doc).expect("dwg");
        let dxf = gravar_dxf(&doc).expect("dxf");
        let d = leitor_dwg::ler_desenho_bytes(dwg, &opcoes_de_teste()).expect("ler dwg");
        let l = cad2d::ler_dxf(&dxf).expect("ler dxf");
        let alvo = |doc: &modelo::Documento2D| {
            let f = doc
                .folhas
                .iter()
                .find(|f| f.nome == "Prancha")
                .expect("folha");
            f.entidades
                .iter()
                .find_map(|e| match &e.forma {
                    Forma2D::Janela(j) if j.numero == 2 => Some(j.clone()),
                    _ => None,
                })
                .map(|j| {
                    (
                        j.contorno
                            .and_then(|id| f.entidades.iter().position(|x| x.id == id)),
                        j.camadas_congeladas.clone(),
                    )
                })
                .expect("janela 2")
        };
        let (pos_dwg, cong_dwg) = alvo(&d.documento);
        let (pos_dxf, cong_dxf) = alvo(&l.documento);
        assert!(pos_dwg.is_some(), "[{versao:?}] janela sem contorno");
        assert_eq!(pos_dwg, pos_dxf, "[{versao:?}] alvo do contorno");
        assert_eq!(cong_dwg, cong_dxf, "[{versao:?}] camadas congeladas");
        let mut a = serde_json::to_value(&d.documento).unwrap();
        let mut b = serde_json::to_value(&l.documento).unwrap();
        sem_grupos_de_impressao(&mut a);
        sem_grupos_de_impressao(&mut b);
        let dif = diferencas(&a, &b, &[]);
        assert!(dif.is_empty(), "[{versao:?}] {}", dif.join("\n"));
    }
}

/// Muitas cotas ligadas por DIMASSOC: o tempo cresce quase linearmente (a busca linear por
/// entidade levava 8 s com 32 mil cotas).
#[test]
fn muitas_cotas_associativas_convertem_em_tempo_quase_linear() {
    let n = 12_000usize;
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    for i in 0..n {
        let y = i as f64;
        let l = doc
            .add_entity(EntityType::Line(Line::from_coords(
                0.0, y, 0.0, 5.0, y, 0.0,
            )))
            .expect("linha");
        let mut cota = DimensionAligned::new(p(0.0, y), p(5.0, y));
        cota.definition_point = p(5.0, y + 3.0);
        let hc = doc
            .add_entity(EntityType::Dimension(Box::new(Dimension::Aligned(cota))))
            .expect("cota");
        let mut objeto = AssociativeObject::new("DIMASSOC", "AcDbDimAssoc");
        objeto.handle = doc.allocate_handle();
        objeto.data = AssociativeData::DimensionAssociation(AssocDimensionAssociation {
            associativity: 1,
            trans_space: false,
            rotated_type: 0,
            dimension: hc,
            references: [
                vec![AssocDimensionReference {
                    class_name: "AcDbOsnapPointRef".into(),
                    osnap_type: 1,
                    xrefs: vec![l],
                    ..AssocDimensionReference::default()
                }],
                Vec::new(),
                Vec::new(),
                Vec::new(),
            ],
        });
        doc.objects
            .insert(objeto.handle, ObjectType::Associative(objeto));
    }
    let t = Instant::now();
    let c = leitor_dwg::converter(&doc);
    let tempo = t.elapsed().as_secs_f64();
    assert_eq!(c.documento.modelo.len(), 2 * n);
    // Folga grande (build de depuração em máquina lenta): o quadrático dava dezenas de segundos.
    assert!(tempo < 20.0, "conversão levou {tempo:.1} s");
}
