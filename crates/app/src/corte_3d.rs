//! A aba "Corte 3D" (PR 3 do corte ajustável): a coluna à direita da vista 3D com a direção, a posição, o ângulo e o
//! lado do corte, e o botão "Corte" da barra das abas. A regra (cotas, faixa, ângulos, lado) fica no `editor`
//! (`corte_ajustavel.rs`); aqui ficam a tela, o texto dos campos e o que cada callback chama. Nada disso vai para o
//! projeto.
//!
//! Ligar o corte (menu Exibir, chave da aba ou botão "Corte") passa por `alternar_ligado` ou `botao`, e a decisão de
//! abrir a aba inteira ou recolhida é a mesma (`abre_inteira`, pela largura da vista 3D). Abrir, recolher e
//! redimensionar nunca mudam a cota.

#[cfg(debug_assertions)]
use std::path::PathBuf;

use editor::{Aba, DirecaoDoCorte};
use slint::ComponentHandle;

use crate::arquivo_ui::Ctx;
use crate::{Corte3dUi, Estado, Janela};

/// Largura da aba inteira, em px lógicos (a faixa recolhida e a aba vêm de `Corte3dUi` no `corte_3d.slint`).
pub const LARGURA_DA_ABA: f64 = 240.0;
/// A vista 3D precisa sobrar com esta largura (px lógicos) para a aba abrir inteira.
pub const LARGURA_MINIMA_DA_3D: f64 = 480.0;

/// O que a aba guarda fora da sessão: se está aberta, a faixa congelada durante um arrasto, a geração dos campos (que
/// faz o campo voltar ao valor do plano) e o pedido de teste (captura) que espera o arquivo da linha de comando.
#[derive(Default)]
pub struct EstadoDoCorte3d {
    pub aberta: bool,
    /// A trava: depois do Esc, ou do botão do meio ou direito que cancelou o arrasto da seta, o resto do clique esquerdo
    /// não faz nada (`main.rs`).
    pub seta_cancelada: bool,
    /// A parada do arrasto: 150 ms sem atualização completam o contorno (ver `armar_parada`).
    pub parada: slint::Timer,
    faixa_congelada: Option<(f64, f64)>,
    geracao: i32,
    #[cfg(debug_assertions)]
    pedido_de_teste: Option<PedidoDeTeste>,
}

/// O pedido de `AXIORDOS_TESTE_CORTE`. Espera o arquivo passado na linha de comando abrir (abrir o projeto cria outra
/// sessão, e o corte ligado antes se perderia).
#[cfg(debug_assertions)]
struct PedidoDeTeste {
    gancho: Gancho,
    arquivo: Option<PathBuf>,
}

/// O que o gancho de captura pede: a direção (se disser), e se a aba deve ficar recolhida.
#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gancho {
    pub direcao: Option<DirecaoDoCorte>,
    pub recolhida: bool,
}

/// Lê um número digitado: aceita vírgula ou ponto, apara os espaços, e recusa vazio, texto, NaN e infinito.
pub fn numero_do_texto(texto: &str) -> Option<f64> {
    let limpo = texto.trim().replace(',', ".");
    if limpo.is_empty() {
        return None;
    }
    limpo.parse::<f64>().ok().filter(|valor| valor.is_finite())
}

/// A posição (mm) na tela: inteira, sem "-0".
pub fn formatar_posicao(mm: f64) -> String {
    let arredondado = mm.round();
    if arredondado == 0.0 {
        return "0".to_owned();
    }
    format!("{arredondado:.0}")
}

/// Um ângulo (graus) na tela: até uma casa, com vírgula, e sem casa quando é inteiro ("45", "22,5", "0").
pub fn formatar_angulo(graus: f64) -> String {
    let decimo = (graus * 10.0).round() / 10.0;
    if decimo == 0.0 {
        return "0".to_owned();
    }
    if decimo.fract() == 0.0 {
        return format!("{decimo:.0}");
    }
    format!("{decimo:.1}").replace('.', ",")
}

/// A aba abre inteira quando a vista 3D, sem a aba, fica com pelo menos 480 px lógicos (720 px no total com a aba).
pub fn abre_inteira(largura_logica: f64) -> bool {
    largura_logica - LARGURA_DA_ABA >= LARGURA_MINIMA_DA_3D
}

