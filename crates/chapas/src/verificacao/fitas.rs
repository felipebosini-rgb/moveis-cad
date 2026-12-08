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

use modelo::{Borda, BordasComFita, Chapa, Papel, Receita, RegraFita, Trecho};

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
