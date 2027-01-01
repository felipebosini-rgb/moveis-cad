//! A tela da foto final: o diálogo (qualidade, tamanho e proporção), a conta do pedido, a faixa de
//! andamento e o fim. A conta do pedido ([`montar_pedido`]), as mensagens e a regra do andamento com
//! "Cancelando…" são funções puras, com teste. [`ligar`] liga os callbacks do global `FotoFinal` (em
//! `foto_final.slint`); [`iniciar`] roda a foto numa thread própria; [`encerrar`] é chamado ao fechar
//! o programa.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use modelo::Projecao;
use render_cena::{OpcoesDaFoto, Saida};
use slint::ComponentHandle;
use vista3d::{CameraVista, CenaVista, OpcoesRealista, ReferenciaObjeto};

use crate::acervo_tela;
use crate::arquivo_ui::Ctx;
use crate::foto_final::processo::{self, Andamento, Falha, FotoPronta, PedidoDaFoto};
use crate::imagem_ui::{self, GuardaDeOcupada};
use crate::{Estado, FotoFinal, Janela};

/// O aviso quando a vista não está em perspectiva: a foto só sai em perspectiva.
pub const AVISO_PARALELA: &str =
    "A foto final usa a vista em perspectiva. Troque a projeção e abra de novo.";
/// O nome do arquivo sugerido no "Salvar como" (o mesmo padrão do "imagem.png").
pub const NOME_SUGERIDO: &str = "foto-final.png";
/// O que aparece quando a thread da foto cai por um pânico.
const FALHA_DO_PROGRAMA: &str = "A foto final parou por um erro do programa. Tente de novo.";
/// Quanto o fechamento do programa espera uma foto que ainda anda.
const ESPERA_AO_FECHAR: Duration = Duration::from_secs(1);

/// O que a foto guarda enquanto existe: uma por vez, o pedido de cancelar e a thread que a roda.
#[derive(Default)]
pub struct EstadoDaFoto {
    pub ocupada: Arc<AtomicBool>,
    pub cancelar: Arc<AtomicBool>,
    /// A thread da foto. O fechamento do programa a espera até [`ESPERA_AO_FECHAR`].
    pub thread: Option<JoinHandle<()>>,
    /// Sai (desconectado) quando a thread da foto acaba: é o que permite esperar com prazo.
    pub terminou: Option<Receiver<()>>,
}

/// A qualidade da foto: quantas amostras por pixel o programa faz. A Padrão vem marcada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Qualidade {
    /// Mais rápida, para conferir.
    Rapida,
    #[default]
    Padrao,
    /// Para impressão e luz difícil.
    Alta,
}

impl Qualidade {
    pub fn amostras(self) -> u32 {
        match self {
            Self::Rapida => 32,
            Self::Padrao => 128,
            Self::Alta => 512,
        }
    }

    /// Pela posição do botão (0 Rápida, 1 Padrão, 2 Alta). Qualquer outro número dá a Padrão.
    pub fn do_indice(indice: i32) -> Self {
        match indice {
            0 => Self::Rapida,
            2 => Self::Alta,
            _ => Self::Padrao,
        }
    }

    /// A posição do botão, o inverso de [`Qualidade::do_indice`].
    pub fn indice(self) -> i32 {
        match self {
            Self::Rapida => 0,
            Self::Padrao => 1,
            Self::Alta => 2,
        }
    }
}

/// As escolhas do diálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Escolhas {
    pub qualidade: Qualidade,
    /// O índice de "Exportar imagem": 0 HD, 1 Full HD, 2 QHD, 3 4K.
    pub tamanho: i32,
    pub proporcao: bool,
}

/// Por que a foto não pode começar com as escolhas dadas. Cada um reabre o diálogo com a explicação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    SemPrograma,
    Paralela,
}

/// Tudo o que [`montar_pedido`] precisa, já copiado do estado.
pub struct Entrada {
    pub cena: CenaVista,
    pub camera: CameraVista,
    pub realista: OpcoesRealista,
    pub sem_sombra: Vec<ReferenciaObjeto>,
    pub escolhas: Escolhas,
    /// O tamanho da vista na janela, em px (a proporção da vista depende dele).
    pub vista: (u32, u32),
    pub destino: PathBuf,
    /// O programa de render instalado; `None` se não há.
    pub programa: Option<PathBuf>,
}

