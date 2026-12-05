//! HATCH: valores conhecidos da conversão e ida e volta pelo DXF do `cad2d`.

mod comum;

use acadrust::CadDocument;
use acadrust::entities::hatch::{
    BoundaryEdge, BoundaryPath, BoundaryPathFlags, CircularArcEdge, EllipticArcEdge, LineEdge,
    PolylineEdge, SplineEdge,
};
use acadrust::entities::{
    EntityType, Hatch, HatchPattern, HatchPatternLine, HatchPatternType, HatchStyleType,
};
use acadrust::types::{Handle, Vector2, Vector3};
use comum::comparar::{diferencas, filtrar_formas};
use leitor_dwg::converter;
use modelo::{BordaHachura, Forma2D, Hachura, Ponto2D};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

fn adicionar(doc: &mut CadDocument, h: Hatch) {
    doc.add_entity(EntityType::Hatch(Box::new(h)))
        .expect("hachura");
}

fn hachuras(doc: &CadDocument) -> (Vec<Hachura>, Vec<String>) {
    let c = converter(doc);
    let lista = c
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Hachura(h) => Some(h.clone()),
            _ => None,
        })
        .collect();
    (lista, c.avisos)
}

fn uma(h: Hatch) -> Hachura {
    let mut doc = CadDocument::new();
    adicionar(&mut doc, h);
    let (mut lista, _) = hachuras(&doc);
    assert_eq!(lista.len(), 1);
    lista.remove(0)
}

