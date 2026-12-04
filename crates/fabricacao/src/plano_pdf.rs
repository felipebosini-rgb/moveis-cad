//! `plano.pdf`: uma página de resumo (chapas por material) e uma página A4 paisagem por chapa,
//! com a chapa desenhada em escala, as peças numeradas e o aproveitamento.
//!
//! Dentro de cada peça sai o número dela (e as medidas, se couber). Quando o número não cabe no
//! retângulo, sai o índice da peça na chapa e a legenda à direita diz qual número é. A legenda
//! tem espaço para umas 45 linhas; passando disso o excedente é contado ("+N peças") e o
//! número vale pela lista de corte.

use crate::pdf::{Documento, Fonte, Pagina, largura_do_texto};
use crate::plano_corte::{ChapaDoPlano, Plano};

const PT: f64 = 72.0 / 25.4;
const LARGURA_MM: f64 = 297.0;
const ALTURA_MM: f64 = 210.0;
const MARGEM: f64 = 10.0;
const CABECALHO: f64 = 26.0;
const RODAPE: f64 = 12.0;
const LEGENDA_LARGURA: f64 = 42.0;
const LINHAS_POR_PAGINA_DE_RESUMO: usize = 24;

fn pc(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}

fn pct(v: f64) -> String {
    format!("{} %", pc(v * 100.0))
}

fn mm(m: modelo::Medida) -> String {
    format!("{}", m.mm()).replace('.', ",")
}

/// Escreve o `plano.pdf` (ver o módulo).
pub(crate) fn gerar_plano_pdf(obra: &str, perfil: &str, plano: &Plano) -> Vec<u8> {
    let mut doc = Documento::novo(&format!("Plano de corte - {obra}"));
    let total = plano.chapas.len();
    let paginas_de_resumo = plano
        .por_material
        .chunks(LINHAS_POR_PAGINA_DE_RESUMO)
        .count()
        .max(1);
    let total_de_paginas = paginas_de_resumo + total;
    for (k, linhas) in plano
        .por_material
        .chunks(LINHAS_POR_PAGINA_DE_RESUMO)
        .enumerate()
    {
        let mut p = Pagina::nova(LARGURA_MM * PT, ALTURA_MM * PT);
        resumo(&mut p, obra, perfil, plano, linhas, k == 0);
        rodape(&mut p, k + 1, total_de_paginas);
        doc.paginas.push(p);
    }
    if plano.por_material.is_empty() {
        let mut p = Pagina::nova(LARGURA_MM * PT, ALTURA_MM * PT);
        resumo(&mut p, obra, perfil, plano, &[], true);
        rodape(&mut p, 1, total_de_paginas);
        doc.paginas.push(p);
    }
    let mut n_do_material: Vec<(usize, usize)> = Vec::new(); // (primeira chapa, total) por material
    for r in &plano.por_material {
        let primeira = n_do_material.last().map_or(0, |(a, n)| a + n);
        n_do_material.push((primeira, r.chapas));
    }
    for (i, chapa) in plano.chapas.iter().enumerate() {
        let (primeira, quantas) = n_do_material
            .iter()
            .copied()
            .find(|(a, n)| i >= *a && i < a + n)
            .unwrap_or((0, total));
        let mut p = Pagina::nova(LARGURA_MM * PT, ALTURA_MM * PT);
        pagina_da_chapa(&mut p, obra, plano, chapa, i - primeira + 1, quantas);
        rodape(&mut p, paginas_de_resumo + i + 1, total_de_paginas);
        doc.paginas.push(p);
    }
    doc.para_bytes()
}

fn rodape(p: &mut Pagina, n: usize, total: usize) {
    let texto = format!("Página {n} de {total}");
    let w = largura_do_texto(Fonte::Normal, 7.0, &texto);
    p.texto(
        LARGURA_MM * PT - MARGEM * PT - w,
        (RODAPE - 6.0) * PT,
        Fonte::Normal,
        7.0,
        &texto,
    );
}

