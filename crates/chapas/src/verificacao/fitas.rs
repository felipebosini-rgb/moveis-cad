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
//! - Mas a borda nova, a inclinada do recorte, fica à vista: quando a borda inteira é tomada, o
//!   recorte que a cobre tem de levar fita (`Usinagem::Recorte.fita`). Recorte de área menor que
//!   1 mm² ou que não toca a chapa não tira borda nenhuma.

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
        let (c, l) = (chapa.comprimento.mm(), chapa.largura.mm());
        let cortes = cortes_da_chapa(chapa);
        let mut faltando: Vec<&str> = Vec::new();
        let mut recorte_sem_fita = false;
        for borda in bordas_exigidas(chapa, exigencia, frente) {
            let (a, b) = segmento_da_borda(borda, c, l);
            match recortes_que_tomam_a_borda(&cortes, a, b) {
                // A borda não existe mais: a nova, a inclinada do recorte, é a que fica à vista.
                Some(que_tomam) => recorte_sem_fita |= que_tomam.iter().any(|k| !k.tem_fita),
                None if chapa.fitas.obter(borda).is_none() => faltando.push(nome_borda(borda)),
                None => {}
            }
        }
        let mut partes = Vec::new();
        if !faltando.is_empty() {
            partes.push(format!(
                "a borda{} {} fica{} à vista e está{} sem fita",
                if faltando.len() == 1 { "" } else { "s" },
                faltando.join(", "),
                if faltando.len() == 1 { "" } else { "m" },
                if faltando.len() == 1 { "" } else { "o" },
            ));
        }
        if recorte_sem_fita {
            partes.push("a borda inclinada do recorte fica à vista e está sem fita".to_string());
        }
        if partes.is_empty() {
            continue;
        }
        ocorrencias.adicionar(
            vec![modelo::RefObjeto::Chapa(id)],
            format!("{}: {}", rotulo(chapa), partes.join("; ")),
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

/// Um recorte que conta para a borda da chapa: o contorno (mm) e se ele leva fita nas arestas que
/// cria (`Usinagem::Recorte.fita`).
struct Corte {
    contorno: Vec<(f64, f64)>,
    tem_fita: bool,
}

/// Os recortes da chapa que contam para as bordas (ver [`cortes_validos`]).
fn cortes_da_chapa(chapa: &Chapa) -> Vec<Corte> {
    let recortes = chapa.usinagens.iter().filter_map(|u| match u {
        Usinagem::Recorte { contorno, fita, .. } => Some((
            contorno.iter().map(|p| (p.x.mm(), p.y.mm())).collect(),
            fita.is_some(),
        )),
        _ => None,
    });
    cortes_validos(chapa.comprimento.mm(), chapa.largura.mm(), recortes)
}

/// Os recortes que contam para a borda: os de área de pelo menos 1 mm² que tocam o interior da
/// chapa. Um recorte degenerado, ou encostado por fora, não tira borda nenhuma.
fn cortes_validos(
    c: f64,
    l: f64,
    recortes: impl Iterator<Item = (Vec<(f64, f64)>, bool)>,
) -> Vec<Corte> {
    recortes
        .filter(|(contorno, _)| area(contorno) >= 1.0 && toca_o_interior(contorno, c, l))
        .map(|(contorno, tem_fita)| Corte { contorno, tem_fita })
        .collect()
}

/// A área do polígono (fórmula de Gauss), em mm².
fn area(p: &[(f64, f64)]) -> f64 {
    let n = p.len();
    let soma: f64 = (0..n)
        .map(|i| {
            let ((x1, y1), (x2, y2)) = (p[i], p[(i + 1) % n]);
            x1 * y2 - x2 * y1
        })
        .sum();
    soma.abs() / 2.0
}

/// Se o polígono toca o interior aberto da chapa (`0..c × 0..l`): um vértice ou o meio de uma
/// aresta dentro dela, ou o centro da chapa dentro do polígono.
fn toca_o_interior(p: &[(f64, f64)], c: f64, l: f64) -> bool {
    let dentro = |q: (f64, f64)| q.0 > 1e-6 && q.0 < c - 1e-6 && q.1 > 1e-6 && q.1 < l - 1e-6;
    let n = p.len();
    p.iter().any(|q| dentro(*q))
        || (0..n).any(|i| {
            let ((x1, y1), (x2, y2)) = (p[i], p[(i + 1) % n]);
            dentro(((x1 + x2) / 2.0, (y1 + y2) / 2.0))
        })
        || dentro_fechado((c / 2.0, l / 2.0), p)
}

/// Os pontos `a` e `b` do segmento que é a borda `borda` da chapa `c × l`.
fn segmento_da_borda(borda: Borda, c: f64, l: f64) -> ((f64, f64), (f64, f64)) {
    match borda {
        Borda::C1 => ((0.0, 0.0), (c, 0.0)),
        Borda::C2 => ((0.0, l), (c, l)),
        Borda::L1 => ((0.0, 0.0), (0.0, l)),
        Borda::L2 => ((c, 0.0), (c, l)),
    }
}

/// Se a borda `a → b` não existe mais, porque a união dos recortes a cobre inteira: devolve os
/// recortes que cobrem algum pedaço dela (são as arestas deles que ficam à vista). `None` se a
/// borda continua existindo, ou se não há recorte.
fn recortes_que_tomam_a_borda(
    cortes: &[Corte],
    a: (f64, f64),
    b: (f64, f64),
) -> Option<Vec<&Corte>> {
    let poligonos: Vec<&[(f64, f64)]> = cortes.iter().map(|k| k.contorno.as_slice()).collect();
    if poligonos.is_empty() || !segmento_coberto(a, b, &poligonos) {
        return None;
    }
    Some(
        cortes
            .iter()
            .filter(|k| pedaco_no_poligono(a, b, &k.contorno))
            .collect(),
    )
}

/// Se o segmento `a → b` está, inteiro, dentro da união dos polígonos (fechados: a borda do
/// polígono conta). Corta o segmento nos pontos em que ele cruza as arestas (e nas projeções dos
/// vértices) e confere o meio de cada pedaço.
fn segmento_coberto<P: AsRef<[(f64, f64)]>>(a: (f64, f64), b: (f64, f64), poligonos: &[P]) -> bool {
    let d = (b.0 - a.0, b.1 - a.1);
    let len2 = d.0 * d.0 + d.1 * d.1;
    if len2 <= 0.0 {
        return false;
    }
    cortes_do_segmento(a, b, poligonos).windows(2).all(|w| {
        if (w[1] - w[0]) * len2.sqrt() < 1e-6 {
            return true;
        }
        let t = (w[0] + w[1]) / 2.0;
        let meio = (a.0 + d.0 * t, a.1 + d.1 * t);
        poligonos.iter().any(|p| dentro_fechado(meio, p.as_ref()))
    })
}

/// Se algum pedaço do segmento `a → b`, de mais de 1 nm, está dentro do polígono (ou na borda dele).
fn pedaco_no_poligono(a: (f64, f64), b: (f64, f64), poligono: &[(f64, f64)]) -> bool {
    let d = (b.0 - a.0, b.1 - a.1);
    let len2 = d.0 * d.0 + d.1 * d.1;
    if len2 <= 0.0 {
        return false;
    }
    cortes_do_segmento(a, b, &[poligono]).windows(2).any(|w| {
        if (w[1] - w[0]) * len2.sqrt() < 1e-6 {
            return false;
        }
        let t = (w[0] + w[1]) / 2.0;
        dentro_fechado((a.0 + d.0 * t, a.1 + d.1 * t), poligono)
    })
}

/// Os parâmetros `t` (de 0 a 1) em que o segmento `a → b` cruza as arestas dos polígonos, e as
/// projeções dos vértices nele, com 0 e 1, em ordem.
fn cortes_do_segmento<P: AsRef<[(f64, f64)]>>(
    a: (f64, f64),
    b: (f64, f64),
    poligonos: &[P],
) -> Vec<f64> {
    let d = (b.0 - a.0, b.1 - a.1);
    let len2 = d.0 * d.0 + d.1 * d.1;
    let mut ts = vec![0.0, 1.0];
    for poligono in poligonos {
        let poligono: &[(f64, f64)] = poligono.as_ref();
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
    ts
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
    use super::{cortes_validos, recortes_que_tomam_a_borda, segmento_coberto};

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

    /// Os recortes que contam para uma chapa de 864 × 400: (contorno, se tem fita).
    fn validos(recortes: Vec<(Vec<(f64, f64)>, bool)>) -> Vec<super::Corte> {
        cortes_validos(864.0, 400.0, recortes.into_iter())
    }

    #[test]
    fn recorte_degenerado_nao_tira_a_borda() {
        // Área zero: o recorte (0,0),(864,0),(432,0) não conta, e a C1 continua existindo.
        let degenerado = vec![(0.0, 0.0), (864.0, 0.0), (432.0, 0.0)];
        let cortes = validos(vec![(degenerado, false)]);
        assert!(cortes.is_empty());
        let a = (0.0, 0.0);
        let b = (864.0, 0.0);
        assert!(recortes_que_tomam_a_borda(&cortes, a, b).is_none());
    }

    #[test]
    fn recorte_encostado_por_fora_nao_tira_a_borda() {
        // 0..864 × −10..0: encosta na C1 por fora, sem tocar o interior da chapa.
        let encostado = vec![(0.0, -10.0), (864.0, -10.0), (864.0, 0.0), (0.0, 0.0)];
        let cortes = validos(vec![(encostado, false)]);
        assert!(cortes.is_empty());
    }

    #[test]
    fn faixa_fina_que_toma_a_borda_inteira_conta_e_pede_fita() {
        // 0..864 × 0..2 sem fita: a borda C1 some, e a nova (y = 2) fica à vista.
        let faixa = vec![(0.0, 0.0), (864.0, 0.0), (864.0, 2.0), (0.0, 2.0)];
        let cortes = validos(vec![(faixa, false)]);
        let tomam = recortes_que_tomam_a_borda(&cortes, (0.0, 0.0), (864.0, 0.0))
            .expect("a C1 está inteira no recorte");
        assert_eq!(tomam.len(), 1);
        assert!(!tomam[0].tem_fita);
    }

    #[test]
    fn recorte_que_toma_a_borda_com_fita_nao_pede_mais_nada() {
        let triangulo = vec![(0.0, 0.0), (322.0, 0.0), (322.0, 322.0)];
        let cortes = validos(vec![(triangulo, true)]);
        let tomam = recortes_que_tomam_a_borda(&cortes, (0.0, 0.0), (322.0, 0.0))
            .expect("a C1 está inteira no triângulo");
        assert!(tomam.iter().all(|k| k.tem_fita));
    }

    #[test]
    fn metade_da_borda_tomada_nao_entra_na_regra_nova() {
        // Só metade da C1 é tomada: a borda continua existindo, e a regra da fita não se aplica.
        let metade = vec![(0.0, 0.0), (161.0, 0.0), (161.0, 322.0)];
        let cortes = validos(vec![(metade, false)]);
        assert!(recortes_que_tomam_a_borda(&cortes, (0.0, 0.0), (322.0, 0.0)).is_none());
    }
}