/// A porcentagem da faixa: a parte inteira, de 0 a 100. Um pouco de folga no ponto flutuante, para que
/// 0,42 dê 42 e não 41.
pub fn porcentagem(fracao: f32) -> u32 {
    if !fracao.is_finite() {
        return 0;
    }
    (fracao.clamp(0.0, 1.0) * 100.0 + 1e-3).floor() as u32
}

/// Quanto falta, pelo que já andou. `decorrido` conta desde o primeiro andamento do render e `fracao` é o
/// que já foi feito (de 0 a 1). Antes de 5% e de 10 s, não há estimativa.
pub fn texto_do_tempo(decorrido: Duration, fracao: f32) -> String {
    const MINIMO_DA_FRACAO: f32 = 0.05;
    const MINIMO_DO_TEMPO: Duration = Duration::from_secs(10);
    if !fracao.is_finite() || fracao < MINIMO_DA_FRACAO || decorrido < MINIMO_DO_TEMPO {
        return "calculando o tempo".to_owned();
    }
    let fracao = f64::from(fracao.min(1.0));
    let falta = decorrido.as_secs_f64() * (1.0 - fracao) / fracao;
    if falta <= 60.0 {
        return "falta menos de 1 min".to_owned();
    }
    let minutos = (falta / 60.0).ceil() as u64;
    if minutos < 60 {
        return format!("faltam cerca de {minutos} min");
    }
    let (horas, resto) = (minutos / 60, minutos % 60);
    if resto == 0 {
        format!("faltam cerca de {horas} h")
    } else {
        format!("faltam cerca de {horas} h {resto} min")
    }
}

/// A duração do fim: "45 s", "2 min 10 s".
pub fn texto_da_duracao(duracao: Duration) -> String {
    let segundos = duracao.as_secs();
    if segundos < 60 {
        format!("{segundos} s")
    } else {
        format!("{} min {} s", segundos / 60, segundos % 60)
    }
}

/// A faixa enquanto o render anda: "Foto final 1920 × 1080: 42%, faltam cerca de 3 min".
pub fn texto_da_faixa(largura: u32, altura: u32, decorrido: Duration, fracao: f32) -> String {
    format!(
        "Foto final {largura} × {altura}: {}%, {}",
        porcentagem(fracao),
        texto_do_tempo(decorrido, fracao)
    )
}

/// O texto do fim, com o caminho gravado: "Foto final gravada em …/foto.png (1920 × 1080, 2 min 10 s)".
pub fn texto_do_fim(caminho: &Path, largura: u32, altura: u32, duracao: Duration) -> String {
    format!(
        "Foto final gravada em {} ({largura} × {altura}, {})",
        caminho.display(),
        texto_da_duracao(duracao)
    )
}

fn em_perspectiva(projecao: Projecao) -> bool {
    matches!(projecao, Projecao::Perspectiva { .. })
}

fn vista_da_janela(app: &Janela) -> (u32, u32) {
    (
        app.get_vista_largura().max(0) as u32,
        app.get_vista_altura().max(0) as u32,
    )
}

/// O resumo do diálogo: o tamanho em px e a frase de que o tempo depende da máquina.
pub fn resumo_da_foto(largura: u32, altura: u32) -> String {
    format!(
        "{largura} × {altura} px. Calculada no processador. O tempo depende do computador e da cena."
    )
}

/// Monta o pedido da foto: as amostras da qualidade, o tamanho de "Exportar imagem", a limpeza ligada, a
/// semente 1, a exposição do Realista como está e os objetos sem sombra. A vista em paralela e a falta
/// do programa são recusadas, com o motivo.
pub fn montar_pedido(entrada: Entrada) -> Result<PedidoDaFoto, Motivo> {
    if !em_perspectiva(entrada.camera.projecao) {
        return Err(Motivo::Paralela);
    }
    let programa = entrada.programa.ok_or(Motivo::SemPrograma)?;
    let (largura, altura) = imagem_ui::tamanho_escolhido(
        entrada.escolhas.tamanho,
        entrada.escolhas.proporcao,
        entrada.vista,
    );
    Ok(PedidoDaFoto {
        cena: entrada.cena,
        opcoes: OpcoesDaFoto {
            nome: "foto".to_owned(),
            saida: Saida {
                largura,
                altura,
                amostras: entrada.escolhas.qualidade.amostras(),
                semente: 1,
                limpar_ruido: true,
            },
            camera: entrada.camera,
            realista: entrada.realista,
            sem_sombra: entrada.sem_sombra,
        },
        destino: entrada.destino,
        threads: processo::threads_padrao(),
        programa,
    })
}

