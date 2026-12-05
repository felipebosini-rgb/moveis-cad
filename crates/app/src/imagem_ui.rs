//! **Exportar imagem** (modo Realista): o botão da barra, o diálogo de tamanho, o "Salvar como" do
//! sistema e a exportação numa thread própria, com a faixa de andamento no rodapé.
//!
//! # Como não trava a janela
//!
//! - O diálogo de arquivo é `rfd::AsyncFileDialog` (como o de importar modelo): o `await` devolve o
//!   controle ao Slint.
//! - A exportação roda **fora da thread da interface**, com um `Renderizador` próprio criado em cima
//!   do mesmo `Device` e da mesma `Queue` do Slint (o wgpu permite usar os dois de várias threads).
//!   A janela continua a desenhar e a responder; a faixa do rodapé mostra o bloco em andamento e
//!   tem o botão "Parar" (o `progresso` do `vista3d` devolve `false` e a exportação termina com
//!   [`ErroExportacao::Cancelada`]).
//! - O que a thread conhece da cena é um `Arc<CenaVista>` imutável (a tela pode mudar de cena que
//!   a exportação segue com a que foi pedida).
//! - Ao terminar, a thread grava os arquivos e avisa a interface por `invoke_from_event_loop`,
//!   que só mexe nas propriedades da janela (sem tocar no estado compartilhado).
//!
//! Arquivos gravados (com `nome` = o escolhido sem `.png`): `nome.png` (a imagem final) e, com
//! "passes para a IA", `nome-albedo.png`, `-profundidade.png`, `-normais.png`, `-ids.png`,
//! `-grupos.png`, `-mascara.png`, `-contornos.png` e `-medidas.json`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::ComponentHandle;
use vista3d::exportacao::{
    ErroExportacao, MemoriaDaExportacao, PedidoExportacao, ProporcaoDaImagem,
    TAMANHOS_PREDEFINIDOS, memoria_da_exportacao, tamanho_pelo_maior_lado,
};
use vista3d::realista::ConteudoDaCena;
use vista3d::realista::materiais::triangulos_de_vidro;
use vista3d::realista::texturas::camadas_necessarias;
use vista3d::wgpu;
use vista3d::{CameraVista, CenaVista, OpcoesRealista, QualidadeRealista, Renderizador};

use crate::Janela;
use crate::arquivo_ui::Ctx;

/// O que o app guarda da exportação de imagem.
#[derive(Default)]
pub struct EstadoDaImagem {
    /// O dispositivo do Slint (para criar o `Renderizador` da thread de exportação).
    pub gpu: Option<(wgpu::Device, wgpu::Queue)>,
    /// Há uma exportação rodando (a própria thread apaga ao terminar).
    pub ocupada: Arc<AtomicBool>,
    /// A pessoa apertou "Parar".
    pub parar: Arc<AtomicBool>,
}

/// O que a exportação pede de tamanho: o do predefinido `indice` (16:9) ou, com
/// `proporcao_da_vista`, o mesmo maior lado na proporção da vista.
pub fn tamanho_escolhido(indice: i32, proporcao_da_vista: bool, vista: (u32, u32)) -> (u32, u32) {
    let (_, l, a) = TAMANHOS_PREDEFINIDOS[indice.clamp(0, 3) as usize];
    if proporcao_da_vista && vista.0 > 0 && vista.1 > 0 {
        let p = f64::from(vista.0) / f64::from(vista.1);
        if let Ok(t) = tamanho_pelo_maior_lado(l.max(a), ProporcaoDaImagem::DaVista(p)) {
            return t;
        }
    }
    (l, a)
}

/// O texto do diálogo: tamanho, blocos e memória estimada.
pub fn resumo(
    largura: u32,
    altura: u32,
    passes: bool,
    limite: u32,
    opcoes: &OpcoesRealista,
    cena: &CenaVista,
) -> String {
    let triangulos: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
    let conteudo = ConteudoDaCena {
        triangulos,
        aparencias: cena.aparencias.len(),
        texturas: camadas_necessarias(
            &cena.texturas,
            vista3d::realista::render::CAMADAS_MAXIMAS_TEXTURA,
        ),
        com_espelho: false,
        triangulos_de_vidro: triangulos_de_vidro(cena),
    };
    let mut o = opcoes.clone();
    o.qualidade = QualidadeRealista::imagem_final();
    match memoria_da_exportacao(largura, altura, limite, &o, passes, &conteudo) {
        Ok(m) => texto_do_resumo(largura, altura, passes, &m),
        Err(e) => e.to_string(),
    }
}

