//! `plano.pdf`: uma página de resumo (chapas por material) e uma página A4 paisagem por chapa,
//! com a chapa desenhada em escala, as peças numeradas e o aproveitamento.
//!
//! **Toda peça é identificável na página.** Dentro do retângulo sai o número dela (e as medidas,
//! se couber). Se o número não cabe, sai o índice da peça na chapa (fonte 6 pt, depois 4,5 pt) e
//! a legenda à direita diz qual número é. Se nem o índice cabe (peça fina), o índice sai **fora**
//! da peça, numa faixa acima da chapa, ligado a ela por uma linha de chamada, e a legenda traz
//! também a posição (x, y) da peça. Se nem a faixa comporta (milhares de peças finas), a peça
//! fica sem índice e a legenda a lista pelo número, com a posição. Nunca há na legenda um
//! índice que não foi desenhado. A legenda que não cabe na coluna da página da chapa continua
//! em páginas de continuação ("Legenda da chapa n de N (continuação)").
//!
use crate::pdf::{Documento, Fonte, Pagina, largura_do_texto};
use crate::plano_corte::{ChapaDoPlano, NestingUsado, Plano};

const PT: f64 = 72.0 / 25.4;
const LARGURA_MM: f64 = 297.0;
const ALTURA_MM: f64 = 210.0;
const MARGEM: f64 = 10.0;
const CABECALHO: f64 = 26.0;
const RODAPE: f64 = 12.0;
const LEGENDA_LARGURA: f64 = 42.0;
const LINHAS_POR_PAGINA_DE_RESUMO: usize = 24;
/// Altura de uma linha de legenda, em mm.
const LINHA_LEGENDA: f64 = 3.4;
/// Colunas e largura (mm) das páginas de continuação da legenda.
const COLUNAS_DE_CONTINUACAO: usize = 4;
const LARGURA_COLUNA: f64 = 66.0;
/// Altura (mm) de uma linha de índices fora das peças e o máximo de linhas.
const LINHA_DE_INDICES: f64 = 2.8;
const MAXIMO_DE_LINHAS_DE_INDICES: usize = 8;

fn pc(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}

fn pct(v: f64) -> String {
    format!("{} %", pc(v * 100.0))
}

fn mm(m: modelo::Medida) -> String {
    format!("{}", m.mm()).replace('.', ",")
}

/// Escreve o `plano.pdf` (ver o módulo). `arquivos` são os `chapas/chapa-NN.dxf` do plano, um por
/// chapa, quando a saída de chapas saiu (a página de cada chapa diz qual é o seu).
pub(crate) fn gerar_plano_pdf(
    obra: &str,
    perfil: &str,
    plano: &Plano,
    arquivos: Option<&[String]>,
) -> Vec<u8> {
    monta_documento(obra, perfil, plano, arquivos).para_bytes()
}

/// O título do plano: "Plano de nesting" com o arranjo livre, "Plano de corte" com a serra.
fn titulo(plano: &Plano) -> &'static str {
    if plano.nesting.is_some() {
        "Plano de nesting"
    } else {
        "Plano de corte"
    }
}

/// A fresa e o espaço entre peças do arranjo livre: o texto que substitui a serra (também no
/// `resumo.txt`).
pub(crate) fn fresa_e_espaco(n: NestingUsado) -> String {
    let espaco = modelo::Medida::de_um(n.diametro_da_fresa.um() + n.folga.um());
    format!(
        "fresa de {} mm, espaço de {} mm entre peças",
        mm(n.diametro_da_fresa),
        mm(espaco)
    )
}