/// O texto da faixa para cada andamento. `inicio` guarda quando o primeiro `Renderizando` chegou.
pub fn texto_do_andamento(
    andamento: Andamento,
    largura: u32,
    altura: u32,
    inicio: &mut Option<Instant>,
) -> (String, f32) {
    match andamento {
        Andamento::Preparando => ("Preparando a foto final…".to_owned(), 0.0),
        Andamento::Renderizando(fracao) => {
            let comeco = *inicio.get_or_insert_with(Instant::now);
            (
                texto_da_faixa(largura, altura, comeco.elapsed(), fracao),
                fracao,
            )
        }
        Andamento::Limpando => ("Limpando o ruído…".to_owned(), 1.0),
        Andamento::Gravando => ("Gravando…".to_owned(), 1.0),
    }
}

/// O texto do fim: o caminho, os avisos da exportação, o aviso do céu (se ele ainda carregava), os blocos
/// suspeitos e o crédito CC BY.
pub fn texto_do_resultado(
    resultado: Result<FotoPronta, Falha>,
    largura: u32,
    altura: u32,
    suspeitos: Option<&str>,
    credito: Option<&'static str>,
    aviso_do_ceu: Option<&str>,
) -> String {
    match resultado {
        Ok(foto) => {
            let mut texto = texto_do_fim(&foto.caminho, largura, altura, foto.duracao);
            for aviso in foto
                .avisos
                .iter()
                .map(String::as_str)
                .chain(aviso_do_ceu)
                .chain(suspeitos)
            {
                texto.push(' ');
                texto.push_str(aviso);
            }
            acervo_tela::com_aviso_de_credito(texto, credito)
        }
        Err(Falha::Cancelada) => "Foto final cancelada.".to_owned(),
        Err(falha) => falha.to_string(),
    }
}

/// Põe o andamento na faixa, a menos que o cancelamento já tenha sido pedido: aí "Cancelando…" fica
/// até o fim (um andamento atrasado não apaga o aviso).
pub fn andamento_na_faixa(app: &Janela, texto: String, fracao: f32) {
    let g = app.global::<FotoFinal>();
    if g.get_cancelando() {
        return;
    }
    g.set_faixa(texto.into());
    g.set_andamento(fracao);
}

/// Pede o cancelamento: a foto para, e a faixa diz "Cancelando…" na hora.
pub fn pedir_cancelamento(app: &Janela, foto: &EstadoDaFoto) {
    foto.cancelar.store(true, Ordering::Relaxed);
    let g = app.global::<FotoFinal>();
    g.set_cancelando(true);
    g.set_faixa("Cancelando…".into());
}

/// Ao fechar o programa: pede o cancelamento e espera a foto que ainda anda, no máximo
/// [`ESPERA_AO_FECHAR`]. O que não acaba a tempo é solto: o `--sair-com-o-pai` cuida do processo.
pub fn encerrar(foto: &mut EstadoDaFoto) {
    foto.cancelar.store(true, Ordering::Relaxed);
    if let Some(terminou) = foto.terminou.take() {
        let _ = terminou.recv_timeout(ESPERA_AO_FECHAR);
    }
    if let Some(thread) = foto.thread.take().filter(JoinHandle::is_finished) {
        let _ = thread.join();
    }
}

fn atualizar_resumo(app: &Janela, tamanho: i32, proporcao: bool) {
    let (largura, altura) = imagem_ui::tamanho_escolhido(tamanho, proporcao, vista_da_janela(app));
    app.global::<FotoFinal>()
        .set_resumo(resumo_da_foto(largura, altura).into());
}

/// Reabre o diálogo com as escolhas de antes e a explicação do motivo.
fn reabrir_com(app: &Janela, motivo: Motivo, escolhas: Escolhas) {
    let g = app.global::<FotoFinal>();
    g.set_qualidade(escolhas.qualidade.indice());
    g.set_tamanho(escolhas.tamanho);
    g.set_proporcao_vista(escolhas.proporcao);
    atualizar_resumo(app, escolhas.tamanho, escolhas.proporcao);
    match motivo {
        Motivo::SemPrograma => g.set_sem_programa(true),
        Motivo::Paralela => g.set_aviso_paralela(AVISO_PARALELA.into()),
    }
    g.set_dialogo(true);
}

