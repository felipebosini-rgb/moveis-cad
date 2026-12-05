//! Conferência das cotas refeitas contra as do AutoCAD (porte de `ConferirTextoDoArquivo` e
//! `ConferirDesenho` de `teste.dxf.pas` do original).
#![allow(dead_code)]

use cad2d::cotas::{ModoDeMedida, gerar_bloco_cota_no_modo};
use cad2d::documento::{Bloco, Cota, Documento2D, Entidade2D, Forma2D, Solido, TextoMultilinha};

use super::{TOL, doc};

type Segmento = [f64; 4];

fn todas_as_linhas(b: &Bloco) -> Vec<Segmento> {
    b.entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some([l.inicio.x, l.inicio.y, l.fim.x, l.fim.y]),
            _ => None,
        })
        .collect()
}

fn segmento_igual(a: &Segmento, b: &Segmento, tol: f64) -> bool {
    let perto = |x: f64, y: f64| (x - y).abs() < tol;
    (perto(a[0], b[0]) && perto(a[1], b[1]) && perto(a[2], b[2]) && perto(a[3], b[3]))
        || (perto(a[0], b[2]) && perto(a[1], b[3]) && perto(a[2], b[0]) && perto(a[3], b[1]))
}

/// Mesmo polígono: o canto 2 (ponta) igual e os cantos 0 e 1 (base) iguais, em qualquer ordem.
fn solido_igual(a: &Solido, b: &Solido) -> bool {
    let perto = |p: &cad2d::documento::Vetor3D, q: &cad2d::documento::Vetor3D| {
        (p.x - q.x).abs() <= 1e-3 && (p.y - q.y).abs() <= 1e-3
    };
    perto(&a.cantos[2], &b.cantos[2])
        && perto(&a.cantos[3], &b.cantos[3])
        && ((perto(&a.cantos[0], &b.cantos[0]) && perto(&a.cantos[1], &b.cantos[1]))
            || (perto(&a.cantos[0], &b.cantos[1]) && perto(&a.cantos[1], &b.cantos[0])))
}

fn mtexto_do_bloco(b: &Bloco) -> Option<&TextoMultilinha> {
    b.entidades.iter().find_map(|e| match &e.forma {
        Forma2D::TextoMultilinha(m) => Some(m),
        _ => None,
    })
}

fn normalizar_360(x: f64) -> f64 {
    x - 360.0 * (x / 360.0).round_ties_even()
}

