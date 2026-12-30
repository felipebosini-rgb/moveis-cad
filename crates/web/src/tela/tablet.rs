//! A tela nova no tablet e no computador (etapas 4a e 5b do croqui). Fora da parede de frente, o cabeçalho é o do
//! celular: uma linha, com o botão "Mais" à direita. Com o croqui na tela, a barra fica à esquerda (ferramentas e
//! "Desenhar com o dedo", com o seletor de nível embaixo), e as opções e o zoom ficam embaixo do desenho. Na Planta
//! e no 3D, o "Mais" do cabeçalho abre o painel de `mais_do_projeto.rs`, e o "Desfazer" e o "Refazer" ficam
//! desligados ("Só no croqui"). O "Mais" do croqui pede à folha (`PedidoDaVista::Mais`), e a folha abre ou fecha o
//! painel dela. No celular a tela nova já vale sempre, e este módulo não muda nada nele (a barra do celular é de
//! `celular.rs`). A parede de frente no tablet continua como está (outro contrato).
//!
//! O CSS das classes `tablet` e `nova` do `<body>` está no `index.html`, no fim do `<style>`.

use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;

use super::Ctx;
use super::abas::{self, CroquiSinais, PedidoDaVista};
use super::barra::{PecasDaBarra, escolher_ferramenta, nivel_da_barra};
use super::cabecalho;
use super::celular;
use super::folha;
use super::icones::{Icone, icone};
use super::painel::{Acao as AcaoDoPainel, Painel, Quando, barra_de_ferramentas};
use crate::croqui_tela::{Camera, ESCALA_MAXIMA, ESCALA_MINIMA, Tela};
use crate::gesto::Ponto;
use crate::pe_do_desenho::grupo_do_zoom;

/// A tela nova está valendo: sempre no celular; no tablet e no computador, em tudo menos na parede de frente (a
/// lista, a abertura, a recuperação, o croqui, a Planta e o 3D). Os dois sinais são lidos sempre.
pub(super) fn tela_nova(ctx: Ctx) -> bool {
    let celular = ctx.celular.get();
    let sem_parede = cabecalho::parede_de_frente_na_frente(ctx).is_none();
    celular || sem_parede
}

/// O botão "Mais" do cabeçalho, com o traço que o separa do resto. Só no tablet e no computador, sem a parede de
/// frente, com um projeto na frente. `aria-expanded` segue `mais_aberto`. No croqui, o clique pede à folha que abra
/// ou feche o "Mais"; na Planta e no 3D, inverte `mais_aberto` (o painel é `mais_do_projeto.rs`).
pub(super) fn botao_mais_do_cabecalho(ctx: Ctx) -> impl IntoView {
    move || -> Option<AnyView> {
        if ctx.celular.get() || cabecalho::parede_de_frente_na_frente(ctx).is_some() {
            return None;
        }
        let id = cabecalho::projeto_na_frente(ctx)?;
        let s = abas::sinais_do_croqui(ctx, id)?;
        let aberto = s.mais_aberto.get();
        Some(
            view! {
                <span class="traco-do-cabecalho" aria-hidden="true"></span>
                <button
                    type="button"
                    class="botao-icone botao-mais"
                    aria-label="Mais"
                    aria-expanded=if aberto { "true" } else { "false" }
                    on:click=move |_| {
                        if cabecalho::croqui_na_frente(ctx).is_some() {
                            s.pedido_da_vista.set(Some(PedidoDaVista::Mais));
                        } else {
                            s.mais_aberto.update(|a| *a = !*a);
                        }
                    }
                >
                    {icone(Icone::Mais)}
                </button>
            }
            .into_any(),
        )
    }
}

/// O pedido "Mais" do cabeçalho, consumido pela folha: abre ou fecha o painel "Mais" (`AbrirMais`). O painel é
/// copiado para `mais_aberto`, só quando muda, e o sinal volta a `false` ao desmontar a folha.
pub(super) fn ouvir_o_mais(
    s: CroquiSinais,
    painel: RwSignal<Option<Painel>>,
    quando: StoredValue<Quando, LocalStorage>,
) {
    // Um pedido "Mais" que chegou antes desta folha montar não vale agora: sai antes de o efeito existir.
    if s.pedido_da_vista.get_untracked() == Some(PedidoDaVista::Mais) {
        s.pedido_da_vista.set(None);
    }
    // Consome o pedido como a barra da parede (`barra_da_parede::ligar_efeitos`): põe `None` antes de agir.
    Effect::new(move |_| {
        if s.pedido_da_vista.get() != Some(PedidoDaVista::Mais) {
            return;
        }
        s.pedido_da_vista.set(None);
        untrack(move || quando.with_value(|q| q(AcaoDoPainel::AbrirMais)));
    });
    Effect::new(move |_| {
        let agora = painel.with(|p| matches!(p, Some(Painel::Mais)));
        if s.mais_aberto.get_untracked() != agora {
            s.mais_aberto.set(agora);
        }
    });
    on_cleanup(move || {
        s.mais_aberto.try_set(false);
    });
}