fn abrir(app: &Janela, e: &mut Estado) {
    if e.foto.ocupada.load(Ordering::Relaxed) {
        return;
    }
    let camera = e.projeto.sessao.camera_vista();
    let g = app.global::<FotoFinal>();
    g.set_qualidade(Qualidade::Padrao.indice());
    g.set_tamanho(1);
    g.set_proporcao_vista(false);
    g.set_sem_programa(processo::localizar().is_none());
    g.set_aviso_paralela(if em_perspectiva(camera.projecao) {
        "".into()
    } else {
        AVISO_PARALELA.into()
    });
    atualizar_resumo(app, 1, false);
    g.set_dialogo(true);
}

/// Começa a foto: copia a cena e a câmera, monta o pedido e roda `tirar_foto` numa thread. Se não
/// pode começar (paralela, sem programa), reabre o diálogo com a explicação.
fn iniciar(app: &Janela, e: &mut Estado, destino: PathBuf, escolhas: Escolhas) {
    if e.foto.ocupada.load(Ordering::Relaxed) {
        return;
    }
    let vista = vista_da_janela(app);
    let (largura, altura) =
        imagem_ui::tamanho_escolhido(escolhas.tamanho, escolhas.proporcao, vista);
    let camera = e.projeto.sessao.camera_vista();
    let cena_base = e.projeto.sessao.cena();
    let (cena, suspeitos) = e.projeto.sessao.preparar_cena_para_exportacao(&cena_base);
    let credito = acervo_tela::aviso_de_credito_na_exportacao(e.projeto.sessao.projeto());
    let aviso_do_ceu = crate::ceu_ui::carregando(e).then_some(imagem_ui::AVISO_DO_CEU_CARREGANDO);
    let entrada = Entrada {
        cena,
        camera,
        realista: e.realista.clone(),
        sem_sombra: e.projeto.sessao.blocos_que_nao_fazem_sombra(),
        escolhas,
        vista,
        destino,
        programa: processo::localizar(),
    };
    let pedido = match montar_pedido(entrada) {
        Ok(pedido) => pedido,
        Err(motivo) => {
            reabrir_com(app, motivo, escolhas);
            return;
        }
    };
    e.foto.cancelar.store(false, Ordering::Relaxed);
    e.foto.ocupada.store(true, Ordering::Relaxed);
    let g = app.global::<FotoFinal>();
    g.set_ocupada(true);
    g.set_exportando(true);
    g.set_cancelando(false);
    g.set_andamento(0.0);
    let inicio = format!("Foto final {largura} × {altura}: calculando o tempo");
    g.set_faixa(
        match aviso_do_ceu {
            Some(aviso) => format!("{inicio} {aviso}"),
            None => inicio,
        }
        .into(),
    );
    let ocupada = Arc::clone(&e.foto.ocupada);
    let cancelar = Arc::clone(&e.foto.cancelar);
    let janela = app.as_weak();
    let (terminou_tx, terminou_rx) = mpsc::channel::<()>();
    let lancada = std::thread::Builder::new()
        .name("foto-final".into())
        .spawn(move || {
            // Sai por último: avisa quem espera que a thread acabou.
            let _terminou = terminou_tx;
            // Zera `ocupada` por qualquer caminho, inclusive o pânico (a mesma guarda da exportação).
            let _guarda = GuardaDeOcupada(&ocupada);
            let mut inicio_do_render = None;
            let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut avisar = |andamento: Andamento| {
                    let (texto, fracao) =
                        texto_do_andamento(andamento, largura, altura, &mut inicio_do_render);
                    let _ = janela
                        .upgrade_in_event_loop(move |app| andamento_na_faixa(&app, texto, fracao));
                };
                processo::tirar_foto(pedido, &mut avisar, &cancelar)
            }));
            // Antes da mensagem final: quem clicar logo depois já pode abrir a foto de novo.
            ocupada.store(false, Ordering::Relaxed);
            let texto = match resultado {
                Ok(resultado) => texto_do_resultado(
                    resultado,
                    largura,
                    altura,
                    suspeitos.as_deref(),
                    credito,
                    aviso_do_ceu,
                ),
                Err(_) => FALHA_DO_PROGRAMA.to_owned(),
            };
            let _ = janela.upgrade_in_event_loop(move |app| {
                let g = app.global::<FotoFinal>();
                g.set_exportando(false);
                g.set_cancelando(false);
                g.set_ocupada(false);
                g.set_faixa(texto.into());
            });
        });
    match lancada {
        Ok(thread) => {
            e.foto.thread = Some(thread);
            e.foto.terminou = Some(terminou_rx);
        }
        Err(erro) => {
            e.foto.ocupada.store(false, Ordering::Relaxed);
            g.set_ocupada(false);
            g.set_exportando(false);
            g.set_faixa(format!("Não foi possível iniciar a foto final: {erro}").into());
        }
    }
}

