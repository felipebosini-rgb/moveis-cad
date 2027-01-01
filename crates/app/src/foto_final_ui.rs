//! A tela da foto final: as contas que ela mostra (qualidade e amostras, porcentagem, tempo que falta,
//! textos da faixa e do fim). São funções puras, com teste. O diálogo em Slint e a ligação ao programa
//! ficam nas próximas etapas da C5c.

use std::path::Path;
use std::time::Duration;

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

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use modelo::Projecao;
use render_cena::{OpcoesDaFoto, Saida};
use slint::ComponentHandle;

use crate::acervo_tela;
use crate::arquivo_ui::Ctx;
use crate::foto_final::processo::{self, Andamento, Falha, FotoPronta, PedidoDaFoto};
use crate::imagem_ui;
use crate::{Estado, FotoFinal, Janela};

/// O que a foto guarda enquanto existe: uma por vez, e o pedido de cancelar.
#[derive(Default)]
pub struct EstadoDaFoto {
    pub ocupada: Arc<AtomicBool>,
    pub cancelar: Arc<AtomicBool>,
}

/// O aviso quando a vista está em perspectiva ou em paralela: a foto só sai em perspectiva.
pub const AVISO_PARALELA: &str =
    "A foto final usa a vista em perspectiva. Troque a projeção e abra de novo.";
/// O nome do arquivo sugerido no "Salvar como" (o mesmo padrão do "imagem.png").
pub const NOME_SUGERIDO: &str = "foto-final.png";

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

/// O texto do fim: o caminho e os avisos da exportação, os blocos suspeitos e o crédito CC BY.
pub fn texto_do_resultado(
    resultado: Result<FotoPronta, Falha>,
    largura: u32,
    altura: u32,
    suspeitos: Option<&str>,
    credito: Option<&'static str>,
) -> String {
    match resultado {
        Ok(foto) => {
            let mut texto = texto_do_fim(&foto.caminho, largura, altura, foto.duracao);
            for aviso in &foto.avisos {
                texto.push(' ');
                texto.push_str(aviso);
            }
            if let Some(aviso) = suspeitos {
                texto.push(' ');
                texto.push_str(aviso);
            }
            acervo_tela::com_aviso_de_credito(texto, credito)
        }
        Err(Falha::Cancelada) => "Foto final cancelada.".to_owned(),
        Err(falha) => falha.to_string(),
    }
}

fn atualizar_resumo(app: &Janela, tamanho: i32, proporcao: bool) {
    let (largura, altura) = imagem_ui::tamanho_escolhido(tamanho, proporcao, vista_da_janela(app));
    app.global::<FotoFinal>()
        .set_resumo(resumo_da_foto(largura, altura).into());
}

fn abrir(app: &Janela, e: &mut Estado) {
    if e.foto.ocupada.load(Ordering::Relaxed) {
        return;
    }
    let g = app.global::<FotoFinal>();
    g.set_qualidade(1);
    g.set_tamanho(1);
    g.set_proporcao_vista(false);
    g.set_sem_programa(processo::localizar().is_none());
    let camera = e.projeto.sessao.camera_vista();
    g.set_aviso_paralela(if em_perspectiva(camera.projecao) {
        "".into()
    } else {
        AVISO_PARALELA.into()
    });
    atualizar_resumo(app, 1, false);
    g.set_dialogo(true);
}

