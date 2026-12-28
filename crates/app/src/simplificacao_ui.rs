//! Bindings da tela de prévia de simplificação de blocos (etapa Q8c) entre `editor::simplificacao_bloco`,
//! o renderizador wgpu (`vista3d::Renderizador`) e a janela Slint (`simplificacao.slint`).

use std::sync::Arc;
use std::time::Duration;

use editor::ErroQuarentena;
use editor::simplificacao_bloco::{
    NivelDeReducao, PedidoDeSimplificacao, PreviaDeSimplificacao, TarefaDeSimplificacao,
    VersaoSimplificada, montar_cena_vista_de_previa,
};
use importador::Acompanhamento;
use importador::cena::Cena;
use modelo::{Id, Projecao, Recurso};
use slint::ComponentHandle;
use vista3d::limite_de_malha::triangulos_em_texto;
use vista3d::{
    CameraVista, CenaVista, FUNDO_MAQUETE, ModoVista, OpcoesDesenho, Renderizador,
    camera_isometrica,
};

use crate::arquivo_ui::Ctx;
use crate::{Estado, Janela, SimplificacaoUi};

/// Intervalo do tique que consulta o progresso e a conclusão da simplificação em segundo plano.
pub const TIQUE: Duration = Duration::from_millis(100);

const AZIMUTE_INICIAL: f64 = 45.0;
const GRAUS_POR_PIXEL: f64 = 0.4;
const ELEVACAO_MAXIMA: f64 = 85.0;
const ZOOM_POR_PASSO: f64 = 1.12;
const ZOOM_MINIMO: f64 = 0.15;
const ZOOM_MAXIMO: f64 = 30.0;

fn elevacao_inicial() -> f64 {
    (1.0f64 / 2.0f64.sqrt()).atan().to_degrees()
}

/// Estado local da janela de prévia de simplificação (não altera o projeto até o usuário aplicar).
pub struct EstadoDaSimplificacao {
    pub aberta: bool,
    recurso: Option<Id<Recurso>>,
    nome_bloco: String,
    cena_importada: Option<Arc<Cena>>,
    mm_por_unidade: Option<f64>,
    nivel: NivelDeReducao,
    cena_original: Option<Arc<CenaVista>>,
    cena_simplificada: Option<Arc<CenaVista>>,
    triangulos_originais: u64,
    previa: Option<PreviaDeSimplificacao>,
    tarefa: Option<TarefaDeSimplificacao>,
    aviso_erro: String,
    azimute: f64,
    elevacao: f64,
    zoom: f64,
    render_original: Option<Renderizador>,
    render_simplificado: Option<Renderizador>,
    versao_original: u64,
    versao_original_gpu: u64,
    versao_simplificado: u64,
    versao_simplificado_gpu: u64,
    suja: bool,
}

impl Default for EstadoDaSimplificacao {
    fn default() -> Self {
        Self {
            aberta: false,
            recurso: None,
            nome_bloco: String::new(),
            cena_importada: None,
            mm_por_unidade: None,
            nivel: NivelDeReducao::Media50,
            cena_original: None,
            cena_simplificada: None,
            triangulos_originais: 0,
            previa: None,
            tarefa: None,
            aviso_erro: String::new(),
            azimute: AZIMUTE_INICIAL,
            elevacao: elevacao_inicial(),
            zoom: 1.0,
            render_original: None,
            render_simplificado: None,
            versao_original: 0,
            versao_original_gpu: 0,
            versao_simplificado: 0,
            versao_simplificado_gpu: 0,
            suja: false,
        }
    }
}

/// Um pedido de aplicação de simplificação, como foi feito: o bloco e o texto do erro máximo. Fica
/// com o trabalho em curso, e a conclusão usa estes dados (não a prévia aberta naquele momento).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoDeAplicacao {
    pub recurso: Id<Recurso>,
    pub nome: String,
    pub texto_erro: String,
}

/// O recado da prévia aberta pela tela de importação: ali ela só mostra, e isto diz onde aplicar.
pub const RECADO_SO_PREVIA: &str = "Esta é só uma prévia. Para usar a versão mais leve: feche, responda «Manter assim», importe e abra «Peso do projeto…» → «Simplificar».";

impl EstadoDaSimplificacao {
    /// A prévia foi aberta pela tela de importação: o bloco ainda não está no projeto, então não há
    /// onde aplicar.
    pub fn so_previa(&self) -> bool {
        self.aberta && self.recurso.is_none()
    }

