//! Peças comuns dos testes: gerador de desenho sintético e gravação em DWG e DXF.
//!
//! Tudo aqui é sintético (nenhum arquivo de pessoa).
#![allow(dead_code)]

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

use acadrust::entities::hatch::{BoundaryEdge, BoundaryPath, PolylineEdge};
use acadrust::entities::{
    Arc, AttributeDefinition, AttributeEntity, Circle, Dimension, DimensionLinear, Ellipse,
    EntityType, Hatch, Insert, Line, LwPolyline, MText, Spline, Text,
};
use acadrust::types::{DxfVersion, Vector2, Vector3};
use acadrust::{BlockRecord, CadDocument, DwgWriter, DxfReader, DxfWriter, TableEntry};
use leitor_dwg::Opcoes;

/// Versões de DWG exercitadas: (versão da `acadrust`, código do cabeçalho, nome).
pub const VERSOES: &[(DxfVersion, &str, &str)] = &[
    (DxfVersion::AC1012, "AC1012", "R13"),
    (DxfVersion::AC1014, "AC1014", "R14"),
    (DxfVersion::AC1015, "AC1015", "2000"),
    (DxfVersion::AC1018, "AC1018", "2004"),
    (DxfVersion::AC1021, "AC1021", "2007"),
    (DxfVersion::AC1024, "AC1024", "2010"),
    (DxfVersion::AC1027, "AC1027", "2013"),
    (DxfVersion::AC1032, "AC1032", "2018"),
];

pub mod amostras;
pub mod comparar;
pub mod ponte;
#[allow(dead_code)]
pub mod rico;

/// Opções padrão do produto, mas sem a trava de leituras simultâneas: os testes de um mesmo
/// binário rodam em paralelo (e alguns deixam threads soltas de propósito), e a trava de 1
/// leitura por processo faria um teste esbarrar no outro. A trava é testada em `ocupado.rs`,
/// um binário com um único teste.
pub fn opcoes_padrao() -> Opcoes {
    Opcoes {
        leituras_simultaneas_maximas: usize::MAX,
        ..Opcoes::default()
    }
}

/// Opções para testes: limites do produto, mas com o total descomprimido menor para uma
/// leitura de arquivo estragado não alocar absurdos no CI.
pub fn opcoes_de_teste() -> Opcoes {
    Opcoes {
        total_descomprimido_maximo: 256 * 1024 * 1024,
        ..opcoes_padrao()
    }
}

fn pontos(valores: &[(f64, f64)]) -> Vec<Vector2> {
    valores.iter().map(|&(x, y)| Vector2::new(x, y)).collect()
}

/// Desenho sintético: linhas, círculos, arcos, polilinha leve, texto, mtext, elipse, spline,
/// hachura, cota linear e um bloco ("Gaveta") com atributo, inserido duas vezes.
pub fn documento_de_teste(versao: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(versao);

    // Bloco com um círculo, uma linha e uma definição de atributo.
    let mut registro = BlockRecord::new("Gaveta");
    let dono = doc.allocate_handle();
    registro.set_handle(dono);
    registro.block_entity_handle = doc.allocate_handle();
    registro.block_end_handle = doc.allocate_handle();
    doc.block_records.add(registro).expect("registro do bloco");
    let mut circulo = EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 10.0));
    circulo.common_mut().owner_handle = dono;
    doc.add_entity(circulo).expect("círculo do bloco");
    let mut linha = EntityType::Line(Line::from_coords(-10.0, 0.0, 0.0, 10.0, 0.0, 0.0));
    linha.common_mut().owner_handle = dono;
    doc.add_entity(linha).expect("linha do bloco");
    let mut definicao = AttributeDefinition::new("COD".into(), "Código".into(), "X1".into());
    definicao.height = 2.5;
    let mut definicao = EntityType::AttributeDefinition(definicao);
    definicao.common_mut().owner_handle = dono;
    doc.add_entity(definicao).expect("atributo do bloco");

    // Geometria simples no modelo.
    for i in 0..5 {
        let y = f64::from(i) * 100.0;
        doc.add_entity(EntityType::Line(Line::from_coords(
            0.0,
            y,
            0.0,
            1200.0 + y,
            y + 50.0,
            0.0,
        )))
        .expect("linha");
    }
    for i in 0..3 {
        let x = f64::from(i) * 300.0;
        doc.add_entity(EntityType::Circle(Circle::from_coords(
            x,
            20.0,
            0.0,
            15.5 + x,
        )))
        .expect("círculo");
    }
    for i in 0..3 {
        let x = f64::from(i) * 50.0;
        doc.add_entity(EntityType::Arc(Arc::from_coords(
            x,
            x + 1.0,
            0.0,
            25.0,
            0.25 * f64::from(i),
            std::f64::consts::PI / 2.0 + f64::from(i),
        )))
        .expect("arco");
    }
    let mut polilinha = LwPolyline::from_points(pontos(&[
        (0.0, 0.0),
        (600.0, 0.0),
        (600.0, 400.0),
        (0.0, 400.0),
    ]));
    polilinha.is_closed = true;
    polilinha.vertices[1].bulge = 0.5;
    doc.add_entity(EntityType::LwPolyline(polilinha))
        .expect("polilinha");

    let mut texto = Text::with_value("Prateleira 18mm", Vector3::new(10.0, 20.0, 0.0));
    texto.height = 3.5;
    doc.add_entity(EntityType::Text(texto)).expect("texto");
    let mut mtext = MText::with_value("Corte\\Pcom serra", Vector3::new(30.0, 40.0, 0.0));
    mtext.height = 2.5;
    doc.add_entity(EntityType::MText(Box::new(mtext)))
        .expect("mtext");

    doc.add_entity(EntityType::Ellipse(Ellipse::from_center_axes(
        Vector3::new(50.0, 50.0, 0.0),
        Vector3::new(40.0, 0.0, 0.0),
        0.5,
    )))
    .expect("elipse");
    doc.add_entity(EntityType::Spline(Spline::from_control_points(
        3,
        vec![
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(5.0, 10.0, 0.0),
            Vector3::new(10.0, 0.0, 0.0),
            Vector3::new(15.0, 10.0, 0.0),
        ],
    )))
    .expect("spline");

    let mut hachura = Hatch::solid();
    let mut laco = BoundaryPath::new();
    laco.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        pontos(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]),
        true,
    )));
    hachura.add_path(laco);
    doc.add_entity(EntityType::Hatch(Box::new(hachura)))
        .expect("hachura");

    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Linear(
        DimensionLinear::new(Vector3::new(0.0, 0.0, 0.0), Vector3::new(100.0, 0.0, 0.0)),
    ))))
    .expect("cota");

    // Duas inserções do bloco, a primeira com atributo e escala.
    let mut primeira = Insert::new("Gaveta", Vector3::new(500.0, 500.0, 0.0));
    primeira.set_x_scale(2.0);
    primeira.set_y_scale(2.0);
    primeira.rotation = 0.5;
    primeira
        .attributes
        .push(AttributeEntity::new("COD".to_string(), "G-01".to_string()));
    doc.add_entity(EntityType::Insert(primeira))
        .expect("inserção 1");
    doc.add_entity(EntityType::Insert(Insert::new(
        "Gaveta",
        Vector3::new(800.0, 500.0, 0.0),
    )))
    .expect("inserção 2");
    doc
}