fn resumo(
    p: &mut Pagina,
    obra: &str,
    perfil: &str,
    plano: &Plano,
    linhas: &[crate::plano_corte::ResumoDoMaterial],
    primeira: bool,
) {
    let topo = ALTURA_MM - MARGEM;
    p.texto(
        MARGEM * PT,
        (topo - 5.0) * PT,
        Fonte::Negrito,
        14.0,
        &format!("Plano de corte - {obra}"),
    );
    p.texto(
        MARGEM * PT,
        (topo - 11.0) * PT,
        Fonte::Normal,
        9.0,
        &format!("Perfil: {perfil} - serra de {} mm", mm(plano.serra)),
    );
    let colunas = [10.0, 108.0, 133.0, 190.0, 210.0, 232.0];
    let titulos = [
        "Material",
        "Espessura",
        "Chapa inteira",
        "Chapas",
        "Peças",
        "Aproveitamento",
    ];
    let mut y = topo - 22.0;
    for (x, t) in colunas.iter().zip(titulos) {
        p.texto(x * PT, y * PT, Fonte::Negrito, 9.0, t);
    }
    p.largura_do_traco(0.5);
    p.linha(
        MARGEM * PT,
        (y - 2.0) * PT,
        (LARGURA_MM - MARGEM) * PT,
        (y - 2.0) * PT,
    );
    for r in linhas {
        y -= 6.5;
        let celulas = [
            crate::pdf::limitar_texto(Fonte::Normal, 9.0, &r.nome_material, 95.0 * PT),
            format!("{} mm", mm(r.espessura)),
            format!("{} x {} mm", mm(r.comprimento), mm(r.largura)),
            r.chapas.to_string(),
            r.pecas.to_string(),
            pct(r.aproveitamento),
        ];
        for (x, t) in colunas.iter().zip(&celulas) {
            p.texto(x * PT, y * PT, Fonte::Normal, 9.0, t);
        }
    }
    if primeira {
        y -= 12.0;
        p.texto(
            MARGEM * PT,
            y * PT,
            Fonte::Negrito,
            10.0,
            &format!(
                "Total: {} chapa(s) inteira(s) - aproveitamento geral {}",
                plano.chapas.len(),
                pct(plano.aproveitamento_total)
            ),
        );
        p.texto(
            MARGEM * PT,
            (y - 6.0) * PT,
            Fonte::Normal,
            8.0,
            "Aproveitamento = área das peças dividida pela área útil (chapa inteira menos o refilo). Plano por faixas, não ótimo.",
        );
    }
}

