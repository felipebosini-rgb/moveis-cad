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
//!
//! # Gravação (`gravar_conjunto`)
//!
//! - **Tudo ou nada**: cada arquivo vai para um temporário na mesma pasta (`nome.png.parcial`...) e
//!   só quando todos foram gravados os temporários são renomeados para os nomes finais. Uma falha
//!   (disco cheio, permissão) apaga os temporários e não altera nenhum arquivo existente: nunca
//!   fica um PNG truncado nem um conjunto misto de passes novos e velhos.
//! - **Renomeio**: a imagem principal é renomeada por **último** (se um passe falha, a imagem que o
//!   usuário já tinha continua intacta); cada renomeio é repetido até 5 vezes com 100 ms de espera
//!   (antivírus e indexador do Windows seguram o arquivo por instantes); se ainda assim falhar, a
//!   mensagem diz quais arquivos já foram substituídos e quais não.
//! - **Nomes**: o nome base é um caminho do sistema (`OsString`); o programa nunca o converte para
//!   texto para montar os nomes, então os passes têm exatamente o nome da imagem, mesmo no Linux com
//!   nomes que não são UTF-8.
//! - **Sobrescrita**: o diálogo "Salvar como" do sistema confirma só `nome.png`. Os arquivos dos
//!   passes com o mesmo nome base são **substituídos sem nova pergunta**, e a mensagem final diz
//!   quantos foram.
//! - **Exportar sem passes por cima de uma exportação com passes**: os passes antigos **não são
//!   apagados** (o programa não apaga arquivos do usuário), mas a mensagem final **avisa** que eles
//!   existem e que não são desta imagem. Quem junta os arquivos para a IA deve conferir a
//!   `largura`/`altura` do `-medidas.json` com a imagem, ou exportar com os passes.

use crate::acervo_tela;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::ComponentHandle;
use vista3d::exportacao::{
    ErroExportacao, MemoriaDaExportacao, PedidoExportacao, ProporcaoDaImagem, SUFIXOS_DOS_PASSES,
    TAMANHOS_PREDEFINIDOS, memoria_da_exportacao, tamanho_pelo_maior_lado,
};
use vista3d::realista::compat::opcoes_efetivas;
use vista3d::realista::materiais::triangulos_de_vidro;
use vista3d::realista::texturas::{camadas_necessarias, texturas_efetivas};
use vista3d::realista::{Capacidades, ConteudoDaCena};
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

/// A memória de GPU que a luz indireta da vista segura durante a exportação (0 fora do Realista ou
/// com a opção desligada, quando a vista não tem `MemoriaRealista`).
fn indireta_segurada(vista: Option<vista3d::MemoriaRealista>) -> u64 {
    vista.map_or(0, |m| m.indireta)
}

/// O texto do diálogo: tamanho, blocos e memória estimada. `indireta_da_vista` é a memória de GPU
/// que a luz indireta da vista segura enquanto a exportação roda (outro `Renderizador`, mesma
/// placa: `Renderizador::memoria_realista().indireta`; 0 fora do Realista ou com a opção desligada).
#[allow(clippy::too_many_arguments)]
pub fn resumo(
    largura: u32,
    altura: u32,
    passes: bool,
    limite: u32,
    opcoes: &OpcoesRealista,
    cena: &CenaVista,
    capacidades: &Capacidades,
    indireta_da_vista: u64,
) -> String {
    let triangulos: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
    let conteudo = ConteudoDaCena {
        triangulos,
        aparencias: cena.aparencias.len(),
        texturas: camadas_necessarias(
            &texturas_efetivas(&cena.texturas, opcoes.relevo_das_fotos),
            vista3d::realista::render::CAMADAS_MAXIMAS_TEXTURA,
        ),
        com_espelho: false,
        triangulos_de_vidro: triangulos_de_vidro(cena),
        indireta_da_vista,
    };
    let mut o = opcoes.clone();
    o.qualidade = QualidadeRealista::imagem_final();
    // No modo de compatibilidade a margem dos blocos é menor (teto do raio do GTAO em pixels).
    let o = opcoes_efetivas(&o, capacidades);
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
    /// O aviso dos créditos CC BY do projeto (`None` quando não há obra CC BY).
    aviso_de_credito: Option<&'static str>,
}