/// A posição depois de um passo (botão − ou +). Dentro da faixa, não passa dela; fora da faixa, o passo anda sem
/// prender (o corte já está fora e o botão só leva de volta).
pub fn passo_da_posicao(atual: f64, passo: f64, faixa: Option<(f64, f64)>) -> f64 {
    let nova = atual + passo;
    match faixa {
        Some((lo, hi)) if (lo..=hi).contains(&atual) => nova.clamp(lo, hi),
        _ => nova,
    }
}

/// O valor do arrasto da barra. A faixa é congelada no primeiro passo do arrasto, porque a faixa da cena inclui a
/// cota atual e encolheria no meio do arrasto; `congelada` volta a `None` quando a barra é solta.
pub fn valor_do_arrasto(
    congelada: &mut Option<(f64, f64)>,
    faixa_atual: Option<(f64, f64)>,
    mm: f64,
) -> f64 {
    if congelada.is_none() {
        *congelada = faixa_atual;
    }
    match *congelada {
        Some((lo, hi)) => mm.clamp(lo, hi),
        None => mm,
    }
}

/// A ajuda de baixo da aba. No Realista fica vazia (o aviso vai para cima, em `aviso_do_realista`). Com a edição de
/// um móvel aberta, a posição conta só dele; no Deitado, a altura conta do zero do projeto; nas outras, do começo
/// do que está desenhado.
pub fn ajuda(realista: bool, editando_movel: bool, deitado: bool) -> &'static str {
    if realista {
        ""
    } else if editando_movel {
        "Com o móvel aberto para edição, a posição conta só dele."
    } else if deitado {
        "A altura conta a partir do zero do projeto."
    } else {
        "O 0 fica no começo do que está desenhado."
    }
}

/// O aviso do Realista, logo abaixo da chave "Ligado". Fora do Realista, vazio.
pub fn aviso_do_realista(realista: bool) -> &'static str {
    if realista {
        "O modo Realista não mostra o corte."
    } else {
        ""
    }
}

/// O que o botão "Corte" faz (item 3 da rodada 1): desligado, liga; ligado com a 3D fora da tela, mostra a 3D;
/// ligado com a 3D na tela, abre ou recolhe a aba.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcaoDoBotao {
    Ligar,
    MostrarNa3d,
    AbrirOuRecolher,
}

pub fn acao_do_botao(ligado: bool, vista_3d_na_tela: bool) -> AcaoDoBotao {
    match (ligado, vista_3d_na_tela) {
        (false, _) => AcaoDoBotao::Ligar,
        (true, false) => AcaoDoBotao::MostrarNa3d,
        (true, true) => AcaoDoBotao::AbrirOuRecolher,
    }
}

/// A posição digitada (item 9): aceita o ponto de milhar ("1.500" = 1500 mm, "1.500,5" = 1500,5, "12.5" = 12,5).
/// Módulo acima de 1.000.000 mm é recusado.
pub fn posicao_do_texto(texto: &str) -> Option<f64> {
    crate::eletro_ui::ler_mm(texto, "Posição")
        .ok()
        .filter(|mm| mm.abs() <= LIMITE_DA_POSICAO_MM)
}

/// O maior módulo de posição aceito digitado (mm).
pub const LIMITE_DA_POSICAO_MM: f64 = 1_000_000.0;

/// O texto do gancho de captura (`AXIORDOS_TESTE_CORTE`). `1` liga; as direções escolhem a direção; `recolhida` liga
/// com a aba recolhida. Qualquer outro texto não nulo liga, como antes.
#[cfg(debug_assertions)]
pub fn gancho_do_texto(texto: &str) -> Gancho {
    let (direcao, recolhida) = match texto.trim() {
        "deitado" => (Some(DirecaoDoCorte::Deitado), false),
        "frente" => (Some(DirecaoDoCorte::DeFrente), false),
        "lado" => (Some(DirecaoDoCorte::DeLado), false),
        "inclinado" => (Some(DirecaoDoCorte::Inclinado), false),
        "recolhida" => (None, true),
        _ => (None, false),
    };
    Gancho { direcao, recolhida }
}