fn pagina_da_chapa(
    p: &mut Pagina,
    obra: &str,
    plano: &Plano,
    c: &ChapaDoPlano,
    n: usize,
    de: usize,
) {
    let topo = ALTURA_MM - MARGEM;
    p.texto(
        MARGEM * PT,
        (topo - 5.0) * PT,
        Fonte::Negrito,
        12.0,
        &format!("Plano de corte - {obra}"),
    );
    p.texto(
        MARGEM * PT,
        (topo - 11.0) * PT,
        Fonte::Normal,
        9.0,
        &format!(
            "Material: {} - espessura {} mm - chapa inteira {} x {} mm - refilo {} mm - serra {} mm",
            c.nome_material,
            mm(c.espessura),
            mm(c.comprimento),
            mm(c.largura),
            mm(c.refilo),
            mm(plano.serra)
        ),
    );
    p.texto(
        MARGEM * PT,
        (topo - 17.0) * PT,
        Fonte::Negrito,
        10.0,
        &format!(
            "Chapa {n} de {de} - aproveitamento {} - {} peça(s){}",
            pct(c.aproveitamento),
            c.pecas.len(),
            if c.tem_veio {
                " - veio ao longo do comprimento (horizontal)"
            } else {
                ""
            }
        ),
    );

    let area_w = LARGURA_MM - 2.0 * MARGEM - LEGENDA_LARGURA;
    let area_h = ALTURA_MM - MARGEM - CABECALHO - RODAPE;
    let esc = (area_w / c.comprimento.mm()).min(area_h / c.largura.mm());
    let (x0, y0) = (MARGEM, RODAPE);
    let refilo = c.refilo.mm();
    p.largura_do_traco(0.8);
    p.retangulo(
        x0 * PT,
        y0 * PT,
        c.comprimento.mm() * esc * PT,
        c.largura.mm() * esc * PT,
    );
    p.largura_do_traco(0.2);
    p.retangulo(
        (x0 + refilo * esc) * PT,
        (y0 + refilo * esc) * PT,
        c.util_comprimento.mm() * esc * PT,
        c.util_largura.mm() * esc * PT,
    );

    let mut legenda: Vec<String> = Vec::new();
    for (k, pc_) in c.pecas.iter().enumerate() {
        let (x, y) = (
            x0 + (refilo + pc_.x.mm()) * esc,
            y0 + (refilo + pc_.y.mm()) * esc,
        );
        let (w, h) = (pc_.comprimento.mm() * esc, pc_.largura.mm() * esc);
        p.largura_do_traco(0.4);
        p.retangulo(x * PT, y * PT, w * PT, h * PT);
        let dentro =
            |texto: &str, tam: f64| largura_do_texto(Fonte::Normal, tam, texto) + 2.0 <= w * PT;
        let indice = (k + 1).to_string();
        let medidas = format!(
            "{} x {}",
            mm(if pc_.girada {
                pc_.largura
            } else {
                pc_.comprimento
            }),
            mm(if pc_.girada {
                pc_.comprimento
            } else {
                pc_.largura
            })
        );
        let (rotulo, cabe) = if dentro(&pc_.numero, 6.0) && h * PT >= 8.0 {
            (pc_.numero.clone(), true)
        } else {
            (indice.clone(), dentro(&indice, 6.0) && h * PT >= 8.0)
        };
        if rotulo == indice && rotulo != pc_.numero {
            legenda.push(format!("{indice} = {} ({medidas})", pc_.numero));
        }
        if cabe {
            let mut ty = y + h / 2.0;
            let com_medidas = dentro(&medidas, 5.0) && h * PT >= 16.0;
            if com_medidas {
                ty += 1.0;
            }
            let tw = largura_do_texto(Fonte::Normal, 6.0, &rotulo);
            p.texto(
                x * PT + (w * PT - tw) / 2.0,
                ty * PT - 2.0,
                Fonte::Normal,
                6.0,
                &rotulo,
            );
            if com_medidas {
                let mw = largura_do_texto(Fonte::Normal, 5.0, &medidas);
                p.texto(
                    x * PT + (w * PT - mw) / 2.0,
                    (ty - 3.0) * PT - 2.0,
                    Fonte::Normal,
                    5.0,
                    &medidas,
                );
            }
        }
    }
    if !legenda.is_empty() {
        let lx = (MARGEM + area_w + 4.0) * PT;
        let mut ly = ALTURA_MM - MARGEM - CABECALHO - 2.0;
        p.texto(lx, ly * PT, Fonte::Negrito, 7.0, "Legenda");
        let maximo = ((area_h - 6.0) / 3.4) as usize;
        for linha in legenda.iter().take(maximo) {
            ly -= 3.4;
            let t =
                crate::pdf::limitar_texto(Fonte::Normal, 5.5, linha, (LEGENDA_LARGURA - 4.0) * PT);
            p.texto(lx, ly * PT, Fonte::Normal, 5.5, &t);
        }
        if legenda.len() > maximo {
            ly -= 3.4;
            p.texto(
                lx,
                ly * PT,
                Fonte::Normal,
                5.5,
                &format!("+{} peça(s): ver lista", legenda.len() - maximo),
            );
        }
    }
}
