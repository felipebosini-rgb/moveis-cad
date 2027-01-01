//! A tela do encaixe da referência do arquiteto na obra (B2a2-b/e): o painel `PainelDoEncaixe` (em `encaixe.slint`)
//! guia os quatro cliques, mostra a sobra, a diferença de planta e de altura, a base em relação ao piso e confirma.
//! A conta e o estado moram no `editor` (`sessao::encaixar`); aqui se traduz cada botão numa chamada da sessão e se
//! espelha o que ela diz. As funções de texto são puras: o teste as lê sem janela.

use editor::encaixe_da_referencia::RESIDUO_SEM_AVISO_MM;
use editor::sessao::TirarDoArquiteto;
use editor::sessao::encaixar::{ErroDeEncaixar, PassoDoEncaixe, SituacaoDoEncaixe};
use editor::{Ferramenta, Item, Sessao};
use modelo::{Id, Remessa};
use slint::{ComponentHandle, SharedString};

use crate::acervo_tela::milhar;
use crate::arquivo_ui::Ctx;
use crate::decoracao_ui::ler_graus;
use crate::{EncaixeUi, Estado, Janela};

const SEM_REFERENCIA: &str = "selecione o modelo do arquiteto.";
const CONFIRMAR: &str = "Confirmar e travar";
/// O que a barra diz quando o Travar aqui acha uma medida digitada e não aplicada.
pub(crate) const MEDIDA_PENDENTE: &str = "Há uma medida digitada sem Enter, que não foi aplicada. Tecle Enter no campo para aplicar, ou clique em \"Travar aqui\" de novo.";
const PARA_CONTINUAR: &str = "Escolha \"Continuar\" para voltar aos cliques. ";
/// Até aqui a base conta como no piso (mm).
const TOLERANCIA_DO_PISO_MM: f64 = 5.0;
pub(crate) const SOBRA_ALTA: &str =
    "Os pontos não batem. Confira os cliques ou confirme assim mesmo.";
pub(crate) const DE_NOVO: &str = "Encaixar de novo muda as diferenças de posição da conferência.";

/// O texto do passo que pede o próximo clique.
pub fn texto_do_passo(passo: PassoDoEncaixe) -> &'static str {
    match passo {
        PassoDoEncaixe::ModeloA => "1 de 4. Clique num canto do modelo do arquiteto.",
        PassoDoEncaixe::ObraA => "2 de 4. Clique no lugar desse canto na obra.",
        PassoDoEncaixe::ModeloB => {
            "3 de 4. Clique em outro canto do modelo, o mais longe que puder. Se já sabe o giro, digite abaixo."
        }
        PassoDoEncaixe::ObraB => "4 de 4. Clique no lugar desse segundo canto na obra.",
        PassoDoEncaixe::Pronto => "Confira o contorno azul. Se está certo, confirme.",
    }
}

/// O passo mostrado: com a ferramenta fora de Encaixar, o texto ganha a instrução de voltar com o Continuar.
pub fn passo_mostrado(s: &SituacaoDoEncaixe) -> String {
    if s.parado {
        format!("{PARA_CONTINUAR}{}", texto_do_passo(s.passo))
    } else if matches!(s.passo, PassoDoEncaixe::ObraA | PassoDoEncaixe::ObraB) {
        // B2c2-b: nos passos da obra, a remessa do encaixe sai da vista (ver `vista_da_referencia.rs`).
        format!(
            "{} O modelo do arquiteto fica escondido neste passo.",
            texto_do_passo(s.passo)
        )
    } else {
        texto_do_passo(s.passo).to_owned()
    }
}

/// A sobra passa do limite do `editor` (`RESIDUO_SEM_AVISO_MM`, maior que): é o único lugar que decide isso.
fn sobra_acima_do_limite(s: &SituacaoDoEncaixe) -> bool {
    s.calculado
        .is_some_and(|c| c.residuo_mm > RESIDUO_SEM_AVISO_MM)
}

/// Um número de milímetros com um decimal, vírgula e ponto de milhar: "2,3", "1.000,0", "12.345,6".
fn texto_mm(mm: f64) -> String {
    let decimos = (mm.max(0.0) * 10.0).round() as u64;
    format!("{},{}", milhar(decimos / 10), decimos % 10)
}

