//! Os botões da aba Planta (etapa 5D-2): liga os botões **que já existem no desenho da janela** (a
//! paleta da esquerda) e os botões novos da faixa "PLANTA 2D" às [`Ferramenta2D`] do `editor`, e
//! diz quais estão habilitados e acesos conforme a seleção e o comando em andamento.
//!
//! Todo botão passa pelo **mesmo caminho** da linha de comando ([`Planta::acionar`]): ele escreve o
//! apelido do comando como se a pessoa o tivesse digitado.
//!
//! # Mapa dos botões desenhados
//!
//! | Índice | Id da janela | Na planta |
//! |---|---|---|
//! | 0 | `selecionar` | cancela o comando (Esc): volta a selecionar |
//! | 1 | `borracha` | `ERASE` |
//! | 2 | `parede` | `PAR` |
//! | 3 | `abertura` | `ABR` |
//! | 4 a 7 | `linha`, `arco`, `retangulo`, `circulo` | `L`, `A`, `REC`, `C` |
//! | 8 a 11 | `mover`, `girar`, `escala`, `deslocar` | `M`, `RO`, `SC`, `O` |
//! | 12 | `cota` | `DLI` (cota linear) |
//! | 13 | `texto` | `T` |
//!
//! `empurrar`, `pintar`, `seguir`, `fita`, `movel` e `chapa` são ferramentas do 3D: ficam
//! apagadas na planta. As demais [`Ferramenta2D`] (24, com a `Ligar`) saem na faixa `PLANTA 2D`
//! ([`extras`]). `Desfazer`, `Refazer` e `Selecionar tudo` são da barra e do menu Editar, e `Pan`
//! e `Zoom` do botão do meio, da roda e de "Enquadrar tudo".

use editor::planta::{Ferramenta2D, Planta};

/// Os ids dos botões desenhados na paleta, na ordem do mapa (o Slint os indexa por este número).
pub const IDS_DESENHADOS: [&str; 14] = [
    "selecionar",
    "borracha",
    "parede",
    "abertura",
    "linha",
    "arco",
    "retangulo",
    "circulo",
    "mover",
    "girar",
    "escala",
    "deslocar",
    "cota",
    "texto",
];

/// O que um botão desenhado faz na planta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alvo {
    /// Cancela o comando (Esc).
    Selecionar,
    Ferramenta(Ferramenta2D),
}

/// O alvo do botão desenhado de índice `i` (`None` fora do mapa).
pub fn alvo_do_indice(i: usize) -> Option<Alvo> {
    use Ferramenta2D as F;
    Some(match i {
        0 => Alvo::Selecionar,
        1 => Alvo::Ferramenta(F::Apagar),
        2 => Alvo::Ferramenta(F::Parede),
        3 => Alvo::Ferramenta(F::Abertura),
        4 => Alvo::Ferramenta(F::Linha),
        5 => Alvo::Ferramenta(F::Arco),
        6 => Alvo::Ferramenta(F::Retangulo),
        7 => Alvo::Ferramenta(F::Circulo),
        8 => Alvo::Ferramenta(F::Mover),
        9 => Alvo::Ferramenta(F::Girar),
        10 => Alvo::Ferramenta(F::Escalar),
        11 => Alvo::Ferramenta(F::Deslocar),
        12 => Alvo::Ferramenta(F::CotaLinear),
        13 => Alvo::Ferramenta(F::Texto),
        _ => return None,
    })
}

/// O alvo do botão desenhado pelo id da janela (`None` para as ferramentas só do 3D).
#[cfg(test)]
pub fn alvo_do_id(id: &str) -> Option<Alvo> {
    IDS_DESENHADOS
        .iter()
        .position(|i| *i == id)
        .and_then(alvo_do_indice)
}