fn texto_do_resumo(largura: u32, altura: u32, passes: bool, m: &MemoriaDaExportacao) -> String {
    let mib = |b: u64| (b as f64 / 1_048_576.0).round() as u64;
    let blocos = if m.blocos > 1 {
        format!(" Sua placa de vídeo desenha em {} blocos.", m.blocos)
    } else {
        String::new()
    };
    format!(
        "{largura} × {altura} px, PNG de 8 bits.{blocos} Memória estimada: {} MiB na placa de vídeo e {} MiB no programa.{}",
        mib(m.gpu_total()),
        mib(m.cpu_total()),
        if passes {
            " Grava também albedo, profundidade, normais, ids, grupos, máscara, contornos e medidas (JSON)."
        } else {
            ""
        }
    )
}

/// Tira o `.png` do nome escolhido: a base dos arquivos dos passes.
pub fn nome_base(caminho: &Path) -> PathBuf {
    let mut c = caminho.to_path_buf();
    if c.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
        c.set_extension("");
    }
    c
}

/// O caminho do arquivo da imagem final (com `.png`).
pub fn caminho_da_imagem(caminho: &Path) -> PathBuf {
    let mut c = nome_base(caminho).into_os_string();
    c.push(".png");
    PathBuf::from(c)
}

/// O "Salvar como" do sistema, sem travar o laço de eventos. Em compilações de teste,
/// `AXIORDOS_TESTE_IMAGEM_SAIDA` dá o caminho sem abrir o diálogo (sob Xvfb ele não existe).
async fn escolher_destino() -> Option<PathBuf> {
    if cfg!(debug_assertions)
        && let Some(c) = std::env::var_os("AXIORDOS_TESTE_IMAGEM_SAIDA").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(c));
    }
    rfd::AsyncFileDialog::new()
        .set_title("Exportar imagem")
        .set_file_name("imagem.png")
        .add_filter("Imagem PNG", &["png"])
        .save_file()
        .await
        .map(|a| a.path().to_path_buf())
}

/// Tudo o que a thread de exportação precisa, já copiado do estado.
struct Trabalho {
    device: wgpu::Device,
    queue: wgpu::Queue,
    cena: Arc<CenaVista>,
    camera: CameraVista,
    opcoes: OpcoesRealista,
    largura: u32,
    altura: u32,
    passes: bool,
    destino: PathBuf,
    parar: Arc<AtomicBool>,
}

