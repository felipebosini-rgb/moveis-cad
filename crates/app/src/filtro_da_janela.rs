//! Os atalhos do menu Arquivo (Ctrl+N, Ctrl+O, Ctrl+S e Ctrl+Shift+S) são apanhados na janela, antes
//! de chegarem à tela.
//!
//! O Slint entrega a tecla só a quem tem o foco. Com o foco num campo de medida do painel, ou na
//! janela de exportação depois de uma lista de perfis, Ctrl+S não chegava à vista nem à planta e
//! não gravava nada. Por isso o atalho é lido no evento da própria janela (winit), que chega antes
//! de qualquer campo. Se a tecla for um atalho que vale agora, ela é consumida aqui; senão segue
//! para a tela como antes.
//!
//! Não vale com um diálogo aberto, com a importação, o IFC ou a faxina em conta: nesses casos a
//! tecla segue para a tela, que decide como sempre. Ctrl+W continua sendo "ciclo de seleção" na
//! planta, por isso não passa por aqui. No macOS o comando é Super, e nada muda para ele.
//!
//! A decisão da tecla é a função pura [`atalho_da_janela`], testada abaixo. [`ligar`] registra o
//! filtro.

use crate::arquivo_ui;
use crate::centralizacao_janela;
use crate::teclado::{AtalhoDeArquivo, EventoDoCtrl, atalho_de_arquivo};
use crate::{algum_dialogo_aberto, executar_atalho_de_arquivo, na_prancha, passo_da_copia};
use slint::ComponentHandle;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use winit::event::{ElementState, WindowEvent};
use winit::keyboard::{Key, ModifiersState};

/// O atalho do arquivo que a tecla pede agora, se algum vale. `Some` só para tecla pressionada,
/// não repetida, com caractere (`Key::Character`), com Ctrl e sem Alt (no Windows, AltGr é
/// Ctrl+Alt e escreve letra) e sem Super. Ctrl+W (`Fechar`) fica de fora: na planta é outro comando.
pub fn atalho_da_janela(
    tecla: &Key,
    estado: ElementState,
    repetida: bool,
    mods: ModifiersState,
) -> Option<AtalhoDeArquivo> {
    if cfg!(target_os = "macos") {
        return None;
    }
    if estado != ElementState::Pressed || repetida {
        return None;
    }
    let Key::Character(texto) = tecla else {
        return None;
    };
    if !mods.control_key() || mods.alt_key() || mods.super_key() {
        return None;
    }
    match atalho_de_arquivo(texto.as_str(), true, mods.shift_key())? {
        AtalhoDeArquivo::Fechar => None,
        atalho => Some(atalho),
    }
}

/// Liga o filtro único da janela principal. Chame uma vez, depois de criar o `ctx`. `centralizar` diz
/// se o tratamento da primeira vez restaurada (`centralizacao_janela::filtro`) também entra.
///
/// Guarda os modificadores do evento `ModifiersChanged` (sempre `Propagate`), roda a centralização
/// só se `centralizar`, e em `KeyboardInput` decide o atalho. Achou um que vale, consome a tecla
/// (`PreventDefault`) e executa; senão a tecla segue para a tela como sempre.
pub fn ligar(ctx: &arquivo_ui::Ctx, centralizar: bool) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ctx = ctx.clone();
    let mut centralizacao = centralizar.then(centralizacao_janela::filtro);
    let mut mods = ModifiersState::empty();
    app.window().on_winit_window_event(move |janela, evento| {
        if let WindowEvent::ModifiersChanged(modificadores) = evento {
            mods = modificadores.state();
        }
        if let Some(filtro) = centralizacao.as_mut() {
            filtro(janela, evento);
        }
        // A tecla que o sistema inventa ao ganhar o foco (`is_synthetic`) não salva.
        let WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } = evento
        else {
            return EventResult::Propagate;
        };
        let Some(atalho) = atalho_da_janela(&event.logical_key, event.state, event.repeat, mods)
        else {
            return EventResult::Propagate;
        };
        if !pode_agir(&ctx) {
            return EventResult::Propagate;
        }
        contar_para_o_ctrl_da_copia(&ctx);
        executar_atalho_de_arquivo(&ctx, atalho);
        EventResult::PreventDefault
    });
}

/// A letra do atalho não chega à tela, mas o Ctrl apertado antes dela chegou. Sem este aviso, a máquina
/// do Ctrl veria "Ctrl apertado e solto sozinho" e ligaria a cópia do Mover depois de um Ctrl+S.
fn contar_para_o_ctrl_da_copia(ctx: &arquivo_ui::Ctx) {
    if let Ok(mut e) = ctx.estado.try_borrow_mut() {
        passo_da_copia(&mut e, EventoDoCtrl::OutraTecla);
    }
}

/// Se o atalho pode agir agora: a janela existe, o estado não está emprestado, nenhum diálogo está
/// aberto (nem o da prancha), e nada de IFC ou faxina em conta. Senão a tecla segue para a tela,
/// como hoje. O empréstimo do `Estado` acaba aqui, antes de qualquer ação.
fn pode_agir(ctx: &arquivo_ui::Ctx) -> bool {
    let Some(app) = ctx.app.upgrade() else {
        return false;
    };
    let Ok(e) = ctx.estado.try_borrow_mut() else {
        return false;
    };
    if e.ifc.ocupado() || e.faxina_projeto.calculando() {
        return false;
    }
    if na_prancha(&e) && e.prancha.tem_dialogo() {
        return false;
    }
    !algum_dialogo_aberto(&app, &e)
}

