//! Trata a janela principal na primeira vez em que ela deixa de estar maximizada.
//!
//! A janela nasce maximizada (`main.rs`), exceto no Windows (ver abaixo). Quando a pessoa a restaura,
//! ela aparece no canto. Aqui essa primeira vez é tratada uma única vez, e depois disso nunca mais a
//! janela é reposicionada ou redimensionada: vale onde a pessoa a puser.
//!
//! - Se o tamanho restaurado for o tamanho normal com que a janela foi criada (1440×900 lógicos),
//!   ela encolhe, se não couber no monitor (sem passar do mínimo 1280×620 lógicos), e é centralizada.
//! - Se for outro tamanho (um encaixe do Windows, como Win+← ou uma zona do Win11), não é movida
//!   nem redimensionada: só fica marcada como tratada.
//!
//! Não se reposiciona uma janela maximizada: no Windows, `set_outer_position` tira a maximização
//! (winit 0.30). Em Wayland a posição é ignorada pelo protocolo, sem erro.
//!
//! No Windows a ordem é outra: a janela é mostrada restaurada, centralizada e só então maximizada.
//! Maximizar antes de mostrar não serve: no primeiro `show` o Slint chama `resize_window` com o
//! tamanho preferido (1440×900 lógicos). A janela continua maximizada para o Windows, mas com esse
//! tamanho errado. Por isso, lá, `filtro` espera a janela aparecer (`deve_maximizar`) e só então
//! centraliza e maximiza. Nos outros sistemas continua como antes.
//!
//! As decisões e as contas são funções puras (`deve_agir`, `planejar`, `tamanho_que_cabe`,
//! `posicao_centralizada`), testadas abaixo. Só `filtro` toca na janela.
//!
//! O filtro não é registrado aqui: a janela aceita um único filtro de eventos, então quem o liga é
//! `filtro_da_janela::ligar`, que o chama junto com o dos atalhos do arquivo.

use slint::winit_030::{WinitWindowAccessor, winit};
use winit::dpi::{PhysicalPosition, PhysicalSize};

/// Tamanho normal da janela em lógicos: o `preferred` de `Janela` (principal.slint).
const TAMANHO_NORMAL: (f64, f64) = (1440.0, 900.0);
/// Mínimo da janela em lógicos: o `min-width` e o `min-height` de `Janela` (principal.slint).
const TAMANHO_MINIMO: (f64, f64) = (1280.0, 620.0);
/// Diferença máxima, em pixels físicos, para um tamanho restaurado ser tomado como o normal.
const TOLERANCIA_FISICA: u32 = 8;

/// Origem e tamanho de um monitor, em pixels físicos.
pub type Monitor = ((i32, i32), (u32, u32));

/// O que fazer na primeira vez em que a janela fica restaurada.
#[derive(Debug, PartialEq)]
pub enum Ajuste {
    /// Tamanho diferente do normal (ex.: encaixe do Windows): não mexe.
    Nenhum,
    /// Tamanho normal: a janela passa a ter o tamanho interno `interno` (igual ao atual se não
    /// precisou encolher) e a posição externa `posicao`.
    Centralizar {
        interno: (u32, u32),
        posicao: (i32, i32),
    },
}

/// Tamanho de `logico` (lógicos) em pixels físicos na escala `escala`.
fn fisico(logico: (f64, f64), escala: f64) -> (u32, u32) {
    (
        (logico.0 * escala).round() as u32,
        (logico.1 * escala).round() as u32,
    )
}

/// Se o evento deve ser tratado: só na primeira vez em que a janela fica restaurada, com tamanho.
pub fn deve_agir(ja_agiu: bool, maximizada: bool, minimizada: bool, interno: (u32, u32)) -> bool {
    !ja_agiu && !maximizada && !minimizada && interno.0 > 0 && interno.1 > 0
}