fn monta_documento(
    obra: &str,
    perfil: &str,
    plano: &Plano,
    arquivos: Option<&[String]>,
) -> Documento {
    let mut doc = Documento::novo(&format!("{} - {obra}", titulo(plano)));
    let total = plano.chapas.len();
    let mut paginas: Vec<Pagina> = Vec::new();
    for (k, linhas) in plano
        .por_material
        .chunks(LINHAS_POR_PAGINA_DE_RESUMO)
        .enumerate()
    {
        let mut p = Pagina::nova(LARGURA_MM * PT, ALTURA_MM * PT);
        resumo(&mut p, obra, perfil, plano, linhas, k == 0);
        paginas.push(p);
    }
    if plano.por_material.is_empty() {
        let mut p = Pagina::nova(LARGURA_MM * PT, ALTURA_MM * PT);
        resumo(&mut p, obra, perfil, plano, &[], true);
        paginas.push(p);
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
        let arquivo = arquivos.and_then(|a| a.get(i)).map(String::as_str);
        let continuacao = pagina_da_chapa(
            &mut p,
            obra,
            plano,
            chapa,
            i - primeira + 1,
            quantas,
            arquivo,
        );
        paginas.push(p);
        paginas.extend(paginas_de_continuacao(
            obra,
            titulo(plano),
            chapa,
            i - primeira + 1,
            quantas,
            &continuacao,
        ));
    }
    // O rodapé só depois: o total de páginas inclui as de continuação da legenda.
    let total_de_paginas = paginas.len();
    for (k, mut p) in paginas.into_iter().enumerate() {
        rodape(&mut p, k + 1, total_de_paginas);
        doc.paginas.push(p);
    }
    doc
}

/// Texto que cabe na largura útil da página.
fn limitar(fonte: Fonte, tamanho: f64, texto: &str) -> String {
    crate::pdf::limitar_texto(fonte, tamanho, texto, (LARGURA_MM - 2.0 * MARGEM) * PT)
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
        &limitar(Fonte::Negrito, 14.0, &format!("{} - {obra}", titulo(plano))),
    );
    let disposicao = match plano.nesting {
        Some(n) => fresa_e_espaco(n),
        None => format!("serra de {} mm", mm(plano.serra)),
    };
    p.texto(
        MARGEM * PT,
        (topo - 11.0) * PT,
        Fonte::Normal,
        9.0,
        &limitar(
            Fonte::Normal,
            9.0,
            &format!("Perfil: {perfil} - {disposicao}"),
        ),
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
            &format!(
                "Aproveitamento = área das peças dividida pela área útil (chapa inteira menos o refilo). {}",
                if plano.nesting.is_some() {
                    "Arranjo livre, não ótimo."
                } else {
                    "Plano com menos chapas entre dois métodos, não ótimo."
                }
            ),
        );
    }
}

/// Como uma peça é identificada na página da chapa.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rotulo {
    /// O número da peça dentro do retângulo.
    Numero,
    /// O índice dentro do retângulo, na fonte (pt) dada.
    IndiceDentro(f64),
    /// O índice fora da peça, na linha `linha` da faixa acima da chapa, com o centro do texto a
    /// `cx` pontos da borda esquerda da chapa, ligado à peça por uma linha de chamada.
    IndiceFora { cx: f64, linha: usize },
    /// Sem índice (faixa cheia): só a legenda, pelo número e pela posição.
    SoLegenda,
}

/// Degraus de fonte (pt) e altura mínima da peça (pt) do índice dentro do retângulo.
const DEGRAUS_DO_INDICE: [(f64, f64, f64); 2] = [(6.0, 8.0, 2.0), (4.5, 6.0, 1.0)];

fn rotulo_dentro(numero: &str, indice: &str, w: f64, h: f64) -> Option<Rotulo> {
    let cabe = |texto: &str, tam: f64, folga: f64| {
        largura_do_texto(Fonte::Normal, tam, texto) + folga <= w
    };
    if cabe(numero, 6.0, 2.0) && h >= 8.0 {
        return Some(Rotulo::Numero);
    }
    DEGRAUS_DO_INDICE
        .iter()
        .find(|(tam, alt, folga)| cabe(indice, *tam, *folga) && h >= *alt)
        .map(|(tam, _, _)| Rotulo::IndiceDentro(*tam))
}

