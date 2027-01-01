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
        "Foto final gravada em {} ({largura} × {altura}, {}).",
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
            so_para_a_camera: Vec::new(),
            panorama: false,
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
            acrescentar_avisos(&mut texto, &foto.avisos, aviso_do_ceu, suspeitos);
            acervo_tela::com_aviso_de_credito(texto, credito)
        }
        // A foto ficou guardada: a mensagem diz onde, e leva os mesmos avisos e o crédito do sucesso.
        Err(Falha::Guardada { caminho, avisos }) => {
            let mut texto = Falha::Guardada {
                caminho,
                avisos: Vec::new(),
            }
            .to_string();
            acrescentar_avisos(&mut texto, &avisos, aviso_do_ceu, suspeitos);
            acervo_tela::com_aviso_de_credito(texto, credito)
        }
        Err(Falha::Cancelada) => "Foto final cancelada.".to_owned(),
        Err(falha) => falha.to_string(),
    }
}

/// Acrescenta os avisos ao texto, cada um como frase: maiúscula e ponto. O do céu já vem pronto.
fn acrescentar_avisos(
    texto: &mut String,
    avisos: &[String],
    aviso_do_ceu: Option<&str>,
    suspeitos: Option<&str>,
) {
    let mut frases: Vec<String> = avisos.iter().map(|a| frase(a)).collect();
    frases.extend(aviso_do_ceu.map(str::to_owned));
    frases.extend(suspeitos.map(frase));
    for aviso in frases {
        texto.push(' ');
        texto.push_str(&aviso);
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

/// Diz à tela se o programa de render (`cycles/axiordos-render.exe`) está instalado. A tela usa isso
/// para esconder o que depende dele (o diálogo e os créditos da foto final na tela Sobre).
fn atualizar_sem_programa(app: &Janela) {
    app.global::<FotoFinal>()
        .set_sem_programa(processo::localizar().is_none());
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
    atualizar_sem_programa(app);
    g.set_aviso_paralela(if em_perspectiva(camera.projecao) {
        "".into()
    } else {
        AVISO_PARALELA.into()
    });
    atualizar_resumo(app, 1, false);
    g.set_dialogo(true);
}

/// O destino da foto: o que a pessoa escolheu, com `.png` (o mesmo caminho da exportação de imagem).
pub fn destino_da_foto(escolhido: &Path) -> PathBuf {
    imagem_ui::caminho_da_imagem(escolhido)
}

/// Roda `trabalho` numa thread própria e entrega o texto final com `entregar`. `ocupada` volta a falso antes
/// da entrega, também quando o trabalho cai (pânico): a mesma guarda da exportação de imagem. Devolve a thread
/// e o canal que sai quando ela acaba (é o que deixa o fechamento esperar com prazo).
fn lancar(
    ocupada: Arc<AtomicBool>,
    trabalho: impl FnOnce() -> String + Send + 'static,
    entregar: impl FnOnce(String) + Send + 'static,
) -> std::io::Result<(JoinHandle<()>, Receiver<()>)> {
    let (terminou_tx, terminou_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("foto-final".into())
        .spawn(move || {
            // Sai por último: avisa quem espera que a thread acabou.
            let _terminou = terminou_tx;
            // Zera `ocupada` por qualquer caminho, inclusive o pânico.
            let _guarda = GuardaDeOcupada(&ocupada);
            let texto = std::panic::catch_unwind(std::panic::AssertUnwindSafe(trabalho))
                .unwrap_or_else(|_| FALHA_DO_PROGRAMA.to_owned());
            // Antes da entrega: quem clicar logo depois já pode abrir a foto de novo.
            ocupada.store(false, Ordering::Relaxed);
            entregar(texto);
        })?;
    Ok((thread, terminou_rx))
}

/// O aviso de que o céu ainda carregava: a foto usa o céu anterior, como na exportação de imagem.
pub fn aviso_para_o_ceu(carregando: bool) -> Option<&'static str> {
    carregando.then_some(imagem_ui::AVISO_DO_CEU_CARREGANDO)
}

/// Acrescenta o aviso do céu como frase separada. Vale para qualquer andamento, então o aviso não some
/// quando a faixa troca para "Preparando…" ou para o andamento do render.
pub fn com_aviso(texto: String, aviso: Option<&str>) -> String {
    match aviso {
        Some(aviso) => {
            // O texto ganha um ponto antes do aviso, se ainda não termina a frase.
            let texto = if texto.ends_with(['.', '…', '!', '?']) {
                texto
            } else {
                format!("{texto}.")
            };
            format!("{texto} {aviso}")
        }
        None => texto,
    }
}

/// Uma frase só: maiúscula no começo e ponto no fim (os avisos do programa chegam sem pontuação).
pub fn frase(texto: &str) -> String {
    let texto = texto.trim();
    let mut letras = texto.chars();
    let mut frase = match letras.next() {
        Some(primeira) => primeira.to_uppercase().chain(letras).collect::<String>(),
        None => return String::new(),
    };
    if !frase.ends_with(['.', '!', '?', '…']) {
        frase.push('.');
    }
    frase
}

/// Depois de "Limpando" o render já terminou: um andamento atrasado do render não volta para a faixa.
/// Devolve se o andamento deve ir para a tela, e marca a limpeza quando ela começa.
pub fn andamento_visivel(andamento: &Andamento, limpando: &mut bool) -> bool {
    match andamento {
        Andamento::Limpando | Andamento::Gravando => {
            *limpando = true;
            true
        }
        Andamento::Renderizando(_) => !*limpando,
        Andamento::Preparando => true,
    }
}

/// Começa a foto: copia a cena e a câmera, monta o pedido e roda `tirar_foto` numa thread. Se não
/// pode começar (paralela, sem programa), reabre o diálogo com a explicação.
fn iniciar(app: &Janela, e: &mut Estado, escolhido: PathBuf, escolhas: Escolhas) {
    if e.foto.ocupada.load(Ordering::Relaxed) {
        return;
    }
    let destino = destino_da_foto(&escolhido);
    let vista = vista_da_janela(app);
    let (largura, altura) =
        imagem_ui::tamanho_escolhido(escolhas.tamanho, escolhas.proporcao, vista);
    let camera = e.projeto.sessao.camera_vista();
    let cena_base = e.projeto.sessao.cena();
    let (cena, suspeitos) = e.projeto.sessao.preparar_cena_para_exportacao(&cena_base);
    let credito = acervo_tela::aviso_de_credito_na_exportacao(e.projeto.sessao.projeto());
    let aviso_do_ceu = aviso_para_o_ceu(crate::ceu_ui::carregando(e));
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
    g.set_faixa(com_aviso(inicio, aviso_do_ceu).into());
    let ocupada = Arc::clone(&e.foto.ocupada);
    let cancelar = Arc::clone(&e.foto.cancelar);
    let janela = app.as_weak();
    let janela_da_entrega = janela.clone();
    let trabalho = move || {
        let mut inicio_do_render = None;
        let mut limpando = false;
        let mut avisar = |andamento: Andamento| {
            if !andamento_visivel(&andamento, &mut limpando) {
                return;
            }
            let (texto, fracao) =
                texto_do_andamento(andamento, largura, altura, &mut inicio_do_render);
            let texto = com_aviso(texto, aviso_do_ceu);
            let _ =
                janela.upgrade_in_event_loop(move |app| andamento_na_faixa(&app, texto, fracao));
        };
        let resultado = processo::tirar_foto(pedido, &mut avisar, &cancelar);
        texto_do_resultado(
            resultado,
            largura,
            altura,
            suspeitos.as_deref(),
            credito,
            aviso_do_ceu,
        )
    };
    let entregar = move |texto: String| {
        let _ = janela_da_entrega.upgrade_in_event_loop(move |app| {
            let g = app.global::<FotoFinal>();
            g.set_exportando(false);
            g.set_cancelando(false);
            g.set_ocupada(false);
            g.set_faixa(texto.into());
        });
    };
    match lancar(ocupada, trabalho, entregar) {
        Ok((thread, terminou)) => {
            e.foto.thread = Some(thread);
            e.foto.terminou = Some(terminou);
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
    atualizar_sem_programa(&app);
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
mod testes;