/// As ferramentas da faixa `PLANTA 2D`: as que a paleta desenhada não tem e que não são da barra
/// de cima, do menu Editar nem do mouse.
pub fn extras() -> Vec<Ferramenta2D> {
    use Ferramenta2D as F;
    let desenhadas: Vec<Ferramenta2D> = (0..IDS_DESENHADOS.len())
        .filter_map(alvo_do_indice)
        .filter_map(|a| match a {
            Alvo::Ferramenta(f) => Some(f),
            Alvo::Selecionar => None,
        })
        .collect();
    Ferramenta2D::TODAS
        .iter()
        .copied()
        .filter(|f| {
            !desenhadas.contains(f)
                && !matches!(
                    f,
                    F::Desfazer | F::Refazer | F::SelecionarTudo | F::Pan | F::Zoom
                )
        })
        .collect()
}

/// Como um botão aparece agora.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EstadoDoBotao {
    pub habilitado: bool,
    /// É o comando em andamento.
    pub ativo: bool,
}

/// O estado de uma ferramenta: habilitada conforme a seleção e o modo somente leitura; acesa se é
/// o comando em andamento.
pub fn estado_da_ferramenta(planta: &Planta, f: Ferramenta2D, so_leitura: bool) -> EstadoDoBotao {
    EstadoDoBotao {
        habilitado: planta.habilitada(f, so_leitura),
        ativo: planta.comando_ativo() == Some(f.verbo()),
    }
}

/// O estado dos botões desenhados (na ordem de [`IDS_DESENHADOS`]; os que são só do 3D, apagados,
/// completam a lista até o fim).
pub fn estado_dos_desenhados(planta: &Planta, so_leitura: bool) -> Vec<EstadoDoBotao> {
    (0..IDS_DESENHADOS.len())
        .map(|i| match alvo_do_indice(i) {
            Some(Alvo::Selecionar) => EstadoDoBotao {
                habilitado: true,
                ativo: planta.comando_ativo().is_none(),
            },
            Some(Alvo::Ferramenta(f)) => estado_da_ferramenta(planta, f, so_leitura),
            None => EstadoDoBotao::default(),
        })
        .collect()
}

/// O estado dos botões extras, na ordem de [`extras`].
pub fn estado_dos_extras(planta: &Planta, so_leitura: bool) -> Vec<EstadoDoBotao> {
    extras()
        .into_iter()
        .map(|f| estado_da_ferramenta(planta, f, so_leitura))
        .collect()
}

/// Os modos da barra de baixo, na ordem em que a janela os indexa.
pub const MODOS: [(editor::planta::ModoAlternavel, &str, &str); 6] = [
    (
        editor::planta::ModoAlternavel::Ortogonal,
        "ORTO",
        "Ortogonal (F8)",
    ),
    (
        editor::planta::ModoAlternavel::Polar,
        "POLAR",
        "Rastreamento polar (F10)",
    ),
    (
        editor::planta::ModoAlternavel::Captura,
        "CAPTURA",
        "Captura de pontos (F3)",
    ),
    (editor::planta::ModoAlternavel::Grade, "GRADE", "Grade (F7)"),
    (
        editor::planta::ModoAlternavel::Salto,
        "SALTO",
        "Salto em passos (F9)",
    ),
    (
        editor::planta::ModoAlternavel::EntradaDinamica,
        "DIN",
        "Entrada dinâmica (F12)",
    ),
];