/// Escala, linhas da faixa de índices fora das peças e o rótulo de cada peça. A faixa tira
/// altura da chapa, o que afina mais peças: repete até estabilizar (as linhas só crescem).
fn planejar_rotulos(c: &ChapaDoPlano, area_w: f64, area_h: f64) -> (f64, usize, Vec<Rotulo>) {
    let escala_com = |linhas: usize| {
        let faixa = if linhas == 0 {
            0.0
        } else {
            linhas as f64 * LINHA_DE_INDICES + 1.0
        };
        (area_w / c.comprimento.mm()).min((area_h - faixa) / c.largura.mm())
    };
    let mut linhas = 0usize;
    loop {
        let esc = escala_com(linhas);
        let chapa_w = c.comprimento.mm() * esc * PT;
        let mut rotulos: Vec<Rotulo> = Vec::with_capacity(c.pecas.len());
        let mut fora: Vec<(usize, f64)> = Vec::new(); // (peça, centro x em pt)
        for (k, p) in c.pecas.iter().enumerate() {
            let (w, h) = (p.comprimento.mm() * esc * PT, p.largura.mm() * esc * PT);
            let r = rotulo_dentro(&p.numero, &(k + 1).to_string(), w, h);
            rotulos.push(r.unwrap_or(Rotulo::SoLegenda));
            if r.is_none() {
                fora.push((
                    k,
                    (c.refilo.mm() + p.x.mm() + p.comprimento.mm() / 2.0) * esc * PT,
                ));
            }
        }
        fora.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        let mut livre = [0.0f64; MAXIMO_DE_LINHAS_DE_INDICES];
        let mut usadas = 0usize;
        for (k, cx) in fora {
            let lw = largura_do_texto(Fonte::Normal, 6.0, &(k + 1).to_string()) + 3.0;
            for (r, l) in livre.iter_mut().enumerate() {
                let centro = cx.max(*l + lw / 2.0);
                if centro + lw / 2.0 <= chapa_w {
                    *l = centro + lw / 2.0;
                    rotulos[k] = Rotulo::IndiceFora {
                        cx: centro,
                        linha: r,
                    };
                    usadas = usadas.max(r + 1);
                    break;
                }
            }
        }
        if usadas <= linhas {
            return (esc, linhas, rotulos);
        }
        linhas = usadas;
    }
}

/// Distribui entradas (de uma ou duas linhas) em colunas de `capacidade` linhas, sem partir
/// uma entrada.
fn colunas(entradas: &[Vec<String>], capacidade: usize) -> Vec<Vec<Vec<String>>> {
    let mut cols: Vec<Vec<Vec<String>>> = Vec::new();
    let mut usadas = capacidade; // força a primeira coluna
    for e in entradas {
        if usadas + e.len() > capacidade {
            cols.push(Vec::new());
            usadas = 0;
        }
        usadas += e.len();
        cols.last_mut().expect("coluna").push(e.clone());
    }
    cols
}

