//! O teclado do programa: quem recebe cada tecla (etapa 5D-2).
//!
//! O Slint entrega o texto da tecla e os modificadores; a decisão de **para onde a tecla vai** é a
//! função pura [`rotear`], sem janela e com teste. As regras de foco:
//!
//! 1. **Quem tem o foco recebe.** Clicar na planta (ou trocar para a aba Planta) leva o foco à
//!    linha de comando; clicar na vista 3D (ou trocar para a aba 3D) o leva à vista 3D. Na área
//!    dividida vale o último clique.
//! 2. **Com o foco na planta**, como no AutoCAD, as letras, os números e a edição do texto
//!    (Backspace, setas esquerda e direita, Home, End, colar) vão para a **linha de comando**.
//!    Vão para a **sessão** (a lógica da planta): F3, F7, F8, F9, F10, F11, F12, Ctrl+Z, Ctrl+Y
//!    (e Ctrl+Shift+Z), Ctrl+A, Ctrl+W, Delete (com a linha vazia), Esc, Tab, as setas para cima e
//!    para baixo (histórico) e Enter e Espaço (que mandam a linha, ou repetem o último comando se
//!    ela está vazia; o Espaço é parte do texto quando o pedido é um texto livre).
//! 3. **Atalhos do arquivo** (Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S) valem nas duas vistas. Os quatro
//!    também são apanhados na janela (`filtro_da_janela`), antes de qualquer campo: valem com o foco
//!    num campo de medida ou de texto, e com nenhum foco, desde que nenhum diálogo esteja aberto.
//!    **Ctrl+W** é "fechar projeto" na vista 3D e "ciclo de seleção" na planta (o do AutoCAD); o
//!    menu Arquivo continua fechando o projeto.
//! 4. **Com o foco na vista 3D** nada muda: os atalhos do arquivo e depois `ao_digitar` (as
//!    ferramentas O, H, Z, E..., Esc, Ctrl+Z, Ctrl+Y). O Delete da vista apaga o modelo livre
//!    selecionado, e com a fita ativa apaga o dígito da medida (nunca um objeto).
//!
//! **Com um diálogo aberto** (qualquer um: ver `EstadoDaTela`), nenhuma tecla chega à vista, à planta
//! nem ao arquivo: o diálogo é quem responde ao teclado e ao mouse.
//! 5. **Na aba Prancha** (etapa 6C) o teclado é o da Planta, tecla por tecla: a mesma linha de
//!    comando vale **no papel** (mm de papel) e **dentro da vista** (coordenadas do modelo); só quem
//!    recebe a tecla muda (o estado da prancha, não o da planta). Esc cancela o arrasto, o comando,
//!    a seleção, a ferramenta de pôr vista, a janela e, por fim, sai da vista; Delete apaga a
//!    janela selecionada.

use editor::Aba;
use editor::planta::TeclaDeComando;
use slint::platform::Key;

/// Atalhos do menu Arquivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtalhoDeArquivo {
    Novo,
    Abrir,
    Salvar,
    SalvarComo,
    Fechar,
}

/// Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S e Ctrl+W. O Slint entrega a letra (ou o caractere de
/// controle correspondente, conforme o sistema), com Shift a letra vem maiúscula.
pub fn atalho_de_arquivo(texto: &str, ctrl: bool, shift: bool) -> Option<AtalhoDeArquivo> {
    if !ctrl {
        return None;
    }
    Some(match texto {
        "n" | "N" | "\u{e}" => AtalhoDeArquivo::Novo,
        "o" | "O" | "\u{f}" => AtalhoDeArquivo::Abrir,
        "s" | "S" | "\u{13}" if shift => AtalhoDeArquivo::SalvarComo,
        "s" | "S" | "\u{13}" => AtalhoDeArquivo::Salvar,
        "w" | "W" | "\u{17}" => AtalhoDeArquivo::Fechar,
        _ => return None,
    })
}

/// Quem tem o teclado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foco {
    Vista3d,
    Planta,
    /// A aba Prancha (sempre uma aba grande só): o teclado é o da Planta, mas a sessão que o
    /// recebe é a da prancha.
    Prancha,
}

/// O que a janela faz com o foco, vendo a aba ativa, a área dividida e quem o tinha por último
/// (o campo da linha de comando tem o foco).
pub fn foco_da_area(planta_ativa: bool, dividida: bool, linha_com_foco: bool) -> Foco {
    if dividida {
        if linha_com_foco {
            Foco::Planta
        } else {
            Foco::Vista3d
        }
    } else if planta_ativa {
        Foco::Planta
    } else {
        Foco::Vista3d
    }
}

/// O foco com a Prancha na conta: a aba Prancha, que nunca é dividida, tem o foco dela; as outras
/// seguem [`foco_da_area`].
pub fn foco_da_aba(aba: Aba, dividida: bool, linha_com_foco: bool) -> Foco {
    if aba == Aba::Prancha && !dividida {
        Foco::Prancha
    } else {
        foco_da_area(aba == Aba::Planta, dividida, linha_com_foco)
    }
}

