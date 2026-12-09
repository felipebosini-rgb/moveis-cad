//! Porta mais larga que o limite (CH013) e frentes vizinhas com veio em sentidos diferentes
//! (CH014).
//!
//! # Leituras escolhidas
//!
//! - **CH013**: largura da porta = a largura real da folha, a aresta da chapa (comprimento ou
//!   largura) que fica na horizontal no móvel, medida antes do giro (I4). A caixa envolvente
//!   de uma porta girada (diagonal, a 45°) dá menos que a folha, por isso não serve. Para uma
//!   chapa em pé é a largura visível, qualquer que seja o lado em que o motor a deitou. Vale
//!   para chapas de papel `Porta`. Largura igual ao limite não é aviso. **A frente basculante não entra:** o limite é para porta de abrir
//!   (dobradiças no lado vertical), e a basculante, presa por dobradiças em cima e pistões,
//!   é larga por natureza (decisão do dono do produto; o aéreo basculante de fábrica nasce
//!   sem aviso). **A folha de correr (`PortaCorrer`) também não entra:** corre no trilho e a
//!   largura dela vem das larguras da frente, não do limite da porta de abrir. Porta sem frente
//!   conhecida (móvel livre) segue o limite.
//! - **CH014**: são frentes as chapas de papel `Porta`, `PortaCorrer`, `FrenteGaveta`,
//!   `FrenteFixa` e `Regua` (a régua de ajuste, F2b). Duas
//!   frentes são **vizinhas** quando estão no mesmo plano (mesmo eixo de espessura, e a
//!   distância entre as caixas nesse eixo não passa da folga) e, num dos eixos do plano, a
//!   distância entre elas não passa da maior folga do padrão (entre portas, entre gavetas ou
//!   da borda) mais 0,05 mm, enquanto no outro eixo elas se sobrepõem. Encostar só pelo canto
//!   não é vizinhança.
//! - O sentido do veio é o eixo do móvel (X, Y ou Z) mais próximo da direção do veio da
//!   chapa depois da rotação dela; só compara frentes cujo material **tem veio** e cujo veio
//!   está definido (`Comprimento` ou `Largura`).

use modelo::{Chapa, Id, Papel, RefObjeto, TipoFrente, TipoMaterial, Veio};

use super::achado::Codigo;
use super::dobradicas::frente_da_chapa;
use super::espaco::{
    CaixaNoMovel, TOLERANCIA_MM, caixa_da_chapa, direcao_no_movel, eixo_dominante, um_de_mm,
};
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, mm_um, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    largura(vista, saida);
    veio_das_frentes(conf, vista, saida);
}

fn largura(vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let limite = vista.padrao.limites.largura_maxima_porta;
    let mut ocorrencias = Ocorrencias::default();
    // A folha da porta de canto não vira par de portas (a frente não aceita): tem a ação e o
    // texto próprios. O nível, o código, os objetos e a conta da largura são os mesmos.
    let mut de_canto = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if chapa.papel != Papel::Porta || !chapa_com_medidas_validas(chapa) {
            continue;
        }
        let frente = frente_da_chapa(vista, chapa);
        if frente.is_some_and(|f| f.tipo == TipoFrente::Basculante) {
            continue;
        }
        if caixa_da_chapa(chapa).is_none() {
            continue;
        }
        let largura = um_de_mm(largura_real_da_folha(chapa));
        if largura > i64::from(limite.um()) {
            if frente.is_some_and(|f| f.tipo == TipoFrente::PortaDeCanto) {
                de_canto.adicionar(
                    vec![RefObjeto::Chapa(id)],
                    format!(
                        "{}: a folha da porta de canto tem {} de largura e o limite é {}",
                        rotulo(chapa),
                        mm_um(largura),
                        mm(limite)
                    ),
                );
            } else {
                ocorrencias.adicionar(
                    vec![RefObjeto::Chapa(id)],
                    format!(
                        "{}: a porta tem {} de largura e o limite é {}",
                        rotulo(chapa),
                        mm_um(largura),
                        mm(limite)
                    ),
                );
            }
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::PortaLarga,
        vista.id,
        "Divida em duas portas (par de portas) ou aceite o aviso.",
    );
    de_canto.emitir(
        saida,
        Codigo::PortaLarga,
        vista.id,
        "A porta de canto não vira par de portas: diminua a largura do trecho dessa folha ou aceite o aviso.",
    );
}