/// Se a janela deve ser centralizada e maximizada agora (só no Windows, na primeira vez em que ela
/// está visível, não minimizada e com tamanho). `no_windows`: se o programa roda no Windows.
pub fn deve_maximizar(
    no_windows: bool,
    ja_abriu: bool,
    visivel: Option<bool>,
    minimizada: bool,
    interno: (u32, u32),
) -> bool {
    no_windows
        && !ja_abriu
        && visivel == Some(true)
        && !minimizada
        && interno.0 > 0
        && interno.1 > 0
}

/// Se o tamanho interno é o tamanho normal (com que a janela foi criada), a menos da tolerância.
pub fn e_tamanho_normal(interno: (u32, u32), escala: f64) -> bool {
    let (w, h) = fisico(TAMANHO_NORMAL, escala);
    interno.0.abs_diff(w) <= TOLERANCIA_FISICA && interno.1.abs_diff(h) <= TOLERANCIA_FISICA
}

/// Tamanho interno que cabe no monitor. A janela encolhe até 90% do monitor, descontada a moldura
/// (a diferença entre o tamanho externo e o interno), e nunca fica abaixo do mínimo. Só encolhe:
/// um tamanho já menor que a área fica como está.
pub fn tamanho_que_cabe(
    interno: (u32, u32),
    moldura: (u32, u32),
    tamanho_monitor: (u32, u32),
    escala: f64,
) -> (u32, u32) {
    let (min_w, min_h) = fisico(TAMANHO_MINIMO, escala);
    let max_w = (tamanho_monitor.0 * 9 / 10)
        .saturating_sub(moldura.0)
        .max(min_w);
    let max_h = (tamanho_monitor.1 * 9 / 10)
        .saturating_sub(moldura.1)
        .max(min_h);
    (interno.0.min(max_w), interno.1.min(max_h))
}

/// Posição (em pixels físicos) que centraliza uma janela de `janela` (largura, altura) no monitor
/// `monitor` (posição de origem e tamanho). A folga em cada eixo nunca é negativa: se a janela for
/// maior que o monitor, ela começa no canto dele.
pub fn posicao_centralizada(monitor: Monitor, janela: (u32, u32)) -> (i32, i32) {
    let ((origem_x, origem_y), (monitor_w, monitor_h)) = monitor;
    let folga_x = (i64::from(monitor_w) - i64::from(janela.0)) / 2;
    let folga_y = (i64::from(monitor_h) - i64::from(janela.1)) / 2;
    let x = i64::from(origem_x) + folga_x.max(0);
    let y = i64::from(origem_y) + folga_y.max(0);
    (
        i32::try_from(x).unwrap_or(i32::MAX),
        i32::try_from(y).unwrap_or(i32::MAX),
    )
}

/// A decisão completa para a primeira vez em que a janela fica restaurada. `interno` é o tamanho
/// interno atual, `moldura` é externo − interno, e `monitor` é o monitor atual.
pub fn planejar(interno: (u32, u32), moldura: (u32, u32), monitor: Monitor, escala: f64) -> Ajuste {
    if !e_tamanho_normal(interno, escala) {
        return Ajuste::Nenhum;
    }
    let novo = tamanho_que_cabe(interno, moldura, monitor.1, escala);
    let externo = (novo.0 + moldura.0, novo.1 + moldura.1);
    Ajuste::Centralizar {
        interno: novo,
        posicao: posicao_centralizada(monitor, externo),
    }
}

/// Centraliza a janela no monitor atual, na posição que `planejar` decide (encolhendo o tamanho se
/// não couber). Não mexe na maximização: quem chama decide. Devolve `true` se centralizou, e `false`
/// se não havia monitor atual ou se `planejar` disse que não era o tamanho normal (`Ajuste::Nenhum`).
fn centralizar(w: &winit::window::Window, escala: f64) -> bool {
    let interno = w.inner_size();
    let interno = (interno.width, interno.height);
    let externo = w.outer_size();
    let moldura = (
        externo.width.saturating_sub(interno.0),
        externo.height.saturating_sub(interno.1),
    );
    let Some(monitor) = w.current_monitor() else {
        return false;
    };
    let monitor: Monitor = (
        (monitor.position().x, monitor.position().y),
        (monitor.size().width, monitor.size().height),
    );
    match planejar(interno, moldura, monitor, escala) {
        Ajuste::Nenhum => false,
        Ajuste::Centralizar {
            interno: novo,
            posicao,
        } => {
            if novo != interno {
                // Some(_) quando o tamanho já foi aplicado; None quando chega depois, como evento.
                // A posição usa o tamanho pedido de qualquer forma.
                let _ = w.request_inner_size(PhysicalSize::new(novo.0, novo.1));
            }
            w.set_outer_position(PhysicalPosition::new(posicao.0, posicao.1));
            true
        }
    }
}