/// A posição de cada direção no global (0 Deitado, 1 De frente, 2 De lado, 3 Inclinado).
fn indice_da_direcao(direcao: DirecaoDoCorte) -> i32 {
    match direcao {
        DirecaoDoCorte::Deitado => 0,
        DirecaoDoCorte::DeFrente => 1,
        DirecaoDoCorte::DeLado => 2,
        DirecaoDoCorte::Inclinado => 3,
    }
}

fn direcao_do_indice(indice: i32) -> Option<DirecaoDoCorte> {
    match indice {
        0 => Some(DirecaoDoCorte::Deitado),
        1 => Some(DirecaoDoCorte::DeFrente),
        2 => Some(DirecaoDoCorte::DeLado),
        3 => Some(DirecaoDoCorte::Inclinado),
        _ => None,
    }
}

/// Põe o estado da aba no global `Corte3dUi`. Com o corte desligado, só a aba e a ajuda; a conta da sessão só roda
/// ligado (a aba não existe desligada).
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let ui = app.global::<Corte3dUi>();
    let ligado = e.projeto.sessao.corte_ajustavel().ligado();
    ui.set_ligado(ligado);
    ui.set_aberta(e.corte_3d.aberta);
    ui.set_geracao(e.corte_3d.geracao);
    let realista = crate::indice_do_modo(e.projeto.sessao.modo_vista()) == 7;
    ui.set_aviso_realista(aviso_do_realista(realista).into());
    // A seta e a ajuda da aba (a ajuda junta a frase da seta com a de `ajuda`): sempre, ligado ou não.
    let sem_botao = !(e.botoes.esquerdo || e.botoes.meio || e.botoes.direito);
    crate::seta_corte_ui::espelhar(app, &mut e.projeto.sessao, e.cursor, sem_botao);
    if !ligado {
        ui.set_barra_visivel(false);
        return;
    }
    let painel = e.projeto.sessao.painel_do_corte();
    ui.set_direcao(indice_da_direcao(painel.direcao));
    ui.set_posicao(formatar_posicao(painel.posicao).into());
    // Durante um arrasto a barra mostra a faixa congelada, e não a faixa que encolhe com a cota.
    let faixa = e.corte_3d.faixa_congelada.or(painel.faixa);
    ui.set_barra_visivel(faixa.is_some());
    if let Some((lo, hi)) = faixa {
        ui.set_barra_min(lo as f32);
        ui.set_barra_max(hi as f32);
        ui.set_barra_valor(painel.posicao as f32);
    }
    let inclinado = painel.inclinacao > 0.0;
    ui.set_inclinacao(formatar_angulo(painel.inclinacao).into());
    let giro = if inclinado {
        formatar_angulo(painel.giro)
    } else {
        String::new()
    };
    ui.set_giro(giro.into());
    ui.set_giro_habilitado(inclinado);
    ui.set_invertido(painel.invertido);
}

/// Descarta o texto digitado que ainda não foi aplicado (sem Enter): o campo volta ao valor do plano e o aperto sobre a
/// seta não o aplica depois. Quem chama é `ao_apertar`, quando pega a seta.
pub fn descartar_pendente(app: &Janela, e: &mut Estado) {
    let ui = app.global::<Corte3dUi>();
    ui.set_pendente_de(0);
    ui.set_pendente_texto("".into());
    e.corte_3d.geracao = e.corte_3d.geracao.wrapping_add(1);
    espelhar(app, e);
}

/// Quanto tempo (ms) o arrasto precisa ficar parado para o contorno completo voltar.
const PARADA_DO_ARRASTO_MS: u64 = 150;

/// Arma (ou reinicia) a parada do arrasto da seta ou da barra: `Corte3dUi.corte-parou()` dispara uma vez, 150 ms depois
/// da última atualização. Sem arrasto, não arma. Chama-se a cada atualização do arrasto, sem olhar o contorno leve (ele
/// só muda quando o quadro é desenhado).
pub fn armar_parada(app: &Janela, e: &mut Estado) {
    if e.projeto.sessao.arrastando_alca_corte() || e.corte_3d.faixa_congelada.is_some() {
        armar_parada_com(&e.corte_3d.parada, app);
    }
}