/// O "Salvar como" do sistema, sem travar a janela. Em compilação de teste, `AXIORDOS_TESTE_FOTO_SAIDA`
/// dá o caminho sem abrir o diálogo.
async fn escolher_destino() -> Option<PathBuf> {
    if cfg!(debug_assertions)
        && let Some(c) = std::env::var_os("AXIORDOS_TESTE_FOTO_SAIDA").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(c));
    }
    rfd::AsyncFileDialog::new()
        .set_title("Foto final")
        .set_file_name(NOME_SUGERIDO)
        .add_filter("Imagem PNG", &["png"])
        .save_file()
        .await
        .map(|a| a.path().to_path_buf())
}

/// Em compilação de depuração, `AXIORDOS_TESTE_FOTO` roda a foto sozinho ao abrir o programa:
/// `abrir` abre o diálogo; `tirar` confirma com a qualidade de `AXIORDOS_TESTE_FOTO_QUALIDADE` (0 a 2,
/// padrão 1) e o tamanho de `AXIORDOS_TESTE_FOTO_TAMANHO` (0 a 3, padrão 1); `cancelar` faz o mesmo e
/// pede o cancelamento 3 s depois da confirmação. O destino vem de `AXIORDOS_TESTE_FOTO_SAIDA`.
fn agendar_teste_de_ponta_a_ponta(app: &Janela) {
    if !cfg!(debug_assertions) {
        return;
    }
    let Ok(acao) = std::env::var("AXIORDOS_TESTE_FOTO") else {
        return;
    };
    let numero = |nome: &str, padrao: i32| {
        std::env::var(nome)
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(padrao)
    };
    let qualidade = numero("AXIORDOS_TESTE_FOTO_QUALIDADE", 1);
    let tamanho = numero("AXIORDOS_TESTE_FOTO_TAMANHO", 1);
    let janela = app.as_weak();
    slint::Timer::single_shot(Duration::from_millis(500), move || {
        let Some(app) = janela.upgrade() else {
            return;
        };
        let g = app.global::<FotoFinal>();
        match acao.as_str() {
            "abrir" => g.invoke_abrir(),
            "tirar" | "cancelar" => {
                g.invoke_abrir();
                g.invoke_confirmar(qualidade, tamanho, false);
                if acao == "cancelar" {
                    let janela = app.as_weak();
                    slint::Timer::single_shot(Duration::from_secs(3), move || {
                        if let Some(app) = janela.upgrade() {
                            app.global::<FotoFinal>().invoke_cancelar();
                        }
                    });
                }
            }
            _ => {}
        }
    });
}

/// Liga os callbacks do global `FotoFinal` ao estado do programa.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let g = app.global::<FotoFinal>();
    {
        let ctx = ctx.clone();
        g.on_abrir(move || ctx.com_estado_e_janela(abrir));
    }
    {
        let ctx = ctx.clone();
        g.on_escolhas(move |_qualidade, tamanho, proporcao| {
            ctx.com_estado_e_janela(|app, _| atualizar_resumo(app, tamanho, proporcao));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_confirmar(move |qualidade, tamanho, proporcao| {
            if ctx.ocupado.replace(true) {
                return;
            }
            if let Some(app) = ctx.app.upgrade() {
                app.global::<FotoFinal>().set_dialogo(false);
            }
            let escolhas = Escolhas {
                qualidade: Qualidade::do_indice(qualidade),
                tamanho,
                proporcao,
            };
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let destino = escolher_destino().await;
                ctx2.ocupado.set(false);
                if let Some(destino) = destino {
                    ctx2.com_estado_e_janela(|app, e| iniciar(app, e, destino, escolhas));
                }
            });
            if lancado.is_err() {
                ctx.ocupado.set(false);
            }
        });
    }
    {
        let ctx = ctx.clone();
        g.on_fechar(move || {
            if let Some(app) = ctx.app.upgrade() {
                app.global::<FotoFinal>().set_dialogo(false);
            }
        });
    }
    {
        let ctx = ctx.clone();
        g.on_cancelar(move || ctx.com_estado_e_janela(|app, e| pedir_cancelamento(app, &e.foto)));
    }
    {
        let ctx = ctx.clone();
        g.on_dispensar(move || {
            if let Some(app) = ctx.app.upgrade() {
                app.global::<FotoFinal>().set_faixa("".into());
            }
        });
    }
    agendar_teste_de_ponta_a_ponta(&app);
}

