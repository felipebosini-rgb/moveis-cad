//! Os ícones da barra: traços nossos, num SVG de 24 px. A cor e a espessura vêm do CSS (`.icone` no
//! `index.html`), então o mesmo desenho serve no cabeçalho do celular e nas outras telas.

use leptos::prelude::*;

/// Qual ícone. Todos têm uso: a barra, o painel "Mais" do celular (`celular.rs`), o cabeçalho e as abas
/// do projeto (`tela.rs`, só aparecem no celular).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icone {
    Voltar,
    Seta,
    Desfazer,
    Refazer,
    Parede,
    Porta,
    Janela,
    Vao,
    Apagar,
    Mais,
    Ajustar,
    Ponto,
    Movel,
    OutroLado,
    Croqui,
    Planta,
    Tres,
    Afastar,
    Aproximar,
    Dedo,
    Selecionar,
}

impl Icone {
    /// O desenho do ícone, no quadro de 24 por 24.
    fn traco(self) -> &'static str {
        match self {
            Icone::Voltar => "M15 5l-7 7 7 7",
            Icone::Seta => "M6 9l6 6 6-6",
            Icone::Desfazer => "M8 5L4 9l4 4M4 9h10a5 5 0 0 1 0 10H9",
            Icone::Refazer => "M16 5l4 4-4 4M20 9H10a5 5 0 0 0 0 10h5",
            Icone::Parede => "M3 6h18v12H3zM12 6v12",
            Icone::Porta => "M9 3.5v17l7 1.5V2zM9 5H6v14h3M13.5 11.5v1.5",
            Icone::Janela => "M4 4h16v16H4zM12 4v16M4 12h16",
            Icone::Vao => "M8 4H4v4M16 4h4v4M8 20H4v-4M16 20h4v-4",
            Icone::Apagar => "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5",
            Icone::Mais => "M5 12h.01M12 12h.01M19 12h.01",
            Icone::Ajustar => "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5M9 9h6v6H9z",
            Icone::Ponto => {
                "M12 21s-6-6.2-6-11a6 6 0 0 1 12 0c0 4.8-6 11-6 11zM12 7.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 1 0 0-5z"
            }
            Icone::Movel => "M4 3h16v18H4zM12 3v18M9.5 12h.01M14.5 12h.01",
            Icone::OutroLado => "M4 8h14l-4-4M20 16H6l4 4",
            Icone::Croqui => "M4 20l1-4L16.5 4.5l3 3L8 19zM14.5 6.5l3 3",
            Icone::Planta => "M4 4h16v16H4zM4 12h7M11 9v6M14 4v5M14 14h6",
            Icone::Tres => "M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9",
            Icone::Afastar => {
                "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 1 0 0-13zM15.2 15.2L21 21M7.5 10.5h6"
            }
            Icone::Aproximar => {
                "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 1 0 0-13zM15.2 15.2L21 21M7.5 10.5h6M10.5 7.5v6"
            }
            Icone::Dedo => {
                "M9 21l-4-6a1.5 1.5 0 0 1 2.4-1.8L9 15V5a1.5 1.5 0 0 1 3 0v6l5 1.2a2.5 2.5 0 0 1 2 2.6L18.5 21z"
            }
            Icone::Selecionar => "M5 3l6 17 2.5-7 7-2.5z",
        }
    }
}

/// O ícone como SVG. Fica escondido para leitor de tela: o texto ou o `aria-label` do botão é que fala.
pub(crate) fn icone(qual: Icone) -> impl IntoView {
    let classe = if qual == Icone::Mais {
        "icone icone-mais"
    } else {
        "icone"
    };
    view! {
        <svg class=classe viewBox="0 0 24 24" aria-hidden="true" focusable="false">
            <path d=qual.traco() />
        </svg>
    }
}