#[cfg(test)]
mod testes {
    use super::*;
    use winit::keyboard::{NamedKey, SmolStr};

    fn letra(texto: &str) -> Key {
        Key::Character(SmolStr::new(texto))
    }

    const APERTADA: ElementState = ElementState::Pressed;

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn ctrl_s_salva() {
        assert_eq!(
            atalho_da_janela(&letra("s"), APERTADA, false, ModifiersState::CONTROL),
            Some(AtalhoDeArquivo::Salvar)
        );
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn ctrl_s_maiusculo_sem_shift_e_o_que_o_teclado_responde() {
        // Caps Lock: o texto vem "S" sem Shift. A decisão é a de `atalho_de_arquivo`.
        assert_eq!(
            atalho_de_arquivo("S", true, false),
            Some(AtalhoDeArquivo::Salvar)
        );
        assert_eq!(
            atalho_da_janela(&letra("S"), APERTADA, false, ModifiersState::CONTROL),
            Some(AtalhoDeArquivo::Salvar)
        );
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn ctrl_shift_s_salva_como() {
        assert_eq!(
            atalho_da_janela(
                &letra("S"),
                APERTADA,
                false,
                ModifiersState::CONTROL | ModifiersState::SHIFT
            ),
            Some(AtalhoDeArquivo::SalvarComo)
        );
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn ctrl_n_novo_e_ctrl_o_abrir() {
        assert_eq!(
            atalho_da_janela(&letra("n"), APERTADA, false, ModifiersState::CONTROL),
            Some(AtalhoDeArquivo::Novo)
        );
        assert_eq!(
            atalho_da_janela(&letra("o"), APERTADA, false, ModifiersState::CONTROL),
            Some(AtalhoDeArquivo::Abrir)
        );
    }

    #[test]
    fn ctrl_w_continua_sendo_da_planta() {
        assert_eq!(
            atalho_da_janela(&letra("w"), APERTADA, false, ModifiersState::CONTROL),
            None
        );
    }

    #[test]
    fn letra_sem_ctrl_nao_e_atalho() {
        assert_eq!(
            atalho_da_janela(&letra("s"), APERTADA, false, ModifiersState::empty()),
            None
        );
    }

    #[test]
    fn ctrl_alt_nao_e_atalho_por_causa_do_altgr() {
        assert_eq!(
            atalho_da_janela(
                &letra("s"),
                APERTADA,
                false,
                ModifiersState::CONTROL | ModifiersState::ALT
            ),
            None
        );
    }

    #[test]
    fn ctrl_super_nao_e_atalho() {
        assert_eq!(
            atalho_da_janela(
                &letra("s"),
                APERTADA,
                false,
                ModifiersState::CONTROL | ModifiersState::SUPER
            ),
            None
        );
    }

    #[test]
    fn tecla_repetida_nao_e_atalho() {
        assert_eq!(
            atalho_da_janela(&letra("s"), APERTADA, true, ModifiersState::CONTROL),
            None
        );
    }

    #[test]
    fn tecla_solta_nao_e_atalho() {
        assert_eq!(
            atalho_da_janela(
                &letra("s"),
                ElementState::Released,
                false,
                ModifiersState::CONTROL
            ),
            None
        );
    }

    #[test]
    fn ctrl_enter_nao_e_atalho() {
        assert_eq!(
            atalho_da_janela(
                &Key::Named(NamedKey::Enter),
                APERTADA,
                false,
                ModifiersState::CONTROL
            ),
            None
        );
    }

    /// O atalho consumido aqui conta como outra tecla para a máquina do Ctrl da cópia, antes de agir.
    /// Prova de fonte: o filtro só roda numa janela de verdade.
    #[test]
    fn o_atalho_consumido_desarma_o_ctrl_da_copia() {
        let codigo = include_str!("filtro_da_janela.rs");
        let ligar = &codigo[codigo.find("pub fn ligar(").expect("ligar existe")..];
        let ligar = &ligar[..ligar.find("\n}\n").expect("o fim de ligar")];
        let aviso = ligar
            .find("contar_para_o_ctrl_da_copia(&ctx);")
            .expect("ligar avisa a máquina");
        let acao = ligar
            .find("executar_atalho_de_arquivo(&ctx, atalho);")
            .expect("ligar executa");
        assert!(aviso < acao);
        let aviso = &codigo[codigo
            .find("fn contar_para_o_ctrl_da_copia(")
            .expect("a função existe")..];
        assert!(aviso[..aviso.find("\n}\n").expect("o fim")].contains("EventoDoCtrl::OutraTecla"));
    }

    /// Só pode haver um filtro de janela no app: `on_winit_window_event` guarda um filtro por
    /// janela, e um segundo registro apagaria o primeiro sem aviso. O texto procurado é montado em
    /// pedaços para este próprio teste não contar.
    #[test]
    fn existe_um_so_filtro_de_janela_no_app() {
        let alvo = format!("{}{}", "on_winit_window", "_event(");
        let pasta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut achados = 0;
        for entrada in std::fs::read_dir(&pasta).expect("a pasta src existe") {
            let caminho = entrada.expect("entrada da pasta src").path();
            if caminho.extension().is_some_and(|e| e == "rs") {
                let texto = std::fs::read_to_string(&caminho).expect("arquivo .rs legível");
                achados += texto.matches(alvo.as_str()).count();
            }
        }
        assert_eq!(
            achados, 1,
            "deve haver um único registro de filtro de janela"
        );
    }
}
