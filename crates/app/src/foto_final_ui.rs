//! A tela da foto final: as contas que ela mostra (qualidade e amostras, porcentagem, tempo que falta,
//! textos da faixa e do fim). São funções puras, com teste. O diálogo em Slint e a ligação ao programa
//! ficam nas próximas etapas da C5c.

use std::path::Path;
use std::time::Duration;

/// A qualidade da foto: quantas amostras por pixel o programa faz. A Padrão vem marcada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Qualidade {
    /// Mais rápida, para conferir.
    Rapida,
    #[default]
    Padrao,
    /// Para impressão e luz difícil.
    Alta,
}

impl Qualidade {
    pub fn amostras(self) -> u32 {
        match self {
            Self::Rapida => 32,
            Self::Padrao => 128,
            Self::Alta => 512,
        }
    }

    /// Pela posição do botão (0 Rápida, 1 Padrão, 2 Alta). Qualquer outro número dá a Padrão.
    pub fn do_indice(indice: i32) -> Self {
        match indice {
            0 => Self::Rapida,
            2 => Self::Alta,
            _ => Self::Padrao,
        }
    }
}

/// A porcentagem da faixa: a parte inteira, de 0 a 100. Um pouco de folga no ponto flutuante, para que
/// 0,42 dê 42 e não 41.
pub fn porcentagem(fracao: f32) -> u32 {
    if !fracao.is_finite() {
        return 0;
    }
    (fracao.clamp(0.0, 1.0) * 100.0 + 1e-3).floor() as u32
}

/// Quanto falta, pelo que já andou. `decorrido` conta desde o primeiro andamento do render e `fracao` é o
/// que já foi feito (de 0 a 1). Antes de 5% e de 10 s, não há estimativa.
pub fn texto_do_tempo(decorrido: Duration, fracao: f32) -> String {
    const MINIMO_DA_FRACAO: f32 = 0.05;
    const MINIMO_DO_TEMPO: Duration = Duration::from_secs(10);
    if !fracao.is_finite() || fracao < MINIMO_DA_FRACAO || decorrido < MINIMO_DO_TEMPO {
        return "calculando o tempo".to_owned();
    }
    let fracao = f64::from(fracao.min(1.0));
    let falta = decorrido.as_secs_f64() * (1.0 - fracao) / fracao;
    if falta <= 60.0 {
        return "falta menos de 1 min".to_owned();
    }
    let minutos = (falta / 60.0).ceil() as u64;
    if minutos < 60 {
        return format!("faltam cerca de {minutos} min");
    }
    let (horas, resto) = (minutos / 60, minutos % 60);
    if resto == 0 {
        format!("faltam cerca de {horas} h")
    } else {
        format!("faltam cerca de {horas} h {resto} min")
    }
}

/// A duração do fim: "45 s", "2 min 10 s".
pub fn texto_da_duracao(duracao: Duration) -> String {
    let segundos = duracao.as_secs();
    if segundos < 60 {
        format!("{segundos} s")
    } else {
        format!("{} min {} s", segundos / 60, segundos % 60)
    }
}

/// A faixa enquanto o render anda: "Foto final 1920 × 1080: 42%, faltam cerca de 3 min".
pub fn texto_da_faixa(largura: u32, altura: u32, decorrido: Duration, fracao: f32) -> String {
    format!(
        "Foto final {largura} × {altura}: {}%, {}",
        porcentagem(fracao),
        texto_do_tempo(decorrido, fracao)
    )
}

/// O texto do fim, com o caminho gravado: "Foto final gravada em …/foto.png (1920 × 1080, 2 min 10 s)".
pub fn texto_do_fim(caminho: &Path, largura: u32, altura: u32, duracao: Duration) -> String {
    format!(
        "Foto final gravada em {} ({largura} × {altura}, {})",
        caminho.display(),
        texto_da_duracao(duracao)
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_qualidade_da_amostras_e_a_padrao_vem_marcada() {
        assert_eq!(Qualidade::Rapida.amostras(), 32);
        assert_eq!(Qualidade::Padrao.amostras(), 128);
        assert_eq!(Qualidade::Alta.amostras(), 512);
        assert_eq!(Qualidade::default(), Qualidade::Padrao);
        assert_eq!(Qualidade::do_indice(0), Qualidade::Rapida);
        assert_eq!(Qualidade::do_indice(1), Qualidade::Padrao);
        assert_eq!(Qualidade::do_indice(2), Qualidade::Alta);
        assert_eq!(Qualidade::do_indice(9), Qualidade::Padrao);
        assert_eq!(Qualidade::do_indice(-1), Qualidade::Padrao);
    }

    #[test]
    fn a_porcentagem_e_a_parte_inteira() {
        assert_eq!(porcentagem(0.0), 0);
        assert_eq!(porcentagem(0.42), 42);
        assert_eq!(porcentagem(0.999), 99);
        assert_eq!(porcentagem(1.0), 100);
        assert_eq!(porcentagem(1.7), 100);
        assert_eq!(porcentagem(-0.2), 0);
        assert_eq!(porcentagem(f32::NAN), 0);
    }

    #[test]
    fn o_tempo_que_falta_segue_a_conta_do_contrato() {
        // t=30 s, p=0,25: 90 s de falta, que sobem para 2 minutos.
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), 0.25),
            "faltam cerca de 2 min"
        );
        // Sem estimativa antes de 5% e de 10 s.
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), 0.0),
            "calculando o tempo"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), 0.04),
            "calculando o tempo"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(5), 0.5),
            "calculando o tempo"
        );
        // Pronto, ou até 60 s de falta.
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), 1.0),
            "falta menos de 1 min"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(60), 0.5),
            "falta menos de 1 min"
        );
        // Minutos, e horas a partir de 60 min: t=600 s, p=0,1 dá 5400 s de falta.
        assert_eq!(
            texto_do_tempo(Duration::from_secs(60), 0.05),
            "faltam cerca de 19 min"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(600), 0.1),
            "faltam cerca de 1 h 30 min"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(600), 0.04),
            "calculando o tempo"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), f32::NAN),
            "calculando o tempo"
        );
    }

    #[test]
    fn a_duracao_e_a_faixa_e_o_fim_com_o_texto_do_contrato() {
        assert_eq!(texto_da_duracao(Duration::from_secs(45)), "45 s");
        assert_eq!(texto_da_duracao(Duration::from_secs(130)), "2 min 10 s");
        assert_eq!(
            texto_da_faixa(1920, 1080, Duration::from_secs(30), 0.25),
            "Foto final 1920 × 1080: 25%, faltam cerca de 2 min"
        );
        assert_eq!(
            texto_do_fim(
                Path::new("/tmp/pasta/foto.png"),
                1920,
                1080,
                Duration::from_secs(130)
            ),
            "Foto final gravada em /tmp/pasta/foto.png (1920 × 1080, 2 min 10 s)"
        );
    }
}
