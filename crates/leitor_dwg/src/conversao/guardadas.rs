//! ELLIPSE, SPLINE, 3DFACE, RAY, XLINE e TRACE: o documento não as interpreta, guarda os
//! grupos do DXF e regrava como vieram ([`Forma2D::Guardada`]). Os grupos são os mesmos que o
//! DXF traria depois do bloco comum (`100 AcDbEntity`), na mesma ordem.

use acadrust::entities::{Ellipse, Face3D, Ray, Solid, Spline, XLine};
use acadrust::types::Vector3;
use cad2d::dxf::numero_dxf;
use modelo::{Entidade2D, Forma2D, GrupoDxf};

use super::entidades::propriedades;
use super::Ctx;
use acadrust::entities::EntityType;

/// Montador de grupos: os números saem como o DXF pede (`numero_dxf`); número não finito
/// marca a lista como inválida, e a entidade é descartada.
#[derive(Default)]
struct Grupos {
    lista: Vec<GrupoDxf>,
    valido: bool,
}

impl Grupos {
    fn novo() -> Self {
        Grupos {
            lista: Vec::new(),
            valido: true,
        }
    }

    fn texto(&mut self, codigo: i32, valor: &str) {
        self.lista.push(GrupoDxf::novo(codigo, valor));
    }

    fn inteiro(&mut self, codigo: i32, valor: i32) {
        self.lista.push(GrupoDxf::novo(codigo, valor.to_string()));
    }

    fn real(&mut self, codigo: i32, valor: f64) {
        match numero_dxf(valor) {
            Ok(t) => self.lista.push(GrupoDxf::novo(codigo, t)),
            Err(_) => self.valido = false,
        }
    }

    fn ponto(&mut self, codigo: i32, p: &Vector3) {
        self.real(codigo, p.x);
        self.real(codigo + 10, p.y);
        self.real(codigo + 20, p.z);
    }

    /// A normal (210, 220, 230) só quando não é a padrão, como o DXF.
    fn normal(&mut self, n: &Vector3) {
        if n.x.abs() > 1e-12 || n.y.abs() > 1e-12 || (n.z - 1.0).abs() > 1e-12 {
            self.real(210, n.x);
            self.real(220, n.y);
            self.real(230, n.z);
        }
    }
}

impl Ctx<'_> {
    fn guardada(
        &mut self,
        tipo: &str,
        grupos: Grupos,
    ) -> Forma2D {
        if !grupos.valido {
            // Um número não finito: a lista fica vazia e a entidade será descartada pelo
            // chamador (`Guardada` não é conferida; marcamos pelo tipo vazio).
            self.ignorar(tipo);
            return Forma2D::Guardada {
                tipo: String::new(),
                grupos: Vec::new(),
            };
        }
        Forma2D::Guardada {
            tipo: tipo.to_owned(),
            grupos: grupos.lista,
        }
    }

    pub(super) fn elipse(&mut self, e: &Ellipse) -> Forma2D {
        let mut g = Grupos::novo();
        g.texto(100, "AcDbEllipse");
        g.ponto(10, &e.center);
        g.ponto(11, &e.major_axis);
        g.real(40, e.minor_axis_ratio);
        g.normal(&e.normal);
        g.real(41, e.start_parameter);
        g.real(42, e.end_parameter);
        self.guardada("ELLIPSE", g)
    }

    pub(super) fn spline(&mut self, s: &Spline) -> Forma2D {
        let mut g = Grupos::novo();
        g.texto(100, "AcDbSpline");
        g.normal(&s.normal);
        let mut flags = 0;
        if s.flags.closed {
            flags |= 1;
        }
        if s.flags.periodic {
            flags |= 2;
        }
        if s.flags.rational {
            flags |= 4;
        }
        if s.flags.planar {
            flags |= 8;
        }
        if s.flags.linear {
            flags |= 16;
        }
        g.inteiro(70, flags);
        g.inteiro(71, s.degree);
        g.inteiro(72, s.knots.len().min(i32::MAX as usize) as i32);
        g.inteiro(73, s.control_points.len().min(i32::MAX as usize) as i32);
        g.inteiro(74, s.fit_points.len().min(i32::MAX as usize) as i32);
        g.real(42, s.knot_tolerance);
        g.real(43, s.control_tolerance);
        g.real(44, s.fit_tolerance);
        if s.begin_tangent != Vector3::ZERO {
            g.ponto(12, &s.begin_tangent);
        }
        if s.end_tangent != Vector3::ZERO {
            g.ponto(13, &s.end_tangent);
        }
        for k in &s.knots {
            g.real(40, *k);
        }
        for (i, p) in s.control_points.iter().enumerate() {
            g.ponto(10, p);
            if s.flags.rational {
                g.real(41, s.weights.get(i).copied().unwrap_or(1.0));
            }
        }
        for p in &s.fit_points {
            g.ponto(11, p);
        }
        self.guardada("SPLINE", g)
    }

    pub(super) fn face_3d(&mut self, f: &Face3D) -> Forma2D {
        let mut g = Grupos::novo();
        g.texto(100, "AcDbFace");
        g.ponto(10, &f.first_corner);
        g.ponto(11, &f.second_corner);
        g.ponto(12, &f.third_corner);
        g.ponto(13, &f.fourth_corner);
        let bits = i32::from(f.invisible_edges.bits());
        if bits != 0 {
            g.inteiro(70, bits);
        }
        self.guardada("3DFACE", g)
    }

    pub(super) fn raio(&mut self, r: &Ray) -> Forma2D {
        let mut g = Grupos::novo();
        g.texto(100, "AcDbRay");
        g.ponto(10, &r.base_point);
        g.ponto(11, &r.direction);
        self.guardada("RAY", g)
    }

    pub(super) fn linha_infinita(&mut self, x: &XLine) -> Forma2D {
        let mut g = Grupos::novo();
        g.texto(100, "AcDbXline");
        g.ponto(10, &x.base_point);
        g.ponto(11, &x.direction);
        self.guardada("XLINE", g)
    }

    /// SOLID marcado como TRACE no DWG.
    pub(super) fn trace(&mut self, e: &EntityType, s: &Solid) -> Option<Entidade2D> {
        let mut g = Grupos::novo();
        g.texto(100, "AcDbTrace");
        g.ponto(10, &s.first_corner);
        g.ponto(11, &s.second_corner);
        g.ponto(12, &s.third_corner);
        g.ponto(13, &s.fourth_corner);
        if s.thickness != 0.0 {
            g.real(39, s.thickness);
        }
        g.normal(&s.normal);
        let forma = self.guardada("TRACE", g);
        let handle = e.common().handle;
        let entidade = Entidade2D::com_propriedades(forma, propriedades(e.common(), &s.normal));
        self.aceitar(handle, entidade)
    }
}
