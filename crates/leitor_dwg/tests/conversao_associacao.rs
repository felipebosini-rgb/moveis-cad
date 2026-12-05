//! Cota associativa (DIMASSOC): as ligações da cota às entidades.

mod comum;

use acadrust::CadDocument;
use acadrust::entities::{Dimension, DimensionAligned, EntityType, Line};
use acadrust::objects::{
    AssocDimensionAssociation, AssocDimensionReference, AssociativeData, AssociativeObject,
    ObjectType,
};
use acadrust::types::{DxfVersion, Handle, Vector3};
use comum::comparar::{diferencas, filtrar_formas, sem_grupos_de_impressao};
use comum::{VERSOES, gravar_dwg, gravar_dxf, opcoes_de_teste};
use modelo::Forma2D;

fn referencia(alvo: Handle, osnap: u8, ponto: Vector3) -> AssocDimensionReference {
    AssocDimensionReference {
        class_name: "AcDbOsnapPointRef".into(),
        osnap_type: osnap,
        xrefs: vec![alvo],
        main_subent_type: 1,
        main_gs_marker: 1,
        osnap_distance: 0.0,
        osnap_point: ponto,
        ..AssocDimensionReference::default()
    }
}

/// Duas linhas e uma cota alinhada ligada a elas pelas duas origens (bits 0 e 1).
fn desenho(versao: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(versao);
    let l1 = doc
        .add_entity(EntityType::Line(Line::from_coords(
            0.0, 0.0, 0.0, 0.0, 50.0, 0.0,
        )))
        .expect("linha 1");
    let l2 = doc
        .add_entity(EntityType::Line(Line::from_coords(
            100.0, 0.0, 0.0, 100.0, 50.0, 0.0,
        )))
        .expect("linha 2");
    let mut cota =
        DimensionAligned::new(Vector3::new(0.0, 0.0, 0.0), Vector3::new(100.0, 0.0, 0.0));
    cota.definition_point = Vector3::new(100.0, 20.0, 0.0);
    cota.base.text_middle_point = Vector3::new(50.0, 20.0, 0.0);
    let hc = doc
        .add_entity(EntityType::Dimension(Box::new(Dimension::Aligned(cota))))
        .expect("cota");
    let mut objeto = AssociativeObject::new("DIMASSOC", "AcDbDimAssoc");
    objeto.handle = doc.allocate_handle();
    objeto.owner = Handle::NULL;
    objeto.data = AssociativeData::DimensionAssociation(AssocDimensionAssociation {
        associativity: 3,
        trans_space: false,
        rotated_type: 0,
        dimension: hc,
        references: [
            vec![referencia(l1, 1, Vector3::new(0.0, 0.0, 0.0))],
            vec![referencia(l2, 1, Vector3::new(100.0, 0.0, 0.0))],
            Vec::new(),
            Vec::new(),
        ],
    });
    doc.objects
        .insert(objeto.handle, ObjectType::Associative(objeto));
    doc
}

#[test]
fn cota_ligada_a_duas_linhas_vira_ligacao_por_id() {
    let doc = desenho(DxfVersion::AC1032);
    let dwg = gravar_dwg(&doc).expect("gravar dwg");
    let d = leitor_dwg::ler_desenho_bytes(dwg, &opcoes_de_teste()).expect("ler");
    assert!(d.documento.tem_associacao);
    let linhas: Vec<_> = d
        .documento
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Linha(_)))
        .map(|e| e.id)
        .collect();
    let cota = d
        .documento
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .expect("cota");
    assert_eq!(cota.ligacoes[0].entidade, Some(linhas[0]));
    assert_eq!(cota.ligacoes[1].entidade, Some(linhas[1]));
    assert_eq!(cota.ligacoes[2].entidade, None);
    assert_eq!(cota.ligacoes[0].osnap, 1);
}

#[test]
fn oraculo_da_associacao_dwg_x_dxf() {
    let mut todas = Vec::new();
    for (versao, codigo, nome) in VERSOES {
        if *versao < DxfVersion::AC1021 {
            continue; // o DIMASSOC só existe do R2007 em diante
        }
        let doc = desenho(*versao);
        let dwg = gravar_dwg(&doc).expect("gravar dwg");
        let dxf = gravar_dxf(&doc).expect("gravar dxf");
        let d = leitor_dwg::ler_desenho_bytes(dwg, &opcoes_de_teste()).expect("ler dwg");
        let l = cad2d::ler_dxf(&dxf).expect("ler dxf");
        let mut a = serde_json::to_value(&d.documento).unwrap();
        let mut b = serde_json::to_value(&l.documento).unwrap();
        filtrar_formas(&mut a, &["linha", "cota"]);
        filtrar_formas(&mut b, &["linha", "cota"]);
        sem_grupos_de_impressao(&mut a);
        sem_grupos_de_impressao(&mut b);
        for x in diferencas(&a, &b, &["/tem_associacao"]) {
            todas.push(format!("[{codigo} {nome}] {x}"));
        }
        assert_eq!(
            d.documento.tem_associacao, l.documento.tem_associacao,
            "[{codigo}] tem_associacao"
        );
    }
    assert!(todas.is_empty(), "diferenças:\n{}", todas.join("\n"));
}
