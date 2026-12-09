//! Borda à vista sem fita (CH015).
//!
//! # Leituras escolhidas
//!
//! - Só avalia móvel **com receita**: a regra de fita (`RegraFita`) é a do padrão da receita.
//!   Em móvel livre não avalia.
//! - Qual regra vale para cada papel:
//!   - `Porta`, `PortaCorrer`, `FrenteGaveta`, `FrenteFixa`, `Regua`: `fita.frentes`;
//!   - `LateralEsquerda` e `LateralDireita`: `fita.lateral_a_vista` se a lateral está marcada à
//!     vista em `caixa.lateral_a_vista` (esquerda = posição 0, direita = posição 1), senão
//!     `fita.caixa`;
//!   - `Base`, `Tampo`, `TravessaFrontal`, `TravessaTraseira`, `Divisoria`, `PrateleiraFixa`,
//!     `PrateleiraRegulavel`: `fita.caixa`;
//!   - os demais papéis (fundo, peças de gaveta, rodapé, tamponamento, fechamento, outros):
//!     nenhuma exigência.
//! - **Qual borda é "a da frente" e "a da traseira"**: a que a rotação da chapa aponta para a
//!   frente do **trecho** da chapa ou para trás dele, com mais de 45° de folga (produto escalar
//!   acima de 0,5). A frente do trecho é −Y no sistema reto dele, levado ao móvel pela
//!   transformação do trecho (`Receita::transformacao_do_trecho`). Em trecho sem rotação
//!   (móvel de um trecho, ou o trecho que passa de um L/U) é a frente do móvel. Chapa sem
//!   chave (manual) não é de trecho e usa a frente do móvel.
//! - Borda da frente exigida e sem fita, ou qualquer borda exigida sem fita, é aviso.
//! - Borda que não existe mais (o segmento inteiro dentro de um `Recorte` da própria chapa, como
//!   a C1 de uma base de canto diagonal) não é avaliada. Borda só parcialmente tomada continua.

use modelo::{Borda, BordasComFita, Chapa, Papel, Receita, RegraFita, Trecho, Usinagem};

use super::achado::Codigo;
use super::espaco::{FRENTE, direcao_no_movel, escalar, normal_local_da_borda};
use super::saida::{Ocorrencias, Saida};
use super::texto::{nome_borda, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let regra = &vista.padrao.fita;
    let mut ocorrencias = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if !chapa_com_medidas_validas(chapa) {
            continue;
        }
        let indice = chapa.chave().map_or(0, |k| k.trecho);
        let Some(trecho) = receita.trecho(indice.into()) else {
            continue;
        };
        let Some(exigencia) = exigencia(trecho, regra, &chapa.papel) else {
            continue;
        };
        let frente = frente_do_trecho(receita, chapa);
        let faltando: Vec<&str> = bordas_exigidas(chapa, exigencia, frente)
            .into_iter()
            .filter(|b| chapa.fitas.obter(*b).is_none())
            .filter(|b| !borda_tomada_por_recorte(chapa, *b))
            .map(nome_borda)
            .collect();
        if faltando.is_empty() {
            continue;
        }
        ocorrencias.adicionar(
            vec![modelo::RefObjeto::Chapa(id)],
            format!(
                "{}: a borda{} {} fica{} à vista e está{} sem fita",
                rotulo(chapa),
                if faltando.len() == 1 { "" } else { "s" },
                faltando.join(", "),
                if faltando.len() == 1 { "" } else { "m" },
                if faltando.len() == 1 { "" } else { "o" },
            ),
        );
    }
    ocorrencias.emitir(
        saida,
        Codigo::BordaAVistaSemFita,
        vista.id,
        "Aplique a fita na borda ou aceite o aviso.",
    );
}