/// Os seis modos ligados ou desligados, na ordem de [`MODOS`].
pub fn estado_dos_modos(planta: &Planta) -> [bool; 6] {
    let mut r = [false; 6];
    for (i, (m, _, _)) in MODOS.iter().enumerate() {
        r[i] = planta.modo_ligado(*m);
    }
    r
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::Sessao;
    use editor::exemplo::projeto_de_exemplo_com_obra;

    #[test]
    fn o_mapa_cobre_as_42_ferramentas_sem_repetir() {
        let mut vistas: Vec<Ferramenta2D> = (0..IDS_DESENHADOS.len())
            .filter_map(alvo_do_indice)
            .filter_map(|a| match a {
                Alvo::Ferramenta(f) => Some(f),
                Alvo::Selecionar => None,
            })
            .collect();
        assert_eq!(vistas.len(), 13);
        vistas.extend(extras());
        let mut unicas = vistas.clone();
        unicas.sort_by_key(|f| format!("{f:?}"));
        unicas.dedup();
        assert_eq!(
            unicas.len(),
            vistas.len(),
            "nenhum botão aparece duas vezes"
        );
        // Mais as cinco da barra, do menu e do mouse: as 42 do `editor`.
        assert_eq!(vistas.len() + 5, Ferramenta2D::TODAS.len());
        assert_eq!(extras().len(), 24);
        assert!(!extras().contains(&Ferramenta2D::Desfazer));
        assert!(extras().contains(&Ferramenta2D::Aparar));
    }

    #[test]
    fn os_ids_da_janela_apontam_para_os_comandos_esperados() {
        use editor::planta::Verbo;
        let apelido = |id: &str| match alvo_do_id(id) {
            Some(Alvo::Ferramenta(f)) => f.verbo().apelido().to_owned(),
            Some(Alvo::Selecionar) => "ESC".to_owned(),
            None => "-".to_owned(),
        };
        assert_eq!(apelido("selecionar"), "ESC");
        assert_eq!(apelido("linha"), "L");
        assert_eq!(apelido("circulo"), "C");
        assert_eq!(apelido("retangulo"), "REC");
        assert_eq!(apelido("mover"), "M");
        assert_eq!(apelido("borracha"), "E");
        assert_eq!(apelido("parede"), "PAR");
        assert_eq!(apelido("abertura"), "ABR");
        // Só do 3D: sem alvo.
        for id in [
            "empurrar", "pintar", "seguir", "fita", "movel", "chapa", "orbitar",
        ] {
            assert_eq!(alvo_do_id(id), None, "{id}");
        }
        let _ = Verbo::Parede;
    }

    #[test]
    fn habilitado_e_aceso_seguem_a_selecao_e_o_comando() {
        let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        let desenhados = |s: &Sessao| estado_dos_desenhados(s.planta(), false);
        // Sem seleção: mover, girar, escala e apagar apagados; linha e parede acesas para uso.
        let d = desenhados(&s);
        assert!(d[0].habilitado && d[0].ativo, "selecionar: sem comando");
        assert!(!d[1].habilitado, "apagar precisa de seleção");
        assert!(!d[8].habilitado, "mover precisa de seleção");
        assert!(d[4].habilitado && !d[4].ativo, "linha");
        assert!(d[2].habilitado, "parede");
        // Um comando em andamento acende o botão dele e solta o `selecionar`.
        s.planta_com(|p, m| p.linha_enter(m, "L"));
        let d = desenhados(&s);
        assert!(d[4].ativo && !d[0].ativo);
        // Enquanto há comando, os de seleção ficam acesos (o botão cancela e começa o dele).
        assert!(d[8].habilitado);
        // Só leitura: o que modifica o desenho apaga.
        let d = estado_dos_desenhados(s.planta(), true);
        assert!(!d[4].habilitado && !d[2].habilitado);
        // Com seleção, mover liga.
        s.planta_com(|p, m| p.tecla(m, editor::planta::TeclaDeComando::Esc));
        s.planta_com(|p, m| {
            p.linha_enter(m, "REC");
            p.linha_enter(m, "0,0");
            p.linha_enter(m, "500,300");
            p.linha_enter(m, "SELECT ALL");
        });
        assert!(s.planta().tem_selecao());
        let d = desenhados(&s);
        assert!(d[8].habilitado && d[1].habilitado);
        let e = estado_dos_extras(s.planta(), false);
        assert_eq!(e.len(), extras().len());
        let i = extras()
            .iter()
            .position(|f| *f == Ferramenta2D::Unir)
            .unwrap();
        assert!(e[i].habilitado);
    }

    #[test]
    fn os_modos_seguem_a_planta() {
        let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        let antes = estado_dos_modos(s.planta());
        s.planta_com(|p, m| p.tecla(m, editor::planta::TeclaDeComando::F8));
        let depois = estado_dos_modos(s.planta());
        assert_ne!(antes[0], depois[0], "ORTO alterna");
        s.planta_com(|p, m| p.tecla(m, editor::planta::TeclaDeComando::F12));
        assert_ne!(antes[5], estado_dos_modos(s.planta())[5], "DIN alterna");
        assert_eq!(MODOS.len(), 6);
    }
}