/// Uma tecla decodificada do que o Slint entrega.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tecla {
    Enter,
    Espaco,
    Esc,
    Tab,
    Delete,
    SetaCima,
    SetaBaixo,
    /// F1 a F24.
    Funcao(u8),
    /// Ctrl mais uma letra (minúscula); `shift` diz se o Shift estava apertado.
    Ctrl {
        letra: char,
        shift: bool,
    },
    /// Todo o resto: letras, números, Backspace, setas laterais, Home, End, Alt+tecla...
    Outra,
}

pub(crate) fn tecla_do_slint(k: Key) -> char {
    char::from(k)
}

/// Decodifica o texto da tecla do Slint e os modificadores.
pub fn decodificar(texto: &str, ctrl: bool, shift: bool, alt: bool) -> Tecla {
    let mut cs = texto.chars();
    let (Some(c), None) = (cs.next(), cs.next()) else {
        return Tecla::Outra;
    };
    // As teclas nomeadas valem com ou sem Ctrl.
    if c == tecla_do_slint(Key::Escape) {
        return Tecla::Esc;
    }
    if c == tecla_do_slint(Key::Return) || c == '\r' {
        return Tecla::Enter;
    }
    if c == tecla_do_slint(Key::Tab) {
        return Tecla::Tab;
    }
    if c == tecla_do_slint(Key::Delete) {
        return Tecla::Delete;
    }
    if c == tecla_do_slint(Key::UpArrow) {
        return Tecla::SetaCima;
    }
    if c == tecla_do_slint(Key::DownArrow) {
        return Tecla::SetaBaixo;
    }
    if c == tecla_do_slint(Key::Backspace) {
        return Tecla::Outra;
    }
    if let Some(n) = FUNCOES.iter().position(|k| tecla_do_slint(*k) == c) {
        return Tecla::Funcao(n as u8 + 1);
    }
    if alt {
        return Tecla::Outra;
    }
    if ctrl {
        // Alguns sistemas entregam o caractere de controle (Ctrl+Z = U+001A).
        let letra = match c {
            '\u{1}'..='\u{1a}' => Some(char::from(b'a' + (c as u8) - 1)),
            c if c.is_ascii_alphabetic() => Some(c.to_ascii_lowercase()),
            _ => None,
        };
        return match letra {
            Some(letra) => Tecla::Ctrl {
                letra,
                // Com Shift o Slint pode entregar a letra maiúscula.
                shift: shift || c.is_ascii_uppercase(),
            },
            None => Tecla::Outra,
        };
    }
    if c == ' ' {
        return Tecla::Espaco;
    }
    Tecla::Outra
}

const FUNCOES: [Key; 12] = [
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
];

/// O que a linha de comando tem agora (o que decide Enter, Espaço e Delete).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EstadoDoCampo {
    /// O campo de texto está vazio.
    pub vazio: bool,
    /// O pedido é um texto livre (o Espaço é parte dele).
    pub pedindo_texto: bool,
}

/// Para onde a tecla vai.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destino {
    /// Um atalho do menu Arquivo (vale com qualquer foco).
    Arquivo(AtalhoDeArquivo),
    /// A sessão da planta: uma [`TeclaDeComando`].
    Planta(TeclaDeComando),
    /// Manda o texto da linha de comando à sessão (Enter ou Espaço com texto).
    EnviarLinha,
    /// O campo de texto da linha de comando trata a tecla (letras, números, edição).
    CampoDeTexto,
    /// O caminho antigo da vista 3D (`ao_digitar`).
    Vista3d,
    /// Delete com a vista 3D e sem fita: apaga o modelo livre selecionado, e só ele (a planta e a fita não).
    ApagarNaVista,
    /// Um diálogo aberto tem o teclado: a tecla não vai a lugar nenhum.
    Ignorada,
}

/// O que está aberto e tem o teclado, antes de rotear a tecla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EstadoDaTela {
    /// Um diálogo está aberto (da tela cheia, do arquivo, da importação, da prancha...). Ele tem o teclado: o
    /// que cobre cada um está em `tratar_tecla` (`algum_dialogo_aberto`).
    pub dialogo_aberto: bool,
    /// A ferramenta é a fita métrica: o Delete apaga o dígito da medida, nunca um objeto.
    pub fita_ativa: bool,
}

// Só os testes e as capturas (`prancha_teste`, compilada com `debug_assertions`) usam esta constante.
// Fora deles, na release, o aviso de código morto quebraria o `-D warnings`.
#[cfg(any(test, debug_assertions))]
impl EstadoDaTela {
    /// Nada aberto, sem fita: a vista de trabalho comum.
    pub const LIVRE: EstadoDaTela = EstadoDaTela {
        dialogo_aberto: false,
        fita_ativa: false,
    };
}

