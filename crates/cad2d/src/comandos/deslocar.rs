//! Deslocar (`O`, `OFFSET`): uma cópia paralela a uma distância, do lado clicado (E3).
//!
//! # Regras
//!
//! - Serve para **linha, arco, círculo e polilinha** (aberta ou fechada). Outros tipos recusam.
//! - A distância é fixa ([`Distancia::Fixa`]) com um ou mais cliques de lado (**múltiplo**: cada
//!   clique desloca o resultado anterior, em cadeia, como o AutoCAD) ou **passando por um ponto**
//!   ([`Distancia::Passando`]: a distância e o lado saem do ponto).
//! - O objeto novo vai para a camada da origem ou para a **camada atual**
//!   ([`OpcoesDeDeslocar::camada_da_origem`]); herda cor, tipo de linha e demais propriedades.
//! - Com `apagar_origem` a origem sai (então a camada travada recusa, como no apagar); sem apagar,
//!   a origem de camada **travada** serve (não muda) e a desligada ou congelada não.
//! - Círculo e arco mudam de raio; se o raio não ficar positivo o deslocamento **some**
//!   ([`MotivoDeComando::DeslocamentoSome`]). A polilinha desloca cada trecho e liga os vizinhos
//!   pela interseção das curvas prolongadas (`OFFSETGAPTYPE` 0, cantos em ponta); trecho que o
//!   deslocamento inverte ou apaga sai. O que o AutoCAD faz a mais (cortar os laços que o
//!   deslocamento deixa nos cantos côncavos) **não** foi portado: ver o rastreio, decisão 8.
//! - A ponta de miter é limitada a 10 000 vezes a distância; além disso o canto vira um trecho
//!   reto (chanfrado). Larguras da polilinha não se preservam.
//!
//! O custo é `O(n)` no número de trechos do objeto; nada varre o documento além do índice.

use std::f64::consts::{PI, TAU};

use modelo::{Documento2D, Entidade2D, Forma2D, Id, Ponto2D};

use crate::edicao::geometria::no_plano;
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::IndiceEntidades;

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, efetivar, resolver_alvos};
use super::desenho::propriedades_novas;
use super::geo::{
    BOJO_MAXIMO, Caminho, Curva, Elevacao, Trecho, angulo, bojo_de, ccw, dist, finito,
    interseccoes, norm_2pi, p, tolerancia,
};
use super::motivo::invalido;

/// A distância do deslocamento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Distancia {
    /// Distância fixa (positiva); o lado vem dos cliques.
    Fixa(f64),
    /// Passando por este ponto: a distância é a do ponto à origem, e o lado é o do ponto.
    Passando(Ponto2D),
}

/// As opções do comando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpcoesDeDeslocar {
    /// Apaga a origem depois de deslocar (`Erase`).
    pub apagar_origem: bool,
    /// Põe o objeto novo na camada da origem (senão, na atual) (`Layer`).
    pub camada_da_origem: bool,
}

impl Default for OpcoesDeDeslocar {
    fn default() -> Self {
        OpcoesDeDeslocar {
            apagar_origem: false,
            camada_da_origem: true,
        }
    }
}

const LIMITE_DA_PONTA: f64 = 1e4;

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

