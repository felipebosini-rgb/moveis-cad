//! Etiquetas de peça em PDF (`etiquetas.pdf`).
//!
//! # O que sai
//!
//! **Uma etiqueta por peça física** (um grupo de 2 peças iguais dá 2 etiquetas, cada uma com
//! o seu número), na ordem das peças. O formato do papel é do perfil
//! ([`crate::perfil::FormatoEtiqueta`]): folha A4 com grade (páginas = ceil(etiquetas / por
//! página)) ou rolo (uma etiqueta por página, do tamanho da etiqueta). Sem peça nenhuma sai uma
//! página em branco (um PDF sem página não abre em todo leitor).
//!
//! # Layout (tudo proporcional ao tamanho da etiqueta, em mm; origem no canto superior esquerdo)
//!
//! ```text
//! +--------------------------------------------+
//! | Obra                    |  croqui           |
//! | Ambiente / Móvel        |  (comprimento na  |
//! | Nome da peça (negrito)  |   horizontal;     |
//! | A-01-04  (grande)       |   traço grosso    |
//! | Corte: 764 x 560 x 18   |   nas bordas com  |
//! | Final: 770 x 562        |   fita; seta do   |
//! | Material                |   veio; furos)    |
//! | ||| ||||| código de barras Code 128 |||| |
//! +--------------------------------------------+
//! ```
//!
//! O texto vai do alto para baixo; a linha que não cabe na altura que sobra é omitida (o
//! número e o nome vêm primeiro) e linha comprida é cortada com reticências. Os campos
//! opcionais são de [`crate::perfil::CamposDaEtiqueta`].
//!
//! # Croqui
//!
//! A peça na **medida de corte**, na escala que cabe, com o comprimento na horizontal e a
//! origem da peça (`C1` e `L1`) embaixo à esquerda. Traço grosso nas bordas com fita; seta de
//! duas pontas no sentido do veio (se a peça tem veio).
//!
//! # Furos
//!
//! Só saem os **furos** (círculo cheio = face principal, círculo vazio = verso, risco curto
//! para dentro = furo de borda), em coordenadas de corte, e só se a furação foi liberada pelas
//! travas ([`crate::Saidas::furacao_na_etiqueta`]). Quando as travas (`FB004`, `FB005`,
//! `FB009`, `FB014`) a bloqueiam, a etiqueta sai sem furos e com o aviso "furação não
//! liberada" nas peças que têm furo. Rasgos, rebaixos e recortes não se desenham: ficam no DXF.

use modelo::{Borda, Face, Usinagem, Veio};

use crate::code128;
use crate::pdf::{Documento, Fonte, Pagina, limitar_texto};
use crate::peca::PecaFabricacao;
use crate::perfil::{A4_ALTURA_MM, A4_LARGURA_MM, ConfigEtiquetas, FormatoEtiqueta, Perfil};

/// Pontos por milímetro.
const PT: f64 = 72.0 / 25.4;
/// Altura de um corpo de 1 pt, em mm.
const MM_POR_PONTO: f64 = 25.4 / 72.0;

/// Texto do aviso quando a furação não está liberada.
pub const AVISO_SEM_FURACAO: &str = "furação não liberada";

/// O que muda de uma etiqueta para outra no desenho.
pub struct Contexto<'a> {
    pub obra: &'a str,
    pub config: &'a ConfigEtiquetas,
    /// A furação está liberada para a etiqueta (`Saidas::furacao_na_etiqueta`).
    pub furacao_liberada: bool,
    /// Casas decimais e separador do perfil, para as medidas.
    pub casas: usize,
    pub separador: char,
}

/// Quantas páginas saem para `etiquetas` etiquetas (no mínimo 1).
pub fn paginas_para(etiquetas: usize, por_pagina: usize) -> usize {
    etiquetas.div_ceil(por_pagina.max(1)).max(1)
}