    /// Conclui, no estado da prévia, a aplicação do bloco de `pedido`, e devolve o texto da barra de
    /// status (que troca a mensagem "Aplicando…" do começo). A prévia só fecha se é a do mesmo bloco:
    /// a aberta agora pode ser a de outro. Uma recusa vai para o aviso dessa prévia (se é a do bloco) e
    /// para a barra, com a prévia aberta ou fechada. Sucesso devolve a barra vazia.
    pub fn concluir(&mut self, pedido: &PedidoDeAplicacao, recusa: Option<&str>) -> String {
        let e_a_do_bloco = self.aberta && self.recurso == Some(pedido.recurso);
        match recusa {
            None => {
                if e_a_do_bloco {
                    self.aberta = false;
                    self.soltar_previa();
                }
                String::new()
            }
            Some(erro) => {
                if e_a_do_bloco {
                    self.aviso_erro = erro.to_owned();
                }
                format!(
                    "Não foi possível aplicar a simplificação de «{}»: {erro}",
                    pedido.nome
                )
            }
        }
    }

    fn camera(&self, aspecto: f64) -> CameraVista {
        let caixa = self
            .cena_original
            .as_ref()
            .map(|c| c.caixa())
            .unwrap_or(vista3d::Caixa3::VAZIA);
        let base = camera_isometrica(&caixa, aspecto);
        let altura = match base.projecao {
            Projecao::Ortogonal { altura } => altura,
            Projecao::Perspectiva { .. } => 2000.0,
        };
        let centro = base.alvo;
        let diagonal = if caixa.e_vazia() {
            2000.0
        } else {
            caixa.diagonal().max(1.0)
        };
        let (az, el) = (self.azimute.to_radians(), self.elevacao.to_radians());
        let para_olho = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
        let distancia = diagonal * 1.5 + 1000.0;
        CameraVista {
            olho: [
                centro[0] + para_olho[0] * distancia,
                centro[1] + para_olho[1] * distancia,
                centro[2] + para_olho[2] * distancia,
            ],
            alvo: centro,
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Ortogonal {
                altura: altura / self.zoom,
            },
            perto: distancia - diagonal,
            longe: distancia + diagonal,
        }
    }

    fn cancelar_tarefa(&mut self) {
        if let Some(tarefa) = self.tarefa.take() {
            tarefa.cancelar();
        }
    }

    /// Solta o que a prévia guardava: as cenas de CPU, os renderizadores (memória de GPU, que na
    /// Intel UHD sai da RAM) e a prévia. Chamado ao fechar e ao aplicar; abrir de novo monta tudo.
    fn soltar_previa(&mut self) {
        self.cancelar_tarefa();
        self.cena_importada = None;
        self.cena_original = None;
        self.cena_simplificada = None;
        self.previa = None;
        self.render_original = None;
        self.render_simplificado = None;
        self.versao_original_gpu = 0;
        self.versao_simplificado_gpu = 0;
        self.triangulos_originais = 0;
    }

    fn iniciar_calculo(&mut self) {
        self.cancelar_tarefa();
        self.previa = None;
        self.cena_simplificada = None;
        self.aviso_erro.clear();
        self.versao_simplificado = self.versao_simplificado.wrapping_add(1);
        self.suja = true;

        if let Some(cena) = self.cena_importada.clone() {
            let acomp = Acompanhamento::default();
            self.tarefa = Some(TarefaDeSimplificacao::iniciar(
                cena,
                self.mm_por_unidade,
                self.nivel,
                acomp,
            ));
        }
    }
}

/// Abre a janela de prévia de simplificação para o recurso escolhido (por exemplo, a partir do
/// painel "Peso do projeto"), iniciando o cálculo em segundo plano no nível padrão de 50%.
pub fn abrir_para_recurso(app: &Janela, e: &mut Estado, recurso: Id<Recurso>) {
    let Some((cena, mm_por_unidade, nome)) =
        e.projeto.sessao.cena_do_recurso_para_simplificar(recurso)
    else {
        e.peso_projeto.mensagem =
            "O modelo deste bloco não está carregado na sessão para simplificação.".to_owned();
        crate::peso_projeto_ui::espelhar(app, e);
        return;
    };
    abrir_previa(app, e, cena, mm_por_unidade, nome, Some(recurso));
}