/// Reinicia `parada` para disparar `corte-parou` 150 ms depois. A função do timer guarda só a janela (fraca), sem o `ctx`.
pub fn armar_parada_com(parada: &slint::Timer, app: &Janela) {
    let janela = app.as_weak();
    parada.start(
        slint::TimerMode::SingleShot,
        std::time::Duration::from_millis(PARADA_DO_ARRASTO_MS),
        move || {
            if let Some(app) = janela.upgrade() {
                app.global::<Corte3dUi>().invoke_corte_parou();
            }
        },
    );
}

/// Para a parada: o arrasto acabou. Um disparo que já estava na fila não faz mal, porque `contorno_leve` já é falso.
pub fn parar_parada(e: &mut Estado) {
    e.corte_3d.parada.stop();
}

/// A parada: com o arrasto da seta ou da barra em curso, a conta completa roda para o plano de agora e a vista é
/// redesenhada. Sem arrasto, ou com o corte desligado, nada.
fn corte_parou(app: &Janela, e: &mut Estado) {
    if e.projeto.sessao.completar_se_parou() {
        crate::redesenhar(app, e);
    }
}

/// Espelha e redesenha: a aba muda de tamanho e a vista 3D acompanha.
fn atualizar(app: &Janela, e: &mut Estado) {
    // O redesenhar passa pela sincronização, que já espelha a aba.
    crate::redesenhar(app, e);
}

/// Depois de cada campo, botão ou comando: o campo volta ao valor do plano (inclusive quando o texto digitado era
/// inválido ou igual ao anterior).
fn depois_de_mudar(app: &Janela, e: &mut Estado) {
    parar_parada(e);
    e.corte_3d.faixa_congelada = None;
    e.projeto.sessao.mover_corte_pela_barra(false);
    e.corte_3d.geracao = e.corte_3d.geracao.wrapping_add(1);
    atualizar(app, e);
}

/// Liga o corte pelo menu ou pela chave da aba. Ligado, desliga; com o corte desligado, liga e abre a aba.
pub fn alternar_ligado(app: &Janela, e: &mut Estado) {
    parar_parada(e);
    if e.projeto.sessao.corte_ajustavel().ligado() {
        e.corte_3d.faixa_congelada = None;
        e.projeto.sessao.alternar_corte_3d();
        atualizar(app, e);
    } else {
        ligar_corte(app, e);
    }
}

/// A 3D está na tela: há edição de móvel (a área fica dividida), a área está dividida, ou a aba ativa é a 3D.
pub(crate) fn vista_3d_na_tela(e: &Estado) -> bool {
    let abas = e.projeto.sessao.abas();
    e.projeto.sessao.edicao_do_movel().is_some() || abas.dividida() || abas.ativa() == Aba::Vista3d
}

/// O botão "Corte" (`acao_do_botao`): desligado, liga e abre a aba; ligado com a 3D fora da tela, abre a aba e leva
/// para a 3D; ligado com a 3D na tela, abre ou recolhe a aba.
pub fn botao(app: &Janela, e: &mut Estado) {
    let ligado = e.projeto.sessao.corte_ajustavel().ligado();
    match acao_do_botao(ligado, vista_3d_na_tela(e)) {
        AcaoDoBotao::Ligar => ligar_corte(app, e),
        AcaoDoBotao::MostrarNa3d => {
            e.corte_3d.aberta = true;
            // A troca de aba espelha e redesenha sozinha.
            crate::trocar_de_aba(app, e, Aba::Vista3d);
        }
        AcaoDoBotao::AbrirOuRecolher => {
            // Recolher com a barra apertada solta a barra: o soltar dela já não chega à aba.
            parar_parada(e);
            e.corte_3d.faixa_congelada = None;
            e.projeto.sessao.mover_corte_pela_barra(false);
            e.corte_3d.aberta = !e.corte_3d.aberta;
            atualizar(app, e);
        }
    }
}

/// Liga o corte e decide a aba. A largura é a da vista 3D sem a aba, em px lógicos (a vista pode estar escondida na
/// Planta, por isso vem da área de vistas). Ligar pela Planta ou pela Prancha (sem dividir) leva para a 3D.
fn ligar_corte(app: &Janela, e: &mut Estado) {
    let largura =
        f64::from(app.get_vista_largura_sem_aba()) / f64::from(app.window().scale_factor());
    e.corte_3d.aberta = abre_inteira(largura);
    e.corte_3d.faixa_congelada = None;
    e.projeto.sessao.alternar_corte_3d();
    let abas = e.projeto.sessao.abas();
    let vai_para_3d = !abas.dividida()
        && matches!(abas.ativa(), Aba::Planta | Aba::Prancha)
        && e.projeto.sessao.edicao_do_movel().is_none();
    if vai_para_3d {
        // Trocar de aba espelha e redesenha sozinha.
        crate::trocar_de_aba(app, e, Aba::Vista3d);
    } else {
        atualizar(app, e);
    }
}

