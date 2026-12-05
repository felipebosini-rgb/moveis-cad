//! Uma vista em SVG, pelas primitivas da exibição (o mesmo caminho que a tela usa): serve para
//! conferir a vista a olho e para anexar nos relatórios. Não é o formato de impressão.
//!
//! O eixo Y do desenho vai para cima; o SVG tem Y para baixo, então tudo é espelhado. As
//! espessuras de linha (centésimos de mm de papel) são multiplicadas pela escala da vista.

use std::fmt::Write as _;

use modelo::Documento2D;

use crate::exibicao::{Exibicao, FormaPrimitiva, OpcoesExibicao};

fn escapar(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// O SVG do documento (modelo). `escala` é o denominador da escala (50 = 1:50), para a espessura
/// dos traços. Devolve um SVG vazio se não há nada para desenhar. Refaz as cotas
/// desatualizadas antes de desenhar (por isso `&mut`).
pub fn para_svg(doc: &mut Documento2D, escala: f64) -> String {
    let x = Exibicao::montar_com_cotas(doc, &OpcoesExibicao::default());
    let Some((mn, mx)) = x.limites() else {
        return "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>\n".into();
    };
    let margem = 20.0 * escala;
    let (x0, y0) = (mn.x - margem, -mx.y - margem);
    let (l, a) = (mx.x - mn.x + 2.0 * margem, mx.y - mn.y + 2.0 * margem);
    let mut s = String::new();
    let _ = writeln!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x0:.3} {y0:.3} {l:.3} {a:.3}\" \
         width=\"{:.0}\" height=\"{:.0}\">",
        (l / escala * 4.0).clamp(200.0, 4000.0),
        (a / escala * 4.0).clamp(200.0, 4000.0)
    );
    let _ = writeln!(
        s,
        "<rect x=\"{x0:.3}\" y=\"{y0:.3}\" width=\"{l:.3}\" height=\"{a:.3}\" fill=\"#ffffff\"/>"
    );
    for p in &x.primitivas {
        // Branco sobre fundo branco não se vê: vira preto, como na impressão.
        let rgb = if p.cor.rgb == 0xFFFFFF {
            0x000000
        } else {
            p.cor.rgb
        };
        let cor = format!("#{rgb:06x}");
        let largura = f64::from(p.espessura.max(13)) / 100.0 * escala;
        match &p.forma {
            FormaPrimitiva::Segmento { a, b } => {
                let _ = writeln!(
                    s,
                    "<line x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\" stroke=\"{cor}\" \
                     stroke-width=\"{largura:.2}\" stroke-linecap=\"round\"/>",
                    a.x, -a.y, b.x, -b.y
                );
            }
            FormaPrimitiva::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                circulo,
            } => {
                if *circulo {
                    let _ = writeln!(
                        s,
                        "<circle cx=\"{:.3}\" cy=\"{:.3}\" r=\"{raio:.3}\" fill=\"none\" \
                         stroke=\"{cor}\" stroke-width=\"{largura:.2}\"/>",
                        centro.x, -centro.y
                    );
                } else {
                    let mut varre = angulo_fim - angulo_inicio;
                    if varre <= 0.0 {
                        varre += 360.0;
                    }
                    let ponto = |ang: f64| {
                        let (sn, cs) = ang.to_radians().sin_cos();
                        (centro.x + raio * cs, -(centro.y + raio * sn))
                    };
                    let (ax, ay) = ponto(*angulo_inicio);
                    let (bx, by) = ponto(angulo_inicio + varre);
                    // Y espelhado: o sentido anti-horário do desenho é horário no SVG (sweep 0).
                    let grande = i32::from(varre > 180.0);
                    let _ = writeln!(
                        s,
                        "<path d=\"M {ax:.3} {ay:.3} A {raio:.3} {raio:.3} 0 {grande} 0 {bx:.3} \
                         {by:.3}\" fill=\"none\" stroke=\"{cor}\" stroke-width=\"{largura:.2}\"/>"
                    );
                }
            }
            FormaPrimitiva::Poligono {
                pontos,
                inicio_aneis,
            } => {
                let mut d = String::new();
                let mut inicios: Vec<usize> = inicio_aneis.clone();
                if inicios.is_empty() {
                    inicios.push(0);
                }
                for (k, &i0) in inicios.iter().enumerate() {
                    let i1 = inicios.get(k + 1).copied().unwrap_or(pontos.len());
                    for (j, q) in pontos[i0.min(i1)..i1].iter().enumerate() {
                        let _ = write!(
                            d,
                            "{} {:.3} {:.3} ",
                            if j == 0 { "M" } else { "L" },
                            q.x,
                            -q.y
                        );
                    }
                    d.push_str("Z ");
                }
                let _ = writeln!(
                    s,
                    "<path d=\"{d}\" fill=\"{cor}\" fill-rule=\"evenodd\" stroke=\"none\"/>"
                );
            }
            FormaPrimitiva::Texto(t) => {
                let _ = writeln!(
                    s,
                    "<text x=\"{:.3}\" y=\"{:.3}\" font-family=\"Arial, Helvetica, sans-serif\" \
                     font-size=\"{:.3}\" fill=\"{cor}\" textLength=\"{:.3}\" \
                     lengthAdjust=\"spacingAndGlyphs\" transform=\"rotate({:.3} {:.3} {:.3})\">{}</text>",
                    t.base.x,
                    -t.base.y,
                    t.altura / 0.72,
                    t.largura,
                    -t.rotacao,
                    t.base.x,
                    -t.base.y,
                    escapar(&t.texto)
                );
            }
        }
    }
    s.push_str("</svg>\n");
    s
}