/// Abre a prévia sobre a cena que está sendo importada (B12 "Ver versão mais leve"). Ainda não há
/// recurso no projeto: a prévia só mostra, sem "Aplicar", e [`RECADO_SO_PREVIA`] diz onde aplicar.
pub fn abrir_para_importacao(
    app: &Janela,
    e: &mut Estado,
    cena: Arc<Cena>,
    mm_por_unidade: Option<f64>,
    nome: String,
) {
    abrir_previa(app, e, cena, mm_por_unidade, nome, None);
}

/// Os dados da prévia "Ver versão mais leve" de uma importação: a cena, a unidade e o nome. A cena já está na
/// unidade da versão limpa (metros, `mm_por_unidade` 1000): a unidade fica `None`, para a prévia usar a da própria
/// cena. Passar a unidade do arquivo original faria a prévia tratar 1 m como 1 mm (mil vezes menor).
pub fn dados_para_a_previa(importacao: &editor::Importacao) -> (Arc<Cena>, Option<f64>, String) {
    (
        Arc::clone(importacao.cena_compartilhada()),
        None,
        importacao.nome().to_owned(),
    )
}

fn abrir_previa(
    app: &Janela,
    e: &mut Estado,
    cena: Arc<Cena>,
    mm_por_unidade: Option<f64>,
    nome: String,
    recurso: Option<Id<Recurso>>,
) {
    let cena_vista_orig = Arc::new(montar_cena_vista_de_previa(&cena, mm_por_unidade));
    let tris_orig: u64 = cena_vista_orig
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();

    let s = &mut e.simplificacao;
    s.cancelar_tarefa();
    s.aberta = true;
    s.recurso = recurso;
    s.nome_bloco = nome;
    s.cena_importada = Some(cena);
    s.mm_por_unidade = mm_por_unidade;
    s.nivel = NivelDeReducao::Media50;
    s.cena_original = Some(cena_vista_orig);
    s.triangulos_originais = tris_orig;
    s.azimute = AZIMUTE_INICIAL;
    s.elevacao = elevacao_inicial();
    s.zoom = 1.0;
    s.versao_original = s.versao_original.wrapping_add(1);
    s.iniciar_calculo();

    espelhar(app, e);
    app.window().request_redraw();
}

/// Solta os recursos de GPU da prévia de simplificação no teardown do renderizador.
pub fn soltar_gpu(e: &mut Estado) {
    e.simplificacao.render_original = None;
    e.simplificacao.render_simplificado = None;
    e.simplificacao.versao_original_gpu = 0;
    e.simplificacao.versao_simplificado_gpu = 0;
}