/// O desenho de teste mais `extras` entidades de cada tipo simples (linha, círculo, arco,
/// texto, polilinha), para o arquivo ter vários milhares de bytes de objetos.
pub fn documento_grande(versao: DxfVersion, extras: usize) -> CadDocument {
    let mut doc = documento_de_teste(versao);
    for i in 0..extras {
        let x = i as f64 * 3.0;
        doc.add_entity(EntityType::Line(Line::from_coords(
            x,
            0.0,
            0.0,
            x + 1.0,
            7.0,
            0.0,
        )))
        .expect("linha");
        doc.add_entity(EntityType::Circle(Circle::from_coords(x, 5.0, 0.0, 2.0)))
            .expect("círculo");
        doc.add_entity(EntityType::Arc(Arc::from_coords(
            x, 9.0, 0.0, 3.0, 0.1, 2.0,
        )))
        .expect("arco");
        doc.add_entity(EntityType::Text(Text::with_value(
            format!("peça {i}"),
            Vector3::new(x, 12.0, 0.0),
        )))
        .expect("texto");
        doc.add_entity(EntityType::LwPolyline(LwPolyline::from_points(pontos(&[
            (x, 0.0),
            (x + 1.0, 1.0),
            (x + 2.0, 0.0),
        ]))))
        .expect("polilinha");
    }
    doc
}

/// Desenho de R12 (AC1009) com `quantidade` linhas e círculos. Só isso: o gravador da `acadrust`
/// não grava o `documento_de_teste` em R12 (falha com "R12 entity references missing table
/// entry", limite do gravador e não do leitor), mas grava linhas e círculos.
pub fn documento_r12(quantidade: usize) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1009);
    for i in 0..quantidade {
        let x = i as f64 * 3.0;
        doc.add_entity(EntityType::Line(Line::from_coords(
            x,
            0.0,
            0.0,
            x + 1.0,
            7.0,
            0.0,
        )))
        .expect("linha");
        doc.add_entity(EntityType::Circle(Circle::from_coords(x, 5.0, 0.0, 2.0)))
            .expect("círculo");
    }
    doc
}

/// Grava em DWG. Panic do gravador vira erro de texto (achado, não derrubada do teste).
pub fn gravar_dwg(documento: &CadDocument) -> Result<Vec<u8>, String> {
    match catch_unwind(AssertUnwindSafe(|| DwgWriter::write_to_vec(documento))) {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(e)) => Err(format!("o gravador de DWG devolveu erro: {e}")),
        Err(_) => Err("o gravador de DWG deu panic".to_string()),
    }
}

/// Grava em DXF (texto).
pub fn gravar_dxf(documento: &CadDocument) -> Result<Vec<u8>, String> {
    match catch_unwind(AssertUnwindSafe(|| {
        DxfWriter::new(documento).write_to_vec()
    })) {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(e)) => Err(format!("o gravador de DXF devolveu erro: {e}")),
        Err(_) => Err("o gravador de DXF deu panic".to_string()),
    }
}

/// Lê um DXF com a `acadrust`.
pub fn ler_dxf(bytes: Vec<u8>) -> Result<CadDocument, String> {
    let leitor =
        DxfReader::from_reader(Cursor::new(bytes)).map_err(|e| format!("DXF não abriu: {e}"))?;
    match catch_unwind(AssertUnwindSafe(|| leitor.read())) {
        Ok(Ok(doc)) => Ok(doc),
        Ok(Err(e)) => Err(format!("leitura do DXF falhou: {e}")),
        Err(_) => Err("leitura do DXF deu panic".to_string()),
    }
}
