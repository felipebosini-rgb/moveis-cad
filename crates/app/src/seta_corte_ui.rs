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

/// Comprimento e meia largura das pontas do arco (px lógicos), normais e com realce.
const PONTA_DO_ARCO: f64 = 12.0;
const MEIA_PONTA_DO_ARCO: f64 = 6.0;
const PONTA_DO_ARCO_REALCE: f64 = 15.0;
const MEIA_PONTA_DO_ARCO_REALCE: f64 = 7.5;

/// Os pontos do arco (px físicos) em px lógicos.
pub fn pontos_logicos(pontos: &[(f64, f64)], escala: f64) -> Vec<(f64, f64)> {
    pontos
        .iter()
        .map(|p| (p.0 / escala, p.1 / escala))
        .collect()
}

/// Os comandos SVG do arco de girar, em px lógicos: "M x y L x y ..." pelos pontos dados, sem Z. Menos de 2 pontos ou
/// coordenada não finita devolve texto vazio.
pub fn comandos_do_arco(pontos: &[(f64, f64)]) -> String {
    if pontos.len() < 2 || !todos_finitos(pontos) {
        return String::new();
    }
    let mut texto = format!("M {}", par(pontos[0]));
    for ponto in &pontos[1..] {
        texto.push_str(" L ");
        texto.push_str(&par(*ponto));
    }
    texto
}

/// As duas pontas do arco em px lógicos: um triângulo fechado em cada extremidade, apontando para fora ao longo do
/// último segmento (e do primeiro, ao contrário). Comprimento 12 e meia largura 6; com realce, 15 e 7,5. A ponta do
/// triângulo fica `comprimento` além do extremo. Menos de 2 pontos, coordenada não finita ou dois pontos iguais nas
/// pontas (sem direção) devolvem texto vazio.
pub fn pontas_do_arco(pontos: &[(f64, f64)], realce: bool) -> String {
    if pontos.len() < 2 || !todos_finitos(pontos) {
        return String::new();
    }
    let (comprimento, meia) = if realce {
        (PONTA_DO_ARCO_REALCE, MEIA_PONTA_DO_ARCO_REALCE)
    } else {
        (PONTA_DO_ARCO, MEIA_PONTA_DO_ARCO)
    };
    let n = pontos.len();
    let fim = triangulo_na_ponta(pontos[n - 2], pontos[n - 1], comprimento, meia);
    let inicio = triangulo_na_ponta(pontos[1], pontos[0], comprimento, meia);
    match (fim, inicio) {
        (Some(fim), Some(inicio)) => format!("{fim} {inicio}"),
        _ => String::new(),
    }
}

/// O triângulo fechado na ponta `ponta`, vindo de `antes` (o ponto vizinho): a base em volta de `ponta`, com meia
/// largura `meia`, e a ponta `comprimento` além dela, no sentido de `antes` para `ponta`. `None` sem direção.
fn triangulo_na_ponta(
    antes: (f64, f64),
    ponta: (f64, f64),
    comprimento: f64,
    meia: f64,
) -> Option<String> {
    let (dx, dy) = (ponta.0 - antes.0, ponta.1 - antes.1);
    let tamanho = dx.hypot(dy);
    let (ux, uy) = (dx / tamanho, dy / tamanho);
    if !(ux.is_finite() && uy.is_finite()) {
        return None;
    }
    let (nx, ny) = (-uy, ux);
    let b1 = (ponta.0 + nx * meia, ponta.1 + ny * meia);
    let b2 = (ponta.0 - nx * meia, ponta.1 - ny * meia);
    let t = (ponta.0 + ux * comprimento, ponta.1 + uy * comprimento);
    Some(format!("M {} L {} L {} Z", par(b1), par(t), par(b2)))
}