fn exigencia(trecho: &Trecho, regra: &RegraFita, papel: &Papel) -> Option<BordasComFita> {
    match papel {
        Papel::Porta
        | Papel::PortaCorrer
        | Papel::FrenteGaveta
        | Papel::FrenteFixa
        | Papel::Regua => Some(regra.frentes),
        Papel::LateralEsquerda => Some(if trecho.caixa.lateral_a_vista[0] {
            regra.lateral_a_vista
        } else {
            regra.caixa
        }),
        Papel::LateralDireita => Some(if trecho.caixa.lateral_a_vista[1] {
            regra.lateral_a_vista
        } else {
            regra.caixa
        }),
        Papel::Base
        | Papel::Tampo
        | Papel::TravessaFrontal
        | Papel::TravessaTraseira
        | Papel::Divisoria
        | Papel::PrateleiraFixa
        | Papel::PrateleiraRegulavel
        | Papel::ReforcoDeCanto => Some(regra.caixa),
        _ => None,
    }
}

/// A direção da frente da chapa no espaço do móvel: a frente do trecho dela (−Y no sistema reto
/// do trecho, levado ao móvel), ou a frente do móvel se a chapa não é de trecho (sem chave).
fn frente_do_trecho(receita: &Receita, chapa: &Chapa) -> [f64; 3] {
    match chapa.chave() {
        Some(k) => receita
            .transformacao_do_trecho(usize::from(k.trecho))
            .aplicar_vetor(FRENTE),
        None => FRENTE,
    }
}

/// Se a borda inteira não existe mais: o segmento dela está dentro de um `Recorte` da própria
/// chapa (a C1 de uma base de canto diagonal, por exemplo). Uma borda só parcialmente tomada
/// continua sendo avaliada.
fn borda_tomada_por_recorte(chapa: &Chapa, borda: Borda) -> bool {
    let (c, l) = (chapa.comprimento.mm(), chapa.largura.mm());
    let (a, b) = match borda {
        Borda::C1 => ((0.0, 0.0), (c, 0.0)),
        Borda::C2 => ((0.0, l), (c, l)),
        Borda::L1 => ((0.0, 0.0), (0.0, l)),
        Borda::L2 => ((c, 0.0), (c, l)),
    };
    let recortes: Vec<Vec<(f64, f64)>> = chapa
        .usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Recorte { contorno, .. } => {
                Some(contorno.iter().map(|p| (p.x.mm(), p.y.mm())).collect())
            }
            _ => None,
        })
        .collect();
    !recortes.is_empty() && segmento_coberto(a, b, &recortes)
}

