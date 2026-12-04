//! Esquemas de mouse: traduzem botão, modificadores e roda em ações de câmera.
//!
//! # Fontes dos mapeamentos (consultadas na web em 2026-12-04)
//!
//! - **SketchUp**: "Órbita: pressione e mantenha a roda de rolagem pressionada. Panorâmica:
//!   mantenha pressionada a roda de rolagem e o botão esquerdo (ou, com a ferramenta Órbita,
//!   a tecla Shift). Zoom: role a roda." — <https://help.sketchup.com/pt-br/sketchup/viewing-model>;
//!   "SketchUp uses the middle button to Orbit and SHIFT+middle button to Pan" (comportamento
//!   corrente em qualquer ferramenta) — <https://forums.sketchup.com/t/pan-orbit-preference/16500>.
//!   O zoom no cursor é o comportamento pedido para o programa (a ajuda do SketchUp diz que,
//!   fora da ferramenta Zoom, ele usa o centro da janela; aqui segue o pedido).
//! - **AutoCAD**: "Zoom: roda para frente/trás. Pan: segure o botão da roda e arraste.
//!   Zoom Extents: duplo clique na roda" — <https://help.autodesk.com/cloudhelp/2016/ENU/AutoCAD-LT/files/GUID-B1CDEE41-F8BF-48A4-A895-273DBB295378.htm>;
//!   "Orbit (3D): segure Shift, depois a roda, e mova o mouse" —
//!   <https://emea.support.arkance.world/hc/cs/articles/36469993616402-AutoCAD-Mouse-Controls>;
//!   Ctrl+Shift+roda é a órbita livre (mesma ação aqui).
//! - **Promob**: "Pan: segure o botão scroll e desloque o ponteiro sobre a área gráfica.
//!   Rotação: segure o botão de rolagem e o botão esquerdo ao mesmo tempo e arraste. Zoom:
//!   posicione o mouse sobre o ponto desejado" — <https://suporte.promob.com/hc/articles/31122574991249>.
//!   O artigo não cita Shift/Ctrl nem o botão direito.
//!
//! Nos três, o botão esquerdo sozinho seleciona (ou arrasta a caixa de seleção) e a roda
//! para a frente aproxima.

use serde::{Deserialize, Serialize};

/// O programa cujo jeito de usar o mouse a pessoa prefere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EsquemaMouse {
    #[serde(rename = "sketchup")]
    SketchUp,
    #[serde(rename = "promob")]
    Promob,
    #[serde(rename = "autocad")]
    AutoCad,
}

impl EsquemaMouse {
    pub const TODOS: [EsquemaMouse; 3] = [
        EsquemaMouse::SketchUp,
        EsquemaMouse::Promob,
        EsquemaMouse::AutoCad,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            EsquemaMouse::SketchUp => "SketchUp",
            EsquemaMouse::Promob => "Promob",
            EsquemaMouse::AutoCad => "AutoCAD",
        }
    }

    /// Texto curto de ajuda para a tela de configurações.
    pub fn resumo(self) -> &'static str {
        match self {
            EsquemaMouse::SketchUp => {
                "Botão do meio: órbita. Shift + meio: deslocar. Roda: aproxima no cursor."
            }
            EsquemaMouse::Promob => {
                "Botão do meio: deslocar. Meio + esquerdo: órbita. Roda: aproxima no cursor."
            }
            EsquemaMouse::AutoCad => {
                "Botão do meio: deslocar. Shift + meio: órbita. Roda: aproxima no cursor. \
                 Duplo clique no meio: enquadrar tudo."
            }
        }
    }
}

/// Botões do mouse pressionados.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Botoes {
    pub esquerdo: bool,
    pub meio: bool,
    pub direito: bool,
}

impl Botoes {
    pub const NENHUM: Botoes = Botoes {
        esquerdo: false,
        meio: false,
        direito: false,
    };
    pub const ESQUERDO: Botoes = Botoes {
        esquerdo: true,
        ..Self::NENHUM
    };
    pub const MEIO: Botoes = Botoes {
        meio: true,
        ..Self::NENHUM
    };
    pub const DIREITO: Botoes = Botoes {
        direito: true,
        ..Self::NENHUM
    };
    pub const MEIO_E_ESQUERDO: Botoes = Botoes {
        meio: true,
        esquerdo: true,
        direito: false,
    };
}

/// Teclas modificadoras pressionadas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modificadores {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl Modificadores {
    pub const NENHUM: Modificadores = Modificadores {
        shift: false,
        ctrl: false,
        alt: false,
    };
    pub const SHIFT: Modificadores = Modificadores {
        shift: true,
        ..Self::NENHUM
    };
    pub const CTRL: Modificadores = Modificadores {
        ctrl: true,
        ..Self::NENHUM
    };
}

/// O que um evento de mouse faz com a câmera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AcaoCamera {
    /// Nada (o evento não é de câmera: o botão esquerdo sozinho é seleção).
    Nada,
    Orbitar,
    Deslocar,
    /// Aproxima (`passos` > 0) ou afasta (< 0); `no_cursor` pede zoom no ponto sob o cursor.
    Aproximar {
        passos: f64,
        no_cursor: bool,
    },
    EnquadrarTudo,
}