/// A barra do croqui no tablet e no computador: à esquerda, as ferramentas, o "Dedo" e o nível; embaixo do
/// desenho, as opções da ferramenta e o zoom. As classes são as do `tablet.css`.
pub(super) fn barra_do_tablet(pecas: PecasDaBarra) -> impl IntoView {
    let PecasDaBarra {
        ctx,
        id,
        s,
        tela,
        ferramenta,
        painel,
        provisorio,
        ..
    } = pecas;
    view! {
        <div class="croqui-barra barra-do-lado">
            <div class="ferramentas-do-lado">
                {barra_de_ferramentas(ferramenta, escolher_ferramenta(painel, ferramenta), true)}
                <button
                    type="button"
                    aria-pressed=move || if s.dedo.get() { "true" } else { "false" }
                    aria-label="Desenhar com o dedo"
                    title="Desenhar com o dedo"
                    on:click=move |_| {
                        s.dedo.update(|ligado| *ligado = !*ligado);
                        s.dedo_manual.set(true);
                    }
                >
                    {icone(Icone::Dedo)}
                    "Dedo"
                </button>
            </div>
            {nivel_da_barra(pecas)}
        </div>
        <div class="croqui-barra barra-do-pe">
            <div class="opcoes-da-ferramenta">{move || celular::opcoes_da_ferramenta(pecas, false)}</div>
            {grupo_do_zoom(
                move || s.camera.with(|c| c.px_por_mm <= ESCALA_MINIMA),
                move || s.camera.with(|c| c.px_por_mm >= ESCALA_MAXIMA),
                move |fator| aproximar(s, tela, fator),
                move || folha::ajustar(ctx, id, s, tela.get_untracked(), provisorio),
            )}
        </div>
    }
}

/// Aproxima (`fator` > 1) ou afasta (`fator` < 1) a folha pelo centro da tela. Não fecha painel nem mexe em medida
/// digitada.
fn aproximar(s: CroquiSinais, tela: RwSignal<Tela>, fator: f64) {
    let t = tela.get_untracked();
    s.camera.update(|c| *c = camera_com_zoom(c, t, fator));
}

/// A câmera depois do zoom de `fator`, pelo centro da tela: a escala muda (respeitando os limites) e o centro do
/// mundo que estava no meio da folha continua no meio.
fn camera_com_zoom(c: &Camera, tela: Tela, fator: f64) -> Camera {
    let centro_da_tela = Ponto {
        x: tela.largura / 2.0,
        y: tela.altura / 2.0,
    };
    c.ampliar_em(centro_da_tela, fator, tela)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::pe_do_desenho::PASSO_DO_ZOOM;
    use modelo::PontoPlanta;

    fn tela() -> Tela {
        Tela {
            largura: 1000.0,
            altura: 500.0,
        }
    }

    fn camera(px_por_mm: f64) -> Camera {
        Camera {
            centro: PontoPlanta { x: 0.0, y: 0.0 },
            px_por_mm,
        }
    }

    #[test]
    fn aproximar_e_afastar_voltam_a_mesma_escala_e_mantem_o_centro() {
        let inicial = camera(0.1);
        let mais = camera_com_zoom(&inicial, tela(), PASSO_DO_ZOOM);
        assert!((mais.px_por_mm - 0.125).abs() < 1e-9);
        assert!(mais.centro.x.abs() < 1e-9);
        assert!(mais.centro.y.abs() < 1e-9);
        let volta = camera_com_zoom(&mais, tela(), 1.0 / PASSO_DO_ZOOM);
        assert!((volta.px_por_mm - 0.1).abs() < 1e-9);
        assert!(volta.centro.x.abs() < 1e-9);
        assert!(volta.centro.y.abs() < 1e-9);
    }

    #[test]
    fn aproximar_no_limite_maximo_nao_passa_dele() {
        let no_limite = camera(ESCALA_MAXIMA);
        let mais = camera_com_zoom(&no_limite, tela(), PASSO_DO_ZOOM);
        assert!((mais.px_por_mm - ESCALA_MAXIMA).abs() < 1e-9);
    }

    #[test]
    fn afastar_no_limite_minimo_nao_passa_dele() {
        let no_limite = camera(ESCALA_MINIMA);
        let menos = camera_com_zoom(&no_limite, tela(), 1.0 / PASSO_DO_ZOOM);
        assert!((menos.px_por_mm - ESCALA_MINIMA).abs() < 1e-12);
    }
}
