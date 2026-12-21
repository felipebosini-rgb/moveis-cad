//! O relógio do navegador para o `arquivo`: a data de gravação e o tempo monotônico vêm de
//! `Date.now()` e `performance.now()`, porque `SystemTime::now()` entra em pânico no wasm.
//! Dormir não faz nada: o projeto é aberto de uma vez, sem esperas.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arquivo::Relogio;

/// Milissegundos (do `Date.now()` ou do `performance.now()`) como duração. Número que não serve
/// (negativo, NaN, infinito) vira zero, para o relógio nunca andar para trás de forma absurda.
pub fn duracao_de_milissegundos(ms: f64) -> Duration {
    if ms.is_finite() && ms > 0.0 {
        Duration::from_secs_f64(ms / 1000.0)
    } else {
        Duration::ZERO
    }
}

/// Milissegundos desde 1970 como momento do sistema.
pub fn momento_de_milissegundos(ms: f64) -> SystemTime {
    UNIX_EPOCH + duracao_de_milissegundos(ms)
}

/// O relógio do navegador (a janela da página).
#[derive(Clone, Copy, Debug, Default)]
pub struct RelogioNavegador;

impl Relogio for RelogioNavegador {
    fn agora(&self) -> SystemTime {
        momento_de_milissegundos(js_sys::Date::now())
    }

    fn instante(&self) -> Duration {
        let ms = web_sys::window()
            .and_then(|janela| janela.performance())
            .map(|desempenho| desempenho.now())
            .unwrap_or(0.0);
        duracao_de_milissegundos(ms)
    }

    fn dormir(&self, _duracao: Duration) {}
}

/// Relógio fixo, para testes: sempre no mesmo instante, em milissegundos desde 1970.
#[derive(Clone, Copy, Debug)]
pub struct RelogioFixo {
    pub ms: f64,
}

impl Relogio for RelogioFixo {
    fn agora(&self) -> SystemTime {
        momento_de_milissegundos(self.ms)
    }

    fn instante(&self) -> Duration {
        duracao_de_milissegundos(self.ms)
    }

    fn dormir(&self, _duracao: Duration) {}
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn milissegundos_viram_momento_e_duracao() {
        assert_eq!(
            momento_de_milissegundos(1_500.0),
            UNIX_EPOCH + Duration::from_millis(1_500)
        );
        assert_eq!(
            duracao_de_milissegundos(2_250.0),
            Duration::from_millis(2_250)
        );
    }

    #[test]
    fn numero_que_nao_serve_vira_zero() {
        for ruim in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -5.0, 0.0] {
            assert_eq!(duracao_de_milissegundos(ruim), Duration::ZERO);
            assert_eq!(momento_de_milissegundos(ruim), UNIX_EPOCH);
        }
    }

    #[test]
    fn relogio_fixo_da_sempre_o_mesmo_instante_e_dormir_nao_espera() {
        let relogio = RelogioFixo { ms: 1_000.0 };
        assert_eq!(relogio.agora(), UNIX_EPOCH + Duration::from_secs(1));
        assert_eq!(relogio.agora(), relogio.agora());
        assert_eq!(relogio.instante(), Duration::from_secs(1));
        // Se dormisse de verdade, isto levaria uma hora.
        relogio.dormir(Duration::from_secs(3_600));
    }

    #[test]
    fn relogio_do_navegador_dormir_nao_faz_nada() {
        // Fora do navegador `dormir` não chama nada do navegador, então dá para testar aqui.
        RelogioNavegador.dormir(Duration::from_secs(3_600));
    }
}