impl EsquemaMouse {
    /// O que um arrasto com estes botões e modificadores faz.
    pub fn acao_de_arrasto(self, botoes: Botoes, mods: Modificadores) -> AcaoCamera {
        match self {
            EsquemaMouse::SketchUp => {
                if botoes.meio && botoes.esquerdo {
                    AcaoCamera::Deslocar
                } else if botoes.meio && !botoes.direito {
                    if mods.shift && !mods.ctrl {
                        AcaoCamera::Deslocar
                    } else {
                        AcaoCamera::Orbitar
                    }
                } else {
                    AcaoCamera::Nada
                }
            }
            EsquemaMouse::Promob => {
                if botoes.meio && botoes.esquerdo {
                    AcaoCamera::Orbitar
                } else if botoes.meio && !botoes.direito {
                    AcaoCamera::Deslocar
                } else {
                    AcaoCamera::Nada
                }
            }
            EsquemaMouse::AutoCad => {
                if botoes.meio && !botoes.esquerdo && !botoes.direito {
                    // Shift (com ou sem Ctrl: órbita livre) orbita; sem Shift desloca.
                    if mods.shift {
                        AcaoCamera::Orbitar
                    } else {
                        AcaoCamera::Deslocar
                    }
                } else {
                    AcaoCamera::Nada
                }
            }
        }
    }

    /// O que a roda faz. `passos` > 0 é a roda para a frente (aproxima).
    pub fn acao_da_roda(self, passos: f64) -> AcaoCamera {
        if passos == 0.0 || !passos.is_finite() {
            return AcaoCamera::Nada;
        }
        AcaoCamera::Aproximar {
            passos,
            no_cursor: true,
        }
    }

    /// O que um duplo clique do botão do meio faz.
    pub fn acao_de_duplo_clique_do_meio(self) -> AcaoCamera {
        match self {
            EsquemaMouse::AutoCad => AcaoCamera::EnquadrarTudo,
            EsquemaMouse::SketchUp | EsquemaMouse::Promob => AcaoCamera::Nada,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use EsquemaMouse::*;

    #[test]
    fn sketchup() {
        assert_eq!(
            SketchUp.acao_de_arrasto(Botoes::MEIO, Modificadores::NENHUM),
            AcaoCamera::Orbitar
        );
        assert_eq!(
            SketchUp.acao_de_arrasto(Botoes::MEIO, Modificadores::SHIFT),
            AcaoCamera::Deslocar
        );
        assert_eq!(
            SketchUp.acao_de_arrasto(Botoes::MEIO_E_ESQUERDO, Modificadores::NENHUM),
            AcaoCamera::Deslocar
        );
    }

    #[test]
    fn autocad() {
        assert_eq!(
            AutoCad.acao_de_arrasto(Botoes::MEIO, Modificadores::NENHUM),
            AcaoCamera::Deslocar
        );
        assert_eq!(
            AutoCad.acao_de_arrasto(Botoes::MEIO, Modificadores::SHIFT),
            AcaoCamera::Orbitar
        );
        let ctrl_shift = Modificadores {
            shift: true,
            ctrl: true,
            alt: false,
        };
        assert_eq!(
            AutoCad.acao_de_arrasto(Botoes::MEIO, ctrl_shift),
            AcaoCamera::Orbitar
        );
        assert_eq!(
            AutoCad.acao_de_duplo_clique_do_meio(),
            AcaoCamera::EnquadrarTudo
        );
    }

    #[test]
    fn promob() {
        assert_eq!(
            Promob.acao_de_arrasto(Botoes::MEIO, Modificadores::NENHUM),
            AcaoCamera::Deslocar
        );
        assert_eq!(
            Promob.acao_de_arrasto(Botoes::MEIO_E_ESQUERDO, Modificadores::NENHUM),
            AcaoCamera::Orbitar
        );
    }

    #[test]
    fn esquerdo_e_direito_sozinhos_nao_mexem_na_camera_em_nenhum_esquema() {
        for e in EsquemaMouse::TODOS {
            for m in [
                Modificadores::NENHUM,
                Modificadores::SHIFT,
                Modificadores::CTRL,
            ] {
                assert_eq!(
                    e.acao_de_arrasto(Botoes::ESQUERDO, m),
                    AcaoCamera::Nada,
                    "{e:?}"
                );
                assert_eq!(
                    e.acao_de_arrasto(Botoes::DIREITO, m),
                    AcaoCamera::Nada,
                    "{e:?}"
                );
                assert_eq!(
                    e.acao_de_arrasto(Botoes::NENHUM, m),
                    AcaoCamera::Nada,
                    "{e:?}"
                );
            }
        }
    }

    #[test]
    fn roda_aproxima_no_cursor_em_todos() {
        for e in EsquemaMouse::TODOS {
            assert_eq!(
                e.acao_da_roda(2.0),
                AcaoCamera::Aproximar {
                    passos: 2.0,
                    no_cursor: true
                }
            );
            assert_eq!(
                e.acao_da_roda(-1.0),
                AcaoCamera::Aproximar {
                    passos: -1.0,
                    no_cursor: true
                }
            );
            assert_eq!(e.acao_da_roda(0.0), AcaoCamera::Nada);
            assert_eq!(e.acao_da_roda(f64::NAN), AcaoCamera::Nada);
        }
    }

    #[test]
    fn so_o_autocad_enquadra_no_duplo_clique_do_meio() {
        assert_eq!(SketchUp.acao_de_duplo_clique_do_meio(), AcaoCamera::Nada);
        assert_eq!(Promob.acao_de_duplo_clique_do_meio(), AcaoCamera::Nada);
    }

    #[test]
    fn esquemas_serializam_em_texto_estavel() {
        assert_eq!(serde_json::to_string(&SketchUp).unwrap(), "\"sketchup\"");
        assert_eq!(serde_json::to_string(&Promob).unwrap(), "\"promob\"");
        assert_eq!(serde_json::to_string(&AutoCad).unwrap(), "\"autocad\"");
    }
}