/// A decisão de roteamento. **Pura**: olha a tecla, o foco, o estado do campo e o que está aberto.
///
/// Regras de quem apaga (B2 da revisão 1C): com um diálogo aberto, nenhuma tecla passa (`Ignorada`), qualquer que
/// seja o foco. Com a fita, o Delete vai para a vista, que apaga o dígito, e nunca pede um objeto. Sem a fita, o
/// Delete da vista pede o modelo livre selecionado (`ApagarNaVista`). No campo de texto da planta, o Delete
/// edita o texto, e só com a linha vazia vai para a planta.
pub fn rotear(
    foco: Foco,
    texto: &str,
    ctrl: bool,
    shift: bool,
    alt: bool,
    campo: EstadoDoCampo,
    tela: EstadoDaTela,
) -> Destino {
    if tela.dialogo_aberto {
        return Destino::Ignorada;
    }
    let tecla = decodificar(texto, ctrl, shift, alt);
    match foco {
        Foco::Vista3d => match atalho_de_arquivo(texto, ctrl, shift) {
            Some(a) => Destino::Arquivo(a),
            None if tecla == Tecla::Delete && !tela.fita_ativa => Destino::ApagarNaVista,
            None => Destino::Vista3d,
        },
        Foco::Planta | Foco::Prancha => rotear_na_planta(tecla, texto, ctrl, shift, campo),
    }
}

fn rotear_na_planta(
    tecla: Tecla,
    texto: &str,
    ctrl: bool,
    shift: bool,
    campo: EstadoDoCampo,
) -> Destino {
    use TeclaDeComando as T;
    match tecla {
        Tecla::Esc => Destino::Planta(T::Esc),
        Tecla::Tab => Destino::Planta(T::Tab),
        Tecla::SetaCima => Destino::Planta(T::SetaCima),
        Tecla::SetaBaixo => Destino::Planta(T::SetaBaixo),
        Tecla::Enter => {
            if campo.vazio {
                Destino::Planta(T::Enter)
            } else {
                Destino::EnviarLinha
            }
        }
        Tecla::Espaco => {
            if campo.vazio {
                Destino::Planta(T::Espaco)
            } else if campo.pedindo_texto {
                Destino::CampoDeTexto
            } else {
                Destino::EnviarLinha
            }
        }
        Tecla::Delete => {
            if campo.vazio {
                Destino::Planta(T::Delete)
            } else {
                Destino::CampoDeTexto
            }
        }
        Tecla::Funcao(3) => Destino::Planta(T::F3),
        Tecla::Funcao(7) => Destino::Planta(T::F7),
        Tecla::Funcao(8) => Destino::Planta(T::F8),
        Tecla::Funcao(9) => Destino::Planta(T::F9),
        Tecla::Funcao(10) => Destino::Planta(T::F10),
        Tecla::Funcao(11) => Destino::Planta(T::F11),
        Tecla::Funcao(12) => Destino::Planta(T::F12),
        Tecla::Funcao(_) => Destino::CampoDeTexto,
        Tecla::Ctrl { letra: 'z', shift } if shift => Destino::Planta(T::CtrlY),
        Tecla::Ctrl { letra: 'z', .. } => Destino::Planta(T::CtrlZ),
        Tecla::Ctrl { letra: 'y', .. } => Destino::Planta(T::CtrlY),
        Tecla::Ctrl { letra: 'a', .. } => Destino::Planta(T::CtrlA),
        Tecla::Ctrl { letra: 'w', .. } => Destino::Planta(T::CtrlW),
        Tecla::Ctrl { .. } => match atalho_de_arquivo(texto, ctrl, shift) {
            Some(a) => Destino::Arquivo(a),
            // Ctrl+C, Ctrl+V, Ctrl+X: o campo de texto.
            None => Destino::CampoDeTexto,
        },
        Tecla::Outra => Destino::CampoDeTexto,
    }
}

/// Estado do Ctrl para a cópia no Mover: o Ctrl apertado e solto sozinho alterna a cópia.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EstadoDoCtrl {
    /// Nenhum Ctrl apertado.
    #[default]
    Solto,
    /// Ctrl apertado e nada mais: ao soltar, alterna a cópia.
    Limpo,
    /// Ctrl apertado com outra tecla ou com clique (ou roda): ao soltar, não alterna.
    Sujo,
}

/// O que chegou do teclado ou do mouse, do ponto de vista do Ctrl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventoDoCtrl {
    /// Uma tecla Ctrl (esquerda ou direita) foi apertada; o Ctrl repetido também conta.
    CtrlApertado,
    /// Uma tecla Ctrl foi solta.
    CtrlSolto,
    /// Qualquer outra tecla foi apertada.
    OutraTecla,
    /// Clique ou roda do mouse.
    Mouse,
    /// A janela perdeu o foco ou um diálogo está aberto: o Ctrl não conta mais.
    DialogoOuFoco,
}