#[cfg(test)]
mod testes {
    use std::cell::RefCell;
    use std::rc::Rc;

    use modelo::Id;

    use super::*;

    struct Plataforma(Instant);

    impl slint::platform::Platform for Plataforma {
        fn create_window_adapter(
            &self,
        ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
            use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }

        fn duration_since_start(&self) -> Duration {
            self.0.elapsed()
        }
    }

    /// Uma janela de teste. A plataforma só pode ser ajustada uma vez por thread: se já foi, segue.
    fn janela() -> Janela {
        let _ = slint::platform::set_platform(Box::new(Plataforma(Instant::now())));
        Janela::new().expect("janela de teste")
    }

    fn entrada(camera: CameraVista, programa: Option<PathBuf>, qualidade: Qualidade) -> Entrada {
        Entrada {
            cena: CenaVista::default(),
            camera,
            realista: OpcoesRealista {
                exposicao_ev: 9.0,
                ..OpcoesRealista::default()
            },
            sem_sombra: vec![ReferenciaObjeto::Decoracao { malha: Id::novo() }],
            escolhas: Escolhas {
                qualidade,
                tamanho: 1,
                proporcao: false,
            },
            vista: (1000, 500),
            destino: PathBuf::from("/x/foto.png"),
            programa,
        }
    }

    fn perspectiva() -> CameraVista {
        CameraVista {
            projecao: Projecao::Perspectiva {
                campo_de_visao: 60.0,
            },
            ..CameraVista::default()
        }
    }

    #[test]
    fn a_qualidade_da_amostras_e_a_padrao_vem_marcada() {
        assert_eq!(Qualidade::Rapida.amostras(), 32);
        assert_eq!(Qualidade::Padrao.amostras(), 128);
        assert_eq!(Qualidade::Alta.amostras(), 512);
        assert_eq!(Qualidade::default(), Qualidade::Padrao);
        assert_eq!(Qualidade::do_indice(0), Qualidade::Rapida);
        assert_eq!(Qualidade::do_indice(1), Qualidade::Padrao);
        assert_eq!(Qualidade::do_indice(2), Qualidade::Alta);
        assert_eq!(Qualidade::do_indice(9), Qualidade::Padrao);
        assert_eq!(Qualidade::do_indice(-1), Qualidade::Padrao);
        assert_eq!(Qualidade::Alta.indice(), 2);
    }

    #[test]
    fn a_porcentagem_e_a_parte_inteira() {
        assert_eq!(porcentagem(0.0), 0);
        assert_eq!(porcentagem(0.42), 42);
        assert_eq!(porcentagem(0.999), 99);
        assert_eq!(porcentagem(1.0), 100);
        assert_eq!(porcentagem(1.7), 100);
        assert_eq!(porcentagem(-0.2), 0);
        assert_eq!(porcentagem(f32::NAN), 0);
    }

