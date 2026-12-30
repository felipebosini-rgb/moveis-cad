//! A seta de arrastar do corte na vista 3D (PR 4, parte C): o desenho da alça (laranja quando pega, cinza quando não),
//! o cursor que muda sobre ela e a frase de ajuda da aba. A regra de pegar e de mover fica no `editor`
//! (`seta_do_corte.rs`); aqui fica só o que vai para o global `Corte3dUi`.

use editor::{DirecaoDoCorte, Sessao, SetaDoCorte, SituacaoDaSeta};
use slint::ComponentHandle;

use crate::{Corte3dUi, Janela};

/// Meia largura da haste (px lógicos), normal e com realce.
const MEIA_HASTE: f64 = 2.0;
const MEIA_HASTE_REALCE: f64 = 3.0;
/// Comprimento da cabeça (px lógicos), normal e com realce.
const CABECA: f64 = 14.0;
const CABECA_REALCE: f64 = 18.0;
/// Meia largura da cabeça (px lógicos), normal e com realce.
const MEIA_CABECA: f64 = 7.0;
const MEIA_CABECA_REALCE: f64 = 9.0;
/// Abaixo deste comprimento (px lógicos), a seta vira um círculo.
const COMPRIMENTO_DO_CIRCULO: f64 = 12.0;

/// Os comandos SVG da seta de arrastar, em px lógicos: um polígono fechado de 10 vértices, com cabeça nas duas
/// pontas (`menos` no sentido −e, `mais` no sentido +e). Abaixo de 12 px, um círculo de raio 6 no meio. Coordenada
/// não finita devolve texto vazio.
pub fn comandos_da_seta(menos: (f64, f64), mais: (f64, f64), realce: bool) -> String {
    let (dx, dy) = (mais.0 - menos.0, mais.1 - menos.1);
    let comprimento = dx.hypot(dy);
    let todas = [menos.0, menos.1, mais.0, mais.1, comprimento];
    if !todas.iter().all(|v| v.is_finite()) {
        return String::new();
    }
    if comprimento < COMPRIMENTO_DO_CIRCULO {
        let (x, y) = ((menos.0 + mais.0) / 2.0, (menos.1 + mais.1) / 2.0);
        return format!(
            "M {} {} A 6 6 0 1 0 {} {} A 6 6 0 1 0 {} {} Z",
            numero(x - 6.0),
            numero(y),
            numero(x + 6.0),
            numero(y),
            numero(x - 6.0),
            numero(y),
        );
    }
    let (ux, uy) = (dx / comprimento, dy / comprimento);
    let (nx, ny) = (-uy, ux);
    let (cabeca_base, meia_cabeca_base, meia_haste_base) = if realce {
        (CABECA_REALCE, MEIA_CABECA_REALCE, MEIA_HASTE_REALCE)
    } else {
        (CABECA, MEIA_CABECA, MEIA_HASTE)
    };
    // Seta curta: a cabeça tem 40% do comprimento, com a largura na mesma proporção; a haste fica no máximo com a
    // metade da meia largura da cabeça.
    let (cabeca, meia_cabeca, meia_haste) = if 2.0 * cabeca_base > 0.8 * comprimento {
        let cabeca = 0.4 * comprimento;
        let meia_cabeca = meia_cabeca_base * cabeca / cabeca_base;
        (cabeca, meia_cabeca, meia_haste_base.min(meia_cabeca / 2.0))
    } else {
        (cabeca_base, meia_cabeca_base, meia_haste_base)
    };
    // Um ponto `base + u·a + n·b`, com `u` o sentido da seta e `n` a normal (à esquerda de `u`).
    let no =
        |base: (f64, f64), a: f64, b: f64| (base.0 + ux * a + nx * b, base.1 + uy * a + ny * b);
    let (p0, p1) = (menos, mais);
    let pontos = [
        no(p0, 0.0, 0.0),
        no(p0, cabeca, meia_cabeca),
        no(p0, cabeca, meia_haste),
        no(p1, -cabeca, meia_haste),
        no(p1, -cabeca, meia_cabeca),
        no(p1, 0.0, 0.0),
        no(p1, -cabeca, -meia_cabeca),
        no(p1, -cabeca, -meia_haste),
        no(p0, cabeca, -meia_haste),
        no(p0, cabeca, -meia_cabeca),
    ];
    let mut texto = format!("M {}", par(pontos[0]));
    for ponto in &pontos[1..] {
        texto.push_str(" L ");
        texto.push_str(&par(*ponto));
    }
    texto.push_str(" Z");
    texto
}