/// Desenha a página da chapa. Devolve as entradas de legenda que não couberam na coluna da
/// página (vão para [`paginas_de_continuacao`]).
fn pagina_da_chapa(
    p: &mut Pagina,
    obra: &str,
    plano: &Plano,
    c: &ChapaDoPlano,
    n: usize,
    de: usize,
    arquivo: Option<&str>,
) -> Vec<Vec<String>> {
    let topo = ALTURA_MM - MARGEM;
    p.texto(
        MARGEM * PT,
        (topo - 5.0) * PT,
        Fonte::Negrito,
        12.0,
        &limitar(Fonte::Negrito, 12.0, &format!("{} - {obra}", titulo(plano))),
    );
    p.texto(
        MARGEM * PT,
        (topo - 11.0) * PT,
        Fonte::Normal,
        9.0,
        &limitar(
            Fonte::Normal,
            9.0,
            &format!(
                "Material: {} - espessura {} mm - chapa inteira {} x {} mm - refilo {} mm - {}",
                c.nome_material,
                mm(c.espessura),
                mm(c.comprimento),
                mm(c.largura),
                mm(c.refilo),
                match plano.nesting {
                    Some(n) => fresa_e_espaco(n),
                    None => format!("serra {} mm", mm(plano.serra)),
                }
            ),
        ),
    );
    p.texto(
        MARGEM * PT,
        (topo - 17.0) * PT,
        Fonte::Negrito,
        10.0,
        &limitar(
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
        ),
    );

    if let Some(arquivo) = arquivo {
        p.texto(
            MARGEM * PT,
            (topo - 23.0) * PT,
            Fonte::Normal,
            9.0,
            &limitar(
                Fonte::Normal,
                9.0,
                &format!("Arquivo DXF desta chapa: {arquivo}"),
            ),
        );
    }
    let area_w = LARGURA_MM - 2.0 * MARGEM - LEGENDA_LARGURA;
    let area_h = ALTURA_MM - MARGEM - CABECALHO - RODAPE;
    let (esc, _linhas, rotulos) = planejar_rotulos(c, area_w, area_h);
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
    let topo_da_chapa = y0 + c.largura.mm() * esc;

    let mut legenda: Vec<Vec<String>> = Vec::new();
    let mut tem_posicao = false;
    for (k, (pc_, rotulo)) in c.pecas.iter().zip(&rotulos).enumerate() {
        let (x, y) = (
            x0 + (refilo + pc_.x.mm()) * esc,
            y0 + (refilo + pc_.y.mm()) * esc,
        );
        let (w, h) = (pc_.comprimento.mm() * esc, pc_.largura.mm() * esc);
        p.largura_do_traco(0.4);
        p.retangulo(x * PT, y * PT, w * PT, h * PT);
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
        let posicao = format!("   x {} y {} (fora da peça)", mm(pc_.x), mm(pc_.y));
        match *rotulo {
            Rotulo::Numero => {
                let dentro = |texto: &str, tam: f64| {
                    largura_do_texto(Fonte::Normal, tam, texto) + 2.0 <= w * PT
                };
                let mut ty = y + h / 2.0;
                let com_medidas = dentro(&medidas, 5.0) && h * PT >= 16.0;
                if com_medidas {
                    ty += 1.0;
                }
                let tw = largura_do_texto(Fonte::Normal, 6.0, &pc_.numero);
                p.texto(
                    x * PT + (w * PT - tw) / 2.0,
                    ty * PT - 2.0,
                    Fonte::Normal,
                    6.0,
                    &pc_.numero,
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
            Rotulo::IndiceDentro(tam) => {
                let tw = largura_do_texto(Fonte::Normal, tam, &indice);
                p.texto(
                    x * PT + (w * PT - tw) / 2.0,
                    (y + h / 2.0) * PT - 0.36 * tam,
                    Fonte::Normal,
                    tam,
                    &indice,
                );
                legenda.push(vec![format!("{indice} = {} ({medidas})", pc_.numero)]);
            }
            Rotulo::IndiceFora { cx, linha } => {
                let base = (topo_da_chapa + 0.8 + linha as f64 * LINHA_DE_INDICES) * PT;
                let tw = largura_do_texto(Fonte::Normal, 6.0, &indice);
                p.texto(x0 * PT + cx - tw / 2.0, base, Fonte::Normal, 6.0, &indice);
                p.largura_do_traco(0.15);
                p.linha((x + w / 2.0) * PT, (y + h) * PT, x0 * PT + cx, base - 0.5);
                legenda.push(vec![
                    format!("{indice} = {} ({medidas})", pc_.numero),
                    posicao,
                ]);
                tem_posicao = true;
            }
            Rotulo::SoLegenda => {
                legenda.push(vec![
                    format!("{} ({medidas})", pc_.numero),
                    format!("   x {} y {} (sem índice)", mm(pc_.x), mm(pc_.y)),
                ]);
                tem_posicao = true;
            }
        }
    }
    if tem_posicao {
        p.texto(
            MARGEM * PT,
            (RODAPE - 6.0) * PT,
            Fonte::Normal,
            6.0,
            "x, y da legenda: canto inferior esquerdo da peça, em mm, a partir do canto inferior esquerdo da área útil.",
        );
    }
    if legenda.is_empty() {
        return Vec::new();
    }
    let capacidade = ((area_h - 6.0) / LINHA_LEGENDA) as usize;
    let mut cols = colunas(&legenda, capacidade);
    if cols.len() > 1 {
        // Uma linha para o aviso de que a legenda continua.
        cols = colunas(&legenda, capacidade - 1);
    }
    let resto: Vec<Vec<String>> = cols.iter().skip(1).flatten().cloned().collect();
    let lx = (MARGEM + area_w + 4.0) * PT;
    let mut ly = ALTURA_MM - MARGEM - CABECALHO - 2.0;
    p.texto(lx, ly * PT, Fonte::Negrito, 7.0, "Legenda");
    for linha in cols[0].iter().flatten() {
        ly -= LINHA_LEGENDA;
        let t = crate::pdf::limitar_texto(Fonte::Normal, 5.5, linha, (LEGENDA_LARGURA - 4.0) * PT);
        p.texto(lx, ly * PT, Fonte::Normal, 5.5, &t);
    }
    if !resto.is_empty() {
        ly -= LINHA_LEGENDA;
        p.texto(
            lx,
            ly * PT,
            Fonte::Normal,
            5.5,
            "(continua na página seguinte)",
        );
    }
    resto
}

/// Páginas "Legenda da chapa n de N (continuação)" com o que não coube na página da chapa.
fn paginas_de_continuacao(
    obra: &str,
    titulo: &str,
    c: &ChapaDoPlano,
    n: usize,
    de: usize,
    resto: &[Vec<String>],
) -> Vec<Pagina> {
    if resto.is_empty() {
        return Vec::new();
    }
    let topo = ALTURA_MM - MARGEM;
    let capacidade = ((topo - 22.0 - RODAPE) / LINHA_LEGENDA) as usize;
    let cols = colunas(resto, capacidade);
    let total = cols.chunks(COLUNAS_DE_CONTINUACAO).count();
    let mut paginas = Vec::new();
    for (k, grupo) in cols.chunks(COLUNAS_DE_CONTINUACAO).enumerate() {
        let mut p = Pagina::nova(LARGURA_MM * PT, ALTURA_MM * PT);
        p.texto(
            MARGEM * PT,
            (topo - 5.0) * PT,
            Fonte::Negrito,
            12.0,
            &limitar(Fonte::Negrito, 12.0, &format!("{titulo} - {obra}")),
        );
        let parte = if total > 1 {
            format!(" - parte {} de {total}", k + 1)
        } else {
            String::new()
        };
        p.texto(
            MARGEM * PT,
            (topo - 11.0) * PT,
            Fonte::Negrito,
            10.0,
            &limitar(
                Fonte::Negrito,
                10.0,
                &format!(
                    "Legenda da chapa {n} de {de} (continuação) - {} {} mm{parte}",
                    c.nome_material,
                    mm(c.espessura)
                ),
            ),
        );
        for (j, col) in grupo.iter().enumerate() {
            let lx = (MARGEM + j as f64 * LARGURA_COLUNA) * PT;
            let mut ly = topo - 19.0;
            for linha in col.iter().flatten() {
                let t = crate::pdf::limitar_texto(
                    Fonte::Normal,
                    6.0,
                    linha,
                    (LARGURA_COLUNA - 3.0) * PT,
                );
                p.texto(lx, ly * PT, Fonte::Normal, 6.0, &t);
                ly -= LINHA_LEGENDA;
            }
        }
        paginas.push(p);
    }
    paginas
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::peca::pecas_do_projeto;
    use crate::perfil::perfis_de_fabrica;
    use crate::plano_corte::{ResumoDoMaterial, planejar};
    use crate::testes_comuns::{Cena, cena, chapa_mat, mm as med};
    use modelo::{Fitas, TipoMaterial};

    fn plano_de(c: &Cena) -> Plano {
        let perfil = perfis_de_fabrica().remove(2);
        let pecas = pecas_do_projeto(&c.projeto, &perfil);
        planejar(&c.projeto, &perfil, &pecas).expect("plano")
    }

    /// Textos `(...) Tj` do conteúdo da página, na ordem em que foram escritos.
    fn textos(p: &Pagina) -> Vec<String> {
        let c = p.conteudo();
        let mut v = Vec::new();
        let mut i = 0;
        while let Some(pos) = c[i..].windows(4).position(|w| w == b" Td ") {
            let mut j = i + pos + 4;
            if c.get(j) != Some(&b'(') {
                i = j;
                continue;
            }
            j += 1;
            let mut s = String::new();
            while c[j] != b')' {
                if c[j] == b'\\' {
                    j += 1;
                }
                s.push(c[j] as char);
                j += 1;
            }
            v.push(s);
            i = j;
        }
        v
    }

    fn retangulos(p: &Pagina) -> usize {
        String::from_utf8_lossy(p.conteudo())
            .lines()
            .filter(|l| l.ends_with(" re S"))
            .count()
    }

    /// Para cada chapa: os textos da página dela e das páginas de continuação da legenda.
    fn por_chapa(doc: &Documento) -> Vec<(Vec<String>, Vec<String>)> {
        let mut r: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        for p in &doc.paginas {
            let t = textos(p);
            if t.iter()
                .any(|x| x.starts_with("Chapa ") && x.contains(" - aproveitamento"))
            {
                r.push((t, Vec::new()));
            } else if t.iter().any(|x| x.starts_with("Legenda da chapa")) {
                r.last_mut()
                    .expect("continuação depois da chapa")
                    .1
                    .extend(t);
            }
        }
        r
    }

    /// Toda peça aparece na página: o número ou o índice desenhado e a linha da legenda (a
    /// legenda nunca tem índice que não foi desenhado).
    fn conferir_identificacao(plano: &Plano, doc: &Documento) {
        let paginas = por_chapa(doc);
        assert_eq!(paginas.len(), plano.chapas.len());
        for (chapa, (pagina, continuacao)) in plano.chapas.iter().zip(&paginas) {
            let legenda: Vec<&String> = pagina.iter().chain(continuacao).collect();
            for (k, p) in chapa.pecas.iter().enumerate() {
                let indice = (k + 1).to_string();
                let numero_desenhado = pagina.contains(&p.numero);
                let indice_desenhado = pagina.contains(&indice);
                assert!(
                    numero_desenhado || indice_desenhado,
                    "peça {} sem identificação",
                    p.numero
                );
                if indice_desenhado {
                    let pref = format!("{indice} = {} (", p.numero);
                    assert!(
                        legenda.iter().any(|l| l.starts_with(&pref)),
                        "índice {indice} sem legenda"
                    );
                } else {
                    // Sem índice desenhado: o número está dentro do retângulo, ou a peça vem
                    // na legenda pelo número, com a posição.
                    assert!(
                        numero_desenhado
                            || legenda
                                .iter()
                                .any(|l| l.starts_with(&format!("{} (", p.numero))),
                        "peça {} sem número desenhado nem linha de legenda",
                        p.numero
                    );
                }
                // Todo número de peça aparece em algum texto do PDF.
                assert!(
                    doc.paginas
                        .iter()
                        .flat_map(textos)
                        .any(|t| t.contains(&p.numero)),
                    "número {} fora do PDF",
                    p.numero
                );
            }
            // Todo índice na legenda foi desenhado.
            for l in &legenda {
                if let Some((ind, _)) = l.split_once(" = ")
                    && ind.chars().all(|c| c.is_ascii_digit())
                {
                    assert!(
                        pagina.iter().any(|t| t == ind),
                        "legenda cita {ind} sem desenhar"
                    );
                }
            }
        }
    }

    #[test]
    fn pecas_finas_tem_indice_dentro_ou_fora_com_posicao_na_legenda() {
        let mut c = cena();
        let medidas = [
            (2000.0, 30.0),
            (2000.0, 12.0),
            (1800.0, 18.0),
            (1500.0, 6.0),
            (800.0, 500.0),
            (700.0, 300.0),
        ];
        for (i, (cc, ll)) in medidas.iter().enumerate() {
            let ch = c.chapa(i as u16 + 1, *cc, *ll, 18.0, Fitas::default());
            c.inserir(ch);
        }
        let plano = plano_de(&c);
        let doc = monta_documento("Obra", "Perfil", &plano, None);
        conferir_identificacao(&plano, &doc);
        let todos: Vec<String> = doc.paginas.iter().flat_map(textos).collect();
        // A peça de 6 mm sai com índice fora, linha de chamada e posição na legenda.
        assert!(
            todos.iter().any(|t| t.contains("(fora da peça)")),
            "{todos:?}"
        );
        // Retângulos: chapa + área útil + peças, em cada página de chapa.
        let (chapa, pagina) = (
            &plano.chapas[0],
            doc.paginas.iter().find(|p| {
                textos(p)
                    .iter()
                    .any(|t| t.starts_with("Chapa ") && t.contains(" - aproveitamento"))
            }),
        );
        assert_eq!(retangulos(pagina.expect("página")), 2 + chapa.pecas.len());
    }

    #[test]
    fn cento_e_vinte_pecas_pequenas_legenda_continua_em_outra_pagina() {
        let mut c = cena();
        for i in 0..120u16 {
            let ch = c.chapa(i + 1, 90.0, 80.0, 18.0, Fitas::default());
            c.inserir(ch);
        }
        let plano = plano_de(&c);
        assert_eq!(plano.chapas.len(), 1);
        let doc = monta_documento("Obra", "Perfil", &plano, None);
        conferir_identificacao(&plano, &doc);
        let todos: Vec<String> = doc.paginas.iter().flat_map(textos).collect();
        assert!(!todos.iter().any(|t| t.contains("ver lista")), "{todos:?}");
        assert!(todos.iter().any(|t| t.contains("(continuação)")));
        assert!(
            todos
                .iter()
                .any(|t| t.starts_with("(continua na página seguinte)"))
        );
        // Todas as 120 linhas da legenda estão no PDF.
        let linhas = todos
            .iter()
            .filter(|t| {
                t.split_once(" = ")
                    .is_some_and(|(i, _)| i.parse::<usize>().is_ok())
            })
            .count();
        assert_eq!(linhas, 120);
        // O rodapé conta as páginas de continuação.
        let n = doc.paginas.len();
        assert!(n > 2);
        let ultimo = textos(doc.paginas.last().expect("páginas"));
        assert!(ultimo.contains(&format!("Página {n} de {n}")), "{ultimo:?}");
    }

    #[test]
    fn muitas_pecas_finas_nunca_listam_indice_nao_desenhado() {
        // Tiras finas demais para a faixa de índices comportar todas: o que sobra vai à legenda
        // pelo número e pela posição.
        let mut c = cena();
        for i in 0..300u16 {
            let ch = c.chapa(i + 1, 1800.0, 6.0, 18.0, Fitas::default());
            c.inserir(ch);
        }
        let plano = plano_de(&c);
        let doc = monta_documento("Obra", "Perfil", &plano, None);
        let paginas = por_chapa(&doc);
        for (chapa, (pagina, continuacao)) in plano.chapas.iter().zip(&paginas) {
            let legenda: Vec<&String> = pagina.iter().chain(continuacao).collect();
            for (k, p) in chapa.pecas.iter().enumerate() {
                let indice = (k + 1).to_string();
                let desenhado = pagina.contains(&indice);
                let na_legenda_pelo_indice = legenda
                    .iter()
                    .any(|l| l.starts_with(&format!("{indice} = {} (", p.numero)));
                let na_legenda_pelo_numero = legenda
                    .iter()
                    .any(|l| l.starts_with(&format!("{} (", p.numero)));
                assert!(
                    (desenhado && na_legenda_pelo_indice) || (!desenhado && na_legenda_pelo_numero),
                    "peça {} sem identificação",
                    p.numero
                );
            }
        }
    }

    #[test]
    fn rotulo_de_veio_so_com_veio_e_duas_chapas_do_mesmo_material() {
        let mut c = cena();
        let mut m = chapa_mat("Carvalho", 18.0);
        if let TipoMaterial::Chapa { tem_veio, .. } = &mut m.tipo {
            *tem_veio = true;
        }
        let mat = c.inserir(m);
        // 2000 x 1000 duas vezes: uma por chapa (1000 + serra + 1000 > 1830).
        for i in 0..2u16 {
            let mut ch = c.chapa(i + 1, 2000.0, 1000.0, 18.0, Fitas::default());
            ch.material = mat;
            c.inserir(ch);
        }
        let plano = plano_de(&c);
        assert_eq!(plano.chapas.len(), 2);
        let doc = monta_documento("Obra", "Perfil", &plano, None);
        let todos: Vec<String> = doc.paginas.iter().flat_map(textos).collect();
        assert!(todos.iter().any(|t| t.starts_with("Chapa 1 de 2 ")));
        assert!(todos.iter().any(|t| t.starts_with("Chapa 2 de 2 ")));
        let com_veio = todos
            .iter()
            .filter(|t| t.contains("veio ao longo do comprimento"))
            .count();
        assert_eq!(com_veio, 2);
        // Resumo + duas chapas, rodapé "Página n de 3".
        assert_eq!(doc.paginas.len(), 3);
        assert!(textos(&doc.paginas[2]).contains(&"Página 3 de 3".to_owned()));
        // Sem veio no material, o rótulo não sai.
        let mut c = cena();
        let ch = c.chapa(1, 500.0, 300.0, 18.0, Fitas::default());
        c.inserir(ch);
        let doc = monta_documento("Obra", "Perfil", &plano_de(&c), None);
        let todos: Vec<String> = doc.paginas.iter().flat_map(textos).collect();
        assert!(!todos.iter().any(|t| t.contains("veio")));
    }

    #[test]
    fn plano_de_nesting_diz_fresa_espaco_e_o_arquivo_de_cada_chapa() {
        let mut c = cena();
        let ch = c.chapa(1, 900.0, 600.0, 18.0, Fitas::default());
        c.inserir(ch);
        let mut perfil = perfis_de_fabrica().remove(2);
        perfil.plano.nesting = Some(crate::perfil::ConfigNesting {
            diametro_da_fresa: Some(med(6.0)),
            folga: med(0.5),
        });
        let pecas = pecas_do_projeto(&c.projeto, &perfil);
        let plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
        let nomes: Vec<String> = (0..plano.chapas.len())
            .map(|i| format!("chapas/chapa-{:02}.dxf", i + 1))
            .collect();
        let todos =
            |doc: &Documento| -> Vec<String> { doc.paginas.iter().flat_map(textos).collect() };
        let com = todos(&monta_documento("Obra", "Perfil X", &plano, Some(&nomes)));
        assert!(
            com.iter().any(|t| t == "Plano de nesting - Obra"),
            "{com:?}"
        );
        assert!(
            com.iter()
                .any(|t| t.contains("fresa de 6 mm, espaço de 6,5 mm entre peças")),
            "{com:?}"
        );
        assert!(!com.iter().any(|t| t.contains("serra")), "{com:?}");
        assert!(
            com.iter().any(|t| t.contains("Arranjo livre, não ótimo.")),
            "{com:?}"
        );
        assert!(
            com.iter()
                .any(|t| t == "Arquivo DXF desta chapa: chapas/chapa-01.dxf"),
            "{com:?}"
        );
        // Sem os arquivos (saída de chapas desligada): nada disso na página da chapa.
        let sem = todos(&monta_documento("Obra", "Perfil X", &plano, None));
        assert!(!sem.iter().any(|t| t.starts_with("Arquivo DXF")), "{sem:?}");
        // O plano de serra continua com o título e o texto de hoje.
        let serra = todos(&monta_documento("Obra", "Perfil X", &plano_de(&c), None));
        assert!(
            serra.iter().any(|t| t == "Plano de corte - Obra"),
            "{serra:?}"
        );
        assert!(
            serra.iter().any(|t| t.contains("serra de 4 mm")),
            "{serra:?}"
        );
        assert!(
            serra
                .iter()
                .any(|t| t.contains("Plano com menos chapas entre dois métodos, não ótimo.")),
            "{serra:?}"
        );
    }

    #[test]
    fn titulo_e_material_longos_sao_limitados() {
        let mut c = cena();
        let ch = c.chapa(1, 500.0, 300.0, 18.0, Fitas::default());
        c.inserir(ch);
        let mut plano = plano_de(&c);
        plano.chapas[0].nome_material = "M".repeat(400);
        let obra = "Obra ".repeat(80);
        let doc = monta_documento(&obra, &"P".repeat(300), &plano, None);
        let largura = (LARGURA_MM - 2.0 * MARGEM) * PT;
        for pagina in &doc.paginas {
            for t in textos(pagina) {
                // Nenhum cabeçalho passa da largura útil (título a 12 pt ou mais estreito, o resto a 9 pt).
                let (fonte, tam) = if t.starts_with("Plano de corte") {
                    (Fonte::Negrito, 12.0)
                } else if t.starts_with("Material:") || t.starts_with("Perfil:") {
                    (Fonte::Normal, 9.0)
                } else {
                    continue;
                };
                assert!(
                    largura_do_texto(fonte, tam, &t) <= largura + 1e-6,
                    "{} ...",
                    &t[..20]
                );
            }
        }
        let todos: Vec<String> = doc.paginas.iter().flat_map(textos).collect();
        assert!(todos.iter().any(|t| t.starts_with("Material: MMM")));
    }

    #[test]
    fn resumo_acima_de_24_materiais_continua_em_outra_pagina() {
        let linhas: Vec<ResumoDoMaterial> = (0..30)
            .map(|i| ResumoDoMaterial {
                material: modelo::Id::novo(),
                nome_material: format!("Material {i}"),
                espessura: med(18.0),
                comprimento: med(2750.0),
                largura: med(1850.0),
                chapas: 0,
                pecas: 0,
                aproveitamento: 0.0,
            })
            .collect();
        let plano = Plano {
            nesting: None,
            serra: med(4.0),
            chapas: Vec::new(),
            por_material: linhas,
            aproveitamento_total: 0.0,
            informacoes: Vec::new(),
        };
        let doc = monta_documento("Obra", "Perfil", &plano, None);
        assert_eq!(doc.paginas.len(), 2);
        let primeira = textos(&doc.paginas[0]);
        let segunda = textos(&doc.paginas[1]);
        assert!(primeira.contains(&"Material 23".to_owned()));
        assert!(!primeira.contains(&"Material 24".to_owned()));
        assert!(segunda.contains(&"Material 29".to_owned()));
        assert!(segunda.contains(&"Página 2 de 2".to_owned()));
        // O PDF fecha (xref e páginas) mesmo assim.
        assert!(doc.para_bytes().starts_with(b"%PDF-1.4"));
    }
}
