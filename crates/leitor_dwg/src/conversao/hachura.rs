//! HATCH: contornos (polilinha ou bordas), padrão, estilo e sementes.
//!
//! O resultado é o que `cad2d::ler_dxf` daria para o HATCH que o gravador de DXF da
//! `acadrust` escreve a partir do mesmo desenho: o que o DXF não grava (ângulo, escala, "dupla"
//! e linhas do padrão de uma hachura sólida; pontos de ajuste da spline; gradiente; associação)
//! não entra aqui também.

use std::f64::consts::TAU;

use acadrust::entities::hatch::{BoundaryEdge, BoundaryPath};
use acadrust::entities::{Hatch, HatchPatternLine};
use modelo::{BordaHachura, ContornoHachura, Forma2D, Hachura, LinhaPadrao, Ponto2D, VerticePoli};

use super::{Ctx, p2};

/// O mesmo que a leitura do DXF espera quando o contorno não tem bojo (`|z| <= 1e-10`).
const LIMITE_BOJO: f64 = 1e-10;

/// Radianos -> graus como o gravador de DXF da `acadrust` escolhe (o valor cujo `to_radians`
/// devolve exatamente os radianos, se existir a poucos passos), para que o resultado seja
/// idêntico ao do arquivo DXF.
fn graus_dxf(radianos: f64) -> f64 {
    let graus = radianos.to_degrees();
    if !graus.is_finite() || graus.to_radians() == radianos {
        return graus;
    }
    let (mut abaixo, mut acima) = (graus, graus);
    for _ in 0..4 {
        acima = acima.next_up();
        if acima.to_radians() == radianos {
            return acima;
        }
        abaixo = abaixo.next_down();
        if abaixo.to_radians() == radianos {
            return abaixo;
        }
    }
    graus
}

/// Move `valor` por voltas inteiras até ficar na mesma volta de `referencia`.
fn mesma_volta(valor: f64, referencia: f64) -> f64 {
    valor + ((referencia - valor) / TAU).round() * TAU
}

/// Parâmetro da elipse (o que o DWG guarda) -> ângulo circular (grupos 50/51 do DXF).
fn parametro_para_angulo(razao: f64, parametro: f64) -> f64 {
    if !(razao > 0.0 && razao.is_finite() && parametro.is_finite()) {
        return parametro;
    }
    let angulo = (parametro.sin() * razao).atan2(parametro.cos());
    mesma_volta(angulo, parametro)
}

fn linha_do_padrao(l: &HatchPatternLine) -> LinhaPadrao {
    LinhaPadrao {
        angulo: graus_dxf(l.angle),
        base: p2(&l.base_point),
        deslocamento: p2(&l.offset),
        tracos: l.dash_lengths.clone(),
    }
}

fn borda(e: &BoundaryEdge) -> Option<BordaHachura> {
    Some(match e {
        BoundaryEdge::Line(l) => BordaHachura::Linha {
            inicio: p2(&l.start),
            fim: p2(&l.end),
        },
        BoundaryEdge::CircularArc(a) => BordaHachura::Arco {
            centro: p2(&a.center),
            raio: a.radius,
            angulo_inicio: graus_dxf(a.start_angle),
            angulo_fim: graus_dxf(a.end_angle),
            anti_horario: a.counter_clockwise,
        },
        BoundaryEdge::EllipticArc(el) => BordaHachura::Elipse {
            centro: p2(&el.center),
            eixo_maior: p2(&el.major_axis_endpoint),
            razao: el.minor_axis_ratio,
            angulo_inicio: graus_dxf(parametro_para_angulo(el.minor_axis_ratio, el.start_angle)),
            angulo_fim: graus_dxf(parametro_para_angulo(el.minor_axis_ratio, el.end_angle)),
            anti_horario: el.counter_clockwise,
        },
        BoundaryEdge::Spline(s) => BordaHachura::Spline {
            grau: s.degree,
            racional: s.rational,
            periodica: s.periodic,
            nos: s.knots.clone(),
            controle: s
                .control_points
                .iter()
                .map(|p| Ponto2D::novo(p.x, p.y))
                .collect(),
            // O peso fica em `z`; só vai para o DXF (e para o documento) se for racional.
            pesos: if s.rational {
                s.control_points.iter().map(|p| p.z).collect()
            } else {
                Vec::new()
            },
        },
        BoundaryEdge::Polyline(_) => return None,
    })
}

fn contorno(c: &BoundaryPath) -> ContornoHachura {
    let polilinha = c.edges.iter().find_map(|e| match e {
        BoundaryEdge::Polyline(p) => Some(p),
        _ => None,
    });
    let mut flags = c.flags.bits() as i32;
    // Uma polilinha dentro de um contorno sem o bit 2 (montado à mão) é lida como polilinha.
    if polilinha.is_some() {
        flags |= 2;
    }
    if flags & 2 == 0 {
        return ContornoHachura {
            flags,
            vertices: Vec::new(),
            fechado: true,
            bordas: c.edges.iter().filter_map(borda).collect(),
        };
    }
    // Contorno em polilinha: só a primeira polilinha conta (é a que o DXF grava inteira).
    let Some(p) = polilinha else {
        return ContornoHachura {
            flags,
            ..ContornoHachura::default()
        };
    };
    let com_bojo = p.vertices.iter().any(|v| v.z.abs() > LIMITE_BOJO);
    ContornoHachura {
        flags,
        vertices: p
            .vertices
            .iter()
            .map(|v| VerticePoli {
                x: v.x,
                y: v.y,
                bojo: if com_bojo { v.z } else { 0.0 },
                ..VerticePoli::default()
            })
            .collect(),
        fechado: p.is_closed,
        bordas: Vec::new(),
    }
}

impl Ctx<'_> {
    pub(super) fn hachura(&mut self, h: &Hatch) -> Option<Forma2D> {
        if h.is_mpolygon {
            self.ignorar("MPOLYGON");
            return None;
        }
        let mut r = Hachura {
            nome_padrao: h.pattern.name.clone(),
            solida: h.is_solid,
            associativa: false,
            estilo: h.style as i32,
            tipo_padrao: h.pattern_type as i32,
            // Hachura sólida: o DXF não grava ângulo, escala, "dupla" nem linhas.
            angulo: 0.0,
            escala: 1.0,
            dupla: false,
            elevacao: h.elevation,
            contornos: h.paths.iter().map(contorno).collect(),
            linhas: Vec::new(),
            sementes: h.seed_points.iter().map(p2).collect(),
        };
        if !h.is_solid {
            r.angulo = graus_dxf(h.pattern_angle);
            r.escala = h.pattern_scale;
            r.dupla = h.is_double;
            r.linhas = h.pattern.lines.iter().map(linha_do_padrao).collect();
        }
        // O gravador de DXF só marca como associativa a que tem objeto de origem.
        let com_origem = h
            .paths
            .iter()
            .any(|c| c.boundary_handles.iter().any(|b| !b.is_null()));
        if h.is_associative && com_origem {
            self.avisar("Hachura associativa lida sem associação (não acompanha mais o contorno).");
        }
        Some(Forma2D::Hachura(r))
    }
}