/// Um passo da máquina do Ctrl. Devolve o estado novo e se a cópia do Mover deve alternar.
pub fn passo_do_ctrl(estado: EstadoDoCtrl, evento: EventoDoCtrl) -> (EstadoDoCtrl, bool) {
    use EstadoDoCtrl::{Limpo, Solto, Sujo};
    use EventoDoCtrl::{CtrlApertado, CtrlSolto, DialogoOuFoco, Mouse, OutraTecla};
    match (evento, estado) {
        (CtrlApertado, Solto | Limpo) => (Limpo, false),
        (CtrlApertado, Sujo) => (Sujo, false),
        (OutraTecla | Mouse, Solto) => (Solto, false),
        (OutraTecla | Mouse, Limpo | Sujo) => (Sujo, false),
        (CtrlSolto, Limpo) => (Solto, true),
        (CtrlSolto, Solto | Sujo) => (Solto, false),
        (DialogoOuFoco, _) => (Solto, false),
    }
}

/// `true` se o texto da tecla é o Ctrl, esquerdo ou direito. Só um caractere conta.
pub fn e_ctrl(texto: &str) -> bool {
    let mut cs = texto.chars();
    match (cs.next(), cs.next()) {
        (Some(c), None) => c == tecla_do_slint(Key::Control) || c == tecla_do_slint(Key::ControlR),
        _ => false,
    }
}