/// O aviso de que o céu escolhido ainda não tinha chegado quando a exportação começou.
pub(crate) const AVISO_DO_CEU_CARREGANDO: &str =
    "O céu escolhido ainda está carregando; a imagem usa o céu anterior.";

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
    let imagem = caminho_da_imagem(&t.destino);
    let base = nome_base(&t.destino);
    let mut arquivos = vec![(
        imagem.clone(),
        img.png_da_cor(&[]).map_err(|e| e.to_string())?,
    )];
    if let Some(p) = &img.passes {
        // Sem passar o nome por texto: o sufixo é juntado ao caminho como `OsString`.
        for a in p.arquivos("", &[]).map_err(|e| e.to_string())? {
            arquivos.push((com_sufixo(&base, &a.nome), a.bytes));
        }
    }
    let antigos = if img.passes.is_none() {
        passes_antigos(&base)
    } else {
        Vec::new()
    };
    // O "Salvar como" do sistema já confirmou a imagem principal; os passes são sobrescritos sem
    // pergunta, e a mensagem diz quantos foram.
    let imagem_existia = imagem.exists();
    let substituidos = gravar_conjunto(&arquivos)?.saturating_sub(usize::from(imagem_existia));
    let n = arquivos.len();
    let mut texto = format!(
        "Imagem exportada ({l} × {a}, {n} arquivo{}): {}",
        if n == 1 { "" } else { "s" },
        imagem.display()
    );
    if substituidos > 1 || (substituidos == 1 && n > 1) {
        texto.push_str(&format!(
            " Substituiu {substituidos} arquivo(s) que já existiam."
        ));
    }
    if !antigos.is_empty() {
        texto.push_str(&format!(
            " Atenção: já existiam {} arquivo(s) de passes para a IA com este nome ({}…) de uma exportação anterior; eles NÃO são desta imagem e não foram apagados.",
            antigos.len(),
            antigos[0].display()
        ));
    }
    Ok(acervo_tela::com_aviso_de_credito(texto, t.aviso_de_credito))
}

/// `base` com `sufixo` colado ao nome (`/pasta/cozinha` + `-ids.png`), sem converter para texto.
pub fn com_sufixo(base: &Path, sufixo: &str) -> PathBuf {
    let mut s = base.as_os_str().to_os_string();
    s.push(sufixo);
    PathBuf::from(s)
}

/// Os arquivos de passes que já existem com o nome base (de uma exportação anterior com passes).
pub fn passes_antigos(base: &Path) -> Vec<PathBuf> {
    SUFIXOS_DOS_PASSES
        .iter()
        .map(|s| com_sufixo(base, s))
        .filter(|c| c.exists())
        .collect()
}

/// O nome do arquivo temporário de `destino`: ao lado dele, na mesma pasta (o `rename` só é
/// atômico dentro do mesmo sistema de arquivos).
fn temporario_de(destino: &Path) -> PathBuf {
    com_sufixo(destino, ".parcial")
}

/// Quantas vezes cada renomeio é tentado antes de desistir, e a espera entre as tentativas. No
/// Windows o antivírus e o indexador seguram por instantes o arquivo recém-gravado, e o `rename`
/// falha com "acesso negado" sem que nada esteja errado de verdade (o instalador do Rust faz o
/// mesmo).
pub(crate) const TENTATIVAS_DO_RENOMEIO: u32 = 5;
pub(crate) const ESPERA_ENTRE_TENTATIVAS: std::time::Duration =
    std::time::Duration::from_millis(100);

/// Grava o conjunto de arquivos **de uma vez só**: cada um vai primeiro para um temporário na mesma
/// pasta (`nome.parcial`) e só quando todos foram gravados os temporários são renomeados para os
/// nomes finais. Se algo falha antes dos renomeios (disco cheio, permissão), os temporários são
/// apagados e **nenhum arquivo existente é alterado**: sem PNG truncado nem conjunto misto de
/// passes novos e velhos. Devolve quantos dos arquivos já existiam (e foram substituídos).
///
/// O **primeiro** da lista é a imagem principal e é renomeado **por último**: se um renomeio falha,
/// a imagem que o usuário já tinha continua intacta (o conjunto novo só vira a "imagem" quando
/// todos os passes já foram trocados). Cada renomeio é tentado até [`TENTATIVAS_DO_RENOMEIO`]
/// vezes, com [`ESPERA_ENTRE_TENTATIVAS`] entre elas. Se mesmo assim falhar, a mensagem diz quais
/// arquivos **já foram substituídos** pelos novos e quais não; os temporários que sobraram são
/// apagados.
///
/// Um destino que é uma pasta é recusado antes de qualquer gravação.
pub fn gravar_conjunto(arquivos: &[(PathBuf, Vec<u8>)]) -> Result<usize, String> {
    gravar_conjunto_com(
        arquivos,
        |de, para| std::fs::rename(de, para),
        TENTATIVAS_DO_RENOMEIO,
        ESPERA_ENTRE_TENTATIVAS,
    )
}

