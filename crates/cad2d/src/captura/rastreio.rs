//! O rastreamento de captura (F11) como **regra pura**: quais pontos já foram "adquiridos" e
//! os alinhamentos que eles dão ao cursor. Sem relógio próprio (quem chama passa o instante em
//! milissegundos) e sem tela.
//!
//! # Regras (seção 6)
//!
//! - Até [`MAXIMO_DE_ADQUIRIDOS`] (7) pontos adquiridos ao mesmo tempo; o oitavo tira o mais
//!   antigo.
//! - Um ponto é adquirido quando o cursor **para sobre ele** por [`ATRASO_DE_AQUISICAO_MS`] (um
//!   quarto de segundo) sem sair de [`RAIO_PARADO_PX`] (8 pixels) do lugar onde começou a
//!   pairar. Pairar sobre um ponto já adquirido não o duplica.
//! - Cada ponto adquirido dá um alinhamento **horizontal** e outro **vertical**: o cursor a menos
//!   do raio de captura dessas retas é levado a elas ([`Rastreio::alinhar`]); perto de duas retas
//!   (de pontos diferentes) vai à interseção delas.
//!
//! Não faz parte: os alinhamentos polares (em ângulos que não os dos eixos) e a interseção do
//! alinhamento com um objeto. Ficam como pendência (ver o rastreio, "Etapa 5A").

use modelo::Ponto2D;

use super::geometria::finito;
use super::{Captura, raio_valido};

/// Quantos pontos adquiridos ao mesmo tempo.
pub const MAXIMO_DE_ADQUIRIDOS: usize = 7;
/// Quanto tempo o cursor precisa pairar para adquirir, em milissegundos.
pub const ATRASO_DE_AQUISICAO_MS: u64 = 250;
/// O quanto o cursor pode andar enquanto paira, em pixels.
pub const RAIO_PARADO_PX: f64 = 8.0;

/// Um alinhamento achado: o ponto do cursor levado à reta (ou às retas) do ponto adquirido.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alinhamento {
    /// O ponto resultante.
    pub ponto: Ponto2D,
    /// O ponto adquirido que dá a reta vertical (a mesma coordenada X), se houve.
    pub vertical_de: Option<Ponto2D>,
    /// O ponto adquirido que dá a reta horizontal (a mesma coordenada Y), se houve.
    pub horizontal_de: Option<Ponto2D>,
}

/// O que se paira agora.
#[derive(Clone, Copy, Debug)]
struct Pairando {
    ponto: Ponto2D,
    desde_ms: u64,
    cursor_px: (f64, f64),
}

/// Os pontos adquiridos e o que se paira agora.
#[derive(Clone, Debug, Default)]
pub struct Rastreio {
    adquiridos: Vec<Captura>,
    pairando: Option<Pairando>,
}

impl Rastreio {
    pub fn novo() -> Self {
        Self::default()
    }

    /// Os pontos adquiridos, do mais antigo ao mais novo.
    pub fn adquiridos(&self) -> &[Captura] {
        &self.adquiridos
    }

    /// Esquece tudo (depois do clique, ou ao desligar o F11).
    pub fn limpar(&mut self) {
        self.adquiridos.clear();
        self.pairando = None;
    }

    /// O mouse andou. `captura` é o que a captura achou sob o cursor agora (`None` se nada) e
    /// `cursor_px` a posição do cursor na tela, em pixels; `agora_ms` é um relógio qualquer que
    /// só cresce. Devolve `true` quando **este** movimento adquiriu um ponto.
    pub fn mover(
        &mut self,
        captura: Option<Captura>,
        cursor_px: (f64, f64),
        agora_ms: u64,
    ) -> bool {
        let Some(c) = captura.filter(|c| finito(c.ponto)) else {
            self.pairando = None;
            return false;
        };
        if !(cursor_px.0.is_finite() && cursor_px.1.is_finite()) {
            self.pairando = None;
            return false;
        }
        let continua = self.pairando.filter(|p| {
            p.ponto == c.ponto
                && (p.cursor_px.0 - cursor_px.0).hypot(p.cursor_px.1 - cursor_px.1)
                    <= RAIO_PARADO_PX
        });
        let Some(p) = continua else {
            self.pairando = Some(Pairando {
                ponto: c.ponto,
                desde_ms: agora_ms,
                cursor_px,
            });
            return false;
        };
        if agora_ms.saturating_sub(p.desde_ms) < ATRASO_DE_AQUISICAO_MS
            || self.adquiridos.iter().any(|a| a.ponto == c.ponto)
        {
            return false;
        }
        if self.adquiridos.len() == MAXIMO_DE_ADQUIRIDOS {
            self.adquiridos.remove(0);
        }
        self.adquiridos.push(c);
        true
    }

    /// Leva o cursor às retas horizontal e vertical dos pontos adquiridos, se estiver a menos do
    /// raio de captura delas (`escala`: unidades do desenho por pixel). `None` se não há
    /// alinhamento.
    pub fn alinhar(&self, cursor: Ponto2D, escala: f64, raio_px: f64) -> Option<Alinhamento> {
        if !(finito(cursor) && escala.is_finite() && escala > 0.0) {
            return None;
        }
        let r = raio_valido(raio_px) * escala;
        let mais_perto = |valor: fn(&Ponto2D) -> f64, alvo: f64| {
            self.adquiridos
                .iter()
                .map(|a| (a.ponto, (valor(&a.ponto) - alvo).abs()))
                .filter(|(_, d)| *d <= r)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(p, _)| p)
        };
        let vertical = mais_perto(|p| p.x, cursor.x);
        let horizontal = mais_perto(|p| p.y, cursor.y);
        if vertical.is_none() && horizontal.is_none() {
            return None;
        }
        Some(Alinhamento {
            ponto: Ponto2D::novo(
                vertical.map_or(cursor.x, |p| p.x),
                horizontal.map_or(cursor.y, |p| p.y),
            ),
            vertical_de: vertical,
            horizontal_de: horizontal,
        })
    }
}