fn perto(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

fn caminho_com(flags: u32, arestas: Vec<BoundaryEdge>) -> BoundaryPath {
    let mut c = BoundaryPath::with_flags(BoundaryPathFlags::from_bits(flags));
    c.edges = arestas;
    c
}

fn polilinha_com_bojo() -> BoundaryPath {
    let mut p = PolylineEdge::new(Vec::new(), true);
    p.add_vertex(Vector2::new(0.0, 0.0), 0.0);
    p.add_vertex(Vector2::new(10.0, 0.0), 0.5);
    p.add_vertex(Vector2::new(10.0, 10.0), -0.25);
    caminho_com(3, vec![BoundaryEdge::Polyline(p)])
}

fn bordas_variadas() -> BoundaryPath {
    caminho_com(
        1,
        vec![
            BoundaryEdge::Line(LineEdge {
                start: Vector2::new(0.0, 0.0),
                end: Vector2::new(10.0, 0.0),
            }),
            BoundaryEdge::CircularArc(CircularArcEdge {
                center: Vector2::new(10.0, 5.0),
                radius: 5.0,
                start_angle: -FRAC_PI_2,
                end_angle: FRAC_PI_2,
                counter_clockwise: true,
            }),
            BoundaryEdge::EllipticArc(EllipticArcEdge {
                center: Vector2::new(5.0, 10.0),
                major_axis_endpoint: Vector2::new(5.0, 0.0),
                minor_axis_ratio: 0.5,
                start_angle: FRAC_PI_4,
                end_angle: 3.0 * FRAC_PI_4,
                counter_clockwise: false,
            }),
            BoundaryEdge::Spline(SplineEdge {
                degree: 2,
                rational: true,
                periodic: false,
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                control_points: vec![
                    Vector3::new(0.0, 10.0, 1.0),
                    Vector3::new(0.0, 5.0, 0.5),
                    Vector3::new(0.0, 0.0, 1.0),
                ],
                fit_points: vec![Vector2::new(1.0, 1.0)],
                start_tangent: Vector2::ZERO,
                end_tangent: Vector2::ZERO,
            }),
            BoundaryEdge::Spline(SplineEdge {
                degree: 1,
                rational: false,
                periodic: true,
                knots: vec![0.0, 0.0, 1.0, 1.0],
                control_points: vec![Vector3::new(1.0, 2.0, 1.0), Vector3::new(3.0, 4.0, 1.0)],
                fit_points: Vec::new(),
                start_tangent: Vector2::ZERO,
                end_tangent: Vector2::ZERO,
            }),
        ],
    )
}

fn padrao_com_linhas() -> Hatch {
    let mut padrao = HatchPattern::new("ANSI31");
    padrao.add_line(HatchPatternLine {
        angle: FRAC_PI_4,
        base_point: Vector2::new(1.0, 2.0),
        offset: Vector2::new(-3.0, 3.0),
        dash_lengths: vec![5.0, -2.5, 0.0],
    });
    padrao.add_line(HatchPatternLine {
        angle: 3.0 * FRAC_PI_4,
        base_point: Vector2::ZERO,
        offset: Vector2::new(0.0, 4.0),
        dash_lengths: Vec::new(),
    });
    let mut h = Hatch::with_pattern(padrao);
    h.pattern_angle = FRAC_PI_4;
    h.pattern_scale = 2.0;
    h.is_double = true;
    h.style = HatchStyleType::Outer;
    h.pattern_type = HatchPatternType::Custom;
    h.elevation = 7.5;
    h.seed_points = vec![Vector2::new(2.0, 3.0), Vector2::new(4.0, 5.0)];
    h.add_path(polilinha_com_bojo());
    h
}

#[test]
fn contorno_de_polilinha_com_bojo() {
    let mut h = Hatch::solid();
    h.add_path(polilinha_com_bojo());
    let r = uma(h);
    assert_eq!(r.contornos.len(), 1);
    let c = &r.contornos[0];
    assert_eq!(c.flags, 3);
    assert!(c.e_polilinha());
    assert!(c.fechado);
    assert!(c.bordas.is_empty());
    let v: Vec<(f64, f64, f64)> = c.vertices.iter().map(|v| (v.x, v.y, v.bojo)).collect();
    assert_eq!(
        v,
        vec![(0.0, 0.0, 0.0), (10.0, 0.0, 0.5), (10.0, 10.0, -0.25)]
    );
}

#[test]
fn polilinha_sem_bojo_e_aberta() {
    let mut h = Hatch::solid();
    let p = PolylineEdge::new(
        vec![
            Vector2::new(0.0, 0.0),
            Vector2::new(4.0, 0.0),
            Vector2::new(4.0, 4.0),
        ],
        false,
    );
    h.add_path(caminho_com(2, vec![BoundaryEdge::Polyline(p)]));
    let r = uma(h);
    let c = &r.contornos[0];
    assert_eq!(c.flags, 2);
    assert!(!c.fechado);
    assert_eq!(c.vertices.len(), 3);
    assert!(c.vertices.iter().all(|v| v.bojo == 0.0));
}

#[test]
fn bordas_de_linha_arco_elipse_e_spline() {
    let mut h = Hatch::solid();
    h.add_path(bordas_variadas());
    let r = uma(h);
    let c = &r.contornos[0];
    assert_eq!(c.flags, 1);
    assert!(c.fechado);
    assert!(c.vertices.is_empty());
    assert_eq!(c.bordas.len(), 5);
    assert_eq!(
        c.bordas[0],
        BordaHachura::Linha {
            inicio: Ponto2D::novo(0.0, 0.0),
            fim: Ponto2D::novo(10.0, 0.0)
        }
    );
    let BordaHachura::Arco {
        centro,
        raio,
        angulo_inicio,
        angulo_fim,
        anti_horario,
    } = &c.bordas[1]
    else {
        panic!("esperava arco");
    };
    assert_eq!(
        (*centro, *raio, *anti_horario),
        (Ponto2D::novo(10.0, 5.0), 5.0, true)
    );
    perto(*angulo_inicio, -90.0);
    perto(*angulo_fim, 90.0);
    // Elipse: o parâmetro vira ângulo circular (atan(0,5) = 26,565...; 180 - isso).
    let BordaHachura::Elipse {
        eixo_maior,
        razao,
        angulo_inicio,
        angulo_fim,
        anti_horario,
        ..
    } = &c.bordas[2]
    else {
        panic!("esperava elipse");
    };
    assert_eq!(
        (*eixo_maior, *razao, *anti_horario),
        (Ponto2D::novo(5.0, 0.0), 0.5, false)
    );
    perto(*angulo_inicio, 0.5_f64.atan().to_degrees());
    perto(*angulo_fim, 180.0 - 0.5_f64.atan().to_degrees());
    // Spline racional: pesos em z; pontos de ajuste ficam de fora (o leitor de DXF os descarta).
    let BordaHachura::Spline {
        grau,
        racional,
        periodica,
        nos,
        controle,
        pesos,
    } = &c.bordas[3]
    else {
        panic!("esperava spline");
    };
    assert_eq!((*grau, *racional, *periodica), (2, true, false));
    assert_eq!(nos, &vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    assert_eq!(
        controle,
        &vec![
            Ponto2D::novo(0.0, 10.0),
            Ponto2D::novo(0.0, 5.0),
            Ponto2D::novo(0.0, 0.0)
        ]
    );
    assert_eq!(pesos, &vec![1.0, 0.5, 1.0]);
    // Spline não racional: sem pesos.
    let BordaHachura::Spline {
        racional,
        periodica,
        pesos,
        controle,
        ..
    } = &c.bordas[4]
    else {
        panic!("esperava spline");
    };
    assert_eq!((*racional, *periodica, controle.len()), (false, true, 2));
    assert!(pesos.is_empty());
}

#[test]
fn elipse_com_volta_inteira_fica_na_mesma_volta() {
    // Parâmetro de 424 graus (uma volta e 64): o ângulo circular fica na mesma volta.
    let mut h = Hatch::solid();
    h.add_path(caminho_com(
        1,
        vec![BoundaryEdge::EllipticArc(EllipticArcEdge {
            center: Vector2::ZERO,
            major_axis_endpoint: Vector2::new(2.0, 0.0),
            minor_axis_ratio: 0.5,
            start_angle: 0.0,
            end_angle: 424.0_f64.to_radians(),
            counter_clockwise: true,
        })],
    ));
    let r = uma(h);
    let BordaHachura::Elipse { angulo_fim, .. } = &r.contornos[0].bordas[0] else {
        panic!("esperava elipse");
    };
    let esperado = (424.0_f64.to_radians().sin() * 0.5)
        .atan2(424.0_f64.to_radians().cos())
        .to_degrees()
        + 360.0;
    perto(*angulo_fim, esperado);
    assert!(*angulo_fim > 360.0);
}

#[test]
fn padrao_com_linhas_estilo_e_sementes() {
    let r = uma(padrao_com_linhas());
    assert_eq!(r.nome_padrao, "ANSI31");
    assert!(!r.solida);
    assert!(!r.associativa);
    assert_eq!((r.estilo, r.tipo_padrao), (1, 2));
    assert!(r.dupla);
    assert_eq!(r.escala, 2.0);
    perto(r.angulo, 45.0);
    assert_eq!(r.elevacao, 7.5);
    assert_eq!(
        r.sementes,
        vec![Ponto2D::novo(2.0, 3.0), Ponto2D::novo(4.0, 5.0)]
    );
    assert_eq!(r.linhas.len(), 2);
    perto(r.linhas[0].angulo, 45.0);
    assert_eq!(r.linhas[0].base, Ponto2D::novo(1.0, 2.0));
    assert_eq!(r.linhas[0].deslocamento, Ponto2D::novo(-3.0, 3.0));
    assert_eq!(r.linhas[0].tracos, vec![5.0, -2.5, 0.0]);
    perto(r.linhas[1].angulo, 135.0);
    assert!(r.linhas[1].tracos.is_empty());
}

#[test]
fn solida_nao_tem_linhas_nem_angulo() {
    let mut h = Hatch::solid();
    h.pattern_angle = 1.0;
    h.pattern_scale = 5.0;
    h.is_double = true;
    h.pattern.add_line(HatchPatternLine {
        angle: 0.0,
        base_point: Vector2::ZERO,
        offset: Vector2::new(0.0, 1.0),
        dash_lengths: Vec::new(),
    });
    h.add_path(polilinha_com_bojo());
    let r = uma(h);
    assert!(r.solida);
    assert_eq!(r.nome_padrao, "SOLID");
    assert!(r.linhas.is_empty());
    assert_eq!((r.angulo, r.escala, r.dupla), (0.0, 1.0, false));
}

#[test]
fn associativa_avisa_uma_vez_e_perde_a_associacao() {
    let mut doc = CadDocument::new();
    for _ in 0..2 {
        let mut h = Hatch::solid();
        h.is_associative = true;
        let mut c = polilinha_com_bojo();
        c.add_boundary_handle(Handle::new(0x2A));
        h.add_path(c);
        adicionar(&mut doc, h);
    }
    let (lista, avisos) = hachuras(&doc);
    assert_eq!(lista.len(), 2);
    assert!(lista.iter().all(|h| !h.associativa));
    let texto = "Hachura associativa lida sem associação (não acompanha mais o contorno).";
    assert_eq!(avisos.iter().filter(|a| a.as_str() == texto).count(), 1);
}

#[test]
fn mpolygon_nao_e_convertido() {
    let mut doc = CadDocument::new();
    let mut h = Hatch::solid();
    h.is_mpolygon = true;
    h.add_path(polilinha_com_bojo());
    adicionar(&mut doc, h);
    let c = converter(&doc);
    assert!(c.documento.modelo.is_empty());
    assert!(
        c.avisos.iter().any(|a| a.contains("MPOLYGON: 1")),
        "{:?}",
        c.avisos
    );
}

#[test]
fn ida_e_volta_pelo_dxf() {
    let mut doc = CadDocument::new();
    let mut a = padrao_com_linhas();
    a.add_path(bordas_variadas());
    adicionar(&mut doc, a);
    let mut b = Hatch::solid();
    b.add_path(polilinha_com_bojo());
    b.seed_points = vec![Vector2::new(1.0, 1.0)];
    adicionar(&mut doc, b);
    let c = converter(&doc);
    assert_eq!(c.documento.modelo.len(), 2, "{:?}", c.avisos);

    let dxf = cad2d::gravar_dxf(&c.documento).expect("gravar dxf");
    let lido = cad2d::ler_dxf(&dxf.bytes).expect("ler dxf");
    let mut x = serde_json::to_value(&c.documento).unwrap();
    let mut y = serde_json::to_value(&lido.documento).unwrap();
    filtrar_formas(&mut x, &["hachura"]);
    filtrar_formas(&mut y, &["hachura"]);
    // Só as entidades do modelo: o resto do documento (folhas, versão) é de outros testes.
    let dif = diferencas(&x["modelo"], &y["modelo"], &[]);
    assert!(dif.is_empty(), "diferenças:\n{}", dif.join("\n"));
}