fn digitar_posicao(app: &Janela, e: &mut Estado, texto: &str) {
    if let Some(mm) = posicao_do_texto(texto) {
        e.projeto.sessao.definir_posicao_do_corte(mm);
    }
    depois_de_mudar(app, e);
}

fn arrastar(app: &Janela, e: &mut Estado, mm: f64) {
    let faixa_atual = e.projeto.sessao.painel_do_corte().faixa;
    let alvo = valor_do_arrasto(&mut e.corte_3d.faixa_congelada, faixa_atual, mm);
    e.projeto.sessao.mover_corte_pela_barra(true);
    e.projeto.sessao.definir_posicao_do_corte(alvo);
    atualizar(app, e);
    armar_parada(app, e);
}

fn soltar(app: &Janela, e: &mut Estado) {
    parar_parada(e);
    e.corte_3d.faixa_congelada = None;
    e.projeto.sessao.mover_corte_pela_barra(false);
    atualizar(app, e);
}

fn passo_posicao(app: &Janela, e: &mut Estado, delta: f64) {
    let painel = e.projeto.sessao.painel_do_corte();
    let alvo = passo_da_posicao(painel.posicao, delta, painel.faixa);
    e.projeto.sessao.definir_posicao_do_corte(alvo);
    depois_de_mudar(app, e);
}

fn escolher_direcao(app: &Janela, e: &mut Estado, indice: i32) {
    if let Some(direcao) = direcao_do_indice(indice) {
        e.projeto.sessao.escolher_direcao_do_corte(direcao);
    }
    depois_de_mudar(app, e);
}

fn digitar_inclinacao(app: &Janela, e: &mut Estado, texto: &str) {
    if let Some(inclinacao) = numero_do_texto(texto) {
        let giro = e.projeto.sessao.painel_do_corte().giro;
        e.projeto.sessao.definir_angulo_do_corte(inclinacao, giro);
    }
    depois_de_mudar(app, e);
}

fn digitar_giro(app: &Janela, e: &mut Estado, texto: &str) {
    if let Some(giro) = numero_do_texto(texto) {
        let inclinacao = e.projeto.sessao.painel_do_corte().inclinacao;
        e.projeto.sessao.definir_angulo_do_corte(inclinacao, giro);
    }
    depois_de_mudar(app, e);
}

fn passo_giro(app: &Janela, e: &mut Estado, delta: f64) {
    let painel = e.projeto.sessao.painel_do_corte();
    e.projeto
        .sessao
        .definir_angulo_do_corte(painel.inclinacao, painel.giro + delta);
    depois_de_mudar(app, e);
}

fn inverter(app: &Janela, e: &mut Estado) {
    e.projeto.sessao.inverter_corte_3d();
    depois_de_mudar(app, e);
}

/// Guarda o pedido do gancho de captura (`AXIORDOS_TESTE_CORTE`). `arquivo` é o da linha de comando, que precisa
/// abrir antes; `tique_do_gancho` roda o pedido depois.
#[cfg(debug_assertions)]
pub fn pedir_gancho(e: &mut Estado, texto: &str, arquivo: Option<PathBuf>) {
    e.corte_3d.pedido_de_teste = Some(PedidoDeTeste {
        gancho: gancho_do_texto(texto),
        arquivo,
    });
}

/// Roda o pedido de teste uma vez: quando o arquivo da linha de comando já abriu (ou não há arquivo) e nenhuma
/// abertura está em curso.
#[cfg(debug_assertions)]
pub fn tique_do_gancho(app: &Janela, e: &mut Estado) {
    let Some(pedido) = e.corte_3d.pedido_de_teste.as_ref() else {
        return;
    };
    if e.abertura_em_curso.is_some() {
        return;
    }
    let pronto = match &pedido.arquivo {
        None => true,
        Some(arquivo) => e.projeto.caminho().is_some_and(|c| c == arquivo.as_path()),
    };
    if !pronto {
        return;
    }
    let Some(pedido) = e.corte_3d.pedido_de_teste.take() else {
        return;
    };
    let gancho = pedido.gancho;
    if let Some(direcao) = gancho.direcao {
        e.projeto.sessao.escolher_direcao_do_corte(direcao);
    }
    if !e.projeto.sessao.corte_ajustavel().ligado() {
        ligar_corte(app, e);
    }
    if gancho.recolhida {
        e.corte_3d.aberta = false;
    }
    depois_de_mudar(app, e);
}

