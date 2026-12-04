//! Usinagem que sai da peça ou furo não passante que atravessa (CH002).
//!
//! # Leituras escolhidas
//!
//! - **Furo**: o círculo inteiro precisa caber na face (a parede do furo não pode passar da
//!   borda da face). Furo não passante com profundidade **maior ou igual** à medida da peça na
//!   direção do furo é erro; furo marcado como passante não é conferido por profundidade.
//! - **Rasgo, rebaixo e recorte**: o retângulo envolvente precisa caber na face (para o
//!   rasgo inclinado, o envolvente do retângulo girado). Rasgo e rebaixo com profundidade
//!   **maior** que a peça saem pelo outro lado; profundidade igual à peça não é acusada
//!   (rasgo e rebaixo de lado a lado são usinagens legítimas).
//! - Contorno vazio não é acusado: não tem área para sair da peça.
//! - Peça com medida zero ou negativa fica de fora (CH009 já a acusa).

use modelo::{Chapa, Usinagem};

use super::achado::Codigo;
use super::formas::{dobro, metade_para_baixo, metade_para_cima, retangulo};
use super::saida::{Ocorrencias, Saida};
use super::texto::{descrever_usinagem, mm, mm_um, nome_face, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas, objetos_da_usinagem};

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut ocorrencias = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if !chapa_com_medidas_validas(chapa) {
            continue;
        }
        for u in &chapa.usinagens {
            if let Some(problema) = problema(chapa, u) {
                ocorrencias.adicionar(
                    objetos_da_usinagem(id, u),
                    format!("{}: {problema}", rotulo(chapa)),
                );
            }
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::UsinagemForaDaPeca,
        vista.id,
        "Mova ou reduza a usinagem para dentro da peça, marque o furo como passante ou reduza a profundidade. \
         Se a usinagem vem de uma ferragem, mova ou troque a ferragem.",
    );
}

fn problema(chapa: &Chapa, u: &Usinagem) -> Option<String> {
    let d = chapa.dimensoes();
    if let Some((face, r)) = retangulo(u) {
        let (fx, fy) = face.tamanho(d);
        let (fx2, fy2) = (dobro(fx), dobro(fy));
        if r.x0 < 0 || r.y0 < 0 || r.x1 > fx2 || r.y1 > fy2 {
            return Some(format!(
                "{} sai da peça (a {} mede {} × {}; a usinagem ocupa de x {} a {} e de y {} a {})",
                descrever_usinagem(u),
                nome_face(face),
                mm(fx),
                mm(fy),
                mm_um(metade_para_baixo(r.x0)),
                mm_um(metade_para_cima(r.x1)),
                mm_um(metade_para_baixo(r.y0)),
                mm_um(metade_para_cima(r.y1)),
            ));
        }
    }
    let (face, profundidade, e_furo_nao_passante) = match u {
        Usinagem::Furo {
            face,
            profundidade,
            passante,
            ..
        } => (*face, *profundidade, !*passante),
        Usinagem::Rasgo {
            face, profundidade, ..
        }
        | Usinagem::Rebaixo {
            face, profundidade, ..
        } => (*face, *profundidade, false),
        Usinagem::Recorte { .. } => return None,
    };
    let atravessada = face.espessura_atravessada(d);
    if e_furo_nao_passante && profundidade >= atravessada {
        return Some(format!(
            "{} atravessa a peça, que mede {} nessa direção",
            descrever_usinagem(u),
            mm(atravessada)
        ));
    }
    if !e_furo_nao_passante && !matches!(u, Usinagem::Furo { .. }) && profundidade > atravessada {
        return Some(format!(
            "{} é mais profunda que a peça, que mede {} nessa direção",
            descrever_usinagem(u),
            mm(atravessada)
        ));
    }
    None
}