/// O tratamento da primeira vez restaurada, como filtro de eventos da janela principal. Olha os
/// eventos de redimensionamento (ver a documentação do módulo). Os eventos seguintes são ignorados
/// sem efeito. Quem o registra é `filtro_da_janela::ligar`, uma vez, logo depois de criar a janela.
///
/// No Windows, antes da primeira vez, olha qualquer evento: quando `deve_maximizar` diz que a janela
/// já apareceu, centraliza e só então maximiza (o tamanho restaurado já fica centralizado e cabendo).
pub fn filtro() -> impl FnMut(&slint::Window, &winit::event::WindowEvent) {
    let mut ja_agiu = false;
    let mut ja_abriu = !cfg!(target_os = "windows");
    move |janela, evento| {
        let escala = f64::from(janela.scale_factor());
        if !ja_abriu {
            janela.with_winit_window(|w| {
                let interno = w.inner_size();
                let minimizada = w.is_minimized() == Some(true);
                if !deve_maximizar(
                    cfg!(target_os = "windows"),
                    ja_abriu,
                    w.is_visible(),
                    minimizada,
                    (interno.width, interno.height),
                ) {
                    return;
                }
                // Marca antes de mexer, como no caminho de redimensionar abaixo. `ja_agiu` vem do
                // resultado: se não centralizou, o tratamento de `Resized` abaixo segue valendo.
                ja_abriu = true;
                ja_agiu = centralizar(w, escala);
                w.set_maximized(true);
            });
            return;
        }
        if ja_agiu || !matches!(evento, winit::event::WindowEvent::Resized(_)) {
            return;
        }
        janela.with_winit_window(|w| {
            let interno = w.inner_size();
            let interno = (interno.width, interno.height);
            let minimizada = w.is_minimized() == Some(true);
            if !deve_agir(ja_agiu, w.is_maximized(), minimizada, interno) {
                return;
            }
            // Marca antes de mexer: o tratamento acontece uma única vez, mesmo que o redimensionar
            // dispare novos eventos, e um tamanho de encaixe também conta como tratado.
            ja_agiu = true;
            centralizar(w, escala);
        });
    }
}

#[cfg(test)]
mod testes {
    use super::{
        Ajuste, deve_agir, deve_maximizar, e_tamanho_normal, planejar, posicao_centralizada,
        tamanho_que_cabe,
    };

    /// Moldura típica do Windows (borda invisível e barra de título), em pixels físicos a 150%.
    const MOLDURA: (u32, u32) = (16, 39);

    #[test]
    fn centraliza_no_monitor_de_origem_zero() {
        // 1920×1080 com janela de 1280×800: folga de 320 e 140.
        assert_eq!(
            posicao_centralizada(((0, 0), (1920, 1080)), (1280, 800)),
            (320, 140)
        );
    }

    #[test]
    fn janela_maior_que_o_monitor_comeca_no_canto() {
        // Janela 1280×800 num monitor de 1024×768: nenhum eixo tem folga, nem negativa.
        assert_eq!(
            posicao_centralizada(((0, 0), (1024, 768)), (1280, 800)),
            (0, 0)
        );
        // Só um eixo estoura: o outro continua centralizado.
        assert_eq!(
            posicao_centralizada(((0, 0), (1024, 1080)), (1280, 800)),
            (0, 140)
        );
    }

