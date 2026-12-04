//! Texto das mensagens: medidas, nomes de faces e bordas, descrição de usinagens.

use modelo::{Borda, Chapa, Face, Medida, Sobreposicao, Usinagem, Veio};

/// Micrômetros em milímetros com vírgula e pelo menos uma casa decimal: `5,0 mm`, `716,5 mm`,
/// `5,25 mm`.
pub(super) fn mm_um(um: i64) -> String {
    let sinal = if um < 0 { "-" } else { "" };
    let absoluto = um.unsigned_abs();
    let inteiro = absoluto / 1000;
    let fracao = absoluto % 1000;
    let casas = if fracao == 0 {
        "0".to_owned()
    } else {
        format!("{fracao:03}").trim_end_matches('0').to_owned()
    };
    format!("{sinal}{inteiro},{casas} mm")
}

/// Uma [`Medida`] no formato de [`mm_um`].
pub(super) fn mm(m: Medida) -> String {
    mm_um(i64::from(m.um()))
}

/// Nome da face para o usuário.
pub(super) const fn nome_face(face: Face) -> &'static str {
    match face {
        Face::Principal => "face principal",
        Face::Verso => "verso",
        Face::C1 => "borda C1",
        Face::C2 => "borda C2",
        Face::L1 => "borda L1",
        Face::L2 => "borda L2",
    }
}

/// Nome da borda para o usuário.
pub(super) const fn nome_borda(borda: Borda) -> &'static str {
    match borda {
        Borda::C1 => "C1",
        Borda::C2 => "C2",
        Borda::L1 => "L1",
        Borda::L2 => "L2",
    }
}

/// Nome da sobreposição.
pub(super) const fn nome_sobreposicao(s: Sobreposicao) -> &'static str {
    match s {
        Sobreposicao::Total => "total",
        Sobreposicao::Meia => "meia",
        Sobreposicao::Embutida => "embutida",
    }
}

/// Nome do veio.
pub(super) const fn nome_veio(v: Veio) -> &'static str {
    match v {
        Veio::Comprimento => "ao longo do comprimento",
        Veio::Largura => "ao longo da largura",
        Veio::Indiferente => "indiferente",
    }
}

/// Como a chapa aparece nas mensagens: o nome e, se foi gerada pela receita, a chave.
pub(super) fn rotulo(chapa: &Chapa) -> String {
    match chapa.chave() {
        Some(chave) => format!("{} ({chave})", chapa.nome_exibido()),
        None => chapa.nome_exibido().to_owned(),
    }
}

/// Descrição curta de uma usinagem para as mensagens.
pub(super) fn descrever_usinagem(u: &Usinagem) -> String {
    match u {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            profundidade,
            passante,
            ..
        } => {
            let fundo = if *passante {
                "passante".to_owned()
            } else {
                format!("de {} de profundidade", mm(*profundidade))
            };
            format!(
                "furo Ø{} {fundo} na {} (x {}, y {})",
                mm(*diametro),
                nome_face(*face),
                mm(*x),
                mm(*y)
            )
        }
        Usinagem::Rasgo {
            face,
            de,
            ate,
            largura,
            profundidade,
            ..
        } => format!(
            "rasgo de {} de largura e {} de profundidade na {} (de x {}, y {} até x {}, y {})",
            mm(*largura),
            mm(*profundidade),
            nome_face(*face),
            mm(de.x),
            mm(de.y),
            mm(ate.x),
            mm(ate.y)
        ),
        Usinagem::Rebaixo {
            face,
            contorno,
            profundidade,
            ..
        } => format!(
            "rebaixo de {} de profundidade na {} ({} pontos no contorno)",
            mm(*profundidade),
            nome_face(*face),
            contorno.len()
        ),
        Usinagem::Recorte { contorno, .. } => {
            format!("recorte com {} pontos no contorno", contorno.len())
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn formata_medidas_com_virgula() {
        assert_eq!(mm_um(5000), "5,0 mm");
        assert_eq!(mm_um(716_500), "716,5 mm");
        assert_eq!(mm_um(5250), "5,25 mm");
        assert_eq!(mm_um(-1500), "-1,5 mm");
        assert_eq!(mm_um(0), "0,0 mm");
        assert_eq!(mm_um(i64::MIN), "-9223372036854775,808 mm");
    }
}