/// As pontas da seta (`menos`, `mais`) em px lógicos: a seta guarda px físicos, e a vista desenha em lógicos.
pub fn pontas_logicas(seta: &SetaDoCorte, escala: f64) -> ((f64, f64), (f64, f64)) {
    let (menos, mais) = (seta.ponta_menos, seta.ponta_mais);
    (
        (menos.0 / escala, menos.1 / escala),
        (mais.0 / escala, mais.1 / escala),
    )
}

/// Um número na tela: uma casa decimal, sem "-0".
fn numero(v: f64) -> String {
    let decimo = (v * 10.0).round() / 10.0;
    if decimo == 0.0 {
        "0.0".to_owned()
    } else {
        format!("{decimo:.1}")
    }
}

fn par(ponto: (f64, f64)) -> String {
    format!("{} {}", numero(ponto.0), numero(ponto.1))
}

/// A frase de ajuda da seta. Pega: a dica de arrastar; não pega: o motivo; sem seta: a barra, se a barra estiver na
/// tela, ou nada.
pub fn ajuda_da_seta(situacao: Option<SituacaoDaSeta>, tem_barra: bool) -> &'static str {
    match situacao {
        Some(SituacaoDaSeta::Livre) => "Arraste a seta laranja para mover o corte.",
        Some(SituacaoDaSeta::EixoParaOOlho) => {
            "Gire a vista para arrastar o corte, ou use a barra."
        }
        Some(SituacaoDaSeta::OutraFerramenta) => "Escolha Selecionar para arrastar o corte.",
        None if tem_barra => "Use a barra para mover o corte.",
        None => "",
    }
}

/// As duas frases da ajuda da aba, juntas com um espaço (sem espaço sobrando quando uma delas é vazia).
fn juntar(frase: &str, base: &str) -> String {
    match (frase.is_empty(), base.is_empty()) {
        (true, _) => base.to_owned(),
        (false, true) => frase.to_owned(),
        (false, false) => format!("{frase} {base}"),
    }
}