/// Etiquetas em PDF: uma por peça. `material` devolve o texto do material de cada peça.
pub fn gerar_etiquetas(
    obra: &str,
    perfil: &Perfil,
    pecas: &[PecaFabricacao],
    material: &dyn Fn(&PecaFabricacao) -> String,
    furacao_liberada: bool,
) -> Vec<u8> {
    let config = &perfil.etiquetas;
    let ctx = Contexto {
        obra,
        config,
        furacao_liberada,
        casas: usize::from(perfil.medidas.casas_decimais),
        separador: perfil.medidas.separador_decimal.caractere(),
    };
    let (w, h) = config.formato.tamanho_da_etiqueta_mm();
    let por_pagina = config.formato.por_pagina();
    let mut doc = Documento::novo(&format!("Etiquetas - {obra}"));
    for _ in 0..paginas_para(pecas.len(), por_pagina) {
        doc.paginas.push(match config.formato {
            FormatoEtiqueta::A4 { .. } => Pagina::nova(A4_LARGURA_MM * PT, A4_ALTURA_MM * PT),
            FormatoEtiqueta::Rolo { .. } => Pagina::nova(w * PT, h * PT),
        });
    }
    for (i, peca) in pecas.iter().enumerate() {
        let pagina = i / por_pagina.max(1);
        let posicao = i % por_pagina.max(1);
        let (x0, y0) = match config.formato {
            FormatoEtiqueta::A4 {
                colunas,
                margem_horizontal,
                margem_vertical,
                espacamento_horizontal,
                espacamento_vertical,
                ..
            } => {
                let coluna = posicao % colunas as usize;
                let linha = posicao / colunas as usize;
                (
                    margem_horizontal.mm() + coluna as f64 * (w + espacamento_horizontal.mm()),
                    margem_vertical.mm() + linha as f64 * (h + espacamento_vertical.mm()),
                )
            }
            FormatoEtiqueta::Rolo { .. } => (0.0, 0.0),
        };
        let altura_pagina = doc.paginas[pagina].altura;
        let mut tela = Tela {
            pagina: &mut doc.paginas[pagina],
            x0: x0 * PT,
            y_topo: altura_pagina - y0 * PT,
        };
        desenhar_etiqueta(&mut tela, w, h, peca, &material(peca), &ctx);
    }
    doc.para_bytes()
}

/// Página e canto superior esquerdo da etiqueta: converte milímetros (de cima para baixo) em
/// pontos do PDF (de baixo para cima).
struct Tela<'a> {
    pagina: &'a mut Pagina,
    x0: f64,
    y_topo: f64,
}

impl Tela<'_> {
    fn x(&self, x: f64) -> f64 {
        self.x0 + x * PT
    }

    fn y(&self, y: f64) -> f64 {
        self.y_topo - y * PT
    }

    fn texto(&mut self, x: f64, y: f64, fonte: Fonte, pontos: f64, texto: &str) {
        let (px, py) = (self.x(x), self.y(y));
        self.pagina.texto(px, py, fonte, pontos, texto);
    }

    fn linha(&mut self, a: (f64, f64), b: (f64, f64)) {
        let (x1, y1, x2, y2) = (self.x(a.0), self.y(a.1), self.x(b.0), self.y(b.1));
        self.pagina.linha(x1, y1, x2, y2);
    }

    fn retangulo(&mut self, x: f64, y: f64, largura: f64, altura: f64) {
        let (px, py) = (self.x(x), self.y(y + altura));
        self.pagina.retangulo(px, py, largura * PT, altura * PT);
    }

    fn retangulo_cheio(&mut self, x: f64, y: f64, largura: f64, altura: f64) {
        let (px, py) = (self.x(x), self.y(y + altura));
        self.pagina
            .retangulo_cheio(px, py, largura * PT, altura * PT);
    }

    fn circulo(&mut self, c: (f64, f64), r: f64, cheio: bool) {
        let (cx, cy) = (self.x(c.0), self.y(c.1));
        if cheio {
            self.pagina.circulo_cheio(cx, cy, r * PT);
        } else {
            self.pagina.circulo(cx, cy, r * PT);
        }
    }

    fn triangulo_cheio(&mut self, pontos: [(f64, f64); 3]) {
        let v: Vec<(f64, f64)> = pontos
            .iter()
            .map(|(x, y)| (self.x(*x), self.y(*y)))
            .collect();
        self.pagina.poligono_cheio(&v);
    }
}