/// As medidas do encaixe calculado. Sobra até o limite: a diferença. Acima dele: a frase de planta (se a diferença
/// em planta passa do limite) e a de altura (se o desnível passa); as duas quando nenhuma passa sozinha. Pelo giro
/// digitado as duas distâncias vêm zero e o texto é vazio.
pub fn medidas(s: &SituacaoDoEncaixe) -> String {
    let Some(c) = s.calculado else {
        return String::new();
    };
    if c.distancia_no_arquivo == 0.0 && c.distancia_na_obra == 0.0 {
        return String::new();
    }
    if !sobra_acima_do_limite(s) {
        return format!(
            "Diferença entre os dois pontos: {} mm.",
            texto_mm(c.residuo_mm)
        );
    }
    let planta_passa = (c.distancia_na_obra - c.distancia_no_arquivo).abs() > RESIDUO_SEM_AVISO_MM;
    let altura_passa = c.desnivel_mm.abs() > RESIDUO_SEM_AVISO_MM;
    let mut frases = Vec::new();
    if planta_passa || !altura_passa {
        frases.push(format!(
            "Entre os dois pontos: {} mm no modelo e {} mm na obra.",
            texto_mm(c.distancia_no_arquivo),
            texto_mm(c.distancia_na_obra)
        ));
    }
    if altura_passa || !planta_passa {
        let lado = if c.desnivel_mm > 0.0 { "alto" } else { "baixo" };
        frases.push(format!(
            "O segundo ponto ficou {} mm mais {lado} na obra que no modelo.",
            texto_mm(c.desnivel_mm.abs())
        ));
    }
    frases.join(" ")
}

/// A base do modelo em relação ao piso do ambiente, só em Pronto. Positivo é acima do piso.
pub fn base_texto(s: &SituacaoDoEncaixe) -> String {
    if s.passo != PassoDoEncaixe::Pronto {
        return String::new();
    }
    let Some(base) = s.base_ao_piso_mm else {
        return String::new();
    };
    if base.abs() <= TOLERANCIA_DO_PISO_MM {
        return "A base do modelo fica no piso.".to_owned();
    }
    let lado = if base > 0.0 { "acima" } else { "abaixo" };
    format!(
        "A base do modelo fica {} mm {lado} do piso.",
        texto_mm(base.abs())
    )
}

/// O quadro laranja: a sobra acima do limite e, em Pronto com a referência já encaixada, o aviso de encaixar de
/// novo. Os dois juntos, separados por espaço; sem nenhum, vazio.
pub fn aviso(s: &SituacaoDoEncaixe) -> String {
    let mut partes = Vec::new();
    if sobra_acima_do_limite(s) {
        partes.push(SOBRA_ALTA);
    }
    if s.passo == PassoDoEncaixe::Pronto && s.ja_encaixada {
        partes.push(DE_NOVO);
    }
    partes.join(" ")
}

/// O texto do botão de confirmar: com a sobra acima do limite, mostra a diferença que vai ser aceita.
pub fn texto_do_confirmar(s: &SituacaoDoEncaixe) -> String {
    match s.calculado {
        Some(c) if sobra_acima_do_limite(s) => {
            format!("Confirmar com {} mm de diferença", texto_mm(c.residuo_mm))
        }
        _ => CONFIRMAR.to_owned(),
    }
}

/// O campo Giro aparece do segundo par de pontos em diante.
pub fn pode_girar(passo: PassoDoEncaixe) -> bool {
    matches!(
        passo,
        PassoDoEncaixe::ModeloB | PassoDoEncaixe::ObraB | PassoDoEncaixe::Pronto
    )
}

/// O botão Voltar um ponto aparece em todo passo menos o primeiro.
pub fn pode_voltar(passo: PassoDoEncaixe) -> bool {
    passo != PassoDoEncaixe::ModeloA
}

/// Só em Pronto há o que confirmar.
pub fn pode_confirmar(passo: PassoDoEncaixe) -> bool {
    passo == PassoDoEncaixe::Pronto
}

/// Centésimos de grau, de 0 a 360 (360 vira 0): a forma de comparar giros, sem erro de texto.
fn centesimos_do_giro(graus: f64) -> i64 {
    ((graus * 100.0).round() as i64).rem_euclid(36_000)
}

/// Um giro em graus como o campo mostra: até dois decimais, vírgula, sem zero à direita, no intervalo de 0 a 360
/// (360 vira 0). "37", "37,5", "37,13"; −0,001 e 359,999 viram "0".
pub fn giro_texto(graus: f64) -> String {
    let centesimos = centesimos_do_giro(graus);
    let inteiro = centesimos / 100;
    let centesimo = centesimos % 100;
    if centesimo == 0 {
        format!("{inteiro}")
    } else if centesimo % 10 == 0 {
        format!("{inteiro},{}", centesimo / 10)
    } else {
        format!("{inteiro},{centesimo:02}")
    }
}

/// O giro no campo: o do cálculo se há, senão o giro atual da malha.
pub fn giro_mostrado(s: &SituacaoDoEncaixe) -> String {
    giro_texto(s.calculado.map_or(s.giro_atual, |c| c.giro_graus))
}

/// Se o texto digitado no Giro é outro giro que o mostrado. Compara números, não texto: "37,13", "37.13°" e
/// " 37,13 " são o mesmo giro, e "360" é "0". Texto inválido conta como mudança.
pub fn giro_digitado_muda(s: &SituacaoDoEncaixe, texto: &str) -> bool {
    let mostrado = s.calculado.map_or(s.giro_atual, |c| c.giro_graus);
    match ler_graus(texto) {
        Ok(graus) => centesimos_do_giro(graus) != centesimos_do_giro(mostrado),
        Err(_) => true,
    }
}