    #[test]
    fn monitor_com_origem_deslocada_segundo_monitor() {
        // Segundo monitor em x=1920: a folga soma-se à origem dele.
        assert_eq!(
            posicao_centralizada(((1920, 0), (1920, 1080)), (1440, 900)),
            (1920 + 240, 90)
        );
    }

    #[test]
    fn monitor_a_esquerda_com_origem_negativa() {
        // Monitor à esquerda do principal: origem em x=-1920.
        assert_eq!(
            posicao_centralizada(((-1920, 0), (1920, 1080)), (1000, 500)),
            (-1920 + 460, 290)
        );
    }

    #[test]
    fn monitor_acima_do_principal_com_origem_negativa_em_y() {
        // Monitor acima do principal: origem em y=-1080. A folga soma-se a essa origem.
        assert_eq!(
            posicao_centralizada(((0, -1080), (1920, 1080)), (1440, 900)),
            (240, -1080 + 90)
        );
    }

    #[test]
    fn tamanho_impar_arredonda_para_baixo() {
        // (1921 - 1280) / 2 = 320; (1081 - 801) / 2 = 140.
        assert_eq!(
            posicao_centralizada(((0, 0), (1921, 1081)), (1280, 801)),
            (320, 140)
        );
    }

    #[test]
    fn so_trata_a_primeira_vez_restaurada_com_tamanho() {
        // Já tratada: nunca mais age.
        assert!(!deve_agir(true, false, false, (1440, 900)));
        // Maximizada ou minimizada: ainda não é a vez.
        assert!(!deve_agir(false, true, false, (1440, 900)));
        assert!(!deve_agir(false, false, true, (1440, 900)));
        // Tamanho zero (minimizada no Windows): ainda não é a vez.
        assert!(!deve_agir(false, false, false, (0, 0)));
        assert!(!deve_agir(false, false, false, (0, 900)));
        // Primeira vez restaurada com tamanho: age.
        assert!(deve_agir(false, false, false, (1440, 900)));
    }

    #[test]
    fn deve_maximizar_no_windows_visivel_restaurada_com_tamanho() {
        // Windows, visível, não minimizada, com tamanho e ainda não tratada: maximiza.
        assert!(deve_maximizar(true, false, Some(true), false, (1440, 900)));
    }

    #[test]
    fn deve_maximizar_nunca_fora_do_windows() {
        // Fora do Windows a janela já nasce maximizada (main.rs): este tratamento não entra.
        assert!(!deve_maximizar(
            false,
            false,
            Some(true),
            false,
            (1440, 900)
        ));
    }

    #[test]
    fn deve_maximizar_so_uma_vez() {
        assert!(!deve_maximizar(true, true, Some(true), false, (1440, 900)));
    }

    #[test]
    fn deve_maximizar_espera_a_janela_aparecer() {
        // Ainda não mostrada (Some(false)) ou sem informação (None): não é a vez.
        assert!(!deve_maximizar(
            true,
            false,
            Some(false),
            false,
            (1440, 900)
        ));
        assert!(!deve_maximizar(true, false, None, false, (1440, 900)));
    }

    #[test]
    fn deve_maximizar_nao_com_minimizada_nem_tamanho_zero() {
        assert!(!deve_maximizar(true, false, Some(true), true, (1440, 900)));
        assert!(!deve_maximizar(true, false, Some(true), false, (0, 900)));
        assert!(!deve_maximizar(true, false, Some(true), false, (1440, 0)));
    }

    #[test]
    fn tamanho_normal_com_tolerancia_de_alguns_pixels() {
        // Normal a 150%: 2160×1350 físicos.
        assert!(e_tamanho_normal((2160, 1350), 1.5));
        assert!(e_tamanho_normal((2164, 1346), 1.5));
        // Fora da tolerância.
        assert!(!e_tamanho_normal((2180, 1350), 1.5));
        // Sem escala, 1440×900 é o normal; 1440×900 físicos a 150% não é.
        assert!(e_tamanho_normal((1440, 900), 1.0));
        assert!(!e_tamanho_normal((1440, 900), 1.5));
    }