/// [`gravar_conjunto`] com o renomeio, o número de tentativas e a espera dados (para os testes).
pub(crate) fn gravar_conjunto_com(
    arquivos: &[(PathBuf, Vec<u8>)],
    mut renomear: impl FnMut(&Path, &Path) -> std::io::Result<()>,
    tentativas: u32,
    espera: std::time::Duration,
) -> Result<usize, String> {
    for (destino, _) in arquivos {
        if destino.is_dir() {
            return Err(format!(
                "Não foi possível gravar {}: já existe uma pasta com esse nome.",
                destino.display()
            ));
        }
    }
    let temporarios: Vec<PathBuf> = arquivos.iter().map(|(d, _)| temporario_de(d)).collect();
    let apagar = |indices: &[usize]| {
        for &i in indices {
            let _ = std::fs::remove_file(&temporarios[i]);
        }
    };
    for (i, (destino, bytes)) in arquivos.iter().enumerate() {
        if let Err(e) = std::fs::write(&temporarios[i], bytes) {
            apagar(&(0..arquivos.len()).collect::<Vec<_>>());
            return Err(format!(
                "Não foi possível gravar {}: {e}",
                destino.display()
            ));
        }
    }
    let substituidos = arquivos.iter().filter(|(d, _)| d.exists()).count();
    // Do último ao primeiro: a imagem principal (a primeira) por último.
    let ordem: Vec<usize> = (0..arquivos.len()).rev().collect();
    for (posicao, &i) in ordem.iter().enumerate() {
        let destino = &arquivos[i].0;
        let mut resultado = renomear(&temporarios[i], destino);
        for _ in 1..tentativas {
            if resultado.is_ok() {
                break;
            }
            std::thread::sleep(espera);
            resultado = renomear(&temporarios[i], destino);
        }
        if let Err(e) = resultado {
            apagar(&ordem[posicao..]);
            let nomes = |indices: &[usize]| {
                indices
                    .iter()
                    .map(|&k| arquivos[k].0.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let ja = &ordem[..posicao];
            let resto = &ordem[posicao..];
            let situacao = if ja.is_empty() {
                "Nenhum arquivo foi substituído.".to_string()
            } else {
                format!(
                    "Já foram substituídos pelos novos: {}. NÃO foram substituídos (continuam os antigos, se existiam): {}.",
                    nomes(ja),
                    nomes(resto)
                )
            };
            return Err(format!(
                "Não foi possível gravar {}: {e}. {situacao}",
                destino.display()
            ));
        }
    }
    Ok(substituidos)
}

/// Zera `ocupada` ao sair do escopo, por qualquer caminho (inclusive o pânico).
pub(crate) struct GuardaDeOcupada<'a>(pub(crate) &'a AtomicBool);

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
    let aviso_do_ceu = crate::ceu_ui::carregando(e).then_some(AVISO_DO_CEU_CARREGANDO);
    let cena_base = e.projeto.sessao.cena();
    let (cena_exportacao, aviso_suspeitos) =
        e.projeto.sessao.preparar_cena_para_exportacao(&cena_base);
    let trabalho = Trabalho {
        device,
        queue,
        cena: Arc::new(cena_exportacao),
        camera: e.projeto.sessao.camera_vista(),
        opcoes,
        largura,
        altura,
        passes,
        destino,
        parar: Arc::clone(&e.imagem.parar),
        aviso_de_credito: acervo_tela::aviso_de_credito_na_exportacao(e.projeto.sessao.projeto()),
    };
    e.imagem.parar.store(false, Ordering::Relaxed);
    e.imagem.ocupada.store(true, Ordering::Relaxed);
    app.set_imagem_exportando(true);
    app.set_imagem_andamento(0.0);
    let inicio = format!("Exportando imagem {largura} × {altura}…");
    app.set_imagem_faixa(
        match aviso_do_ceu {
            Some(aviso) => format!("{inicio} {aviso}"),
            None => inicio,
        }
        .into(),
    );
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
                        // A mensagem final repete o aviso: a faixa já passou pelo andamento.
                        let texto = match aviso_do_ceu {
                            Some(aviso) => format!("{texto} {aviso}"),
                            None => texto,
                        };
                        let texto = match aviso_suspeitos.as_deref() {
                            Some(aviso) => format!("{texto} {aviso}"),
                            None => texto,
                        };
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
    let (cena_exportacao, aviso_suspeitos) = e.projeto.sessao.preparar_cena_para_exportacao(&cena);
    let capacidades = e
        .render
        .as_ref()
        .map(|r| r.capacidades().clone())
        .unwrap_or_default();
    // A luz indireta da vista continua alocada durante a exportação (M5).
    let indireta_da_vista = indireta_segurada(e.render.as_ref().and_then(|r| r.memoria_realista()));
    let mut texto = resumo(
        l,
        a,
        passes,
        limite,
        &e.realista,
        &cena_exportacao,
        &capacidades,
        indireta_da_vista,
    );
    if let Some(aviso) = aviso_suspeitos {
        texto.push('\n');
        texto.push_str(&aviso);
    }
    app.set_imagem_resumo(texto.into());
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
    fn o_dialogo_pega_a_indireta_da_memoria_realista_da_vista() {
        // E2 do PR 45: a passagem da memória da vista ao diálogo (o `0` fixo sobrevivia).
        let m = vista3d::MemoriaRealista {
            indireta: 123 * 1_048_576,
            alvos: 9,
            ..Default::default()
        };
        assert_eq!(indireta_segurada(Some(m)), 123 * 1_048_576);
        assert_eq!(
            indireta_segurada(Some(vista3d::MemoriaRealista::default())),
            0
        );
        assert_eq!(indireta_segurada(None), 0);
    }

    #[test]
    fn o_resumo_da_exportacao_desconta_a_indireta_que_a_vista_segura() {
        // M5: a luz indireta da vista (BVH, acumulador, caches) fica alocada enquanto a exportação
        // roda e entra na memória de GPU do diálogo.
        let cena = CenaVista::default();
        let o = OpcoesRealista::default();
        let mib_na_placa = |indireta_da_vista: u64| -> u64 {
            let t = resumo(
                1280,
                720,
                false,
                8192,
                &o,
                &cena,
                &Capacidades::default(),
                indireta_da_vista,
            );
            let depois = t.split("Memória estimada: ").nth(1).expect(&t);
            depois.split(' ').next().unwrap().parse().expect(&t)
        };
        let sem = mib_na_placa(0);
        assert_eq!(mib_na_placa(200 * 1_048_576), sem + 200);
        assert_eq!(mib_na_placa(1_048_576 * 1024), sem + 1024);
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

    /// Uma pasta nova e vazia em `temp_dir`, apagada ao sair do escopo.
    struct PastaDeTeste(PathBuf);

    impl PastaDeTeste {
        fn nova(nome: &str) -> Self {
            let p = std::env::temp_dir().join(format!("axiordos-{nome}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            PastaDeTeste(p)
        }

        fn arquivos(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        }
    }

    impl Drop for PastaDeTeste {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn grava_o_conjunto_inteiro_sem_deixar_temporarios() {
        let pasta = PastaDeTeste::nova("conjunto");
        let base = pasta.0.join("cozinha");
        let arquivos = vec![
            (caminho_da_imagem(&base), b"imagem".to_vec()),
            (com_sufixo(&base, "-ids.png"), b"ids".to_vec()),
            (com_sufixo(&base, "-medidas.json"), b"{}".to_vec()),
        ];
        assert_eq!(gravar_conjunto(&arquivos), Ok(0));
        assert_eq!(
            pasta.arquivos(),
            ["cozinha-ids.png", "cozinha-medidas.json", "cozinha.png"]
        );
        assert_eq!(
            std::fs::read(com_sufixo(&base, "-ids.png")).unwrap(),
            b"ids"
        );
        // De novo por cima: tudo substituído e nenhum temporário sobra.
        let novos: Vec<_> = arquivos
            .iter()
            .map(|(c, _)| (c.clone(), b"novo".to_vec()))
            .collect();
        assert_eq!(gravar_conjunto(&novos), Ok(3));
        assert_eq!(std::fs::read(caminho_da_imagem(&base)).unwrap(), b"novo");
        assert_eq!(pasta.arquivos().len(), 3);
    }

    #[test]
    fn uma_falha_no_meio_nao_altera_nenhum_arquivo_existente() {
        let pasta = PastaDeTeste::nova("falha");
        let base = pasta.0.join("v");
        let imagem = caminho_da_imagem(&base);
        std::fs::write(&imagem, b"antiga").unwrap();
        std::fs::write(com_sufixo(&base, "-ids.png"), b"ids antigo").unwrap();
        // O terceiro temporário não pode ser criado (já existe uma pasta com o nome dele).
        std::fs::create_dir(temporario_de(&com_sufixo(&base, "-mascara.png"))).unwrap();
        let arquivos = vec![
            (imagem.clone(), b"nova".to_vec()),
            (com_sufixo(&base, "-ids.png"), b"ids novo".to_vec()),
            (com_sufixo(&base, "-mascara.png"), b"mascara".to_vec()),
        ];
        let erro = gravar_conjunto(&arquivos).unwrap_err();
        assert!(erro.contains("Não foi possível gravar"), "{erro}");
        // Os antigos intactos, nenhum temporário dos gravados, nada do que faltava.
        assert_eq!(std::fs::read(&imagem).unwrap(), b"antiga");
        assert_eq!(
            std::fs::read(com_sufixo(&base, "-ids.png")).unwrap(),
            b"ids antigo"
        );
        assert_eq!(
            pasta.arquivos(),
            ["v-ids.png", "v-mascara.png.parcial", "v.png"]
        );
        // Um destino que é pasta é recusado antes de gravar qualquer coisa.
        std::fs::create_dir(com_sufixo(&base, "-albedo.png")).unwrap();
        let arquivos = vec![
            (imagem.clone(), b"nova".to_vec()),
            (com_sufixo(&base, "-albedo.png"), b"x".to_vec()),
        ];
        assert!(gravar_conjunto(&arquivos).unwrap_err().contains("pasta"));
        assert_eq!(std::fs::read(&imagem).unwrap(), b"antiga");
        // Pasta que não existe: erro e nada criado.
        let sumida = vec![(pasta.0.join("nao-existe").join("a.png"), b"x".to_vec())];
        assert!(gravar_conjunto(&sumida).is_err());
    }

    #[test]
    fn o_renomeio_repete_e_a_imagem_principal_vai_por_ultimo() {
        let pasta = PastaDeTeste::nova("repete");
        let base = pasta.0.join("c");
        let arquivos = vec![
            (caminho_da_imagem(&base), b"imagem".to_vec()),
            (com_sufixo(&base, "-ids.png"), b"ids".to_vec()),
            (com_sufixo(&base, "-medidas.json"), b"{}".to_vec()),
        ];
        // O -ids falha 2 vezes ("acesso negado") e na terceira passa; registra a ordem dos renomeios.
        let mut falhas = 0;
        let mut ordem: Vec<String> = Vec::new();
        let r = gravar_conjunto_com(
            &arquivos,
            |de, para| {
                if para.to_string_lossy().ends_with("-ids.png") && falhas < 2 {
                    falhas += 1;
                    return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
                }
                ordem.push(para.file_name().unwrap().to_string_lossy().into_owned());
                std::fs::rename(de, para)
            },
            5,
            std::time::Duration::ZERO,
        );
        assert_eq!(r, Ok(0));
        assert_eq!(falhas, 2);
        assert_eq!(ordem, ["c-medidas.json", "c-ids.png", "c.png"]);
        assert_eq!(pasta.arquivos(), ["c-ids.png", "c-medidas.json", "c.png"]);
    }

    #[test]
    fn falha_no_renomeio_diz_o_que_ja_foi_substituido_e_preserva_a_imagem() {
        let pasta = PastaDeTeste::nova("falha-renomeio");
        let base = pasta.0.join("c");
        let imagem = caminho_da_imagem(&base);
        std::fs::write(&imagem, b"imagem antiga").unwrap();
        std::fs::write(com_sufixo(&base, "-ids.png"), b"ids antigo").unwrap();
        let arquivos = vec![
            (imagem.clone(), b"imagem nova".to_vec()),
            (com_sufixo(&base, "-ids.png"), b"ids novo".to_vec()),
            (
                com_sufixo(&base, "-medidas.json"),
                b"medidas novas".to_vec(),
            ),
        ];
        // O -ids nunca deixa renomear (o arquivo antigo está aberto em outro programa).
        let mut tentativas_do_ids = 0;
        let erro = gravar_conjunto_com(
            &arquivos,
            |de, para| {
                if para.to_string_lossy().ends_with("-ids.png") {
                    tentativas_do_ids += 1;
                    return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
                }
                std::fs::rename(de, para)
            },
            4,
            std::time::Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(tentativas_do_ids, 4);
        // Dito na mensagem: o -medidas.json já foi trocado; o -ids e a imagem não.
        assert!(erro.contains("c-ids.png"), "{erro}");
        let (ja, nao) = erro.split_once("NÃO foram substituídos").unwrap();
        assert!(ja.contains("Já foram substituídos"), "{erro}");
        assert!(ja.contains("c-medidas.json"), "{erro}");
        assert!(nao.contains("c-ids.png") && nao.contains("c.png"), "{erro}");
        // A imagem que o usuário já tinha continua intacta, e nenhum temporário sobrou.
        assert_eq!(std::fs::read(&imagem).unwrap(), b"imagem antiga");
        assert_eq!(
            std::fs::read(com_sufixo(&base, "-ids.png")).unwrap(),
            b"ids antigo"
        );
        assert_eq!(
            std::fs::read(com_sufixo(&base, "-medidas.json")).unwrap(),
            b"medidas novas"
        );
        assert_eq!(pasta.arquivos(), ["c-ids.png", "c-medidas.json", "c.png"]);
        // Falhando já no primeiro renomeio (o último arquivo da lista): nada foi substituído.
        let erro = gravar_conjunto_com(
            &arquivos,
            |_, _| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
            2,
            std::time::Duration::ZERO,
        )
        .unwrap_err();
        assert!(erro.contains("Nenhum arquivo foi substituído"), "{erro}");
        assert_eq!(pasta.arquivos(), ["c-ids.png", "c-medidas.json", "c.png"]);
    }

    #[test]
    fn passes_antigos_sao_achados_pelo_nome_base() {
        let pasta = PastaDeTeste::nova("antigos");
        let base = pasta.0.join("sala");
        assert!(passes_antigos(&base).is_empty());
        std::fs::write(com_sufixo(&base, "-ids.png"), b"x").unwrap();
        std::fs::write(com_sufixo(&base, "-medidas.json"), b"{}").unwrap();
        // Outro nome base não conta.
        std::fs::write(pasta.0.join("sala2-ids.png"), b"x").unwrap();
        let achados = passes_antigos(&base);
        assert_eq!(
            achados,
            [
                com_sufixo(&base, "-ids.png"),
                com_sufixo(&base, "-medidas.json")
            ]
        );
    }

    /// O nome-base que não é UTF-8 (possível no Linux) não é alterado: os passes têm o mesmo nome
    /// da imagem, byte a byte.
    #[cfg(unix)]
    #[test]
    fn nome_que_nao_e_utf8_vale_para_os_passes() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let pasta = PastaDeTeste::nova("bytes");
        let estranho = OsStr::from_bytes(b"cozinha-\xff\xfe");
        assert!(estranho.to_str().is_none());
        let base = pasta.0.join(estranho);
        let arquivos = vec![
            (caminho_da_imagem(&base), b"i".to_vec()),
            (com_sufixo(&base, "-ids.png"), b"d".to_vec()),
        ];
        assert_eq!(gravar_conjunto(&arquivos), Ok(0));
        let mut nomes: Vec<Vec<u8>> = std::fs::read_dir(&pasta.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().as_bytes().to_vec())
            .collect();
        nomes.sort();
        assert_eq!(
            nomes,
            [
                b"cozinha-\xff\xfe-ids.png".to_vec(),
                b"cozinha-\xff\xfe.png".to_vec()
            ]
        );
        assert_eq!(passes_antigos(&base), [com_sufixo(&base, "-ids.png")]);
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