/// Roda a exportação (na thread própria) e grava os arquivos. Devolve a mensagem final.
fn executar(t: &Trabalho, janela: &slint::Weak<Janela>) -> Result<String, String> {
    let mut r = Renderizador::novo(&t.device, &t.queue);
    r.definir_cena(Arc::clone(&t.cena), t.camera.alvo);
    let mut pedido = PedidoExportacao::nova(t.largura, t.altura, &t.opcoes);
    if t.passes {
        pedido = pedido.com_passes();
    }
    let (l, a) = (t.largura, t.altura);
    let aviso = |texto: String, andamento: f32| {
        let _ = janela.upgrade_in_event_loop(move |app| {
            app.set_imagem_faixa(texto.into());
            app.set_imagem_andamento(andamento);
        });
    };
    aviso(format!("Exportando imagem {l} × {a}…"), 0.0);
    let mut progresso = |feito: usize, total: usize| -> bool {
        if total > 1 && feito < total {
            aviso(
                format!(
                    "Exportando imagem {l} × {a}: bloco {} de {total}…",
                    feito + 1
                ),
                feito as f32 / total as f32,
            );
        }
        !t.parar.load(Ordering::Relaxed)
    };
    let img = r
        .exportar_imagem(&t.camera, &pedido, Some(&mut progresso))
        .map_err(|e| match e {
            ErroExportacao::Cancelada => "Exportação interrompida.".to_string(),
            outro => outro.to_string(),
        })?;
    // Os recursos de GPU do `Renderizador` (dezenas a centenas de MiB a 4K) saem agora, antes de
    // codificar e gravar os PNG: numa placa integrada a memória é a mesma do processo.
    drop(r);
    if t.parar.load(Ordering::Relaxed) {
        return Err("Exportação interrompida.".to_string());
    }
    aviso(format!("Gravando os arquivos de {l} × {a}…"), 1.0);
    let escrever = |caminho: &Path, bytes: &[u8]| {
        std::fs::write(caminho, bytes)
            .map_err(|e| format!("Não foi possível gravar {}: {e}", caminho.display()))
    };
    let imagem = caminho_da_imagem(&t.destino);
    escrever(&imagem, &img.png_da_cor(&[]).map_err(|e| e.to_string())?)?;
    let mut n = 1;
    if let Some(p) = &img.passes {
        let base = nome_base(&t.destino);
        let nome = base
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "imagem".to_string());
        let pasta = base.parent().map(Path::to_path_buf).unwrap_or_default();
        for arquivo in p.arquivos(&nome, &[]).map_err(|e| e.to_string())? {
            escrever(&pasta.join(&arquivo.nome), &arquivo.bytes)?;
            n += 1;
        }
    }
    Ok(format!(
        "Imagem exportada ({l} × {a}, {n} arquivo{}): {}",
        if n == 1 { "" } else { "s" },
        imagem.display()
    ))
}

/// Zera `ocupada` ao sair do escopo, por qualquer caminho (inclusive o pânico).
struct GuardaDeOcupada<'a>(&'a AtomicBool);

impl Drop for GuardaDeOcupada<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// O texto de um pânico capturado (`&str` ou `String`) ou um genérico.
fn texto_do_panico(causa: &(dyn std::any::Any + Send)) -> String {
    causa
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| causa.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "erro interno".to_string())
}

/// Roda `trabalho` e publica a mensagem final (a da exportação ou a do erro). **Sempre** limpa
/// `ocupada` e publica uma mensagem, mesmo se o trabalho entrar em pânico: o dispositivo do Slint
/// não tem tratador de erros do wgpu, então uma falha da placa de vídeo (falta de memória a 4K numa
/// integrada, por exemplo) pode virar pânico nesta thread, e sem isto o app ficaria em
/// "Exportando…" para sempre, com o botão "Parar" sem efeito e sem aceitar nova exportação.
fn concluir_com_guarda(
    ocupada: &AtomicBool,
    trabalho: impl FnOnce() -> Result<String, String>,
    publicar: impl FnOnce(String),
) {
    let _guarda = GuardaDeOcupada(ocupada);
    let texto = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(trabalho)) {
        Ok(Ok(m) | Err(m)) => m,
        Err(causa) => format!(
            "A exportação falhou ({}). Tente um tamanho menor ou feche outros programas.",
            texto_do_panico(causa.as_ref())
        ),
    };
    publicar(texto);
}