    #[test]
    fn tamanho_que_cabe_encolhe_o_normal_no_1080p_a_150() {
        // 2160×1350 num monitor 1920×1080: encolhe até 90% do monitor, descontada a moldura, mas o
        // mínimo 1280×620 lógicos (1920×930 a 150%) prevalece na largura.
        assert_eq!(
            tamanho_que_cabe((2160, 1350), MOLDURA, (1920, 1080), 1.5),
            (1920, 933)
        );
    }

    #[test]
    fn tamanho_que_cabe_nao_cresce_nem_mexe_num_tamanho_que_ja_cabe() {
        // 1440×900 a 100% num monitor 1920×1080 cabe: fica como está.
        assert_eq!(
            tamanho_que_cabe((1440, 900), MOLDURA, (1920, 1080), 1.0),
            (1440, 900)
        );
    }

    #[test]
    fn tamanho_que_cabe_nao_passa_do_minimo_em_monitor_pequeno() {
        // Monitor 1024×640 a 100%: a área (921 − 16 e 576 − 39 = 537) fica abaixo do mínimo
        // 1280×620, que vence nos dois eixos.
        assert_eq!(
            tamanho_que_cabe((1440, 900), MOLDURA, (1024, 640), 1.0),
            (1280, 620)
        );
        // Monitor 1024×768 a 100%: a largura vai para o mínimo, a altura cabe na área (652).
        assert_eq!(
            tamanho_que_cabe((1440, 900), MOLDURA, (1024, 768), 1.0),
            (1280, 652)
        );
    }

    #[test]
    fn planejar_normal_no_1080p_a_150_encolhe_e_centraliza() {
        let monitor = ((0, 0), (1920, 1080));
        // Janela 2160×1350 interna com moldura de 16×39: externa de 2176×1389.
        assert_eq!(
            planejar((2160, 1350), MOLDURA, monitor, 1.5),
            Ajuste::Centralizar {
                interno: (1920, 933),
                // Externa 1936×972: folga horizontal negativa vira 0; vertical (1080-972)/2 = 54.
                posicao: (0, 54),
            }
        );
    }

    #[test]
    fn planejar_normal_com_monitor_acima_do_principal() {
        // Mesmo caso com o monitor deslocado para cima (origem y=-1080).
        assert_eq!(
            planejar((2160, 1350), MOLDURA, ((0, -1080), (1920, 1080)), 1.5),
            Ajuste::Centralizar {
                interno: (1920, 933),
                posicao: (0, -1080 + 54),
            }
        );
    }

    #[test]
    fn planejar_normal_que_cabe_so_centraliza() {
        // 1440×900 a 100% num 1080p: não encolhe, só centraliza a janela externa 1456×939.
        assert_eq!(
            planejar((1440, 900), MOLDURA, ((0, 0), (1920, 1080)), 1.0),
            Ajuste::Centralizar {
                interno: (1440, 900),
                posicao: (232, 70),
            }
        );
    }

    #[test]
    fn planejar_monitor_menor_que_o_minimo_fica_no_canto() {
        // Monitor 1024×768 a 100%: a largura vai para o mínimo (1280) e a altura cabe na área
        // (652). A externa 1296×691 é mais larga que o monitor, então começa em x=0.
        assert_eq!(
            planejar((1440, 900), MOLDURA, ((0, 0), (1024, 768)), 1.0),
            Ajuste::Centralizar {
                interno: (1280, 652),
                posicao: (0, 38),
            }
        );
    }

    #[test]
    fn planejar_snap_de_meia_tela_nao_mexe() {
        // Meia tela num 1080p a 150%: 960×1080 físicos, não é o normal. Nada a fazer.
        assert_eq!(
            planejar((960, 1080), MOLDURA, ((0, 0), (1920, 1080)), 1.5),
            Ajuste::Nenhum
        );
        // Meia tela num 1440p a 100%: 1280×1440, também não é o normal.
        assert_eq!(
            planejar((1280, 1408), MOLDURA, ((0, 0), (2560, 1440)), 1.0),
            Ajuste::Nenhum
        );
    }
}