/// Se o Confirmar só deve aplicar o giro digitado, sem gravar: o texto muda o giro que ainda não foi aplicado.
pub fn giro_pendente(s: &SituacaoDoEncaixe, digitado: &str) -> bool {
    giro_digitado_muda(s, digitado)
}

/// Se a referência já está encaixada e travada, como o `editor` grava.
#[cfg(test)]
pub(crate) fn ja_encaixada_da(r: &Remessa) -> bool {
    r.travada && r.encaixe.is_some()
}

/// A remessa da decoração selecionada: o id, se tem encaixe gravado, se está travada e o nome do arquivo.
struct Selecionada {
    id: Id<Remessa>,
    encaixada: bool,
    travada: bool,
    /// Sem desenho (a remessa não tem malha): o painel só deixa tirar da obra.
    sem_desenho: bool,
    nome: String,
}

fn remessa_da_selecao(s: &Sessao) -> Option<Selecionada> {
    // Com o painel "Modelo do arquiteto" aberto, vale a remessa dele (B3a-b). Dentro da edição de um móvel ou de um
    // objeto livre, a remessa do painel não vale: segue a regra da seleção (A2).
    if let Some(aberto) = s
        .blocos_abertos()
        .filter(|_| s.editando_livre().is_none() && s.edicao_do_movel().is_none())
    {
        let remessa = s.projeto().remessas().obter(aberto.remessa)?;
        return Some(selecionada_de(aberto.remessa, remessa));
    }
    let mut itens = s.selecao().itens();
    let malha = match (itens.next(), itens.next()) {
        (Some(Item::Decoracao(id)), None) => id,
        _ => return None,
    };
    let (id, remessa) = s.projeto().remessa_da_malha(malha)?;
    Some(selecionada_de(id, remessa))
}

/// A remessa como a tela a lê: o id, se está encaixada e travada, se tem desenho e o nome do arquivo.
fn selecionada_de(id: Id<Remessa>, remessa: &Remessa) -> Selecionada {
    Selecionada {
        id,
        encaixada: remessa.encaixe.is_some(),
        travada: remessa.travada,
        sem_desenho: remessa.malha.is_none(),
        nome: remessa.arquivo.nome.clone(),
    }
}

/// Aplica o giro digitado no campo, pelo mesmo caminho do Enter. Texto inválido é recusado com a mensagem.
fn aplicar_giro_digitado(s: &mut Sessao, texto: &str) -> Result<(), String> {
    let giro = ler_graus(texto)?;
    s.encaixar_pelo_giro(giro).map_err(|erro| erro.to_string())
}

/// O Confirmar da tela. Com um giro digitado ainda não aplicado, só aplica o giro e não grava: o próximo clique
/// grava. Devolve se o encaixe foi gravado.
pub(crate) fn confirmar_pela_tela(s: &mut Sessao, digitado: &str) -> Result<bool, String> {
    if s.encaixando()
        .is_some_and(|em_curso| giro_pendente(&em_curso, digitado))
    {
        aplicar_giro_digitado(s, digitado)?;
        s.definir_mensagem("Giro aplicado. Confira o contorno azul e confirme.".to_owned());
        return Ok(false);
    }
    let aceita = s.encaixando().as_ref().is_some_and(sobra_acima_do_limite);
    match s.confirmar_encaixe(aceita) {
        Ok(()) => Ok(true),
        // A sobra pede confirmação: não é erro, e nada foi gravado.
        Err(ErroDeEncaixar::PrecisaConfirmar { .. }) => Ok(false),
        Err(erro) => Err(erro.to_string()),
    }
}

/// Faz uma ação de botão do encaixe e devolve o teclado à vista 3D, depois de soltar o estado (A3b). Só o giro não
/// passa por aqui: o teclado fica no campo dele.
fn com_foco(ctx: &Ctx, acao: impl FnOnce(&Janela, &mut Estado)) {
    ctx.com_estado_e_janela(acao);
    crate::modelo_arquiteto_ui::devolver_foco(ctx);
}

