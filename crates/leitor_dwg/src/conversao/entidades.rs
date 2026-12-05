//! Propriedades comuns e as entidades de forma simples (LINE, CIRCLE, ARC, POINT, SOLID,
//! LWPOLYLINE e POLYLINE 2D). O despacho para as outras (texto, hachura, cota...) também fica
//! aqui.

use acadrust::Color;
use acadrust::entities::polyline::Polyline2D;
use acadrust::entities::{EntityCommon, EntityType};
use acadrust::types::Vector3;
use modelo::{
    Arco, Circulo, Entidade2D, Forma2D, Linha, Polilinha, PontoCad, Propriedades, Solido,
    VerticePoli,
};

use super::tabelas::espessura;
use super::{Ctx, graus, v3};
use acadrust::Entity;

/// A normal padrão do plano (a extrusão de quem não tem normal).
const NORMAL_Z: Vector3 = Vector3 {
    x: 0.0,
    y: 0.0,
    z: 1.0,
};

/// Cor do DWG -> `(cor, cor_rgb)` do documento (ACI; 0 por bloco, 256 por camada).
pub(crate) fn cor(cor: &Color) -> (i32, Option<u32>) {
    match cor {
        Color::ByLayer | Color::None => (modelo::COR_POR_CAMADA, None),
        Color::ByBlock => (modelo::COR_POR_BLOCO, None),
        Color::Index(n) => (i32::from(*n), None),
        Color::Rgb { r, g, b } => (
            i32::from(cor.approximate_index()),
            Some(u32::from_be_bytes([0, *r, *g, *b])),
        ),
    }
}

impl Ctx<'_> {
    /// Propriedades comuns da entidade. O DWG anterior ao R2000 não tem espessura de linha: a
    /// leitura do DXF desse tempo dá "por camada", e a conversão também.
    pub(crate) fn propriedades(&self, comuns: &EntityCommon, normal: &Vector3) -> Propriedades {
        propriedades(comuns, normal, self.espessura_antiga)
    }
}

/// Propriedades comuns da entidade (ver [`Ctx::propriedades`]).
fn propriedades(comuns: &EntityCommon, normal: &Vector3, sem_espessura: bool) -> Propriedades {
    let (c, rgb) = cor(&comuns.color);
    let mut tipo_linha = comuns.linetype.clone();
    if tipo_linha.eq_ignore_ascii_case("ByLayer") {
        tipo_linha.clear();
    }
    Propriedades {
        camada: comuns.layer.clone(),
        cor: c,
        cor_rgb: rgb,
        tipo_linha,
        escala_tipo: comuns.linetype_scale,
        espessura: if sem_espessura {
            modelo::ESPESSURA_POR_CAMADA
        } else {
            espessura(&comuns.line_weight)
        },
        invisivel: comuns.invisible,
        extrusao: v3(normal),
    }
}

impl Ctx<'_> {
    /// Converte uma entidade do DWG na forma do documento, com as propriedades comuns.
    pub(super) fn forma_da_entidade(&mut self, e: &EntityType) -> Option<Entidade2D> {
        let (forma, normal) = match e {
            EntityType::Line(l) => (
                Forma2D::Linha(Linha {
                    inicio: v3(&l.start),
                    fim: v3(&l.end),
                }),
                l.normal,
            ),
            EntityType::Circle(c) => (
                Forma2D::Circulo(Circulo {
                    centro: v3(&c.center),
                    raio: c.radius,
                }),
                c.normal,
            ),
            EntityType::Arc(a) => (
                Forma2D::Arco(Arco {
                    centro: v3(&a.center),
                    raio: a.radius,
                    angulo_inicio: graus(a.start_angle),
                    angulo_fim: graus(a.end_angle),
                }),
                a.normal,
            ),
            EntityType::Point(p) => (
                Forma2D::Ponto(PontoCad {
                    posicao: v3(&p.location),
                }),
                p.normal,
            ),
            EntityType::Solid(s) if s.is_trace => {
                return self.trace(e, s);
            }
            EntityType::Solid(s) => (
                Forma2D::Solido(Solido {
                    cantos: [
                        v3(&s.first_corner),
                        v3(&s.second_corner),
                        v3(&s.third_corner),
                        v3(&s.fourth_corner),
                    ],
                }),
                s.normal,
            ),
            EntityType::LwPolyline(p) => (
                Forma2D::Polilinha(Polilinha {
                    vertices: p
                        .vertices
                        .iter()
                        .map(|v| VerticePoli {
                            x: v.location.x,
                            y: v.location.y,
                            largura_inicio: v.start_width,
                            largura_fim: v.end_width,
                            bojo: v.bulge,
                        })
                        .collect(),
                    fechada: p.is_closed,
                    largura_constante: p.constant_width,
                    elevacao: p.elevation,
                }),
                p.normal,
            ),
            EntityType::Polyline2D(p) => match polilinha_2d(p) {
                Some(forma) => (forma, p.normal),
                None => {
                    self.ignorar("POLYLINE");
                    return None;
                }
            },
            EntityType::Text(t) => (self.texto_simples(t), t.normal),
            EntityType::AttributeDefinition(d) => (self.definicao_de_atributo(d), d.normal),
            EntityType::MText(m) => (self.texto_multilinha(m), m.normal),
            EntityType::Insert(i) => (self.insercao(i), i.normal),
            EntityType::Hatch(h) => (self.hachura(h)?, h.normal),
            EntityType::Dimension(d) => (self.cota(d)?, d.base().normal),
            EntityType::Viewport(v) => (self.janela(v), NORMAL_Z),
            EntityType::Leader(l) => (self.chamada(l), l.normal),
            EntityType::Ellipse(el) => (self.elipse(el), el.normal),
            EntityType::Spline(s) => (self.spline(s), s.normal),
            EntityType::Face3D(f) => (self.face_3d(f), NORMAL_Z),
            EntityType::Ray(r) => (self.raio(r), NORMAL_Z),
            EntityType::XLine(x) => (self.linha_infinita(x), NORMAL_Z),
            // Marcas de bloco: não são desenho.
            EntityType::Block(_) | EntityType::BlockEnd(_) | EntityType::Seqend(_) => return None,
            outra => {
                self.ignorar(outra.entity_type());
                return None;
            }
        };
        Some(Entidade2D::com_propriedades(
            forma,
            self.propriedades(e.common(), &normal),
        ))
    }
}

/// POLYLINE 2D antiga como polilinha leve, se for simples (sem ajuste de curva, malha, 3D,
/// vértices de ajuste ou de spline): a mesma regra do leitor de DXF.
fn polilinha_2d(p: &Polyline2D) -> Option<Forma2D> {
    if p.flags.bits() & (2 | 4 | 8 | 16 | 32 | 64) != 0 {
        return None;
    }
    if p.vertices
        .iter()
        .any(|v| v.flags.bits() & (1 | 8 | 16 | 32 | 64 | 128) != 0)
    {
        return None;
    }
    Some(Forma2D::Polilinha(Polilinha {
        vertices: p
            .vertices
            .iter()
            .map(|v| VerticePoli {
                x: v.location.x,
                y: v.location.y,
                largura_inicio: v.start_width,
                largura_fim: v.end_width,
                bojo: v.bulge,
            })
            .collect(),
        fechada: p.flags.is_closed(),
        largura_constante: 0.0,
        elevacao: p.elevation,
    }))
}