/// A largura real da folha (I4): a aresta da chapa, comprimento ou largura, que fica mais na
/// horizontal no móvel. Não depende do giro da chapa: a porta diagonal (girada a 45°) tem a
/// folha inteira, e a caixa envolvente dela dá menos.
fn largura_real_da_folha(chapa: &Chapa) -> f64 {
    let vertical = |local: [f64; 3]| direcao_no_movel(chapa, local)[2].abs();
    if vertical([1.0, 0.0, 0.0]) <= vertical([0.0, 1.0, 0.0]) {
        chapa.comprimento.mm()
    } else {
        chapa.largura.mm()
    }
}

struct Frente<'a> {
    id: Id<Chapa>,
    chapa: &'a Chapa,
    caixa: CaixaNoMovel,
    /// Eixo do móvel (0 = X, 1 = Y, 2 = Z) ao longo do qual corre o veio.
    eixo_do_veio: usize,
}

fn veio_das_frentes(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut frentes: Vec<Frente<'_>> = Vec::new();
    for &(id, chapa) in &vista.chapas {
        if !matches!(
            chapa.papel,
            Papel::Porta
                | Papel::PortaCorrer
                | Papel::FrenteGaveta
                | Papel::FrenteFixa
                | Papel::Regua
        ) || !chapa_com_medidas_validas(chapa)
        {
            continue;
        }
        let tem_veio = conf
            .projeto
            .materiais()
            .obter(chapa.material)
            .is_some_and(|m| matches!(m.tipo, TipoMaterial::Chapa { tem_veio: true, .. }));
        let local = match chapa.veio {
            Veio::Comprimento => [1.0, 0.0, 0.0],
            Veio::Largura => [0.0, 1.0, 0.0],
            Veio::Indiferente => continue,
        };
        let Some(caixa) = caixa_da_chapa(chapa) else {
            continue;
        };
        if !tem_veio {
            continue;
        }
        frentes.push(Frente {
            id,
            chapa,
            caixa,
            eixo_do_veio: eixo_dominante(direcao_no_movel(chapa, local)),
        });
    }

    let f = &vista.padrao.folgas;
    let folga_mm = f
        .entre_portas
        .max(f.entre_gavetas)
        .max(f.borda_externa)
        .mm()
        + TOLERANCIA_MM;
    let mut ocorrencias = Ocorrencias::default();
    for (i, a) in frentes.iter().enumerate() {
        for b in frentes.iter().skip(i + 1) {
            if a.eixo_do_veio == b.eixo_do_veio || !vizinhas(&a.caixa, &b.caixa, folga_mm) {
                continue;
            }
            ocorrencias.adicionar(
                vec![RefObjeto::Chapa(a.id), RefObjeto::Chapa(b.id)],
                format!(
                    "{} tem o veio {} e {} tem o veio {}",
                    rotulo(a.chapa),
                    sentido(a.eixo_do_veio),
                    rotulo(b.chapa),
                    sentido(b.eixo_do_veio),
                ),
            );
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::FrentesComVeioDiferente,
        vista.id,
        "Gire uma das frentes ou ajuste o veio dela para que o veio siga no mesmo sentido, ou aceite o aviso.",
    );
}

const fn sentido(eixo: usize) -> &'static str {
    match eixo {
        2 => "na vertical",
        _ => "na horizontal",
    }
}

/// Distância entre dois intervalos num eixo: positiva se separados, negativa (menos a
/// sobreposição) se se cruzam.
fn folga_no_eixo(a: &CaixaNoMovel, b: &CaixaNoMovel, eixo: usize) -> f64 {
    let (a0, a1) = (a.min.get(eixo), a.max.get(eixo));
    let (b0, b1) = (b.min.get(eixo), b.max.get(eixo));
    match (a0, a1, b0, b1) {
        (Some(a0), Some(a1), Some(b0), Some(b1)) => a0.max(*b0) - a1.min(*b1),
        _ => f64::INFINITY,
    }
}

fn vizinhas(a: &CaixaNoMovel, b: &CaixaNoMovel, folga_mm: f64) -> bool {
    let normal = a.eixo_da_espessura();
    if normal != b.eixo_da_espessura() || folga_no_eixo(a, b, normal) > folga_mm {
        return false;
    }
    let (p, q) = match normal {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let (gp, gq) = (folga_no_eixo(a, b, p), folga_no_eixo(a, b, q));
    (gp <= folga_mm && gq < -TOLERANCIA_MM) || (gq <= folga_mm && gp < -TOLERANCIA_MM)
}