    #[test]
    fn o_tempo_que_falta_segue_a_conta_do_contrato() {
        // t=30 s, p=0,25: 90 s de falta, que sobem para 2 minutos.
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), 0.25),
            "faltam cerca de 2 min"
        );
        // Sem estimativa antes de 5% e de 10 s.
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), 0.0),
            "calculando o tempo"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), 0.04),
            "calculando o tempo"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(5), 0.5),
            "calculando o tempo"
        );
        // Pronto, ou até 60 s de falta.
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), 1.0),
            "falta menos de 1 min"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(60), 0.5),
            "falta menos de 1 min"
        );
        // Minutos, e horas a partir de 60 min: t=600 s, p=0,1 dá 5400 s de falta.
        assert_eq!(
            texto_do_tempo(Duration::from_secs(60), 0.05),
            "faltam cerca de 19 min"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(600), 0.1),
            "faltam cerca de 1 h 30 min"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(600), 0.04),
            "calculando o tempo"
        );
        assert_eq!(
            texto_do_tempo(Duration::from_secs(30), f32::NAN),
            "calculando o tempo"
        );
    }

    #[test]
    fn a_duracao_e_a_faixa_e_o_fim_com_o_texto_do_contrato() {
        assert_eq!(texto_da_duracao(Duration::from_secs(45)), "45 s");
        assert_eq!(texto_da_duracao(Duration::from_secs(130)), "2 min 10 s");
        assert_eq!(
            texto_da_faixa(1920, 1080, Duration::from_secs(30), 0.25),
            "Foto final 1920 × 1080: 25%, faltam cerca de 2 min"
        );
        assert_eq!(
            texto_do_fim(
                Path::new("/tmp/pasta/foto.png"),
                1920,
                1080,
                Duration::from_secs(130)
            ),
            "Foto final gravada em /tmp/pasta/foto.png (1920 × 1080, 2 min 10 s)"
        );
    }

    #[test]
    fn o_andamento_vira_a_faixa_na_ordem_do_contrato() {
        let mut inicio = None;
        assert_eq!(
            texto_do_andamento(Andamento::Preparando, 640, 360, &mut inicio),
            ("Preparando a foto final…".to_owned(), 0.0)
        );
        assert_eq!(
            texto_do_andamento(Andamento::Limpando, 640, 360, &mut inicio),
            ("Limpando o ruído…".to_owned(), 1.0)
        );
        assert_eq!(
            texto_do_andamento(Andamento::Gravando, 640, 360, &mut inicio),
            ("Gravando…".to_owned(), 1.0)
        );
        // O primeiro render marca o começo; sem tempo decorrido, ainda não há estimativa.
        let (texto, fracao) =
            texto_do_andamento(Andamento::Renderizando(0.0), 640, 360, &mut inicio);
        assert_eq!(texto, "Foto final 640 × 360: 0%, calculando o tempo");
        assert_eq!(fracao, 0.0);
        assert!(inicio.is_some());
    }

    #[test]
    fn o_resultado_mostra_o_caminho_os_avisos_o_ceu_e_as_falhas() {
        let foto = FotoPronta {
            caminho: PathBuf::from("/x/foto.png"),
            avisos: vec!["Luz fora da cena.".to_owned()],
            duracao: Duration::from_secs(130),
        };
        let texto = texto_do_resultado(
            Ok(foto),
            640,
            360,
            Some("Bloco suspeito."),
            None,
            Some("O céu ainda carrega."),
        );
        assert!(
            texto.starts_with("Foto final gravada em /x/foto.png (640 × 360, 2 min 10 s)"),
            "{texto}"
        );
        assert!(texto.contains("Luz fora da cena."), "{texto}");
        assert!(texto.contains("O céu ainda carrega."), "{texto}");
        assert!(texto.ends_with("Bloco suspeito."), "{texto}");
        assert_eq!(
            texto_do_resultado(Err(Falha::Cancelada), 640, 360, None, None, None),
            "Foto final cancelada."
        );
        assert!(
            texto_do_resultado(Err(Falha::SemImagem), 640, 360, None, None, None)
                .contains("sem gerar a imagem")
        );
    }

    #[test]
    fn o_resumo_traz_o_tamanho_e_a_frase_do_contrato() {
        assert_eq!(
            resumo_da_foto(1920, 1080),
            "1920 × 1080 px. Calculada no processador. O tempo depende do computador e da cena."
        );
    }

    #[test]
    fn o_pedido_leva_as_amostras_o_tamanho_a_limpeza_e_a_semente() {
        for qualidade in [Qualidade::Rapida, Qualidade::Padrao, Qualidade::Alta] {
            let e = entrada(perspectiva(), Some(PathBuf::from("/x/render")), qualidade);
            let pedido = montar_pedido(e).expect("o pedido");
            assert_eq!(pedido.opcoes.saida.amostras, qualidade.amostras());
        }
        let e = entrada(
            perspectiva(),
            Some(PathBuf::from("/x/render")),
            Qualidade::Padrao,
        );
        let sem_sombra = e.sem_sombra.clone();
        let realista = format!("{:?}", e.realista);
        let pedido = montar_pedido(e).expect("o pedido");
        // O tamanho é o de "Exportar imagem" (índice 1, sem proporção da vista).
        assert_eq!(
            (pedido.opcoes.saida.largura, pedido.opcoes.saida.altura),
            imagem_ui::tamanho_escolhido(1, false, (1000, 500))
        );
        assert!(pedido.opcoes.saida.limpar_ruido);
        assert_eq!(pedido.opcoes.saida.semente, 1);
        assert_eq!(pedido.opcoes.sem_sombra, sem_sombra);
        assert_eq!(pedido.opcoes.realista.exposicao_ev, 9.0);
        // A exposição e o resto do Realista são os da vista, como estão.
        assert_eq!(format!("{:?}", pedido.opcoes.realista), realista);
        assert_eq!(pedido.opcoes.nome, "foto");
        assert_eq!(pedido.destino, PathBuf::from("/x/foto.png"));
        assert_eq!(pedido.programa, PathBuf::from("/x/render"));
    }

    #[test]
    fn a_vista_paralela_e_o_programa_sumido_sao_recusados_com_o_motivo() {
        let ortogonal = CameraVista {
            projecao: Projecao::Ortogonal { altura: 1000.0 },
            ..CameraVista::default()
        };
        let r = montar_pedido(entrada(
            ortogonal,
            Some(PathBuf::from("/x/render")),
            Qualidade::Padrao,
        ));
        assert_eq!(r.err(), Some(Motivo::Paralela));
        let r = montar_pedido(entrada(perspectiva(), None, Qualidade::Padrao));
        assert_eq!(r.err(), Some(Motivo::SemPrograma));
    }

    #[test]
    fn cancelar_pede_a_parada_e_mostra_cancelando() {
        let app = janela();
        let foto = EstadoDaFoto::default();
        pedir_cancelamento(&app, &foto);
        assert!(foto.cancelar.load(Ordering::Relaxed));
        let g = app.global::<FotoFinal>();
        assert!(g.get_cancelando());
        assert_eq!(g.get_faixa().as_str(), "Cancelando…");
    }

    #[test]
    fn um_andamento_atrasado_nao_apaga_cancelando() {
        let app = janela();
        let g = app.global::<FotoFinal>();
        g.set_cancelando(true);
        g.set_faixa("Cancelando…".into());
        andamento_na_faixa(
            &app,
            "Foto final 640 × 360: 40%, faltam cerca de 1 min".into(),
            0.4,
        );
        assert_eq!(g.get_faixa().as_str(), "Cancelando…");
        g.set_cancelando(false);
        andamento_na_faixa(
            &app,
            "Foto final 640 × 360: 40%, faltam cerca de 1 min".into(),
            0.4,
        );
        assert_eq!(
            g.get_faixa().as_str(),
            "Foto final 640 × 360: 40%, faltam cerca de 1 min"
        );
    }

    #[test]
    fn os_callbacks_do_global_recebem_os_argumentos_de_cada_botao() {
        let app = janela();
        let g = app.global::<FotoFinal>();
        let chamadas = Rc::new(RefCell::new(Vec::<String>::new()));
        {
            let c = Rc::clone(&chamadas);
            g.on_abrir(move || c.borrow_mut().push("abrir".to_owned()));
        }
        {
            let c = Rc::clone(&chamadas);
            g.on_escolhas(move |q, t, p| c.borrow_mut().push(format!("escolhas {q} {t} {p}")));
        }
        {
            let c = Rc::clone(&chamadas);
            g.on_confirmar(move |q, t, p| c.borrow_mut().push(format!("confirmar {q} {t} {p}")));
        }
        {
            let c = Rc::clone(&chamadas);
            g.on_fechar(move || c.borrow_mut().push("fechar".to_owned()));
        }
        {
            let c = Rc::clone(&chamadas);
            g.on_cancelar(move || c.borrow_mut().push("cancelar".to_owned()));
        }
        {
            let c = Rc::clone(&chamadas);
            g.on_dispensar(move || c.borrow_mut().push("dispensar".to_owned()));
        }
        g.invoke_abrir();
        g.invoke_escolhas(0, 2, true);
        g.invoke_confirmar(2, 3, false);
        g.invoke_fechar();
        g.invoke_cancelar();
        g.invoke_dispensar();
        assert_eq!(
            chamadas.borrow().as_slice(),
            [
                "abrir",
                "escolhas 0 2 true",
                "confirmar 2 3 false",
                "fechar",
                "cancelar",
                "dispensar",
            ]
        );
    }

    #[test]
    fn um_pânico_da_foto_zera_ocupada_e_a_mensagem_e_a_do_contrato() {
        let ocupada = AtomicBool::new(true);
        let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guarda = GuardaDeOcupada(&ocupada);
            panic!("falha de teste");
        }));
        assert!(resultado.is_err());
        assert!(!ocupada.load(Ordering::Relaxed));
        assert_eq!(
            FALHA_DO_PROGRAMA,
            "A foto final parou por um erro do programa. Tente de novo."
        );
    }

    #[test]
    fn encerrar_sem_foto_em_andamento_nao_espera_nada() {
        let mut foto = EstadoDaFoto::default();
        let inicio = Instant::now();
        encerrar(&mut foto);
        assert!(foto.cancelar.load(Ordering::Relaxed));
        assert!(inicio.elapsed() < Duration::from_millis(500));
    }
}