/// Liga os botões do painel: começar, o giro (Enter), voltar, confirmar, cancelar e continuar.
pub fn ligar(ctx: &Ctx) {
    // O painel "Modelo do arquiteto" liga junto com o encaixe (B3a-b).
    crate::modelo_arquiteto_ui::ligar(ctx);
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<EncaixeUi>();
    {
        let ctx = ctx.clone();
        ui.on_comecar(move || {
            com_foco(&ctx, |app, e| {
                let resultado = match remessa_da_selecao(&e.projeto.sessao) {
                    Some(sel) => e
                        .projeto
                        .sessao
                        .comecar_a_encaixar(sel.id)
                        .map_err(|erro| erro.to_string()),
                    None => Err(SEM_REFERENCIA.to_owned()),
                };
                // Começar leva para a vista 3D, onde se clica; a recusa não troca de aba.
                if resultado.is_ok() && !crate::corte_3d::vista_3d_na_tela(e) {
                    crate::trocar_de_aba(app, e, editor::Aba::Vista3d);
                }
                concluir(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_giro(move |texto| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = match e.projeto.sessao.encaixando() {
                    // Enter sem mudar o giro: no passo de girar aceita o giro atual por inteiro; nos outros, não faz nada.
                    Some(em_curso) if !giro_digitado_muda(&em_curso, texto.as_str()) => {
                        if em_curso.passo != PassoDoEncaixe::ModeloB {
                            return;
                        }
                        e.projeto
                            .sessao
                            .encaixar_pelo_giro(em_curso.giro_atual)
                            .map_err(|erro| erro.to_string())
                    }
                    _ => aplicar_giro_digitado(&mut e.projeto.sessao, texto.as_str()),
                };
                concluir(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_voltar(move || {
            com_foco(&ctx, |app, e| {
                e.projeto.sessao.voltar_um_ponto_do_encaixe();
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar(move || {
            com_foco(&ctx, |app, e| {
                let digitado = app.global::<EncaixeUi>().get_giro_digitado();
                let resultado =
                    confirmar_pela_tela(&mut e.projeto.sessao, digitado.as_str()).map(|_| ());
                concluir(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_cancelar(move || {
            com_foco(&ctx, |app, e| {
                e.projeto.sessao.cancelar_encaixe();
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_continuar(move || {
            com_foco(&ctx, |app, e| {
                e.projeto.sessao.definir_ferramenta(Ferramenta::Encaixar);
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_travar(move || {
            com_foco(&ctx, |app, e| {
                let resultado = remessa_ou_erro(&e.projeto.sessao).and_then(|remessa| {
                    e.projeto
                        .sessao
                        .travar_do_arquiteto(remessa)
                        .map_err(|erro| erro.to_string())
                });
                concluir_trava(app, e, "travar", resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_travar_pendente(move || {
            com_foco(&ctx, |app, e| {
                e.projeto
                    .sessao
                    .definir_mensagem(MEDIDA_PENDENTE.to_owned());
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_destravar(move || {
            com_foco(&ctx, |app, e| {
                let resultado = remessa_ou_erro(&e.projeto.sessao).and_then(|remessa| {
                    e.projeto
                        .sessao
                        .destravar_do_arquiteto(remessa)
                        .map_err(|erro| erro.to_string())
                });
                concluir_trava(app, e, "destravar", resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_tirar_desenho(move |tirar_id: SharedString| {
            com_foco(&ctx, |app, e| {
                let resultado =
                    remessa_do_quadro(&e.projeto.sessao, tirar_id.as_str()).and_then(|remessa| {
                        e.projeto
                            .sessao
                            .tirar_do_arquiteto(remessa, TirarDoArquiteto::SoODesenho)
                            .map_err(|erro| erro.to_string())
                    });
                concluir_trava(app, e, "tirar", resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_tirar_tudo(move |tirar_id: SharedString| {
            com_foco(&ctx, |app, e| {
                let resultado =
                    remessa_do_quadro(&e.projeto.sessao, tirar_id.as_str()).and_then(|remessa| {
                        e.projeto
                            .sessao
                            .tirar_do_arquiteto(remessa, TirarDoArquiteto::Tudo)
                            .map_err(|erro| erro.to_string())
                    });
                concluir_trava(app, e, "tirar", resultado);
            });
        });
    }
}

/// A remessa que o quadro de tirar abriu, se ela ainda é a da seleção. Compara o id, não o nome: dois arquivos com o
/// mesmo nome são remessas diferentes. Senão, a recusa com o motivo.
pub(crate) fn remessa_do_quadro(s: &Sessao, tirar_id: &str) -> Result<Id<Remessa>, String> {
    match remessa_da_selecao(s) {
        Some(sel) if sel.id.to_string() == tirar_id => Ok(sel.id),
        _ => Err(SEM_REFERENCIA.to_owned()),
    }
}

/// A remessa da seleção, ou a recusa com o motivo (nenhuma referência selecionada).
fn remessa_ou_erro(s: &Sessao) -> Result<Id<Remessa>, String> {
    remessa_da_selecao(s)
        .map(|sel| sel.id)
        .ok_or_else(|| SEM_REFERENCIA.to_owned())
}

/// A recusa de travar, destravar ou tirar o modelo do arquiteto vai para a barra de status, com o motivo.
fn concluir_trava(app: &Janela, e: &mut Estado, acao: &str, resultado: Result<(), String>) {
    if let Err(motivo) = resultado {
        e.projeto
            .sessao
            .definir_mensagem(texto_da_recusa(acao, &motivo));
    }
    crate::redesenhar(app, e);
}

/// O texto da barra quando travar, destravar ou tirar o modelo do arquiteto é recusado: o motivo do `editor`.
pub(crate) fn texto_da_recusa(acao: &str, motivo: &str) -> String {
    format!("Não foi possível {acao} o modelo do arquiteto: {motivo}")
}

/// Uma recusa vai para a barra de status (a sessão já não mudou nada); o desenho segue.
fn concluir(app: &Janela, e: &mut Estado, resultado: Result<(), String>) {
    if let Err(motivo) = resultado {
        e.projeto
            .sessao
            .definir_mensagem(format!("Não foi possível encaixar: {motivo}"));
    }
    crate::redesenhar(app, e);
}

/// O espelho da sincronização (`main.rs`, `sincronizar`): o da quarentena e o do encaixe, juntos.
pub fn espelhar_com_quarentena(app: &Janela, s: &Sessao) {
    crate::quarentena_ui::espelhar(app, s);
    espelhar(app, s);
}

/// Espelha o painel: fora do encaixe, com a referência selecionada, o botão; no encaixe, os passos. Cada texto só
/// muda quando o valor muda. A versão sobe quando o giro ou o passo muda (o campo digitado volta ao valor).
pub fn espelhar(app: &Janela, s: &Sessao) {
    let ui = app.global::<EncaixeUi>();
    let em_curso = s.encaixando();
    let selecao = remessa_da_selecao(s);
    let referencia = em_curso.is_some() || selecao.is_some();
    let travada = selecao.as_ref().is_some_and(|sel| sel.travada);
    let ja_encaixada = match &em_curso {
        Some(situacao) => situacao.ja_encaixada,
        None => selecao.as_ref().is_some_and(|sel| sel.encaixada),
    };
    let nome = selecao
        .as_ref()
        .map(|sel| sel.nome.clone())
        .unwrap_or_default();
    let remessa_id = selecao
        .as_ref()
        .map(|sel| sel.id.to_string())
        .unwrap_or_default();
    let encaixando = em_curso.is_some();
    let passo = em_curso.as_ref().map(passo_mostrado).unwrap_or_default();
    let medidas_texto = em_curso.as_ref().map(medidas).unwrap_or_default();
    let base = em_curso.as_ref().map(base_texto).unwrap_or_default();
    let aviso_texto = em_curso.as_ref().map(aviso).unwrap_or_default();
    let giro = em_curso.as_ref().map(giro_mostrado).unwrap_or_default();
    let pode_g = em_curso.as_ref().is_some_and(|s| pode_girar(s.passo));
    let pode_c = em_curso.as_ref().is_some_and(|s| pode_confirmar(s.passo));
    let pode_v = em_curso.as_ref().is_some_and(|s| pode_voltar(s.passo));
    let confirmar = em_curso
        .as_ref()
        .map(texto_do_confirmar)
        .unwrap_or_default();
    let parado = em_curso.as_ref().is_some_and(|s| s.parado);
    let mudou_passo = ui.get_passo_texto().as_str() != passo;
    let mudou_giro = ui.get_giro().as_str() != giro;

    // O quadro de tirar fecha quando o encaixe começa ou a remessa selecionada muda (pelo id, não pelo nome).
    if em_curso.is_some() || ui.get_remessa_id().as_str() != remessa_id {
        ui.set_confirmando_tirar(false);
    }
    ui.set_travada(travada);
    ui.set_nome(nome.into());
    ui.set_remessa_id(remessa_id.into());
    ui.set_referencia(referencia);
    ui.set_encaixando(encaixando);
    ui.set_ja_encaixada(ja_encaixada);
    ui.set_passo_texto(passo.into());
    ui.set_medidas_texto(medidas_texto.into());
    ui.set_base_texto(base.into());
    ui.set_aviso_texto(aviso_texto.into());
    ui.set_pode_girar(pode_g);
    ui.set_giro(giro.into());
    ui.set_pode_confirmar(pode_c);
    ui.set_confirmar_texto(confirmar.into());
    ui.set_pode_voltar(pode_v);
    ui.set_parado(parado);
    ui.set_sem_desenho(selecao.as_ref().is_some_and(|sel| sel.sem_desenho));
    if mudou_passo || mudou_giro {
        ui.set_versao(ui.get_versao().wrapping_add(1));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::encaixe_da_referencia::EncaixeCalculado;
    use modelo::Transformacao;

    fn situacao(
        passo: PassoDoEncaixe,
        calculado: Option<EncaixeCalculado>,
        ja_encaixada: bool,
        parado: bool,
    ) -> SituacaoDoEncaixe {
        SituacaoDoEncaixe {
            remessa: Id::novo(),
            nome: "Arquiteto".into(),
            passo,
            giro_atual: 0.0,
            calculado,
            ja_encaixada,
            parado,
            base_ao_piso_mm: None,
        }
    }

    /// Uma conta com a sobra dada, as distâncias em planta (mm) e o desnível (0 = mesma altura).
    fn conta(residuo: f64, no_arquivo: f64, na_obra: f64) -> Option<EncaixeCalculado> {
        conta_com_desnivel(residuo, no_arquivo, na_obra, 0.0)
    }

    fn conta_com_desnivel(
        residuo: f64,
        no_arquivo: f64,
        na_obra: f64,
        desnivel_mm: f64,
    ) -> Option<EncaixeCalculado> {
        Some(EncaixeCalculado {
            encaixe: Transformacao::identidade(),
            giro_graus: 0.0,
            residuo_mm: residuo,
            distancia_no_arquivo: no_arquivo,
            distancia_na_obra: na_obra,
            desnivel_mm,
        })
    }

    /// A conta com a sobra de verdade: a planta e o desnível compõem a sobra (o residuo é a hipotenusa).
    fn conta_3d(no_arquivo: f64, na_obra: f64, desnivel_mm: f64) -> Option<EncaixeCalculado> {
        let planta = (na_obra - no_arquivo).abs();
        conta_com_desnivel(planta.hypot(desnivel_mm), no_arquivo, na_obra, desnivel_mm)
    }

    #[test]
    fn so_os_passos_da_obra_dizem_que_o_modelo_fica_escondido() {
        const FRASE: &str = " O modelo do arquiteto fica escondido neste passo.";
        let obra_b = situacao(PassoDoEncaixe::ObraB, None, false, false);
        assert_eq!(
            passo_mostrado(&obra_b),
            format!("{}{FRASE}", texto_do_passo(PassoDoEncaixe::ObraB))
        );
        for passo in [
            PassoDoEncaixe::ModeloA,
            PassoDoEncaixe::ModeloB,
            PassoDoEncaixe::Pronto,
        ] {
            let s = situacao(passo, None, false, false);
            assert_eq!(passo_mostrado(&s), texto_do_passo(passo), "passo {passo:?}");
        }
        // Parado, a frase não entra, mesmo na obra.
        let parado = situacao(PassoDoEncaixe::ObraA, None, false, true);
        assert!(!passo_mostrado(&parado).contains("escondido"));
    }

    #[test]
    fn cada_passo_tem_o_texto_do_guia() {
        assert_eq!(
            texto_do_passo(PassoDoEncaixe::ModeloA),
            "1 de 4. Clique num canto do modelo do arquiteto."
        );
        assert_eq!(
            texto_do_passo(PassoDoEncaixe::ObraA),
            "2 de 4. Clique no lugar desse canto na obra."
        );
        assert_eq!(
            texto_do_passo(PassoDoEncaixe::ModeloB),
            "3 de 4. Clique em outro canto do modelo, o mais longe que puder. Se já sabe o giro, digite abaixo."
        );
        assert_eq!(
            texto_do_passo(PassoDoEncaixe::ObraB),
            "4 de 4. Clique no lugar desse segundo canto na obra."
        );
        assert_eq!(
            texto_do_passo(PassoDoEncaixe::Pronto),
            "Confira o contorno azul. Se está certo, confirme."
        );
    }

    #[test]
    fn fora_da_ferramenta_o_passo_ganha_a_instrucao_do_continuar() {
        let s = situacao(PassoDoEncaixe::ObraA, None, false, true);
        assert_eq!(
            passo_mostrado(&s),
            "Escolha \"Continuar\" para voltar aos cliques. 2 de 4. Clique no lugar desse canto na obra."
        );
        let s = situacao(PassoDoEncaixe::ObraA, None, false, false);
        assert_eq!(
            passo_mostrado(&s),
            "2 de 4. Clique no lugar desse canto na obra. O modelo do arquiteto fica escondido neste passo."
        );
    }

    #[test]
    fn medidas_com_sobra_zero_e_com_2_34_mostram_a_diferenca_com_um_decimal() {
        let zero = situacao(
            PassoDoEncaixe::Pronto,
            conta(0.0, 3600.0, 3600.0),
            false,
            false,
        );
        assert_eq!(medidas(&zero), "Diferença entre os dois pontos: 0,0 mm.");
        let dois = situacao(
            PassoDoEncaixe::Pronto,
            conta(2.34, 3600.0, 3597.66),
            false,
            false,
        );
        assert_eq!(medidas(&dois), "Diferença entre os dois pontos: 2,3 mm.");
    }

    #[test]
    fn medidas_com_sobra_no_limite_de_cinco_ainda_mostram_a_diferenca() {
        let s = situacao(
            PassoDoEncaixe::Pronto,
            conta(5.0, 3600.0, 3595.0),
            false,
            false,
        );
        assert_eq!(medidas(&s), "Diferença entre os dois pontos: 5,0 mm.");
        assert_eq!(aviso(&s), "");
    }

    #[test]
    fn medidas_so_de_planta_quando_so_a_planta_passa_do_limite() {
        let s = situacao(
            PassoDoEncaixe::Pronto,
            conta(5.1, 3600.0, 3594.9),
            false,
            false,
        );
        assert_eq!(
            medidas(&s),
            "Entre os dois pontos: 3.600,0 mm no modelo e 3.594,9 mm na obra."
        );
        assert_eq!(aviso(&s), SOBRA_ALTA);
    }

    #[test]
    fn medidas_so_de_altura_dizem_se_o_segundo_ponto_ficou_mais_alto() {
        let s = situacao(
            PassoDoEncaixe::Pronto,
            conta_3d(3600.0, 3600.0, 100.0),
            false,
            false,
        );
        assert_eq!(
            medidas(&s),
            "O segundo ponto ficou 100,0 mm mais alto na obra que no modelo."
        );
    }

    #[test]
    fn a_altura_negativa_diz_mais_baixo() {
        let s = situacao(
            PassoDoEncaixe::Pronto,
            conta_3d(3600.0, 3600.0, -100.0),
            false,
            false,
        );
        assert_eq!(
            medidas(&s),
            "O segundo ponto ficou 100,0 mm mais baixo na obra que no modelo."
        );
    }

    #[test]
    fn planta_e_altura_juntas_quando_as_duas_passam_do_limite() {
        let s = situacao(
            PassoDoEncaixe::Pronto,
            conta_3d(3600.0, 3590.0, 100.0),
            false,
            false,
        );
        assert_eq!(
            medidas(&s),
            "Entre os dois pontos: 3.600,0 mm no modelo e 3.590,0 mm na obra. O segundo ponto ficou 100,0 mm mais alto na obra que no modelo."
        );
    }

    #[test]
    fn as_duas_quando_nenhuma_passa_sozinha() {
        let s = situacao(
            PassoDoEncaixe::Pronto,
            conta_3d(3600.0, 3596.0, 4.0),
            false,
            false,
        );
        assert!(sobra_acima_do_limite(&s), "a sobra 5,7 passa do limite");
        assert_eq!(
            medidas(&s),
            "Entre os dois pontos: 3.600,0 mm no modelo e 3.596,0 mm na obra. O segundo ponto ficou 4,0 mm mais alto na obra que no modelo."
        );
    }

    #[test]
    fn pelo_giro_ou_sem_calculo_as_medidas_ficam_vazias() {
        let pelo_giro = situacao(PassoDoEncaixe::Pronto, conta(0.0, 0.0, 0.0), false, false);
        assert_eq!(medidas(&pelo_giro), "");
        let sem_calculo = situacao(PassoDoEncaixe::ModeloB, None, false, false);
        assert_eq!(medidas(&sem_calculo), "");
    }

    #[test]
    fn o_numero_tem_um_decimal_virgula_e_ponto_de_milhar() {
        assert_eq!(texto_mm(0.0), "0,0");
        assert_eq!(texto_mm(2.34), "2,3");
        assert_eq!(texto_mm(999.95), "1.000,0");
        assert_eq!(texto_mm(12345.6), "12.345,6");
    }

    #[test]
    fn o_giro_tem_dois_decimais_sem_zero_a_direita() {
        assert_eq!(giro_texto(37.0), "37");
        assert_eq!(giro_texto(37.5), "37,5");
        assert_eq!(giro_texto(37.126), "37,13");
        assert_eq!(giro_texto(-0.001), "0");
        assert_eq!(giro_texto(359.999), "0");
        assert_eq!(giro_texto(-90.0), "270");
    }

    #[test]
    fn a_base_fala_do_piso_so_em_pronto() {
        let mut acima = situacao(PassoDoEncaixe::Pronto, conta(0.0, 0.0, 0.0), false, false);
        acima.base_ao_piso_mm = Some(150.0);
        assert_eq!(
            base_texto(&acima),
            "A base do modelo fica 150,0 mm acima do piso."
        );
        acima.base_ao_piso_mm = Some(-150.0);
        assert_eq!(
            base_texto(&acima),
            "A base do modelo fica 150,0 mm abaixo do piso."
        );
        acima.base_ao_piso_mm = Some(3.0);
        assert_eq!(base_texto(&acima), "A base do modelo fica no piso.");
        acima.passo = PassoDoEncaixe::ObraB;
        acima.base_ao_piso_mm = Some(150.0);
        assert_eq!(base_texto(&acima), "", "fora de Pronto não há base");
        let sem_base = situacao(PassoDoEncaixe::Pronto, conta(0.0, 0.0, 0.0), false, false);
        assert_eq!(base_texto(&sem_base), "");
    }

    #[test]
    fn o_giro_digitado_compara_numeros_e_nao_texto() {
        let mut pronto = situacao(PassoDoEncaixe::Pronto, conta(0.0, 0.0, 0.0), false, false);
        pronto.calculado.as_mut().expect("calculado").giro_graus = 37.13;
        for igual in ["37,13", "37.13", "37,13°", " 37,13 "] {
            assert!(
                !giro_digitado_muda(&pronto, igual),
                "{igual:?} é o mesmo giro"
            );
        }
        assert!(giro_digitado_muda(&pronto, "37,14"), "outro giro muda");
        assert!(
            giro_digitado_muda(&pronto, "abc"),
            "texto inválido conta como mudança"
        );
        assert!(
            giro_digitado_muda(&pronto, ""),
            "campo vazio conta como mudança"
        );
        let mut zero = situacao(PassoDoEncaixe::Pronto, conta(0.0, 0.0, 0.0), false, false);
        zero.calculado.as_mut().expect("calculado").giro_graus = 0.0;
        assert!(!giro_digitado_muda(&zero, "360"), "360 é o mesmo que 0");
        assert!(
            !giro_digitado_muda(&zero, "-0,001"),
            "−0,001 arredonda para 0"
        );
    }

    #[test]
    fn no_passo_de_girar_o_mesmo_giro_nao_muda_e_o_texto_novo_muda() {
        let mut no_passo_3 = situacao(PassoDoEncaixe::ModeloB, conta(0.0, 0.0, 0.0), false, false);
        no_passo_3.calculado.as_mut().expect("calculado").giro_graus = 37.5;
        assert!(
            !giro_digitado_muda(&no_passo_3, "37,5"),
            "o mesmo giro não muda"
        );
        assert!(giro_digitado_muda(&no_passo_3, "38"), "outro giro muda");
        let sem_calculo = situacao(PassoDoEncaixe::Pronto, None, false, false);
        assert!(
            giro_digitado_muda(&sem_calculo, "37,5"),
            "sem cálculo dos pontos, vale"
        );
    }

    #[test]
    fn o_giro_pendente_e_o_giro_digitado_que_muda_o_encaixe() {
        let mut pronto = situacao(PassoDoEncaixe::Pronto, conta(0.0, 0.0, 0.0), false, false);
        pronto.calculado.as_mut().expect("calculado").giro_graus = 37.13;
        assert!(giro_pendente(&pronto, "270"), "270 ainda não foi aplicado");
        assert!(
            !giro_pendente(&pronto, "37,13"),
            "o giro já aplicado não fica pendente"
        );
    }

    #[test]
    fn o_aviso_de_encaixar_de_novo_so_vale_em_pronto_e_ja_encaixada() {
        let pronto_ja = situacao(
            PassoDoEncaixe::Pronto,
            conta(2.0, 3600.0, 3598.0),
            true,
            false,
        );
        assert_eq!(aviso(&pronto_ja), DE_NOVO);
        let no_meio_ja = situacao(PassoDoEncaixe::ObraB, None, true, false);
        assert_eq!(aviso(&no_meio_ja), "");
    }

    #[test]
    fn com_sobra_alta_e_ja_encaixada_os_dois_avisos_vao_juntos() {
        let s = situacao(
            PassoDoEncaixe::Pronto,
            conta(10.0, 3600.0, 3590.0),
            true,
            false,
        );
        assert_eq!(aviso(&s), format!("{SOBRA_ALTA} {DE_NOVO}"));
    }

    #[test]
    fn o_botao_de_confirmar_diz_a_diferenca_so_acima_do_limite() {
        let dentro = situacao(
            PassoDoEncaixe::Pronto,
            conta(5.0, 3600.0, 3595.0),
            false,
            false,
        );
        assert_eq!(texto_do_confirmar(&dentro), "Confirmar e travar");
        let acima = situacao(
            PassoDoEncaixe::Pronto,
            conta(10.0, 3600.0, 3590.0),
            false,
            false,
        );
        assert_eq!(
            texto_do_confirmar(&acima),
            "Confirmar com 10,0 mm de diferença"
        );
    }

    #[test]
    fn o_giro_mostrado_e_o_do_calculo_ou_o_atual() {
        let mut com_calculo = situacao(PassoDoEncaixe::Pronto, conta(0.0, 0.0, 0.0), false, false);
        com_calculo
            .calculado
            .as_mut()
            .expect("calculado")
            .giro_graus = 37.5;
        assert_eq!(giro_mostrado(&com_calculo), "37,5");
        let mut sem_calculo = situacao(PassoDoEncaixe::ModeloB, None, false, false);
        sem_calculo.giro_atual = 90.0;
        assert_eq!(giro_mostrado(&sem_calculo), "90");
    }

    #[test]
    fn girar_voltar_e_confirmar_seguem_o_passo() {
        assert!(!pode_girar(PassoDoEncaixe::ModeloA));
        assert!(!pode_girar(PassoDoEncaixe::ObraA));
        assert!(pode_girar(PassoDoEncaixe::ModeloB));
        assert!(pode_girar(PassoDoEncaixe::ObraB));
        assert!(pode_girar(PassoDoEncaixe::Pronto));
        assert!(!pode_voltar(PassoDoEncaixe::ModeloA));
        assert!(pode_voltar(PassoDoEncaixe::ObraA));
        assert!(!pode_confirmar(PassoDoEncaixe::ObraB));
        assert!(pode_confirmar(PassoDoEncaixe::Pronto));
    }
}

#[cfg(test)]
mod testes_da_recusa {
    use super::texto_da_recusa;

    #[test]
    fn a_recusa_de_travar_diz_o_motivo_na_barra() {
        assert_eq!(
            texto_da_recusa("travar", "selecione o modelo do arquiteto."),
            "Não foi possível travar o modelo do arquiteto: selecione o modelo do arquiteto."
        );
        assert_eq!(
            texto_da_recusa("tirar", "x"),
            "Não foi possível tirar o modelo do arquiteto: x"
        );
    }
}