/// Se o segmento `a → b` está, inteiro, dentro da união dos polígonos (fechados: a borda do
/// polígono conta). Corta o segmento nos pontos em que ele cruza as arestas (e nas projeções dos
/// vértices) e confere o meio de cada pedaço.
fn segmento_coberto(a: (f64, f64), b: (f64, f64), poligonos: &[Vec<(f64, f64)>]) -> bool {
    let d = (b.0 - a.0, b.1 - a.1);
    let len2 = d.0 * d.0 + d.1 * d.1;
    if len2 <= 0.0 {
        return false;
    }
    let mut ts = vec![0.0, 1.0];
    for poligono in poligonos {
        let n = poligono.len();
        for i in 0..n {
            let p = poligono[i];
            let q = poligono[(i + 1) % n];
            let t_vertice = ((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / len2;
            if t_vertice > 0.0 && t_vertice < 1.0 {
                ts.push(t_vertice);
            }
            let e = (q.0 - p.0, q.1 - p.1);
            let denom = cross(d, e);
            if denom.abs() > 1e-12 {
                let ap = (p.0 - a.0, p.1 - a.1);
                let t = cross(ap, e) / denom;
                let u = cross(ap, d) / denom;
                if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                    ts.push(t);
                }
            }
        }
    }
    ts.sort_by(|x, y| x.total_cmp(y));
    ts.windows(2).all(|w| {
        if (w[1] - w[0]) * len2.sqrt() < 1e-6 {
            return true;
        }
        let t = (w[0] + w[1]) / 2.0;
        let meio = (a.0 + d.0 * t, a.1 + d.1 * t);
        poligonos.iter().any(|p| dentro_fechado(meio, p))
    })
}

fn cross(u: (f64, f64), v: (f64, f64)) -> f64 {
    u.0 * v.1 - u.1 * v.0
}

/// Se `p` está dentro do polígono, ou sobre a borda dele (regra par-ímpar para o interior).
fn dentro_fechado(p: (f64, f64), poligono: &[(f64, f64)]) -> bool {
    let n = poligono.len();
    if n < 3 {
        return false;
    }
    let mut dentro = false;
    for i in 0..n {
        let (x1, y1) = poligono[i];
        let (x2, y2) = poligono[(i + 1) % n];
        // Sobre a aresta (distância menor que 1 nm).
        let e = (x2 - x1, y2 - y1);
        let ee = e.0 * e.0 + e.1 * e.1;
        let t = if ee > 0.0 {
            (((p.0 - x1) * e.0 + (p.1 - y1) * e.1) / ee).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (cx, cy) = (x1 + e.0 * t, y1 + e.1 * t);
        if (p.0 - cx).hypot(p.1 - cy) < 1e-6 {
            return true;
        }
        if (y1 > p.1) != (y2 > p.1) && p.0 < (x2 - x1) * (p.1 - y1) / (y2 - y1) + x1 {
            dentro = !dentro;
        }
    }
    dentro
}

fn bordas_exigidas(chapa: &Chapa, exigencia: BordasComFita, frente: [f64; 3]) -> Vec<Borda> {
    let para_a_frente = |b: Borda, sentido: f64| {
        let normal = direcao_no_movel(chapa, normal_local_da_borda(b));
        escalar(normal, frente) * sentido > 0.5
    };
    match exigencia {
        BordasComFita::Nenhuma => Vec::new(),
        BordasComFita::Todas => Borda::TODAS.to_vec(),
        BordasComFita::SoFrente => Borda::TODAS
            .into_iter()
            .filter(|b| para_a_frente(*b, 1.0))
            .collect(),
        BordasComFita::TodasMenosTraseira => Borda::TODAS
            .into_iter()
            .filter(|b| !para_a_frente(*b, -1.0))
            .collect(),
    }
}

#[cfg(test)]
mod testes {
    use super::segmento_coberto;

    #[test]
    fn borda_inteira_dentro_de_um_recorte_some() {
        // A C1 (y = 0, de x 0 a 322) toda no contorno (0,0), (322,0), (322,322): a borda não existe.
        let triangulo = vec![(0.0, 0.0), (322.0, 0.0), (322.0, 322.0)];
        assert!(segmento_coberto((0.0, 0.0), (322.0, 0.0), &[triangulo]));
    }

    #[test]
    fn metade_da_borda_tomada_continua_sendo_avaliada() {
        // O recorte toma só x de 0 a 161 da C1: a metade de x 161 a 322 segue sendo borda.
        let metade = vec![(0.0, 0.0), (161.0, 0.0), (161.0, 322.0)];
        assert!(!segmento_coberto((0.0, 0.0), (322.0, 0.0), &[metade]));
    }

    #[test]
    fn a_borda_pode_ser_coberta_por_mais_de_um_recorte() {
        let esquerda = vec![(0.0, 0.0), (161.0, 0.0), (161.0, 50.0), (0.0, 50.0)];
        let direita = vec![(161.0, 0.0), (322.0, 0.0), (322.0, 50.0), (161.0, 50.0)];
        assert!(segmento_coberto(
            (0.0, 0.0),
            (322.0, 0.0),
            &[esquerda, direita]
        ));
    }

    #[test]
    fn borda_fora_do_recorte_nao_some() {
        // A L1 (x = 0) não toca o triângulo que começa em x = 10.
        let longe = vec![(10.0, 0.0), (100.0, 0.0), (100.0, 100.0)];
        assert!(!segmento_coberto((0.0, 0.0), (0.0, 100.0), &[longe]));
    }
}
