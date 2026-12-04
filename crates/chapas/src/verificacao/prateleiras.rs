//! Prateleira com vão livre acima do limite do material (CH011).
//!
//! # Leituras escolhidas
//!
//! - **Vão livre** = comprimento da prateleira no eixo X do móvel (a largura do armário),
//!   isto é, o vão entre as laterais ou divisórias que a seguram. Vale a caixa envolvente da
//!   chapa no espaço do móvel, então não importa como a chapa está girada.
//! - **Limite** = `Limites::vao_maximo_para(espessura)`: o da maior espessura listada que não
//!   passa da espessura da prateleira. Espessura menor que todas as listadas: sem limite,
//!   não avalia.
//! - Papéis avaliados: `PrateleiraFixa` e `PrateleiraRegulavel`. Vão igual ao limite não é
//!   aviso.

use modelo::{Papel, RefObjeto};

use super::achado::Codigo;
use super::espaco::{caixa_da_chapa, um_de_mm};
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, mm_um, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut ocorrencias = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if !matches!(
            chapa.papel,
            Papel::PrateleiraFixa | Papel::PrateleiraRegulavel
        ) || !chapa_com_medidas_validas(chapa)
        {
            continue;
        }
        let Some(limite) = vista.padrao.limites.vao_maximo_para(chapa.espessura) else {
            continue;
        };
        let Some(caixa) = caixa_da_chapa(chapa) else {
            continue;
        };
        let vao = um_de_mm(caixa.extensao(0));
        if vao > i64::from(limite.um()) {
            ocorrencias.adicionar(
                vec![RefObjeto::Chapa(id)],
                format!(
                    "{}: vão livre de {} em chapa de {}, e o limite é {}",
                    rotulo(chapa),
                    mm_um(vao),
                    mm(chapa.espessura),
                    mm(limite)
                ),
            );
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::PrateleiraComVaoGrande,
        vista.id,
        "Reduza o vão com uma divisória, use chapa mais grossa ou aceite o aviso.",
    );
}