/// Linhas (todas) e setas (SOLID e INSERT) do bloco refeito iguais às do bloco do AutoCAD, cada
/// uma com uma distinta do programa. Tolerância 0,001 mm; os segmentos paralelos à linha de cota
/// ganham `tol_paralela` (texto horizontal numa linha inclinada). `dir` = direção da linha de
/// cota.
pub fn conferir_desenho(
    nome: &str,
    ba: &Bloco,
    bd: &Bloco,
    tol_paralela: f64,
    dir: (f64, f64),
) -> Result<(), String> {
    let seg_a = todas_as_linhas(ba);
    let seg_d = todas_as_linhas(bd);
    if seg_a.len() != seg_d.len() {
        return Err(format!(
            "{nome}: número de linhas: AutoCAD {}, programa {}",
            seg_a.len(),
            seg_d.len()
        ));
    }
    let mut usado = vec![false; seg_d.len()];
    for (k, a) in seg_a.iter().enumerate() {
        let mut tol = 1e-3;
        let comp = (a[2] - a[0]).hypot(a[3] - a[1]);
        if comp > 1e-9 {
            let cruz = ((a[2] - a[0]) * dir.1 - (a[3] - a[1]) * dir.0) / comp;
            if cruz.abs() < 1e-6 {
                tol = tol_paralela;
            }
        }
        let achou = (0..seg_d.len()).find(|&q| !usado[q] && segmento_igual(a, &seg_d[q], tol));
        match achou {
            Some(q) => usado[q] = true,
            None => {
                return Err(format!(
                    "{nome}: linha {k} do AutoCAD ({},{})-({},{}) não saiu igual; as do programa: {seg_d:?}",
                    a[0], a[1], a[2], a[3]
                ));
            }
        }
    }
    let contar =
        |b: &Bloco, tipo: &str| b.entidades.iter().filter(|e| e.nome_dxf() == tipo).count();
    for tipo in ["SOLID", "INSERT"] {
        if contar(ba, tipo) != contar(bd, tipo) {
            return Err(format!(
                "{nome}: número de setas {tipo}: AutoCAD {}, programa {}",
                contar(ba, tipo),
                contar(bd, tipo)
            ));
        }
    }
    for e in &ba.entidades {
        match &e.forma {
            Forma2D::Solido(s) => {
                let achou = bd
                    .entidades
                    .iter()
                    .any(|f| matches!(&f.forma, Forma2D::Solido(t) if solido_igual(s, t)));
                if !achou {
                    return Err(format!("{nome}: seta SOLID do AutoCAD não saiu igual"));
                }
            }
            Forma2D::Insercao(i) => {
                let achou = bd.entidades.iter().any(|f| match &f.forma {
                    Forma2D::Insercao(j) => {
                        (i.posicao.x - j.posicao.x).abs() < 1e-3
                            && (i.posicao.y - j.posicao.y).abs() < 1e-3
                            && normalizar_360(i.rotacao - j.rotacao).abs() < 1e-3
                    }
                    _ => false,
                });
                if !achou {
                    return Err(format!(
                        "{nome}: seta INSERT do AutoCAD não saiu igual (posição ou rotação)"
                    ));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// O ajuste da cota como número, senão o do estilo, senão o padrão.
pub fn var_cota(d: &Documento2D, c: &Cota, codigo: i32, padrao: f64) -> f64 {
    if let Some(v) = c.ajuste(codigo).and_then(|s| s.trim().parse::<f64>().ok()) {
        return v;
    }
    d.estilo_cota(&c.estilo)
        .map_or(padrao, |e| e.numero(codigo, padrao))
}

/// O que `conferir_texto_do_arquivo` achou.
#[derive(Debug)]
pub struct Conferencia {
    /// Quantas cotas tem o arquivo.
    pub total: usize,
    /// Número (de 1) das cotas que saíram diferentes do AutoCAD, com o motivo.
    pub diferentes: Vec<(usize, String)>,
}

impl Conferencia {
    pub fn indices(&self) -> Vec<usize> {
        self.diferentes.iter().map(|(k, _)| *k).collect()
    }
    /// Quantas cotas saíram iguais (o "cotas conferidas" do original).
    pub fn conferidas(&self) -> usize {
        self.total - self.diferentes.len()
    }
}

/// Cada cota do arquivo: o programa refaz o bloco `*D` e o MTEXT (posição, ângulo), o grupo 11 da
/// cota, as linhas e as setas saem como o AutoCAD gravou. Tolerância: 0,001 mm na posição, 0,001
/// grau no ângulo; `tol_paralela` vale só para segmentos paralelos à linha de cota quando o
/// texto horizontal fica numa linha inclinada.
pub fn conferir_texto_do_arquivo(
    arquivo: &str,
    tol_paralela: f64,
    modo: ModoDeMedida,
) -> Conferencia {
    let mut d = doc(arquivo);
    let ids: Vec<usize> = d
        .modelo
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e.forma, Forma2D::Cota(_)))
        .map(|(i, _)| i)
        .collect();
    let mut r = Conferencia {
        total: ids.len(),
        diferentes: Vec::new(),
    };
    for (n, &pos) in ids.iter().enumerate() {
        let indice = n + 1;
        let Forma2D::Cota(c0) = &d.modelo[pos].forma else {
            continue;
        };
        let mut c = c0.clone();
        let teta = if c.tipo == cad2d::documento::TipoCota::Linear {
            c.rotacao.to_radians()
        } else {
            (c.ponto14.y - c.ponto13.y).atan2(c.ponto14.x - c.ponto13.x)
        };
        let nome = format!("{arquivo}, cota {indice} ({} mm)", c.medida);
        let Some(antes) = d.bloco(&c.nome_bloco).cloned() else {
            r.diferentes.push((indice, format!("{nome}: sem bloco")));
            continue;
        };
        let Some(m_antes) = mtexto_do_bloco(&antes).cloned() else {
            r.diferentes
                .push((indice, format!("{nome}: bloco sem MTEXT")));
            continue;
        };
        let antes11 = c.ponto_texto;
        let nao_paralelo =
            var_cota(&d, &c, 73, 1.0) != 0.0 && teta.sin().abs() > 1e-6 && teta.cos().abs() > 1e-6;
        let resultado = (|| -> Result<(), String> {
            gerar_bloco_cota_no_modo(&mut d, &mut c, modo).map_err(|e| e.to_string())?;
            let depois = d
                .bloco(&c.nome_bloco)
                .ok_or_else(|| format!("{nome}: bloco novo não achado"))?;
            let m_dep = mtexto_do_bloco(depois)
                .ok_or_else(|| format!("{nome}: sem MTEXT no bloco novo"))?;
            let perto = |a: f64, b: f64, o: &str| -> Result<(), String> {
                if (a - b).abs() <= 1e-3 {
                    Ok(())
                } else {
                    Err(format!("{nome}: {o}: AutoCAD {a}, programa {b}"))
                }
            };
            perto(m_antes.posicao.x, m_dep.posicao.x, "X do texto")?;
            perto(m_antes.posicao.y, m_dep.posicao.y, "Y do texto")?;
            perto(
                0.0,
                normalizar_360(m_antes.rotacao - m_dep.rotacao),
                "ângulo do texto",
            )?;
            if m_antes.anexo != m_dep.anexo {
                return Err(format!("{nome}: anexo"));
            }
            perto(antes11.x, c.ponto_texto.x, "X do grupo 11")?;
            perto(antes11.y, c.ponto_texto.y, "Y do grupo 11")?;
            let tol = if nao_paralelo { tol_paralela } else { 1e-3 };
            conferir_desenho(&nome, &antes, depois, tol, (teta.cos(), teta.sin()))
        })();
        if let Err(m) = resultado {
            r.diferentes.push((indice, m));
        }
        // O bloco novo não é mais preciso: tira para a busca por nome não crescer.
        let novo = c.nome_bloco.clone();
        d.blocos.retain(|b| b.nome != novo || b.nome == antes.nome);
    }
    let _ = TOL;
    r
}

/// Só para o compilador: o tipo usado nas assinaturas acima.
pub fn _entidade(_: &Entidade2D) {}