/// Começa a exportação numa thread. A interface já mostra a faixa de andamento.
fn iniciar(app: &Janela, e: &mut crate::Estado, destino: PathBuf, tamanho: (i32, bool, bool)) {
    let (indice, passes, da_vista) = tamanho;
    if e.imagem.ocupada.load(Ordering::Relaxed) {
        return;
    }
    let Some((device, queue)) = e.imagem.gpu.clone() else {
        app.set_imagem_faixa("Não foi possível exportar: a vista 3D ainda não iniciou.".into());
        return;
    };
    let vista = (
        app.get_vista_largura().max(0) as u32,
        app.get_vista_altura().max(0) as u32,
    );
    let (largura, altura) = tamanho_escolhido(indice, da_vista, vista);
    let mut opcoes = e.realista.clone();
    opcoes.qualidade = QualidadeRealista::imagem_final();
    let trabalho = Trabalho {
        device,
        queue,
        cena: e.projeto.sessao.cena(),
        camera: e.projeto.sessao.camera_vista(),
        opcoes,
        largura,
        altura,
        passes,
        destino,
        parar: Arc::clone(&e.imagem.parar),
    };
    e.imagem.parar.store(false, Ordering::Relaxed);
    e.imagem.ocupada.store(true, Ordering::Relaxed);
    app.set_imagem_exportando(true);
    app.set_imagem_andamento(0.0);
    app.set_imagem_faixa(format!("Exportando imagem {largura} × {altura}…").into());
    let ocupada = Arc::clone(&e.imagem.ocupada);
    let janela = app.as_weak();
    let lancada = std::thread::Builder::new()
        .name("exportar-imagem".into())
        .spawn({
            let ocupada = Arc::clone(&ocupada);
            move || {
                concluir_com_guarda(
                    &ocupada,
                    || executar(&trabalho, &janela),
                    |texto| {
                        let _ = janela.upgrade_in_event_loop(move |app| {
                            app.set_imagem_exportando(false);
                            app.set_imagem_faixa(texto.into());
                        });
                    },
                );
            }
        });
    if let Err(erro) = lancada {
        ocupada.store(false, Ordering::Relaxed);
        app.set_imagem_exportando(false);
        app.set_imagem_faixa(format!("Não foi possível iniciar a exportação: {erro}").into());
    }
}

/// Atualiza o texto do diálogo para as escolhas atuais.
fn atualizar_resumo(
    app: &Janela,
    e: &mut crate::Estado,
    indice: i32,
    passes: bool,
    da_vista: bool,
) {
    let vista = (
        app.get_vista_largura().max(0) as u32,
        app.get_vista_altura().max(0) as u32,
    );
    let (l, a) = tamanho_escolhido(indice, da_vista, vista);
    let limite = e
        .imagem
        .gpu
        .as_ref()
        .map_or(2048, |(d, _)| d.limits().max_texture_dimension_2d);
    let cena = e.projeto.sessao.cena();
    app.set_imagem_resumo(resumo(l, a, passes, limite, &e.realista, &cena).into());
}

