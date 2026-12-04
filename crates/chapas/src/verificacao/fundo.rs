//! Rasgo mais estreito que o fundo que entra nele (CH006).
//!
//! # Leituras escolhidas
//!
//! - O rasgo de fundo é o `Rasgo` de origem **Receita** (os de ferragem e manuais não contam).
//! - Cada rasgo é comparado com o fundo **do mesmo grupo**: rasgos em chapas da caixa
//!   (laterais, base, tampo, travessas, divisórias, prateleiras...) contra as chapas de papel
//!   `Fundo`; rasgos em peças de gaveta (lateral, frente, contrafrente, traseira) contra as de
//!   papel `FundoGaveta`. Assim o fundo de gaveta de 3 mm e o da caixa de 6 mm não se
//!   confundem. Havendo vários fundos no grupo, vale o mais grosso.
//! - Sem fundo no grupo, nada a comparar.
//! - Largura **igual** à espessura do fundo serve; só a menor é erro.

use modelo::{Chapa, Id, OrigemUsinagem, Papel, RefObjeto, Usinagem};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, rotulo};
use super::vista::{Conferencia, Vista};

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let fundo_da_caixa = fundo_mais_grosso(vista, &Papel::Fundo);
    let fundo_de_gaveta = fundo_mais_grosso(vista, &Papel::FundoGaveta);
    let mut ocorrencias = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if matches!(chapa.papel, Papel::Fundo | Papel::FundoGaveta) {
            continue;
        }
        let Some((id_fundo, fundo)) = (if e_peca_de_gaveta(&chapa.papel) {
            fundo_de_gaveta
        } else {
            fundo_da_caixa
        }) else {
            continue;
        };
        for u in &chapa.usinagens {
            let Usinagem::Rasgo {
                largura,
                origem: OrigemUsinagem::Receita,
                ..
            } = u
            else {
                continue;
            };
            if *largura < fundo.espessura {
                ocorrencias.adicionar(
                    vec![RefObjeto::Chapa(id), RefObjeto::Chapa(id_fundo)],
                    format!(
                        "{}: o rasgo tem {} de largura e o fundo «{}» tem {} de espessura",
                        rotulo(chapa),
                        mm(*largura),
                        rotulo(fundo),
                        mm(fundo.espessura)
                    ),
                );
            }
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::RasgoMaisEstreitoQueFundo,
        vista.id,
        "Alargue o rasgo (o padrão é a espessura do fundo mais a folga) ou troque o fundo por um mais fino.",
    );
}

fn e_peca_de_gaveta(papel: &Papel) -> bool {
    matches!(
        papel,
        Papel::LateralGaveta
            | Papel::FrenteGaveta
            | Papel::ContrafrenteGaveta
            | Papel::TraseiraGaveta
    )
}

/// A chapa do papel dado de maior espessura (em empate, a de menor identificador).
fn fundo_mais_grosso<'a>(vista: &Vista<'a>, papel: &Papel) -> Option<(Id<Chapa>, &'a Chapa)> {
    let mut melhor: Option<(Id<Chapa>, &'a Chapa)> = None;
    for &(id, chapa) in &vista.chapas {
        if &chapa.papel != papel {
            continue;
        }
        let mais_grossa = melhor.is_none_or(|(_, m)| chapa.espessura > m.espessura);
        if mais_grossa {
            melhor = Some((id, chapa));
        }
    }
    melhor
}