/// Desloca a entidade `origem`. `lados`: um ponto por cópia (modo múltiplo = vários); ignorado
/// com [`Distancia::Passando`].
pub fn deslocar(
    documento: &mut Documento2D,
    origem: Id<Entidade2D>,
    distancia: Distancia,
    lados: &[Ponto2D],
    opcoes: OpcoesDeDeslocar,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    match distancia {
        Distancia::Fixa(d) => {
            if !d.is_finite() {
                return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
            }
            if d <= 0.0 {
                return recusa(invalido("A distância de deslocamento deve ser positiva."));
            }
            if lados.is_empty() {
                return recusa(invalido("Falta o ponto do lado do deslocamento."));
            }
            if lados.iter().any(|q| !finito(*q)) {
                return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
            }
        }
        Distancia::Passando(q) => {
            if !finito(q) {
                return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
            }
        }
    }
    if lados.len() > 10_000 {
        return recusa(MotivoDeComando::MuitasCopias {
            quantidade: lados.len() as u64,
            limite: 10_000,
        });
    }
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let alvos = resolver_alvos(documento, &indice, &regras, &[origem], opcoes.apagar_origem);
    if alvos.esta_vazio() {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let (_, lista) = alvos.ids[0];
    let Some(e) = indice.entidade(documento, origem) else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    if !no_plano(e) {
        return recusa(MotivoDeComando::ForaDoPlano);
    }
    let Some((caminho, tipo)) = Caminho::de_forma(&e.forma) else {
        return recusa(match e.forma {
            Forma2D::Linha(_) | Forma2D::Arco(_) | Forma2D::Circulo(_) | Forma2D::Polilinha(_) => {
                MotivoDeComando::GeometriaDegenerada
            }
            _ => MotivoDeComando::TipoNaoSuportado {
                tipo: e.nome_dxf().to_owned(),
                comando: "deslocar",
            },
        });
    };
    let modelo_poli = match &e.forma {
        Forma2D::Polilinha(pl) => Some(pl.clone()),
        _ => None,
    };
    let mut comuns = e.comuns.clone();
    let mut plano = Plano::default();
    if !opcoes.camada_da_origem {
        match propriedades_novas(documento) {
            Ok((novas, aviso)) => {
                comuns.camada = novas.camada;
                if let Some(a) = aviso {
                    plano.avisar(a);
                }
            }
            Err(r) => return ResultadoEdicao::recusado(r),
        }
    }

    // Os caminhos novos, em cadeia.
    let mut caminhos: Vec<Caminho> = Vec::new();
    match distancia {
        Distancia::Fixa(d) => {
            let mut atual = caminho.clone();
            for q in lados {
                let Some(lado) = lado_do_ponto(&atual, *q) else {
                    return recusa(invalido(
                        "O ponto do lado está sobre o objeto: não dá para saber de que lado deslocar.",
                    ));
                };
                match deslocar_caminho(&atual, lado * d) {
                    Ok(novo) => {
                        caminhos.push(novo.clone());
                        atual = novo;
                    }
                    Err(m) => {
                        if caminhos.is_empty() {
                            return recusa(m);
                        }
                        plano.avisar(format!(
                            "Só {} de {} cópias couberam: {m}",
                            caminhos.len(),
                            lados.len()
                        ));
                        break;
                    }
                }
            }
        }
        Distancia::Passando(q) => {
            let Some((_, _, d)) = caminho.mais_proximo(q) else {
                return recusa(MotivoDeComando::GeometriaDegenerada);
            };
            if d <= tolerancia(q) {
                return recusa(invalido(
                    "O ponto está sobre o objeto: a distância do deslocamento seria zero.",
                ));
            }
            let Some(lado) = lado_do_ponto(&caminho, q) else {
                return recusa(invalido("Não dá para saber de que lado fica o ponto."));
            };
            match deslocar_caminho(&caminho, lado * d) {
                Ok(novo) => caminhos.push(novo),
                Err(m) => return recusa(m),
            }
        }
    }

    let z = Elevacao::da_forma(&e.forma);
    for c in &caminhos {
        let Some(forma) = c.para_forma(tipo, modelo_poli.as_ref(), &z) else {
            return recusa(MotivoDeComando::GeometriaDegenerada);
        };
        plano.acrescentar(lista, Entidade2D::com_propriedades(forma, comuns.clone()));
    }
    if opcoes.apagar_origem {
        plano.expandir(origem, Vec::new());
    }
    drop(indice);
    efetivar(documento, plano, ctx, false)
}

// ---------------------------------------------------------------------------------------
// Geometria
// ---------------------------------------------------------------------------------------

/// O lado do ponto: `+1` à esquerda do sentido do caminho, `-1` à direita; `None` se está sobre ele.
pub fn lado_do_ponto(c: &Caminho, q: Ponto2D) -> Option<f64> {
    // (distância, produto vetorial com a tangente) de cada trecho.
    let mut medidas: Vec<(f64, f64)> = Vec::with_capacity(c.trechos.len());
    for t in &c.trechos {
        if t.degenerado() {
            continue;
        }
        let (_, pt) = t.mais_proximo(q);
        let (tx, ty) = match t.arco() {
            None => {
                let l = t.corda();
                ((t.b.x - t.a.x) / l, (t.b.y - t.a.y) / l)
            }
            Some(a) => {
                let (rx, ry) = ((pt.x - a.c.x) / a.r, (pt.y - a.c.y) / a.r);
                if t.bojo > 0.0 { (-ry, rx) } else { (ry, -rx) }
            }
        };
        medidas.push((dist(pt, q), tx * (q.y - pt.y) - ty * (q.x - pt.x)));
    }
    let menor = medidas.iter().map(|m| m.0).fold(f64::INFINITY, f64::min);
    if !menor.is_finite() || menor <= tolerancia(q) {
        return None;
    }
    // Perto de um vértice vários trechos empatam: vale o que não é tangente ao ponto (o ponto na
    // prolongação de um trecho tem produto zero com ele, mas não com o vizinho).
    let cruz = medidas
        .iter()
        .filter(|m| m.0 <= menor + tolerancia(q))
        .map(|m| m.1)
        .max_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    if cruz > 0.0 {
        Some(1.0)
    } else if cruz < 0.0 {
        Some(-1.0)
    } else {
        None
    }
}

/// O trecho deslocado `d` para a esquerda (negativo = direita); `None` se o arco some.
fn deslocar_trecho(t: &Trecho, d: f64) -> Option<Trecho> {
    match t.arco() {
        None => {
            let l = t.corda();
            let (nx, ny) = (-(t.b.y - t.a.y) / l * d, (t.b.x - t.a.x) / l * d);
            Some(Trecho::reto(
                p(t.a.x + nx, t.a.y + ny),
                p(t.b.x + nx, t.b.y + ny),
            ))
        }
        Some(a) => {
            let r2 = a.r - d * t.bojo.signum();
            if !(r2 > tolerancia(t.a) && r2.is_finite()) {
                return None;
            }
            let k = r2 / a.r;
            let mover = |q: Ponto2D| p(a.c.x + (q.x - a.c.x) * k, a.c.y + (q.y - a.c.y) * k);
            Some(Trecho {
                a: mover(t.a),
                b: mover(t.b),
                bojo: t.bojo,
            })
        }
    }
}

enum Junta {
    /// Os dois trechos terminam e começam neste ponto.
    Ponto(Ponto2D),
    /// Os deslocados não se encontram: um trecho liga o fim do primeiro ao começo do segundo. O
    /// terceiro número é o bojo dele: 0 é um trecho reto; não nulo é o arco de raio `|d|`
    /// centrado no vértice (canto externo com arco, ver [`junta`]).
    Ponte(Ponto2D, Ponto2D, f64),
}

impl Junta {
    fn fim_do_anterior(&self) -> Ponto2D {
        match self {
            Junta::Ponto(q) | Junta::Ponte(q, ..) => *q,
        }
    }
    fn inicio_do_seguinte(&self) -> Ponto2D {
        match self {
            Junta::Ponto(q) | Junta::Ponte(_, q, _) => *q,
        }
    }
}

fn junta(v: Ponto2D, x: &Trecho, y: &Trecho, d: f64) -> Junta {
    let tol = tolerancia(v).max(1e-9 * d.abs());
    if dist(x.b, y.a) <= tol * 10.0 {
        return Junta::Ponto(p((x.b.x + y.a.x) / 2.0, (x.b.y + y.a.y) / 2.0));
    }
    if let (Some(cx), Some(cy)) = (Curva::de_trecho(x), Curva::de_trecho(y)) {
        let melhor = interseccoes(&cx, &cy, true, true)
            .into_iter()
            .filter(|q| finito(*q))
            .min_by(|a, b| dist(*a, v).total_cmp(&dist(*b, v)));
        if let Some(q) = melhor
            && dist(q, v) <= LIMITE_DA_PONTA * d.abs().max(tol)
        {
            return Junta::Ponto(q);
        }
    }
    Junta::Ponte(x.b, y.a, bojo_da_junta_redonda(v, x, y, d))
}

/// Canto **externo** com um arco: os dois deslocados terminam a `|d|` do vértice `v` (cada
/// ponta é a original empurrada `d` pela normal) e, se os prolongamentos não se cruzam, uma reta
/// entre eles passaria a `|d| cos(θ/2)` do vértice, mais perto que `d`. Liga-se então com o
/// **arco de raio `|d|` centrado no vértice** (a junta redonda do OFFSETGAPTYPE 1), que fica a
/// `d` exatos do original (revisão do PR 38, M16). O bojo é o do arco que gira como o
/// caminho (`θ` entre as duas tangentes); retas, cantos internos e pontas que não estão a `|d|`
/// do vértice ficam com a reta (bojo 0, como antes).
///
/// [CONFERIR] com o AutoCAD o que `OFFSETGAPTYPE 0` faz quando os arcos não se encontram.
fn bojo_da_junta_redonda(v: Ponto2D, x: &Trecho, y: &Trecho, d: f64) -> f64 {
    if !(x.e_arco() || y.e_arco()) {
        return 0.0;
    }
    let (Some(tx), Some(ty)) = (x.tangente(false), y.tangente(true)) else {
        return 0.0;
    };
    let cruz = tx.0 * ty.1 - tx.1 * ty.0;
    let ponto = tx.0 * ty.0 + tx.1 * ty.1;
    // Externo: o deslocamento fica do lado de fora da curva (à esquerda, `d > 0`, de uma curva
    // para a direita, e ao contrário).
    if d * cruz >= 0.0 {
        return 0.0;
    }
    let tol = tolerancia(v).max(1e-6 * d.abs());
    if (dist(v, x.b) - d.abs()).abs() > tol || (dist(v, y.a) - d.abs()).abs() > tol {
        return 0.0;
    }
    let theta = cruz.atan2(ponto);
    if theta.abs() <= 1e-9 || theta.abs() >= PI - 1e-9 {
        return 0.0;
    }
    bojo_de(theta)
}

/// A área com sinal (anti-horário positivo) de um caminho fechado, com os segmentos de arco.
fn area_com_sinal(c: &Caminho) -> f64 {
    let mut a = 0.0;
    for t in &c.trechos {
        a += 0.5 * (t.a.x * t.b.y - t.b.x * t.a.y);
        if let Some(ar) = t.arco() {
            let th = ar.varre;
            let seg = 0.5 * ar.r * ar.r * (th - th.sin());
            a += if t.bojo > 0.0 { seg } else { -seg };
        }
    }
    a
}

/// O caminho deslocado `d` para a esquerda do sentido (negativo = direita).
pub fn deslocar_caminho(c: &Caminho, d: f64) -> Result<Caminho, MotivoDeComando> {
    let mut originais: Vec<Trecho> = c
        .trechos
        .iter()
        .copied()
        .filter(|t| t.valido() && !t.degenerado())
        .collect();
    if originais.is_empty() {
        return Err(MotivoDeComando::GeometriaDegenerada);
    }
    let area_antes = if c.fechado { area_com_sinal(c) } else { 0.0 };
    let max_voltas = originais.len() + 2;
    for _ in 0..max_voltas {
        let deslocados: Vec<(usize, Trecho)> = originais
            .iter()
            .enumerate()
            .filter_map(|(i, t)| deslocar_trecho(t, d).map(|o| (i, o)))
            .collect();
        if deslocados.len() < originais.len() {
            // Um arco sumiu: sai o trecho e tenta de novo com os vizinhos.
            let ficam: Vec<usize> = deslocados.iter().map(|(i, _)| *i).collect();
            originais = ficam.iter().map(|i| originais[*i]).collect();
            if originais.is_empty() {
                return Err(MotivoDeComando::DeslocamentoSome);
            }
            continue;
        }
        let n = deslocados.len();
        let offs: Vec<Trecho> = deslocados.into_iter().map(|(_, o)| o).collect();
        let juntas: Vec<Junta> = (0..if c.fechado { n } else { n - 1 })
            .map(|i| junta(originais[i].b, &offs[i], &offs[(i + 1) % n], d))
            .collect();
        // Os trechos aparados nas juntas.
        let mut feitos: Vec<Trecho> = Vec::with_capacity(n);
        let mut invertidos: Vec<usize> = Vec::new();
        for i in 0..n {
            let inicio = if i == 0 && !c.fechado {
                offs[0].a
            } else {
                juntas[(i + n - 1) % n].inicio_do_seguinte()
            };
            let fim = if i == n - 1 && !c.fechado {
                offs[n - 1].b
            } else {
                juntas[i].fim_do_anterior()
            };
            match aparar_trecho(&offs[i], &originais[i], inicio, fim) {
                Some(t) => feitos.push(t),
                None => invertidos.push(i),
            }
        }
        if !invertidos.is_empty() && n > 1 {
            originais = originais
                .iter()
                .enumerate()
                .filter(|(i, _)| !invertidos.contains(i))
                .map(|(_, t)| *t)
                .collect();
            if originais.is_empty() {
                return Err(MotivoDeComando::DeslocamentoSome);
            }
            continue;
        }
        if !invertidos.is_empty() {
            return Err(MotivoDeComando::DeslocamentoSome);
        }
        // Monta o caminho com as pontes.
        let mut trechos: Vec<Trecho> = Vec::with_capacity(n * 2);
        for (i, t) in feitos.iter().enumerate() {
            trechos.push(*t);
            if let Some(Junta::Ponte(a, b, bojo)) = juntas.get(i) {
                trechos.push(Trecho {
                    a: *a,
                    b: *b,
                    bojo: *bojo,
                });
            }
        }
        let resultado = Caminho {
            trechos,
            fechado: c.fechado,
        };
        if resultado.trechos.iter().any(|t| !t.valido()) {
            return Err(MotivoDeComando::GeometriaDegenerada);
        }
        if c.fechado {
            let depois = area_com_sinal(&resultado);
            let nao_colapsou = depois.is_finite()
                && depois * area_antes > 0.0
                && depois.abs() > 1e-12 * area_antes.abs();
            if !nao_colapsou || resultado.trechos.len() < 2 {
                return Err(MotivoDeComando::DeslocamentoSome);
            }
        }
        return Ok(resultado);
    }
    Err(MotivoDeComando::DeslocamentoSome)
}

/// O trecho deslocado `o`, do ponto `ini` ao ponto `fim`; `None` se o aparo o inverte ou o apaga.
fn aparar_trecho(o: &Trecho, original: &Trecho, ini: Ponto2D, fim: Ponto2D) -> Option<Trecho> {
    if !finito(ini) || !finito(fim) {
        return None;
    }
    match o.arco() {
        None => {
            let (dx, dy) = (original.b.x - original.a.x, original.b.y - original.a.y);
            let ponto = (fim.x - ini.x) * dx + (fim.y - ini.y) * dy;
            let l = dist(ini, fim);
            (ponto > 0.0 && l > tolerancia(ini)).then(|| Trecho::reto(ini, fim))
        }
        Some(a) => {
            let (ai, af) = (angulo(a.c, ini), angulo(a.c, fim));
            let theta = if o.bojo > 0.0 {
                ccw(ai, af)
            } else {
                -ccw(af, ai)
            };
            let t = theta.abs();
            // Varredura de uma volta ou mais, ou reversão (a varredura "dá a volta"): sai.
            if t <= 1e-9 || t > a.varre + PI || t >= TAU - 1e-9 {
                return None;
            }
            let bojo = bojo_de(theta);
            if !bojo.is_finite() || bojo.abs() > BOJO_MAXIMO {
                return None;
            }
            let _ = norm_2pi;
            Some(Trecho {
                a: ini,
                b: fim,
                bojo,
            })
        }
    }
}
