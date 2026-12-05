//! Desenho "rico" do oráculo: o que o desenho básico de `documento_de_teste` não tem (texto
//! girado, inclinado e espelhado, alinhamentos, atributos, camadas desligada e congelada,
//! hachura com elipse, POLYLINE antiga com larguras e bojo, janelas com giro). Tudo sintético.

use acadrust::entities::hatch::{
    BoundaryEdge, BoundaryPath, CircularArcEdge, EllipticArcEdge, LineEdge, PolylineEdge,
};
use acadrust::entities::{
    Arc, AttributeDefinition, AttributeEntity, Circle, EntityType, Hatch, HatchPattern,
    HatchPatternLine, HorizontalAlignment, Insert, Line, MText, Polyline2D, Text,
    TextHorizontalAlignment, TextVerticalAlignment, Vertex2D, VerticalAlignment, Viewport,
};
use acadrust::tables::{Layer, TextStyle};
use acadrust::types::{Color, DxfVersion, LineWeight, Vector2, Vector3};
use acadrust::{BlockRecord, CadDocument, TableEntry};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6};

fn p(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

/// Desenho "rico": o que o desenho do oráculo do PR não tem.
pub fn documento_rico(versao: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(versao);

    // Camadas: desligada, congelada; estilo de texto inclinado.
    let mut desligada = Layer::new("Desligada");
    desligada.flags.off = true;
    desligada.color = Color::Index(3);
    doc.layers.add(desligada).expect("camada desligada");
    let mut congelada = Layer::new("Congelada");
    congelada.flags.frozen = true;
    congelada.line_weight = LineWeight::Value(50);
    doc.layers.add(congelada).expect("camada congelada");
    let mut estilo = TextStyle::new("Inclinado");
    estilo.oblique_angle = 15f64.to_radians();
    estilo.width_factor = 0.8;
    doc.text_styles.add(estilo).expect("estilo de texto");

    // 1. TEXT girado, inclinado, alinhado ao centro/meio, espelhado em X.
    let mut t = Text::with_value("A", Vector3::new(10.0, 20.0, 0.0));
    t.height = 2.5;
    t.rotation = FRAC_PI_6; // 30 graus
    t.oblique_angle = 10f64.to_radians();
    t.width_factor = 0.75;
    t.horizontal_alignment = TextHorizontalAlignment::Center;
    t.vertical_alignment = TextVerticalAlignment::Middle;
    t.alignment_point = Some(Vector3::new(15.0, 22.0, 0.0));
    t.generation_flags = 2;
    t.style = "Inclinado".into();
    let mut t = EntityType::Text(t);
    t.common_mut().layer = "Desligada".into();
    t.common_mut().linetype = "ByBlock".into();
    t.common_mut().color = Color::Rgb {
        r: 200,
        g: 10,
        b: 30,
    };
    t.common_mut().line_weight = LineWeight::Value(35);
    doc.add_entity(t).expect("texto");

    // 2. MTEXT girado 45 graus, anexo meio/centro.
    let mut m = MText::with_value("B\\PC", Vector3::new(30.0, 40.0, 0.0));
    m.height = 2.0;
    m.rotation = FRAC_PI_4;
    m.attachment_point = acadrust::entities::AttachmentPoint::MiddleCenter;
    m.rectangle_width = 33.0;
    m.line_spacing_factor = 1.5;
    doc.add_entity(EntityType::MText(Box::new(m)))
        .expect("mtext");

    // 3. Bloco com ATTDEF alinhado e girado; INSERT espelhado (x = -1), z = 3, com ATTRIB
    //    alinhado e girado.
    let mut registro = BlockRecord::new("Porta");
    let dono = doc.allocate_handle();
    registro.set_handle(dono);
    registro.block_entity_handle = doc.allocate_handle();
    registro.block_end_handle = doc.allocate_handle();
    registro.base_point = Vector3::new(1.0, 2.0, 0.0);
    doc.block_records.add(registro).expect("bloco");
    let mut l = EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0));
    l.common_mut().owner_handle = dono;
    doc.add_entity(l).expect("linha do bloco");
    let mut d = AttributeDefinition::new("COD".into(), "Código".into(), "X".into());
    d.height = 2.0;
    d.rotation = FRAC_PI_6;
    d.horizontal_alignment = HorizontalAlignment::Center;
    d.vertical_alignment = VerticalAlignment::Middle;
    d.insertion_point = Vector3::new(1.0, 1.0, 0.0);
    d.alignment_point = Vector3::new(5.0, 1.0, 0.0);
    let mut d = EntityType::AttributeDefinition(d);
    d.common_mut().owner_handle = dono;
    doc.add_entity(d).expect("attdef");
    let mut ins = Insert::new("Porta", Vector3::new(100.0, 100.0, 0.0));
    ins.set_scale_unchecked(-1.0, 2.0, 3.0);
    ins.rotation = 20f64.to_radians();
    let mut a = AttributeEntity::new("COD".to_string(), "P-01".to_string());
    a.height = 2.0;
    a.rotation = 40f64.to_radians();
    a.horizontal_alignment = HorizontalAlignment::Right;
    a.vertical_alignment = VerticalAlignment::Top;
    a.insertion_point = Vector3::new(101.0, 101.0, 0.0);
    a.alignment_point = Vector3::new(108.0, 103.0, 0.0);
    a.text_generation_flags = 4;
    ins.attributes.push(a);
    doc.add_entity(EntityType::Insert(ins)).expect("insert");

    // 4. ARC com normal (0, 0, -1) (no WCS, sentido horário).
    let mut arco = Arc::from_coords(50.0, 50.0, 0.0, 10.0, 0.3, 2.0);
    arco.normal = Vector3::new(0.0, 0.0, -1.0);
    doc.add_entity(EntityType::Arc(arco)).expect("arco");
    // Círculo com espessura de linha por bloco.
    let mut c = EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 5.0));
    c.common_mut().line_weight = LineWeight::ByBlock;
    c.common_mut().color = Color::ByBlock;
    doc.add_entity(c).expect("círculo");

    // 5. HATCH com padrão (ângulo 45, escala 2) e bordas: arco horário e elipse parcial.
    let mut padrao = HatchPattern::new("ANSI31");
    padrao.add_line(HatchPatternLine {
        angle: FRAC_PI_4,
        base_point: Vector2::new(0.0, 0.0),
        offset: Vector2::new(-2.2, 2.2),
        dash_lengths: vec![],
    });
    let mut h = Hatch::with_pattern(padrao);
    h.pattern_angle = FRAC_PI_4;
    h.pattern_scale = 2.0;
    h.is_solid = false;
    let mut laco = BoundaryPath::new();
    laco.add_edge(BoundaryEdge::Line(LineEdge {
        start: Vector2::new(0.0, 0.0),
        end: Vector2::new(20.0, 0.0),
    }));
    laco.add_edge(BoundaryEdge::CircularArc(CircularArcEdge {
        center: Vector2::new(20.0, 10.0),
        radius: 10.0,
        start_angle: FRAC_PI_2,
        end_angle: 1.3 * std::f64::consts::PI,
        counter_clockwise: false,
    }));
    laco.add_edge(BoundaryEdge::EllipticArc(EllipticArcEdge {
        center: Vector2::new(10.0, 20.0),
        major_axis_endpoint: Vector2::new(10.0, 0.0),
        minor_axis_ratio: 0.4,
        start_angle: 0.3,
        end_angle: 2.4,
        counter_clockwise: true,
    }));
    h.add_path(laco);
    let mut laco2 = BoundaryPath::new();
    laco2.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(
        vec![
            Vector2::new(40.0, 0.0),
            Vector2::new(60.0, 0.0),
            Vector2::new(60.0, 20.0),
        ],
        true,
    )));
    h.add_path(laco2);
    doc.add_entity(EntityType::Hatch(Box::new(h)))
        .expect("hachura");

    // 6. POLYLINE 2D antiga com larguras e bojo.
    let mut pl = Polyline2D::new();
    pl.add_vertex(
        Vertex2D::new(p(0.0, 0.0))
            .with_width(1.0, 2.0)
            .with_bulge(0.5),
    );
    pl.add_vertex(Vertex2D::new(p(10.0, 0.0)).with_width(2.0, 0.5));
    pl.add_vertex(Vertex2D::new(p(10.0, 10.0)));
    pl.close();
    doc.add_entity(EntityType::Polyline2D(pl))
        .expect("polyline 2d");

    // 7. Uma segunda folha com duas janelas (giro, camada congelada na janela).
    doc.add_layout("Folha B").expect("layout");
    for (k, giro) in [(0.0f64, 0.0f64), (1.0, 30.0)] {
        let mut vp = Viewport::new();
        vp.center = Vector3::new(100.0 + 150.0 * k, 100.0, 0.0);
        vp.width = 120.0;
        vp.height = 80.0;
        vp.id = 2 + k as i16;
        vp.view_center = Vector3::new(50.0, 50.0, 0.0);
        vp.view_height = 200.0;
        vp.twist_angle = giro.to_radians();
        doc.add_entity_to_layout(EntityType::Viewport(Box::new(vp)), "Folha B")
            .expect("janela");
    }
    doc
}