fn todos_finitos(pontos: &[(f64, f64)]) -> bool {
    pontos.iter().all(|p| p.0.is_finite() && p.1.is_finite())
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

/// A frase de ajuda da seta. Girando o arco: a dica do Ctrl. Pega: a dica de arrastar (com o arco, a dica de girar
/// também); não pega: o motivo; sem seta: a barra, se a barra estiver na tela, ou nada.
pub fn ajuda_da_seta(
    situacao: Option<SituacaoDaSeta>,
    tem_barra: bool,
    arco_pega: bool,
    arrastando_arco: bool,
) -> &'static str {
    if arrastando_arco {
        return "Segure Ctrl para girar de 1 em 1 grau.";
    }
    match situacao {
        Some(SituacaoDaSeta::Livre) if arco_pega => {
            "Arraste a seta laranja para mover o corte e o arco para girar."
        }
        Some(SituacaoDaSeta::Livre) => "Arraste a seta laranja para mover o corte.",
        Some(SituacaoDaSeta::EixoParaOOlho) if arco_pega => {
            "Arraste o arco para girar o corte. Para mover, use a barra."
        }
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
    let arco = sessao.arco_do_corte();
    let arrastando_arco = sessao.arrastando_arco_corte();
    let (visivel, comandos, pega, realce) = match seta {
        Some(seta) => {
            let (menos, mais) = pontas_logicas(&seta, escala);
            // Arrastando o arco, a seta não realça: o realce é de quem está em curso.
            let realce = (sessao.arrastando_alca_corte() && !arrastando_arco)
                || (sem_botao && sessao.sobre_a_seta_do_corte(cursor));
            let pega = seta.situacao == SituacaoDaSeta::Livre;
            (true, comandos_da_seta(menos, mais, realce), pega, realce)
        }
        None => (false, String::new(), false, false),
    };
    let arco_pega = arco.as_ref().is_some_and(|a| a.pega);
    let arco_visivel = arco.is_some();
    let (arco_comandos, arco_pontas, arco_realce) = match &arco {
        Some(a) => {
            let pontos = pontos_logicos(&a.pontos, escala);
            let realce = arrastando_arco || (sem_botao && sessao.sobre_o_arco_do_corte(cursor));
            (
                comandos_do_arco(&pontos),
                pontas_do_arco(&pontos, realce),
                realce,
            )
        }
        None => (String::new(), String::new(), false),
    };
    // O giro durante o arrasto do arco, na posição do ponteiro (px lógicos). Fora dele, nada.
    let (arco_angulo, angulo_x, angulo_y) = if arrastando_arco {
        let giro = crate::corte_3d::formatar_angulo(sessao.corte_ajustavel().giro());
        (format!("{giro}°"), cursor.0 / escala, cursor.1 / escala)
    } else {
        (String::new(), 0.0, 0.0)
    };
    let realista = crate::indice_do_modo(sessao.modo_vista()) == 7;
    let editando = sessao.edicao_do_movel().is_some();
    let deitado = sessao.corte_ajustavel().direcao() == DirecaoDoCorte::Deitado;
    let base = crate::corte_3d::ajuda(realista, editando, deitado);
    let tem_barra = sessao.corte_ajustavel().ligado() && sessao.painel_do_corte().faixa.is_some();
    let frase = ajuda_da_seta(
        seta.map(|seta| seta.situacao),
        tem_barra,
        arco_pega,
        arrastando_arco,
    );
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
    ui.set_arco_visivel(arco_visivel);
    ui.set_arco_comandos(arco_comandos.into());
    ui.set_arco_pontas(arco_pontas.into());
    ui.set_arco_pega(arco_pega);
    ui.set_arco_realce(arco_realce);
    ui.set_arco_angulo(arco_angulo.into());
    ui.set_arco_angulo_x(angulo_x as f32);
    ui.set_arco_angulo_y(angulo_y as f32);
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
            ajuda_da_seta(Some(SituacaoDaSeta::Livre), false, false, false),
            "Arraste a seta laranja para mover o corte."
        );
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::EixoParaOOlho), true, false, false),
            "Gire a vista para arrastar o corte, ou use a barra."
        );
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::OutraFerramenta), false, false, false),
            "Escolha Selecionar para arrastar o corte."
        );
        assert_eq!(
            ajuda_da_seta(None, true, false, false),
            "Use a barra para mover o corte."
        );
        assert_eq!(ajuda_da_seta(None, false, false, false), "");
    }

    #[test]
    fn ajuda_do_arco_pega_e_girando() {
        // Seta livre com o arco pegando: a frase junta a seta e o arco.
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::Livre), false, true, false),
            "Arraste a seta laranja para mover o corte e o arco para girar."
        );
        // Eixo para o olho, com o arco pegando: a dica do arco, e a barra para mover.
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::EixoParaOOlho), false, true, false),
            "Arraste o arco para girar o corte. Para mover, use a barra."
        );
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::EixoParaOOlho), false, false, false),
            "Gire a vista para arrastar o corte, ou use a barra."
        );
        // Durante o arrasto do arco, a dica do Ctrl (com ou sem a barra).
        assert_eq!(
            ajuda_da_seta(Some(SituacaoDaSeta::Livre), true, true, true),
            "Segure Ctrl para girar de 1 em 1 grau."
        );
    }

    #[test]
    fn comandos_do_arco_em_l_sem_z() {
        assert_eq!(
            comandos_do_arco(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]),
            "M 0.0 0.0 L 10.0 0.0 L 10.0 10.0"
        );
    }

    #[test]
    fn pontas_do_arco_apontam_para_fora() {
        // Reta de (0,0) a (20,0): o fim aponta para +x, o começo para −x. Base de meia largura 6 no fim.
        let reta = [(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)];
        assert_eq!(
            pontas_do_arco(&reta, false),
            "M 20.0 6.0 L 32.0 0.0 L 20.0 -6.0 Z M 0.0 -6.0 L -12.0 0.0 L 0.0 6.0 Z"
        );
        // Com realce: comprimento 15 e meia largura 7,5.
        assert_eq!(
            pontas_do_arco(&reta, true),
            "M 20.0 7.5 L 35.0 0.0 L 20.0 -7.5 Z M 0.0 -7.5 L -15.0 0.0 L 0.0 7.5 Z"
        );
    }

    #[test]
    fn arco_vazio_nao_finito_ou_sem_direcao_devolve_texto_vazio() {
        assert_eq!(comandos_do_arco(&[]), "");
        assert_eq!(comandos_do_arco(&[(1.0, 1.0)]), "");
        assert_eq!(comandos_do_arco(&[(f64::NAN, 0.0), (1.0, 1.0)]), "");
        assert_eq!(pontas_do_arco(&[], false), "");
        assert_eq!(pontas_do_arco(&[(1.0, 1.0)], true), "");
        assert_eq!(
            pontas_do_arco(&[(0.0, 0.0), (f64::INFINITY, 0.0)], false),
            ""
        );
        // Dois pontos iguais nas pontas: não há direção para a ponta.
        assert_eq!(pontas_do_arco(&[(5.0, 5.0), (5.0, 5.0)], false), "");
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