/// Uma linha de texto: conteúdo, fonte e múltiplo do tamanho base.
struct LinhaDeTexto {
    texto: String,
    fonte: Fonte,
    escala: f64,
}

fn medida_texto(ctx: &Contexto<'_>, mm: f64) -> String {
    format!("{mm:.*}", ctx.casas).replace('.', &ctx.separador.to_string())
}

fn desenhar_etiqueta(
    t: &mut Tela<'_>,
    w: f64,
    h: f64,
    peca: &PecaFabricacao,
    material: &str,
    ctx: &Contexto<'_>,
) {
    let campos = &ctx.config.campos;
    let pad = (h * 0.05).clamp(0.8, 1.6);
    let interna_w = w - 2.0 * pad;
    let base = (h * 0.155).clamp(4.5, 10.0);
    t.pagina.largura_do_traco(0.25);
    if ctx.config.moldura {
        t.retangulo(0.0, 0.0, w, h);
    }

    // Código de barras na base.
    let altura_barras = if campos.codigo_de_barras {
        (h * 0.2).clamp(5.0, 14.0)
    } else {
        0.0
    };
    let fundo_do_texto = if altura_barras > 0.0 {
        h - pad - altura_barras - 1.0
    } else {
        h - pad
    };
    if altura_barras > 0.0 {
        // Número fora do Code 128 B (caractere não ASCII) fica sem código de barras.
        if let Ok(modulos) = code128::modulos(&peca.numero) {
            let largura_do_modulo = (interna_w / modulos.len() as f64).min(0.5);
            let inicio = pad + (interna_w - largura_do_modulo * modulos.len() as f64) / 2.0;
            let topo = h - pad - altura_barras;
            for (ini, n) in code128::barras(&modulos) {
                t.retangulo_cheio(
                    inicio + ini as f64 * largura_do_modulo,
                    topo,
                    n as f64 * largura_do_modulo,
                    altura_barras,
                );
            }
        }
    }

    // Texto (coluna da esquerda) e croqui (coluna da direita).
    let croqui_ligado = campos.croqui;
    let largura_do_texto = if croqui_ligado {
        interna_w * 0.52
    } else {
        interna_w
    };
    let mut linhas: Vec<LinhaDeTexto> = Vec::new();
    let mut nova = |texto: String, fonte: Fonte, escala: f64| {
        linhas.push(LinhaDeTexto {
            texto,
            fonte,
            escala,
        });
    };
    if campos.obra && !ctx.obra.trim().is_empty() {
        nova(ctx.obra.to_owned(), Fonte::Normal, 1.0);
    }
    if campos.ambiente_e_movel {
        nova(
            format!("{} / {}", peca.nome_ambiente, peca.nome_movel),
            Fonte::Normal,
            1.0,
        );
    }
    nova(peca.nome.clone(), Fonte::Negrito, 1.15);
    nova(peca.numero.clone(), Fonte::Negrito, 1.9);
    nova(
        format!(
            "Corte: {} x {} x {}",
            medida_texto(ctx, peca.comprimento_corte.mm()),
            medida_texto(ctx, peca.largura_corte.mm()),
            medida_texto(ctx, peca.espessura.mm())
        ),
        Fonte::Normal,
        1.0,
    );
    if campos.medidas_finais {
        nova(
            format!(
                "Final: {} x {}",
                medida_texto(ctx, peca.comprimento_final.mm()),
                medida_texto(ctx, peca.largura_final.mm())
            ),
            Fonte::Normal,
            1.0,
        );
    }
    if campos.material && !material.trim().is_empty() {
        nova(material.to_owned(), Fonte::Normal, 1.0);
    }
    let mut cursor = pad;
    for l in &linhas {
        let corpo = base * l.escala;
        let altura_da_linha = corpo * 1.2 * MM_POR_PONTO;
        if cursor + altura_da_linha > fundo_do_texto + 0.01 {
            continue;
        }
        let texto = limitar_texto(l.fonte, corpo, &l.texto, largura_do_texto * PT);
        t.texto(
            pad,
            cursor + corpo * 0.95 * MM_POR_PONTO,
            l.fonte,
            corpo,
            &texto,
        );
        cursor += altura_da_linha;
    }

    if croqui_ligado {
        let x = pad + largura_do_texto + 1.5;
        let area = Area {
            x,
            y: pad,
            largura: (w - pad - x).max(0.0),
            altura: (fundo_do_texto - pad).max(0.0),
        };
        desenhar_croqui(t, &area, peca, base, ctx);
    }
}