/// Liga os callbacks da global Slint `SimplificacaoUi` ao estado da janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<SimplificacaoUi>();

    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.simplificacao.soltar_previa();
                e.simplificacao.aberta = false;
                espelhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_cancelar_calculo(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.simplificacao.cancelar_tarefa();
                espelhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_nivel(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                let nivel = NivelDeReducao::de_indice(indice.max(0) as usize);
                if e.simplificacao.nivel != nivel || e.simplificacao.previa.is_none() {
                    e.simplificacao.nivel = nivel;
                    e.simplificacao.iniciar_calculo();
                    espelhar(app, e);
                    app.window().request_redraw();
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_orbitar(move |dx, dy| {
            ctx.com_estado_e_janela(|app, e| {
                e.simplificacao.azimute -= f64::from(dx) * GRAUS_POR_PIXEL;
                e.simplificacao.elevacao = (e.simplificacao.elevacao
                    + f64::from(dy) * GRAUS_POR_PIXEL)
                    .clamp(-ELEVACAO_MAXIMA, ELEVACAO_MAXIMA);
                e.simplificacao.suja = true;
                app.window().request_redraw();
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_zoom(move |dy| {
            ctx.com_estado_e_janela(|app, e| {
                let fator = if dy > 0.0 {
                    ZOOM_POR_PASSO
                } else {
                    1.0 / ZOOM_POR_PASSO
                };
                e.simplificacao.zoom =
                    (e.simplificacao.zoom * fator).clamp(ZOOM_MINIMO, ZOOM_MAXIMO);
                e.simplificacao.suja = true;
                app.window().request_redraw();
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar(move || {
            ctx.com_estado_e_janela(|app, e| {
                let Some(previa) = e.simplificacao.previa.clone() else {
                    return;
                };
                // Na prévia da importação o botão nem aparece (ver `so_previa`).
                let Some(recurso) = e.simplificacao.recurso else {
                    return;
                };
                // A versão limpa é calculada em segundo plano (ver `trabalho_de_bloco`); ao terminar,
                // `concluir_aplicacao` grava e fecha a prévia. Uma aplicação por vez.
                if let Some(recusa) = crate::trabalho_de_bloco::recusa_de_novo_trabalho(e) {
                    e.simplificacao.aviso_erro = recusa.to_owned();
                    espelhar(app, e);
                    return;
                }
                let nome = e.simplificacao.nome_bloco.clone();
                match crate::trabalho_de_bloco::comecar_simplificacao(
                    e,
                    recurso,
                    nome.clone(),
                    previa,
                ) {
                    Ok(()) => e.projeto.sessao.definir_mensagem(format!(
                        "Aplicando a simplificação de {nome}… (pode levar alguns segundos)"
                    )),
                    Err(erro) => e.simplificacao.aviso_erro = erro,
                }
                espelhar(app, e);
            });
        });
    }
}

/// O desfecho da aplicação da simplificação em segundo plano: grava (a sessão recusa se um bloco
/// mudou enquanto a versão limpa era calculada), fecha a prévia e põe a mensagem no painel de peso.
pub fn concluir_aplicacao(
    app: &Janela,
    e: &mut Estado,
    pedido: PedidoDeAplicacao,
    resultado: Result<(PedidoDeSimplificacao, VersaoSimplificada), ErroQuarentena>,
) {
    let aplicado = resultado.and_then(|(versao_pedido, versao)| {
        e.projeto
            .sessao
            .aplicar_simplificacao(versao_pedido, versao)
    });
    match aplicado {
        Ok(res) => {
            // A barra deixa de dizer que aplica.
            let barra = e.simplificacao.concluir(&pedido, None);
            e.projeto.sessao.definir_mensagem(barra);
            e.peso_projeto.mensagem = format!(
                "Bloco «{}» simplificado: {} → {} triângulos (erro máximo: {}; Ctrl+Z desfaz).",
                pedido.nome,
                triangulos_em_texto(res.triangulos_antes),
                triangulos_em_texto(res.triangulos_depois),
                pedido.texto_erro,
            );
            e.peso_projeto.ultima_chave = None;
            espelhar(app, e);
            crate::redesenhar(app, e);
        }
        Err(err) => {
            // A recusa aparece na barra de status mesmo com a prévia fechada.
            let erro = err.to_string();
            let barra = e.simplificacao.concluir(&pedido, Some(&erro));
            e.projeto.sessao.definir_mensagem(barra);
            espelhar(app, e);
            crate::redesenhar(app, e);
        }
    }
}

/// Tique periódico: atualiza progresso da simplificação em segundo plano e recebe a prévia pronta.
pub fn tique(app: &Janela, e: &mut Estado) {
    if !e.simplificacao.aberta {
        return;
    }
    let Some(tarefa) = e.simplificacao.tarefa.as_ref() else {
        return;
    };

    if let Some(resultado) = tarefa.tentar_receber() {
        e.simplificacao.tarefa = None;
        if let Some(previa) = resultado {
            let cena_vista_simp = Arc::new(previa.cena_vista_simplificada());
            e.simplificacao.cena_simplificada = Some(cena_vista_simp);
            e.simplificacao.previa = Some(previa);
            e.simplificacao.versao_simplificado =
                e.simplificacao.versao_simplificado.wrapping_add(1);
            e.simplificacao.suja = true;
            espelhar(app, e);
            app.window().request_redraw();
        } else {
            espelhar(app, e);
        }
    } else {
        espelhar(app, e);
    }
}

/// Espelha o estado da prévia de simplificação para a global Slint `SimplificacaoUi`.
pub fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<SimplificacaoUi>();
    let s = &e.simplificacao;

    ui.set_aberta(s.aberta);
    ui.set_recado_so_previa(if s.so_previa() { RECADO_SO_PREVIA } else { "" }.into());
    ui.set_nome_bloco(s.nome_bloco.clone().into());
    ui.set_nivel_indice(s.nivel.indice() as i32);
    ui.set_somente_leitura(e.projeto.sessao.somente_leitura());
    ui.set_texto_original(triangulos_em_texto(s.triangulos_originais).into());

    if let Some(tarefa) = s.tarefa.as_ref() {
        let prog = tarefa.progresso();
        ui.set_calculando(true);
        ui.set_progresso(prog.fracao.unwrap_or(0.0).clamp(0.0, 1.0) as f32);
        let texto = if !prog.etapa.is_empty() {
            format!("{}…", prog.etapa)
        } else if !prog.rotulo.is_empty() {
            format!("{}…", prog.rotulo)
        } else {
            "Calculando prévia…".to_owned()
        };
        ui.set_texto_progresso(texto.into());
        ui.set_texto_simplificado("Calculando…".into());
        ui.set_texto_reducao("".into());
        ui.set_texto_erro_mm("—".into());
        ui.set_quase_nao_alivia(false);
        ui.set_aviso(s.aviso_erro.clone().into());
        ui.set_pode_aplicar(false);
        return;
    }

    ui.set_calculando(false);
    ui.set_progresso(1.0);

    if let Some(previa) = s.previa.as_ref() {
        let pct = (previa.reducao_real * 100.0).round();
        ui.set_texto_simplificado(triangulos_em_texto(previa.triangulos_depois).into());
        ui.set_texto_reducao(format!("-{pct:.0}%").into());
        ui.set_texto_erro_mm(previa.texto_erro_mm().into());
        ui.set_quase_nao_alivia(previa.quase_nao_alivia);
        let aviso = if !s.aviso_erro.is_empty() {
            s.aviso_erro.clone()
        } else {
            previa.mensagem_aviso.clone().unwrap_or_default()
        };
        ui.set_aviso(aviso.into());
        ui.set_pode_aplicar(previa.pode_aplicar());
    } else {
        ui.set_texto_simplificado("—".into());
        ui.set_texto_reducao("".into());
        ui.set_texto_erro_mm("—".into());
        ui.set_quase_nao_alivia(false);
        ui.set_aviso(s.aviso_erro.clone().into());
        ui.set_pode_aplicar(false);
    }
}

/// Desenha as duas vistas 3D sincronizadas (original e simplificado) quando a janela está aberta.
pub fn desenhar_previas(app: &Janela, e: &mut Estado) {
    if !e.simplificacao.aberta {
        return;
    }
    let ui = app.global::<SimplificacaoUi>();
    let largura = ui.get_previa_largura().max(1) as u32;
    let altura = ui.get_previa_altura().max(1) as u32;

    if e.simplificacao.render_original.is_none()
        && let Some((device, queue)) = e.imagem.gpu.as_ref()
    {
        e.simplificacao.render_original = Some(Renderizador::novo(device, queue));
        e.simplificacao.render_simplificado = Some(Renderizador::novo(device, queue));
    }

    let s = &mut e.simplificacao;
    if !s.suja
        && s.versao_original_gpu == s.versao_original
        && s.versao_simplificado_gpu == s.versao_simplificado
    {
        return;
    }

    let camera = s.camera(f64::from(largura) / f64::from(altura));
    let opcoes = OpcoesDesenho {
        veu: None,
        modo: ModoVista::SombreadoComArestas,
        selecionados: &[],
        anotacoes: &[],
        destaques: &[],
        fundo: FUNDO_MAQUETE,
        realista: None,
    };

    if let (Some(cena_orig), Some(render)) = (s.cena_original.as_ref(), s.render_original.as_mut())
    {
        if s.versao_original_gpu != s.versao_original {
            render.definir_cena(cena_orig.clone(), camera.alvo);
            s.versao_original_gpu = s.versao_original;
        }
        let tex = render.desenhar(&camera, &opcoes, largura, altura);
        if let Ok(img) = slint::Image::try_from(tex) {
            ui.set_imagem_original(img);
        }
    }

    if let (Some(cena_simp), Some(render)) =
        (s.cena_simplificada.as_ref(), s.render_simplificado.as_mut())
    {
        if s.versao_simplificado_gpu != s.versao_simplificado {
            render.definir_cena(cena_simp.clone(), camera.alvo);
            s.versao_simplificado_gpu = s.versao_simplificado;
        }
        let tex = render.desenhar(&camera, &opcoes, largura, altura);
        if let Ok(img) = slint::Image::try_from(tex) {
            ui.set_imagem_simplificado(img);
        }
    } else if s.versao_simplificado_gpu != s.versao_simplificado {
        ui.set_imagem_simplificado(slint::Image::default());
        s.versao_simplificado_gpu = s.versao_simplificado;
    }

    s.suja = false;
}

#[cfg(test)]
mod testes_de_soltura {
    use super::*;

    #[test]
    fn soltar_previa_tira_cenas_renderizadores_e_versoes_da_gpu() {
        let mut s = EstadoDaSimplificacao {
            aberta: true,
            cena_original: Some(Arc::new(vista3d::CenaVista::vazia())),
            cena_simplificada: Some(Arc::new(vista3d::CenaVista::vazia())),
            versao_original_gpu: 3,
            versao_simplificado_gpu: 4,
            triangulos_originais: 10,
            ..Default::default()
        };

        s.soltar_previa();

        assert!(
            s.cena_original.is_none(),
            "a cena original precisa sair da memória"
        );
        assert!(
            s.cena_simplificada.is_none(),
            "a cena simplificada precisa sair da memória"
        );
        assert!(s.render_original.is_none() && s.render_simplificado.is_none());
        assert_eq!((s.versao_original_gpu, s.versao_simplificado_gpu), (0, 0));
        assert_eq!(s.triangulos_originais, 0);
    }
}

#[cfg(test)]
mod testes_de_conclusao {
    use super::*;

    /// Aberta pela importação, a prévia não oferece "Aplicar": o bloco ainda não está no projeto.
    #[test]
    fn a_previa_da_importacao_nao_oferece_aplicar() {
        let da_importacao = EstadoDaSimplificacao {
            aberta: true,
            recurso: None,
            ..Default::default()
        };
        assert!(da_importacao.so_previa());
        assert!(!previa_aberta_de(Id::novo()).so_previa());
        assert!(!EstadoDaSimplificacao::default().so_previa());
    }

    fn pedido(recurso: Id<Recurso>, nome: &str) -> PedidoDeAplicacao {
        PedidoDeAplicacao {
            recurso,
            nome: nome.to_owned(),
            texto_erro: "0,5 mm".to_owned(),
        }
    }

    /// Uma prévia aberta do bloco `recurso` (o nome dela é o do bloco aberto agora).
    fn previa_aberta_de(recurso: Id<Recurso>) -> EstadoDaSimplificacao {
        EstadoDaSimplificacao {
            aberta: true,
            recurso: Some(recurso),
            nome_bloco: "Outro bloco".to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn a_aplicacao_do_bloco_fecha_a_previa_dele() {
        let a = Id::novo();
        let mut s = previa_aberta_de(a);
        assert_eq!(s.concluir(&pedido(a, "Lateral"), None), "");
        assert!(!s.aberta);
    }

    /// Enquanto o cálculo roda, a pessoa pode fechar e abrir a prévia de outro bloco: a conclusão
    /// não a fecha nem a altera.
    #[test]
    fn a_aplicacao_de_outro_bloco_nao_fecha_a_previa_aberta() {
        let a = Id::novo();
        let b = Id::novo();
        let mut s = previa_aberta_de(a);
        assert_eq!(s.concluir(&pedido(b, "Tampo"), None), "");
        assert!(s.aberta);
        assert_eq!(s.recurso, Some(a));
        assert!(s.aviso_erro.is_empty());
    }

    /// Com a prévia fechada, a recusa ainda aparece: volta como texto para a barra de status.
    #[test]
    fn a_recusa_aparece_na_barra_mesmo_com_a_previa_fechada() {
        let a = Id::novo();
        let mut s = EstadoDaSimplificacao::default();
        let barra = s.concluir(&pedido(a, "Lateral"), Some("um dos blocos mudou"));
        assert!(barra.contains("«Lateral»"), "{barra}");
        assert!(barra.contains("um dos blocos mudou"), "{barra}");
        assert!(s.aviso_erro.is_empty());
    }

    /// A recusa de outro bloco não vai para o aviso da prévia que está aberta.
    #[test]
    fn a_recusa_de_outro_bloco_nao_vai_para_o_aviso_da_previa_aberta() {
        let a = Id::novo();
        let b = Id::novo();
        let mut s = previa_aberta_de(a);
        let barra = s.concluir(&pedido(b, "Tampo"), Some("um dos blocos mudou"));
        assert!(barra.contains("«Tampo»"));
        assert!(s.aviso_erro.is_empty());
        assert!(s.aberta);
    }

    /// A recusa do próprio bloco aparece no aviso da prévia dele e na barra; a prévia segue aberta.
    #[test]
    fn a_recusa_do_proprio_bloco_vai_para_o_aviso_da_previa_e_para_a_barra() {
        let a = Id::novo();
        let mut s = previa_aberta_de(a);
        assert!(!s.concluir(&pedido(a, "Lateral"), Some("mudou")).is_empty());
        assert_eq!(s.aviso_erro, "mudou");
        assert!(s.aberta);
    }
}
