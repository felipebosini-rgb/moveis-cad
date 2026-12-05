//! A **luz indireta** do Realista na interface: o botão, o texto de andamento e o relógio que diz
//! quando a câmera parou (a acumulação só roda parada; ver `vista3d::realista::EstadoDaIndireta`).

use std::time::{Duration, Instant};

use slint::ComponentHandle;
use vista3d::realista::EstadoDaIndireta;

use crate::{Estado, Janela};

/// Quanto tempo sem mexer em nada até a câmera valer como parada.
pub const PARADA_APOS: Duration = Duration::from_millis(300);
/// Período do relógio da luz indireta.
pub const TIQUE: Duration = Duration::from_millis(100);

/// O texto do botão da luz indireta. `disponivel`: a placa tem compute e armazenamento.
pub fn texto_do_botao(ligada: bool, disponivel: bool, estado: &EstadoDaIndireta) -> String {
    if !disponivel {
        return "Luz indireta: indisponível".into();
    }
    if !ligada {
        return "Luz indireta: desligada".into();
    }
    match estado {
        EstadoDaIndireta::Desligada | EstadoDaIndireta::EmMovimento => {
            "Luz indireta: ligada".into()
        }
        EstadoDaIndireta::MontandoBvh => "Luz indireta: preparando a cena…".into(),
        EstadoDaIndireta::Acumulando { amostras, maximo } => {
            format!("Luz indireta: {amostras}/{maximo}")
        }
        EstadoDaIndireta::Completa { amostras } => {
            format!("Luz indireta: {amostras} (completa)")
        }
        EstadoDaIndireta::Indisponivel(_) => "Luz indireta: indisponível".into(),
    }
}

/// O que mexeu na vista: a câmera deixa de valer como parada e o relógio recomeça.
pub fn marcar_movimento(e: &mut Estado) {
    e.camera_parada = false;
    e.ultimo_movimento = Instant::now();
}

/// O botão: liga e desliga (sem efeito onde a placa não tem compute).
pub fn alternar(app: &Janela, e: &mut Estado) {
    if !e.indireta_disponivel {
        return;
    }
    e.realista.luz_indireta = !e.realista.luz_indireta;
    marcar_movimento(e);
    atualizar_texto(app, e);
}

/// Escreve o texto do botão.
pub fn atualizar_texto(app: &Janela, e: &Estado) {
    let estado = e
        .render
        .as_ref()
        .map_or(EstadoDaIndireta::Desligada, |r| r.estado_da_indireta());
    app.set_realista_indireta(
        texto_do_botao(e.realista.luz_indireta, e.indireta_disponivel, &estado).into(),
    );
}

/// O relógio: dá a câmera por parada depois de [`PARADA_APOS`] sem mexer, pede o quadro que
/// começa a acumular e acompanha a montagem da BVH.
pub fn tique(app: &Janela, e: &mut Estado) {
    if !e.realista.luz_indireta || !e.indireta_disponivel {
        return;
    }
    let pede = e.render.as_ref().is_some_and(|r| r.pede_novo_quadro());
    let parou = !e.camera_parada && e.ultimo_movimento.elapsed() >= PARADA_APOS;
    if parou {
        e.camera_parada = true;
        e.quadro_extra = true;
    }
    atualizar_texto(app, e);
    if parou || pede {
        app.window().request_redraw();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_texto_do_botao_acompanha_o_estado() {
        let acumulando = EstadoDaIndireta::Acumulando {
            amostras: 128,
            maximo: 1024,
        };
        assert_eq!(
            texto_do_botao(true, false, &acumulando),
            "Luz indireta: indisponível"
        );
        assert_eq!(
            texto_do_botao(false, true, &acumulando),
            "Luz indireta: desligada"
        );
        assert_eq!(
            texto_do_botao(true, true, &acumulando),
            "Luz indireta: 128/1024"
        );
        assert_eq!(
            texto_do_botao(true, true, &EstadoDaIndireta::EmMovimento),
            "Luz indireta: ligada"
        );
        assert_eq!(
            texto_do_botao(true, true, &EstadoDaIndireta::MontandoBvh),
            "Luz indireta: preparando a cena…"
        );
        assert_eq!(
            texto_do_botao(true, true, &EstadoDaIndireta::Completa { amostras: 1024 }),
            "Luz indireta: 1024 (completa)"
        );
        assert_eq!(
            texto_do_botao(true, true, &EstadoDaIndireta::Indisponivel("x".into())),
            "Luz indireta: indisponível"
        );
    }
}