/// Retângulo livre para o croqui, em mm.
struct Area {
    x: f64,
    y: f64,
    largura: f64,
    altura: f64,
}

fn tem_furo(peca: &PecaFabricacao) -> bool {
    peca.usinagens
        .iter()
        .any(|u| matches!(u, Usinagem::Furo { .. }))
}

fn desenhar_croqui(
    t: &mut Tela<'_>,
    area: &Area,
    peca: &PecaFabricacao,
    base: f64,
    ctx: &Contexto<'_>,
) {
    let (comp, larg) = (peca.comprimento_corte.mm(), peca.largura_corte.mm());
    if comp <= 0.0 || larg <= 0.0 || area.largura <= 0.0 || area.altura <= 0.0 {
        return;
    }
    let campos = &ctx.config.campos;
    let aviso = campos.furos && !ctx.furacao_liberada && tem_furo(peca);
    let corpo_do_aviso = base * 0.8;
    let altura_do_aviso = if aviso {
        corpo_do_aviso * 1.2 * MM_POR_PONTO
    } else {
        0.0
    };
    let folga = 1.0;
    let escala = ((area.largura - 2.0 * folga) / comp)
        .min((area.altura - altura_do_aviso - 2.0 * folga) / larg);
    if escala <= 0.0 {
        return;
    }
    let (rw, rh) = (comp * escala, larg * escala);
    let rx = area.x + (area.largura - rw) / 2.0;
    let ry = area.y + folga + (area.altura - altura_do_aviso - 2.0 * folga - rh) / 2.0;
    // Coordenadas de corte (x ao longo do comprimento, y ao longo da largura, origem embaixo à
    // esquerda) para a etiqueta (y para baixo).
    let ponto = |x: f64, y: f64| (rx + x * escala, ry + rh - y * escala);

    t.pagina.largura_do_traco(0.4);
    t.retangulo(rx, ry, rw, rh);

    // Fita: traço grosso na borda.
    t.pagina.largura_do_traco(2.0);
    for (borda, a, b) in [
        (Borda::C1, (0.0, 0.0), (comp, 0.0)),
        (Borda::C2, (0.0, larg), (comp, larg)),
        (Borda::L1, (0.0, 0.0), (0.0, larg)),
        (Borda::L2, (comp, 0.0), (comp, larg)),
    ] {
        if peca.fitas.obter(borda).is_some() {
            t.linha(ponto(a.0, a.1), ponto(b.0, b.1));
        }
    }
    t.pagina.largura_do_traco(0.4);

    // Veio: seta de duas pontas no meio da peça.
    let (cx, cy) = (comp / 2.0, larg / 2.0);
    let veio = match peca.veio {
        Veio::Comprimento => Some(((cx - comp * 0.3, cy), (cx + comp * 0.3, cy))),
        Veio::Largura => Some(((cx, cy - larg * 0.3), (cx, cy + larg * 0.3))),
        Veio::Indiferente => None,
    };
    if let Some((a, b)) = veio {
        let (pa, pb) = (ponto(a.0, a.1), ponto(b.0, b.1));
        let comprimento = ((pb.0 - pa.0).powi(2) + (pb.1 - pa.1).powi(2)).sqrt();
        if comprimento >= 3.0 {
            t.linha(pa, pb);
            let cabeca = (comprimento / 4.0).min(1.4);
            let (dx, dy) = ((pb.0 - pa.0) / comprimento, (pb.1 - pa.1) / comprimento);
            for (ponta, sinal) in [(pb, -1.0), (pa, 1.0)] {
                let base_x = ponta.0 + sinal * dx * cabeca;
                let base_y = ponta.1 + sinal * dy * cabeca;
                t.triangulo_cheio([
                    ponta,
                    (base_x - dy * cabeca * 0.45, base_y + dx * cabeca * 0.45),
                    (base_x + dy * cabeca * 0.45, base_y - dx * cabeca * 0.45),
                ]);
            }
        }
    }

    // Furos, se liberados.
    if campos.furos && ctx.furacao_liberada {
        for u in &peca.usinagens {
            let Usinagem::Furo {
                face,
                x,
                y,
                diametro,
                ..
            } = u
            else {
                continue;
            };
            let (x, y) = (x.mm().clamp(0.0, comp), y.mm().clamp(0.0, larg));
            let raio = (diametro.mm() / 2.0 * escala).max(0.35);
            match face {
                Face::Principal => t.circulo(ponto(x, y), raio, true),
                Face::Verso => t.circulo(ponto(x, y), raio, false),
                borda => {
                    // Furo de borda: risco curto para dentro da peça, na posição ao longo da borda.
                    let (de, para) = match borda {
                        Face::C1 => ((x, 0.0), (x, 1.5 / escala)),
                        Face::C2 => ((x, larg), (x, larg - 1.5 / escala)),
                        Face::L1 => ((0.0, x), (1.5 / escala, x)),
                        _ => ((comp, x.min(larg)), (comp - 1.5 / escala, x.min(larg))),
                    };
                    t.linha(ponto(de.0, de.1), ponto(para.0, para.1));
                }
            }
        }
    }

    if aviso {
        let texto = limitar_texto(
            Fonte::Normal,
            corpo_do_aviso,
            AVISO_SEM_FURACAO,
            area.largura * PT,
        );
        let y = area.y + area.altura - 0.2 * corpo_do_aviso * MM_POR_PONTO;
        let largura = crate::pdf::largura_do_texto(Fonte::Normal, corpo_do_aviso, &texto) / PT;
        t.texto(
            area.x + (area.largura - largura) / 2.0,
            y,
            Fonte::Normal,
            corpo_do_aviso,
            &texto,
        );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn paginas_sao_o_teto_da_divisao_e_nunca_zero() {
        assert_eq!(paginas_para(0, 24), 1);
        assert_eq!(paginas_para(1, 24), 1);
        assert_eq!(paginas_para(24, 24), 1);
        assert_eq!(paginas_para(25, 24), 2);
        assert_eq!(paginas_para(48, 24), 2);
        assert_eq!(paginas_para(49, 24), 3);
        assert_eq!(paginas_para(5, 1), 5);
    }

    #[test]
    fn a4_3x8_padrao_tem_70_por_37() {
        let (l, a) = FormatoEtiqueta::a4_3x8().tamanho_da_etiqueta_mm();
        assert!((l - 70.0).abs() < 1e-9, "{l}");
        assert!((a - 36.9375).abs() < 1e-9, "{a}");
        assert_eq!(FormatoEtiqueta::a4_3x8().por_pagina(), 24);
    }
}