/// O evento do Ctrl para uma tecla apertada. Com a janela sem foco ou com diálogo aberto, a tecla
/// não conta (`DialogoOuFoco`).
pub fn evento_da_tecla(texto: &str, na_vista: bool) -> EventoDoCtrl {
    if !na_vista {
        EventoDoCtrl::DialogoOuFoco
    } else if e_ctrl(texto) {
        EventoDoCtrl::CtrlApertado
    } else {
        EventoDoCtrl::OutraTecla
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use TeclaDeComando as T;

    const VAZIO: EstadoDoCampo = EstadoDoCampo {
        vazio: true,
        pedindo_texto: false,
    };
    const COM_TEXTO: EstadoDoCampo = EstadoDoCampo {
        vazio: false,
        pedindo_texto: false,
    };
    const EM_TEXTO: EstadoDoCampo = EstadoDoCampo {
        vazio: false,
        pedindo_texto: true,
    };
    const TELA_LIVRE: EstadoDaTela = EstadoDaTela::LIVRE;
    const COM_FITA: EstadoDaTela = EstadoDaTela {
        dialogo_aberto: false,
        fita_ativa: true,
    };
    const COM_DIALOGO: EstadoDaTela = EstadoDaTela {
        dialogo_aberto: true,
        fita_ativa: false,
    };

    fn k(k: Key) -> String {
        char::from(k).to_string()
    }

    fn na_planta(texto: &str, ctrl: bool, shift: bool, campo: EstadoDoCampo) -> Destino {
        rotear(Foco::Planta, texto, ctrl, shift, false, campo, TELA_LIVRE)
    }

    /// Delete com o foco na vista 3D (sem fita, sem diálogo) pede o objeto da vista: o modelo livre selecionado
    /// (`decoracao_ui::apagar_pela_tecla`), e não vai para a planta. Os outros objetos não se apagam por essa tecla.
    #[test]
    fn delete_com_foco_na_vista_3d_pede_o_objeto_da_vista() {
        assert_eq!(
            rotear(
                Foco::Vista3d,
                &k(Key::Delete),
                false,
                false,
                false,
                VAZIO,
                TELA_LIVRE
            ),
            Destino::ApagarNaVista
        );
        assert_eq!(
            decodificar(&k(Key::Delete), false, false, false),
            Tecla::Delete
        );
    }

    #[test]
    fn as_teclas_nomeadas_do_slint_sao_decodificadas() {
        assert_eq!(
            decodificar(&k(Key::Escape), false, false, false),
            Tecla::Esc
        );
        assert_eq!(decodificar("\n", false, false, false), Tecla::Enter);
        assert_eq!(decodificar("\r", false, false, false), Tecla::Enter);
        assert_eq!(decodificar("\t", false, false, false), Tecla::Tab);
        assert_eq!(decodificar(" ", false, false, false), Tecla::Espaco);
        assert_eq!(
            decodificar(&k(Key::Delete), false, false, false),
            Tecla::Delete
        );
        assert_eq!(
            decodificar(&k(Key::Backspace), false, false, false),
            Tecla::Outra
        );
        assert_eq!(
            decodificar(&k(Key::UpArrow), false, false, false),
            Tecla::SetaCima
        );
        assert_eq!(
            decodificar(&k(Key::DownArrow), false, false, false),
            Tecla::SetaBaixo
        );
        assert_eq!(
            decodificar(&k(Key::LeftArrow), false, false, false),
            Tecla::Outra
        );
        for n in 1..=12u8 {
            let f = FUNCOES[usize::from(n) - 1];
            assert_eq!(decodificar(&k(f), false, false, false), Tecla::Funcao(n));
        }
        // Mais de um caractere (composição, colar) e vazio: o campo de texto.
        assert_eq!(decodificar("ab", false, false, false), Tecla::Outra);
        assert_eq!(decodificar("", false, false, false), Tecla::Outra);
    }

    #[test]
    fn ctrl_com_letra_ou_com_caractere_de_controle() {
        let z = Tecla::Ctrl {
            letra: 'z',
            shift: false,
        };
        assert_eq!(decodificar("z", true, false, false), z);
        assert_eq!(decodificar("\u{1a}", true, false, false), z);
        assert_eq!(
            decodificar("Z", true, true, false),
            Tecla::Ctrl {
                letra: 'z',
                shift: true
            }
        );
        // Ctrl+Enter continua sendo Enter (e não a letra J, que tem o mesmo código de controle).
        assert_eq!(decodificar("\n", true, false, false), Tecla::Enter);
        assert_eq!(decodificar("1", true, false, false), Tecla::Outra);
        // Alt + letra não é Ctrl + letra.
        assert_eq!(decodificar("z", true, false, true), Tecla::Outra);
    }

    #[test]
    fn na_planta_as_letras_e_a_edicao_vao_para_a_linha_de_comando() {
        for t in ["l", "L", "c", "r", "e", "3", "@", ",", "-", "."] {
            assert_eq!(
                na_planta(t, false, false, VAZIO),
                Destino::CampoDeTexto,
                "{t}"
            );
        }
        for tecla in [
            Key::Backspace,
            Key::LeftArrow,
            Key::RightArrow,
            Key::Home,
            Key::End,
        ] {
            assert_eq!(
                na_planta(&k(tecla), false, false, COM_TEXTO),
                Destino::CampoDeTexto
            );
        }
        // Colar e copiar: o campo.
        assert_eq!(
            na_planta("v", true, false, COM_TEXTO),
            Destino::CampoDeTexto
        );
        assert_eq!(
            na_planta("c", true, false, COM_TEXTO),
            Destino::CampoDeTexto
        );
        // F1, F5, F2: ainda sem função, o campo ignora.
        assert_eq!(
            na_planta(&k(Key::F5), false, false, VAZIO),
            Destino::CampoDeTexto
        );
    }

    #[test]
    fn na_planta_as_teclas_de_funcao_e_os_atalhos_vao_para_a_sessao() {
        let casos = [
            (Key::F3, T::F3),
            (Key::F7, T::F7),
            (Key::F8, T::F8),
            (Key::F9, T::F9),
            (Key::F10, T::F10),
            (Key::F11, T::F11),
            (Key::F12, T::F12),
        ];
        for (f, t) in casos {
            // Com a linha vazia ou com texto: as teclas de modo sempre vão para a sessão.
            assert_eq!(na_planta(&k(f), false, false, VAZIO), Destino::Planta(t));
            assert_eq!(
                na_planta(&k(f), false, false, COM_TEXTO),
                Destino::Planta(t)
            );
        }
        assert_eq!(
            na_planta("z", true, false, COM_TEXTO),
            Destino::Planta(T::CtrlZ)
        );
        assert_eq!(
            na_planta("\u{1a}", true, false, VAZIO),
            Destino::Planta(T::CtrlZ)
        );
        assert_eq!(
            na_planta("y", true, false, VAZIO),
            Destino::Planta(T::CtrlY)
        );
        assert_eq!(na_planta("Z", true, true, VAZIO), Destino::Planta(T::CtrlY));
        assert_eq!(
            na_planta("a", true, false, COM_TEXTO),
            Destino::Planta(T::CtrlA)
        );
        assert_eq!(
            na_planta("w", true, false, VAZIO),
            Destino::Planta(T::CtrlW)
        );
        assert_eq!(
            na_planta(&k(Key::Escape), false, false, COM_TEXTO),
            Destino::Planta(T::Esc)
        );
        assert_eq!(
            na_planta(&k(Key::UpArrow), false, false, VAZIO),
            Destino::Planta(T::SetaCima)
        );
        assert_eq!(
            na_planta(&k(Key::DownArrow), false, false, COM_TEXTO),
            Destino::Planta(T::SetaBaixo)
        );
        assert_eq!(
            na_planta("\t", false, false, VAZIO),
            Destino::Planta(T::Tab)
        );
    }

    #[test]
    fn enter_espaco_e_delete_dependem_de_a_linha_ter_texto() {
        // Vazia: Enter e Espaço repetem o comando (ou terminam o pedido); Delete apaga a seleção.
        assert_eq!(
            na_planta("\n", false, false, VAZIO),
            Destino::Planta(T::Enter)
        );
        assert_eq!(
            na_planta(" ", false, false, VAZIO),
            Destino::Planta(T::Espaco)
        );
        assert_eq!(
            na_planta(&k(Key::Delete), false, false, VAZIO),
            Destino::Planta(T::Delete)
        );
        // Com texto: Enter e Espaço mandam a linha; Delete edita o texto.
        assert_eq!(
            na_planta("\n", false, false, COM_TEXTO),
            Destino::EnviarLinha
        );
        assert_eq!(
            na_planta(" ", false, false, COM_TEXTO),
            Destino::EnviarLinha
        );
        assert_eq!(
            na_planta(&k(Key::Delete), false, false, COM_TEXTO),
            Destino::CampoDeTexto
        );
        // Pedido de texto livre: o Espaço é parte do texto; o Enter ainda manda.
        assert_eq!(
            na_planta(" ", false, false, EM_TEXTO),
            Destino::CampoDeTexto
        );
        assert_eq!(
            na_planta("\n", false, false, EM_TEXTO),
            Destino::EnviarLinha
        );
    }

    #[test]
    fn os_atalhos_do_arquivo_valem_nas_duas_vistas_e_ctrl_w_muda_de_dono() {
        for foco in [Foco::Planta, Foco::Vista3d, Foco::Prancha] {
            let r = |t, shift| rotear(foco, t, true, shift, false, VAZIO, TELA_LIVRE);
            assert_eq!(r("n", false), Destino::Arquivo(AtalhoDeArquivo::Novo));
            assert_eq!(r("o", false), Destino::Arquivo(AtalhoDeArquivo::Abrir));
            assert_eq!(r("s", false), Destino::Arquivo(AtalhoDeArquivo::Salvar));
            assert_eq!(r("S", true), Destino::Arquivo(AtalhoDeArquivo::SalvarComo));
            assert_eq!(
                r("\u{13}", false),
                Destino::Arquivo(AtalhoDeArquivo::Salvar)
            );
        }
        // Ctrl+W: fechar projeto na 3D, ciclo de seleção na planta.
        assert_eq!(
            rotear(Foco::Vista3d, "w", true, false, false, VAZIO, TELA_LIVRE),
            Destino::Arquivo(AtalhoDeArquivo::Fechar)
        );
        assert_eq!(
            rotear(Foco::Planta, "w", true, false, false, VAZIO, TELA_LIVRE),
            Destino::Planta(T::CtrlW)
        );
    }

    /// Quantas vezes a máquina do Ctrl alterna a cópia, a partir do estado inicial.
    fn alternancias(eventos: &[EventoDoCtrl]) -> usize {
        let mut estado = EstadoDoCtrl::default();
        let mut vezes = 0;
        for &ev in eventos {
            let (novo, alterna) = passo_do_ctrl(estado, ev);
            estado = novo;
            vezes += usize::from(alterna);
        }
        vezes
    }

    #[test]
    fn as_15_casas_da_tabela_do_ctrl() {
        use EstadoDoCtrl::{Limpo, Solto, Sujo};
        use EventoDoCtrl::{CtrlApertado, CtrlSolto, DialogoOuFoco, Mouse, OutraTecla};
        let casas = [
            (Solto, CtrlApertado, Limpo, false),
            (Limpo, CtrlApertado, Limpo, false),
            (Sujo, CtrlApertado, Sujo, false),
            (Solto, OutraTecla, Solto, false),
            (Limpo, OutraTecla, Sujo, false),
            (Sujo, OutraTecla, Sujo, false),
            (Solto, Mouse, Solto, false),
            (Limpo, Mouse, Sujo, false),
            (Sujo, Mouse, Sujo, false),
            (Solto, CtrlSolto, Solto, false),
            (Limpo, CtrlSolto, Solto, true),
            (Sujo, CtrlSolto, Solto, false),
            (Solto, DialogoOuFoco, Solto, false),
            (Limpo, DialogoOuFoco, Solto, false),
            (Sujo, DialogoOuFoco, Solto, false),
        ];
        assert_eq!(casas.len(), 15);
        for (estado, ev, esperado, alterna) in casas {
            assert_eq!(
                passo_do_ctrl(estado, ev),
                (esperado, alterna),
                "{estado:?} com {ev:?}"
            );
        }
    }

    #[test]
    fn o_ctrl_sozinho_alterna_a_copia_uma_vez() {
        use EventoDoCtrl::{CtrlApertado, CtrlSolto};
        assert_eq!(alternancias(&[CtrlApertado, CtrlSolto]), 1);
        // Ctrl direito: aperta o esquerdo, aperta o direito, solta um, solta o outro.
        assert_eq!(
            alternancias(&[CtrlApertado, CtrlApertado, CtrlSolto, CtrlSolto]),
            1
        );
        // Ctrl segurado com repetição (no Windows): dez repetições e a soltura.
        let mut repetido = vec![CtrlApertado; 10];
        repetido.push(CtrlSolto);
        assert_eq!(alternancias(&repetido), 1);
    }

    #[test]
    fn atalhos_com_ctrl_nao_alternam_a_copia() {
        use EventoDoCtrl::{CtrlApertado, CtrlSolto, DialogoOuFoco, Mouse, OutraTecla};
        // Ctrl+Z, Ctrl+Y, Ctrl+S, Ctrl+O, Ctrl+Delete e AltGr (Ctrl e Alt) têm a mesma forma: a
        // tecla vem entre o aperto e a soltura do Ctrl.
        assert_eq!(alternancias(&[CtrlApertado, OutraTecla, CtrlSolto]), 0);
        // Ctrl e clique, com ou sem repetição; Ctrl e roda (a roda também é Mouse).
        let mut clique_repetido = vec![CtrlApertado, Mouse];
        clique_repetido.extend(vec![CtrlApertado; 10]);
        clique_repetido.push(CtrlSolto);
        assert_eq!(alternancias(&[CtrlApertado, Mouse, CtrlSolto]), 0);
        assert_eq!(alternancias(&clique_repetido), 0);
        // Ctrl e o foco saindo da janela.
        assert_eq!(alternancias(&[CtrlApertado, DialogoOuFoco, CtrlSolto]), 0);
        // Ctrl+S inteiro e depois o Ctrl sozinho: só o segundo alterna.
        assert_eq!(
            alternancias(&[CtrlApertado, OutraTecla, CtrlSolto, CtrlApertado, CtrlSolto]),
            1
        );
    }

    #[test]
    fn e_ctrl_e_o_evento_da_tecla() {
        let (ctrl_esq, ctrl_dir) = (
            char::from(Key::Control).to_string(),
            char::from(Key::ControlR).to_string(),
        );
        assert!(e_ctrl(&ctrl_esq));
        assert!(e_ctrl(&ctrl_dir));
        assert!(!e_ctrl("s"));
        assert!(!e_ctrl("\u{13}x"));
        assert!(!e_ctrl(""));
        assert_eq!(evento_da_tecla(&ctrl_esq, true), EventoDoCtrl::CtrlApertado);
        assert_eq!(evento_da_tecla("s", true), EventoDoCtrl::OutraTecla);
        assert_eq!(
            evento_da_tecla(&ctrl_esq, false),
            EventoDoCtrl::DialogoOuFoco
        );
        // Ctrl+S: o atalho do arquivo continua indo para o arquivo.
        assert_eq!(
            rotear(Foco::Planta, "s", true, false, false, VAZIO, TELA_LIVRE),
            Destino::Arquivo(AtalhoDeArquivo::Salvar)
        );
    }

    #[test]
    fn na_vista_3d_nada_muda() {
        for t in ["o", "h", "z", "\u{1b}", "\n", " ", "l"] {
            assert_eq!(
                rotear(Foco::Vista3d, t, false, false, false, VAZIO, TELA_LIVRE),
                Destino::Vista3d,
                "{t:?}"
            );
        }
        // Ctrl+Z e Ctrl+Y na 3D seguem o caminho antigo (`ao_digitar`).
        assert_eq!(
            rotear(Foco::Vista3d, "z", true, false, false, VAZIO, TELA_LIVRE),
            Destino::Vista3d
        );
        assert_eq!(
            rotear(
                Foco::Vista3d,
                &k(Key::F8),
                false,
                false,
                false,
                VAZIO,
                TELA_LIVRE
            ),
            Destino::Vista3d
        );
    }

    #[test]
    fn o_foco_da_area_segue_a_aba_e_o_ultimo_clique() {
        assert_eq!(foco_da_area(true, false, false), Foco::Planta);
        assert_eq!(foco_da_area(false, false, true), Foco::Vista3d);
        assert_eq!(foco_da_area(true, true, true), Foco::Planta);
        assert_eq!(foco_da_area(true, true, false), Foco::Vista3d);
        assert_eq!(foco_da_area(false, true, true), Foco::Planta);
    }

    #[test]
    fn na_prancha_o_teclado_e_o_da_planta_com_a_mesma_linha_de_comando() {
        // O foco da aba Prancha (grande só) é dela; dividida, a Prancha nem aparece.
        assert_eq!(foco_da_aba(Aba::Prancha, false, false), Foco::Prancha);
        assert_eq!(foco_da_aba(Aba::Planta, false, false), Foco::Planta);
        assert_eq!(foco_da_aba(Aba::Vista3d, false, true), Foco::Vista3d);
        assert_eq!(foco_da_aba(Aba::Planta, true, false), Foco::Vista3d);
        // Todas as teclas da planta vão aos mesmos destinos, no papel e dentro da vista.
        let teclas: [(&str, bool, bool, EstadoDoCampo); 12] = [
            ("\u{1b}", false, false, VAZIO),
            ("\n", false, false, VAZIO),
            ("\n", false, false, COM_TEXTO),
            (" ", false, false, VAZIO),
            (" ", false, false, EM_TEXTO),
            ("\u{7f}", false, false, VAZIO),
            ("\u{7f}", false, false, COM_TEXTO),
            ("z", true, false, VAZIO),
            ("z", true, true, VAZIO),
            ("a", true, false, VAZIO),
            ("l", false, false, VAZIO),
            ("n", true, false, VAZIO),
        ];
        for (t, ctrl, shift, campo) in teclas {
            assert_eq!(
                rotear(Foco::Prancha, t, ctrl, shift, false, campo, TELA_LIVRE),
                rotear(Foco::Planta, t, ctrl, shift, false, campo, TELA_LIVRE),
                "{t:?}"
            );
        }
        // Esc e Delete (com a linha vazia) chegam ao estado da prancha como teclas de comando.
        assert_eq!(
            rotear(
                Foco::Prancha,
                "\u{1b}",
                false,
                false,
                false,
                VAZIO,
                TELA_LIVRE
            ),
            Destino::Planta(T::Esc)
        );
        assert_eq!(
            rotear(
                Foco::Prancha,
                &k(Key::Delete),
                false,
                false,
                false,
                VAZIO,
                TELA_LIVRE
            ),
            Destino::Planta(T::Delete)
        );
        // Digitar um comando: a letra vai para o campo, e Enter com texto envia a linha.
        assert_eq!(
            rotear(Foco::Prancha, "l", false, false, false, VAZIO, TELA_LIVRE),
            Destino::CampoDeTexto
        );
        assert_eq!(
            rotear(
                Foco::Prancha,
                "\n",
                false,
                false,
                false,
                COM_TEXTO,
                TELA_LIVRE
            ),
            Destino::EnviarLinha
        );
    }

    /// B2: com a fita, o Delete nunca pede um objeto: a vista apaga o dígito (`ao_digitar`). Sem a fita, pede o objeto.
    #[test]
    fn delete_com_a_fita_nunca_pede_o_objeto_e_sem_fita_pede() {
        let delete = k(Key::Delete);
        assert_eq!(
            rotear(Foco::Vista3d, &delete, false, false, false, VAZIO, COM_FITA),
            Destino::Vista3d,
            "a fita apaga o dígito"
        );
        assert_eq!(
            rotear(
                Foco::Vista3d,
                &delete,
                false,
                false,
                false,
                COM_TEXTO,
                COM_FITA
            ),
            Destino::Vista3d
        );
        assert_eq!(
            rotear(
                Foco::Vista3d,
                &delete,
                false,
                false,
                false,
                VAZIO,
                TELA_LIVRE
            ),
            Destino::ApagarNaVista
        );
    }

    /// B2: com um diálogo aberto, nenhuma tecla passa, em nenhum foco nem com nenhum campo: nem o Delete, nem o
    /// Esc, nem Ctrl+S, nem texto. O diálogo é quem responde ao teclado e ao mouse.
    #[test]
    fn com_dialogo_aberto_nenhuma_tecla_passa_em_nenhum_foco() {
        let teclas = [
            k(Key::Delete),
            k(Key::Escape),
            k(Key::Return),
            " ".to_string(),
            "l".to_string(),
            "\u{1a}".to_string(),
        ];
        for foco in [Foco::Vista3d, Foco::Planta, Foco::Prancha] {
            for campo in [VAZIO, COM_TEXTO, EM_TEXTO] {
                for t in &teclas {
                    assert_eq!(
                        rotear(foco, t, false, false, false, campo, COM_DIALOGO),
                        Destino::Ignorada,
                        "foco {foco:?}, tecla {t:?}, campo {campo:?}"
                    );
                }
                assert_eq!(
                    rotear(foco, "s", true, false, false, campo, COM_DIALOGO),
                    Destino::Ignorada,
                    "Ctrl+S com diálogo: o arquivo não recebe"
                );
            }
        }
    }

    /// B2: sem diálogo, o Delete do campo de texto da planta edita o texto (nunca vai para a planta com texto), e
    /// com a linha vazia segue para a planta, como antes.
    #[test]
    fn delete_no_campo_de_texto_edita_o_texto_e_com_linha_vazia_vai_a_planta() {
        let delete = k(Key::Delete);
        assert_eq!(
            rotear(
                Foco::Planta,
                &delete,
                false,
                false,
                false,
                COM_TEXTO,
                TELA_LIVRE
            ),
            Destino::CampoDeTexto
        );
        assert_eq!(
            rotear(
                Foco::Planta,
                &delete,
                false,
                false,
                false,
                VAZIO,
                TELA_LIVRE
            ),
            Destino::Planta(T::Delete)
        );
    }
}