/// Liga os callbacks da janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    {
        let ctx = ctx.clone();
        app.on_imagem_abrir(move || {
            ctx.com_estado_e_janela(|app, e| {
                if e.imagem.ocupada.load(Ordering::Relaxed) {
                    return;
                }
                let (i, p, v) = (
                    app.get_imagem_tamanho(),
                    app.get_imagem_passes(),
                    app.get_imagem_proporcao_vista(),
                );
                atualizar_resumo(app, e, i, p, v);
                app.set_imagem_dialogo(true);
            });
        });
    }
    {
        let ctx = ctx.clone();
        app.on_imagem_escolhas(move |i, p, v| {
            ctx.com_estado_e_janela(|app, e| atualizar_resumo(app, e, i, p, v));
        });
    }
    {
        let ctx = ctx.clone();
        app.on_imagem_confirmar(move |i, p, v| {
            if ctx.ocupado.replace(true) {
                return;
            }
            if let Some(app) = ctx.app.upgrade() {
                app.set_imagem_dialogo(false);
            }
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let destino = escolher_destino().await;
                ctx2.ocupado.set(false);
                if let Some(destino) = destino {
                    ctx2.com_estado_e_janela(|app, e| iniciar(app, e, destino, (i, p, v)));
                }
            });
            if lancado.is_err() {
                ctx.ocupado.set(false);
            }
        });
    }
    {
        let ctx = ctx.clone();
        app.on_imagem_parar(move || {
            ctx.com_estado(|e| e.imagem.parar.store(true, Ordering::Relaxed));
        });
    }
    {
        let ctx = ctx.clone();
        app.on_imagem_dispensar(move || {
            if let Some(app) = ctx.app.upgrade() {
                app.set_imagem_faixa("".into());
            }
        });
    }

    // Só em compilações de teste (capturas sob Xvfb, onde ninguém clica):
    // `AXIORDOS_TESTE_IMAGEM=abrir` abre o diálogo; `=exportar` exporta (tamanho de
    // `AXIORDOS_TESTE_IMAGEM_TAMANHO`, 0 a 3; passes se `AXIORDOS_TESTE_IMAGEM_PASSES` existe) para
    // `AXIORDOS_TESTE_IMAGEM_SAIDA`. Os dois ligam o modo Realista.
    if cfg!(debug_assertions)
        && let Some(modo) = std::env::var_os("AXIORDOS_TESTE_IMAGEM")
    {
        let indice = std::env::var("AXIORDOS_TESTE_IMAGEM_TAMANHO")
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(1);
        let passes = std::env::var_os("AXIORDOS_TESTE_IMAGEM_PASSES").is_some();
        app.set_imagem_tamanho(indice);
        app.set_imagem_passes(passes);
        let ctx2 = ctx.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
            ctx2.com_estado_e_janela(|app, e| {
                e.projeto
                    .sessao
                    .definir_modo_vista(vista3d::ModoVista::Realista);
                crate::redesenhar(app, e);
            });
        });
        let ctx3 = ctx.clone();
        let exportar = modo == "exportar";
        slint::Timer::single_shot(std::time::Duration::from_millis(4000), move || {
            ctx3.com_estado_e_janela(|app, e| {
                if exportar {
                    if let Some(destino) = std::env::var_os("AXIORDOS_TESTE_IMAGEM_SAIDA") {
                        iniciar(app, e, PathBuf::from(destino), (indice, passes, false));
                    }
                } else {
                    atualizar_resumo(app, e, indice, passes, false);
                    app.set_imagem_dialogo(true);
                }
            });
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_tamanhos_predefinidos_e_a_proporcao_da_vista() {
        assert_eq!(tamanho_escolhido(0, false, (1000, 500)), (1280, 720));
        assert_eq!(tamanho_escolhido(3, false, (1000, 500)), (3840, 2160));
        // Vista 2:1: o maior lado do predefinido vale para a largura.
        assert_eq!(tamanho_escolhido(3, true, (1000, 500)), (3840, 1920));
        // Vista alta (1:2): o maior lado é a altura.
        assert_eq!(tamanho_escolhido(1, true, (500, 1000)), (960, 1920));
        // Sem vista (tamanho 0): o predefinido.
        assert_eq!(tamanho_escolhido(1, true, (0, 0)), (1920, 1080));
        // Índice fora da faixa: o mais próximo.
        assert_eq!(tamanho_escolhido(9, false, (1, 1)), (3840, 2160));
    }

    #[test]
    fn um_panico_na_exportacao_limpa_o_estado_e_mostra_o_erro() {
        let ocupada = AtomicBool::new(true);
        let mut publicado = None;
        concluir_com_guarda(
            &ocupada,
            || -> Result<String, String> { panic!("wgpu error: Validation Error") },
            |t| publicado = Some(t),
        );
        assert!(!ocupada.load(Ordering::Relaxed), "continua 'Exportando…'");
        let texto = publicado.expect("a faixa recebe uma mensagem");
        assert!(texto.contains("falhou") && texto.contains("Validation Error"));
        // Sem pânico: a mensagem do trabalho, e o estado também é limpo (sucesso e erro).
        for (res, esperado) in [
            (Ok("ok".to_string()), "ok"),
            (Err("ruim".to_string()), "ruim"),
        ] {
            ocupada.store(true, Ordering::Relaxed);
            let mut p = None;
            concluir_com_guarda(&ocupada, || res, |t| p = Some(t));
            assert_eq!(p.as_deref(), Some(esperado));
            assert!(!ocupada.load(Ordering::Relaxed));
        }
    }

    #[test]
    fn nomes_dos_arquivos() {
        assert_eq!(
            nome_base(Path::new("/tmp/cozinha.png")),
            PathBuf::from("/tmp/cozinha")
        );
        assert_eq!(
            nome_base(Path::new("/tmp/cozinha.PNG")),
            PathBuf::from("/tmp/cozinha")
        );
        assert_eq!(
            nome_base(Path::new("/tmp/cozinha")),
            PathBuf::from("/tmp/cozinha")
        );
        assert_eq!(
            caminho_da_imagem(Path::new("/tmp/cozinha")),
            PathBuf::from("/tmp/cozinha.png")
        );
        // Um ponto no nome não é extensão de PNG.
        assert_eq!(
            caminho_da_imagem(Path::new("/tmp/v1.2")),
            PathBuf::from("/tmp/v1.2.png")
        );
    }
}