/// Começa a foto: copia a cena e a câmera, monta o pedido e roda `tirar_foto` numa thread.
fn iniciar(
    app: &Janela,
    e: &mut Estado,
    destino: PathBuf,
    qualidade: i32,
    tamanho: i32,
    proporcao: bool,
) {
    if e.foto.ocupada.load(Ordering::Relaxed) {
        return;
    }
    let g = app.global::<FotoFinal>();
    let Some(programa) = processo::localizar() else {
        g.set_sem_programa(true);
        return;
    };
    let (largura, altura) = imagem_ui::tamanho_escolhido(tamanho, proporcao, vista_da_janela(app));
    let camera = e.projeto.sessao.camera_vista();
    if !em_perspectiva(camera.projecao) {
        g.set_aviso_paralela(AVISO_PARALELA.into());
        return;
    }
    let cena_base = e.projeto.sessao.cena();
    let (cena, suspeitos) = e.projeto.sessao.preparar_cena_para_exportacao(&cena_base);
    let credito = acervo_tela::aviso_de_credito_na_exportacao(e.projeto.sessao.projeto());
    let pedido = PedidoDaFoto {
        cena,
        opcoes: OpcoesDaFoto {
            nome: "foto".to_owned(),
            saida: Saida {
                largura,
                altura,
                amostras: processo_qualidade(qualidade).amostras(),
                semente: 1,
                limpar_ruido: true,
            },
            camera,
            realista: e.realista.clone(),
            sem_sombra: e.projeto.sessao.blocos_que_nao_fazem_sombra(),
        },
        destino,
        threads: processo::threads_padrao(),
        programa,
    };
    e.foto.cancelar.store(false, Ordering::Relaxed);
    e.foto.ocupada.store(true, Ordering::Relaxed);
    g.set_ocupada(true);
    g.set_exportando(true);
    g.set_cancelando(false);
    g.set_andamento(0.0);
    g.set_faixa(format!("Foto final {largura} × {altura}: calculando o tempo").into());
    let ocupada = Arc::clone(&e.foto.ocupada);
    let cancelar = Arc::clone(&e.foto.cancelar);
    let janela = app.as_weak();
    let lancada = std::thread::Builder::new()
        .name("foto-final".into())
        .spawn(move || {
            let mut inicio = None;
            let resultado = {
                let mut avisar = |andamento: Andamento| {
                    let (texto, fracao) =
                        texto_do_andamento(andamento, largura, altura, &mut inicio);
                    let _ = janela.upgrade_in_event_loop(move |app| {
                        let g = app.global::<FotoFinal>();
                        g.set_faixa(texto.into());
                        g.set_andamento(fracao);
                    });
                };
                processo::tirar_foto(pedido, &mut avisar, &cancelar)
            };
            ocupada.store(false, Ordering::Relaxed);
            let texto =
                texto_do_resultado(resultado, largura, altura, suspeitos.as_deref(), credito);
            let _ = janela.upgrade_in_event_loop(move |app| {
                let g = app.global::<FotoFinal>();
                g.set_exportando(false);
                g.set_cancelando(false);
                g.set_ocupada(false);
                g.set_faixa(texto.into());
            });
        });
    if lancada.is_err() {
        e.foto.ocupada.store(false, Ordering::Relaxed);
        g.set_ocupada(false);
        g.set_exportando(false);
        g.set_faixa("Não foi possível iniciar a foto final.".into());
    }
}

fn processo_qualidade(indice: i32) -> Qualidade {
    Qualidade::do_indice(indice)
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

/// Liga os callbacks do global `FotoFinal`. Cada um tem um teste que o aciona.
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
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let destino = escolher_destino().await;
                ctx2.ocupado.set(false);
                if let Some(destino) = destino {
                    ctx2.com_estado_e_janela(|app, e| {
                        iniciar(app, e, destino, qualidade, tamanho, proporcao)
                    });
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
        g.on_cancelar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.foto.cancelar.store(true, Ordering::Relaxed);
                let g = app.global::<FotoFinal>();
                g.set_cancelando(true);
                g.set_faixa("Cancelando…".into());
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_dispensar(move || {
            if let Some(app) = ctx.app.upgrade() {
                app.global::<FotoFinal>().set_faixa("".into());
            }
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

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
}

#[cfg(test)]
mod testes_da_ligacao {
    use super::*;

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
    fn o_resultado_mostra_o_caminho_os_avisos_e_as_falhas() {
        let foto = FotoPronta {
            caminho: PathBuf::from("/x/foto.png"),
            avisos: vec!["Luz fora da cena.".to_owned()],
            duracao: Duration::from_secs(130),
        };
        let texto = texto_do_resultado(Ok(foto), 640, 360, Some("Bloco suspeito."), None);
        assert!(
            texto.starts_with("Foto final gravada em /x/foto.png (640 × 360, 2 min 10 s)"),
            "{texto}"
        );
        assert!(
            texto.contains("Luz fora da cena.") && texto.ends_with("Bloco suspeito."),
            "{texto}"
        );
        assert_eq!(
            texto_do_resultado(Err(Falha::Cancelada), 640, 360, None, None),
            "Foto final cancelada."
        );
        assert!(
            texto_do_resultado(Err(Falha::SemImagem), 640, 360, None, None)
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
}