/// Liga os callbacks do global `Corte3dUi` ao estado da janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<Corte3dUi>();
    {
        let ctx = ctx.clone();
        ui.on_alternar(move || ctx.com_estado_e_janela(alternar_ligado));
    }
    {
        let ctx = ctx.clone();
        ui.on_botao(move || ctx.com_estado_e_janela(botao));
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_direcao(move |indice| {
            ctx.com_estado_e_janela(|app, e| escolher_direcao(app, e, indice));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_digitar_posicao(move |texto| {
            ctx.com_estado_e_janela(|app, e| digitar_posicao(app, e, texto.as_str()));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_passo_posicao(move |delta| {
            ctx.com_estado_e_janela(|app, e| passo_posicao(app, e, f64::from(delta)));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_arrastar_barra(move |mm| {
            ctx.com_estado_e_janela(|app, e| arrastar(app, e, f64::from(mm)));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_soltar_barra(move || ctx.com_estado_e_janela(soltar));
    }
    {
        let ctx = ctx.clone();
        ui.on_digitar_inclinacao(move |texto| {
            ctx.com_estado_e_janela(|app, e| digitar_inclinacao(app, e, texto.as_str()));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_digitar_giro(move |texto| {
            ctx.com_estado_e_janela(|app, e| digitar_giro(app, e, texto.as_str()));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_passo_giro(move |delta| {
            ctx.com_estado_e_janela(|app, e| passo_giro(app, e, f64::from(delta)));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_inverter(move || ctx.com_estado_e_janela(inverter));
    }
    {
        let ctx = ctx.clone();
        ui.on_corte_parou(move || ctx.com_estado_e_janela(corte_parou));
    }
    {
        // Enter, Esc e os botões devolvem o teclado à vista 3D (o `focar-vista` do `principal.slint`).
        let janela = ctx.app.clone();
        ui.on_devolver_foco(move || {
            if let Some(app) = janela.upgrade() {
                app.invoke_focar_vista();
            }
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numero_do_texto_aceita_vírgula_e_ponto_e_recusa_o_resto() {
        assert_eq!(numero_do_texto("1500"), Some(1500.0));
        assert_eq!(numero_do_texto(" 1500,5 "), Some(1500.5));
        assert_eq!(numero_do_texto("1500.5"), Some(1500.5));
        assert_eq!(numero_do_texto("1.500"), Some(1.5));
        assert_eq!(numero_do_texto("-20"), Some(-20.0));
        assert_eq!(numero_do_texto(""), None);
        assert_eq!(numero_do_texto("   "), None);
        assert_eq!(numero_do_texto("abc"), None);
        assert_eq!(numero_do_texto("NaN"), None);
        assert_eq!(numero_do_texto("inf"), None);
    }

    #[test]
    fn posicao_na_tela_e_inteira_sem_menos_zero() {
        assert_eq!(formatar_posicao(1499.6), "1500");
        assert_eq!(formatar_posicao(-0.2), "0");
        assert_eq!(formatar_posicao(0.0), "0");
        assert_eq!(formatar_posicao(-45.0), "-45");
    }

    #[test]
    fn angulo_na_tela_tem_uma_casa_com_virgula() {
        assert_eq!(formatar_angulo(22.5), "22,5");
        assert_eq!(formatar_angulo(45.0), "45");
        assert_eq!(formatar_angulo(45.04), "45");
        assert_eq!(formatar_angulo(-0.04), "0");
        assert_eq!(formatar_angulo(0.0), "0");
    }

    #[test]
    fn aba_abre_inteira_a_partir_de_720_px() {
        assert!(!abre_inteira(719.0));
        assert!(abre_inteira(720.0));
        assert!(!abre_inteira(f64::NAN));
    }

    #[test]
    fn passo_de_dez_para_no_limite_da_faixa_e_anda_fora_dela() {
        let faixa = Some((0.0, 100.0));
        assert_eq!(passo_da_posicao(95.0, 10.0, faixa), 100.0);
        assert_eq!(passo_da_posicao(100.0, 10.0, faixa), 100.0);
        assert_eq!(passo_da_posicao(5.0, -10.0, faixa), 0.0);
        // Fora da faixa, o passo não prende.
        assert_eq!(passo_da_posicao(300.0, 10.0, faixa), 310.0);
        assert_eq!(passo_da_posicao(-50.0, -10.0, faixa), -60.0);
        // Sem faixa (cena vazia), anda sem limite.
        assert_eq!(passo_da_posicao(5.0, 10.0, None), 15.0);
    }

    #[test]
    fn arrasto_congela_a_faixa_ate_soltar() {
        let mut congelada = None;
        let inicial = Some((-50.0, 9050.0));
        assert_eq!(valor_do_arrasto(&mut congelada, inicial, 9000.0), 9000.0);
        // A faixa da cena encolhe com a cota, mas a congelada segue.
        assert_eq!(
            valor_do_arrasto(&mut congelada, Some((-50.0, 9000.0)), 100.0),
            100.0
        );
        assert_eq!(congelada, inicial);
        assert_eq!(valor_do_arrasto(&mut congelada, inicial, 20000.0), 9050.0);
        // Soltar a barra: a próxima faixa vale.
        congelada = None;
        assert_eq!(
            valor_do_arrasto(&mut congelada, Some((-50.0, 150.0)), 20000.0),
            150.0
        );
    }

    #[test]
    fn ajuda_de_baixo_muda_por_direcao_e_some_no_realista() {
        assert_eq!(ajuda(true, false, true), "");
        assert_eq!(
            ajuda(false, true, false),
            "Com o móvel aberto para edição, a posição conta só dele."
        );
        assert_eq!(
            ajuda(false, false, true),
            "A altura conta a partir do zero do projeto."
        );
        assert_eq!(
            ajuda(false, false, false),
            "O 0 fica no começo do que está desenhado."
        );
        assert_eq!(
            aviso_do_realista(true),
            "O modo Realista não mostra o corte."
        );
        assert_eq!(aviso_do_realista(false), "");
    }

    #[test]
    fn botao_corte_tem_as_quatro_combinacoes() {
        assert_eq!(acao_do_botao(false, false), AcaoDoBotao::Ligar);
        assert_eq!(acao_do_botao(false, true), AcaoDoBotao::Ligar);
        assert_eq!(acao_do_botao(true, false), AcaoDoBotao::MostrarNa3d);
        assert_eq!(acao_do_botao(true, true), AcaoDoBotao::AbrirOuRecolher);
    }

    #[test]
    fn posicao_digitada_aceita_ponto_de_milhar_e_recusa_o_que_passa_do_limite() {
        assert_eq!(posicao_do_texto("1500"), Some(1500.0));
        assert_eq!(posicao_do_texto("1.500"), Some(1500.0));
        assert_eq!(posicao_do_texto("1.500,5"), Some(1500.5));
        assert_eq!(posicao_do_texto("12.5"), Some(12.5));
        assert_eq!(posicao_do_texto("1000000"), Some(1_000_000.0));
        assert_eq!(posicao_do_texto("1000001"), None);
        assert_eq!(posicao_do_texto("-1000001"), None);
        assert_eq!(posicao_do_texto("abc"), None);
        assert_eq!(posicao_do_texto(""), None);
    }

    #[test]
    #[cfg(debug_assertions)]
    fn gancho_aceita_as_direcoes_e_a_recolhida() {
        assert_eq!(gancho_do_texto("1").direcao, None);
        assert_eq!(
            gancho_do_texto("frente").direcao,
            Some(DirecaoDoCorte::DeFrente)
        );
        assert_eq!(
            gancho_do_texto("lado").direcao,
            Some(DirecaoDoCorte::DeLado)
        );
        assert_eq!(
            gancho_do_texto("inclinado").direcao,
            Some(DirecaoDoCorte::Inclinado)
        );
        assert!(gancho_do_texto("recolhida").recolhida);
        assert!(!gancho_do_texto("deitado").recolhida);
    }
}