/// Põe a seta, o cursor e a ajuda da aba no global `Corte3dUi`. `cursor` está em pixels físicos, como a seta do
/// `editor`; `sem_botao` é o ponteiro sem botão apertado (só então a seta realça ao passar por cima). Chama
/// `seta_do_corte` uma vez e só muda propriedades: não redesenha.
pub fn espelhar(app: &Janela, sessao: &mut Sessao, cursor: (f64, f64), sem_botao: bool) {
    let escala = sessao.escala();
    let seta = sessao.seta_do_corte();
    let (visivel, comandos, pega, realce) = match seta {
        Some(seta) => {
            let (menos, mais) = pontas_logicas(&seta, escala);
            let realce = sessao.arrastando_alca_corte()
                || (sem_botao && sessao.sobre_a_seta_do_corte(cursor));
            let pega = seta.situacao == SituacaoDaSeta::Livre;
            (true, comandos_da_seta(menos, mais, realce), pega, realce)
        }
        None => (false, String::new(), false, false),
    };
    let realista = crate::indice_do_modo(sessao.modo_vista()) == 7;
    let editando = sessao.edicao_do_movel().is_some();
    let deitado = sessao.corte_ajustavel().direcao() == DirecaoDoCorte::Deitado;
    let base = crate::corte_3d::ajuda(realista, editando, deitado);
    let tem_barra = sessao.corte_ajustavel().ligado() && sessao.painel_do_corte().faixa.is_some();
    let frase = ajuda_da_seta(seta.map(|seta| seta.situacao), tem_barra);
    let ajuda = if realista {
        String::new()
    } else {
        juntar(frase, base)
    };
    let ui = app.global::<Corte3dUi>();
    ui.set_seta_visivel(visivel);
    ui.set_seta_comandos(comandos.into());
    ui.set_seta_pega(pega);
    ui.set_seta_realce(realce);
    ui.set_ajuda(ajuda.into());
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Os vértices (x, y) de um comando "M x y L x y ... Z" (só os pares de números).
    fn vertices(comandos: &str) -> Vec<(f64, f64)> {
        let numeros: Vec<f64> = comandos
            .split_whitespace()
            .filter_map(|t| t.parse().ok())
            .collect();
        numeros
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| (c[0], c[1]))
            .collect()
    }

    fn largura_em_y(v: &[(f64, f64)]) -> f64 {
        let min = v.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let max = v.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        max - min
    }

    #[test]
    fn seta_horizontal_tem_pontas_dez_vertices_e_largura_14_ou_18() {
        let s = comandos_da_seta((10.0, 50.0), (190.0, 50.0), false);
        assert!(s.starts_with("M 10.0 50.0 L "), "{s}");
        assert!(s.contains("190.0 50.0"), "{s}");
        let v = vertices(&s);
        assert_eq!(v.len(), 10, "{s}");
        assert!((largura_em_y(&v) - 14.0).abs() < 1e-9, "{s}");
        let com_realce = comandos_da_seta((10.0, 50.0), (190.0, 50.0), true);
        assert!((largura_em_y(&vertices(&com_realce)) - 18.0).abs() < 1e-9);
    }

    #[test]
    fn seta_de_20_px_tem_cabeca_de_8() {
        let s = comandos_da_seta((0.0, 0.0), (20.0, 0.0), false);
        let v = vertices(&s);
        assert_eq!(v.len(), 10, "{s}");
        // A ponta de trás vai até a base da cabeça: 8 px de comprimento, meia largura 4.
        assert!(v.contains(&(8.0, 4.0)), "{s}");
        assert!(v.contains(&(8.0, -4.0)), "{s}");
    }

    #[test]
    fn seta_de_5_px_vira_circulo() {
        let s = comandos_da_seta((0.0, 0.0), (5.0, 0.0), false);
        assert!(s.contains("A 6 6 0 1 0"), "{s}");
        assert!(!s.contains(" L "), "{s}");
    }

    #[test]
    fn coordenada_nao_finita_devolve_texto_vazio() {
        assert_eq!(comandos_da_seta((f64::NAN, 0.0), (10.0, 0.0), false), "");
        assert_eq!(
            comandos_da_seta((0.0, 0.0), (0.0, f64::INFINITY), false),
            ""
        );
        assert_eq!(
            comandos_da_seta((f64::NEG_INFINITY, 0.0), (10.0, 0.0), true),
            ""
        );
    }

    #[test]
    fn ajuda_da_seta_tem_os_cinco_casos() {
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::Livre), false),
            "Arraste a seta laranja para mover o corte."
        );
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::EixoParaOOlho), true),
            "Gire a vista para arrastar o corte, ou use a barra."
        );
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::OutraFerramenta), false),
            "Escolha Selecionar para arrastar o corte."
        );
        assert_eq!(ajuda_da_seta(None, true), "Use a barra para mover o corte.");
        assert_eq!(ajuda_da_seta(None, false), "");
    }

    #[test]
    fn pontas_logicas_dividem_pela_escala() {
        let seta = SetaDoCorte {
            base: (400.0, 40.0),
            ponta_menos: (200.0, 40.0),
            ponta_mais: (600.0, 40.0),
            situacao: SituacaoDaSeta::Livre,
        };
        // Escala 2: as pontas físicas 200 e 600 viram 100 e 300 px lógicos.
        assert_eq!(pontas_logicas(&seta, 2.0), ((100.0, 20.0), (300.0, 20.0)));
        assert_eq!(pontas_logicas(&seta, 1.0), ((200.0, 40.0), (600.0, 40.0)));
    }

    #[test]
    fn as_duas_frases_da_ajuda_se_juntam_sem_espaco_sobrando() {
        assert_eq!(juntar("A.", "B."), "A. B.");
        assert_eq!(juntar("", "B."), "B.");
        assert_eq!(juntar("A.", ""), "A.");
        assert_eq!(juntar("", ""), "");
    }
}
