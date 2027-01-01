//! A foto final em outro processo. Exporta a cena para a pasta da rodada, chama o programa de render,
//! acompanha o andamento, cancela (fecha a entrada e, se ele não sair em 500 ms, mata o processo) e só
//! grava a foto no destino quando ela está inteira e do tamanho pedido. Com `panorama`, a foto é o JPG da
//! foto 360° (a marca `GPano`, em `vista3d::exportacao::panorama`), e com título sai junto o `.html` dela
//! (`pagina`), depois do JPG; sem `panorama`, é o PNG do programa.
//!
//! O programa lê a entrada padrão: quando ela fecha (o Axiordos Arq caiu ou cancelou), ele apaga o que fez e
//! sai com 3. Saída 0 é foto pronta. A saída padrão traz `andamento 0.ddd` e `limpando`; o resto é ignorado.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use render_cena::projeto::exportar_para_pasta_cancelavel;
use render_cena::{ErroDaFoto, OpcoesDaFoto};
use vista3d::CenaVista;
use vista3d::exportacao::panorama::jpeg_da_foto_360;

use super::pagina::{self, Pagina};
use super::pasta::{self, PastaDaFoto};
use crate::imagem_ui;

/// Nome da imagem dentro da pasta da rodada.
const NOME_DA_IMAGEM: &str = "foto.png";
/// Nome da saída de erro dentro da pasta da rodada.
const NOME_DOS_ERROS: &str = "erros";
/// Pasta, dentro da base, onde fica a foto pronta que não coube no destino.
const NOME_DAS_GUARDADAS: &str = "guardadas";
/// Código de saída do programa quando a entrada padrão fecha.
const STDIN_FECHADA: i32 = 3;
/// Quanto a saída de erro pode crescer: passou disso, o programa está desgovernado.
const ERROS_MAXIMO: u64 = 64 * 1024;
/// Quanto se espera o programa sair depois de fechada a entrada, antes de matá-lo.
const ESPERA_PARA_SAIR: Duration = Duration::from_millis(500);
/// Quanto se espera o leitor da saída padrão depois que o programa sai. Passou disso, um neto do programa
/// ainda segura a saída: o leitor fica solto e o andamento que faltar se perde.
const ESPERA_DO_LEITOR: Duration = Duration::from_secs(1);
/// De quanto em quanto tempo se confere o cancelamento, o andamento e a saída do programa.
const INTERVALO: Duration = Duration::from_millis(20);
/// Tamanho máximo de uma linha da saída padrão; o resto da linha é descartado sem crescer a memória.
const LINHA_MAXIMA: usize = 4096;
/// Quantos caracteres do stderr viram o resumo da falha.
const RESUMO_MAXIMO: usize = 200;
const ASSINATURA_PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// O que a foto precisa: a cena (o chamador a copia ao começar), as opções, onde gravar, quantos núcleos
/// o programa usa e qual é o programa.
pub struct PedidoDaFoto {
    pub cena: CenaVista,
    pub opcoes: OpcoesDaFoto,
    pub destino: PathBuf,
    pub threads: u32,
    pub programa: PathBuf,
    /// O título da página da foto 360° (o `.html`). `None` não grava página; só vale com `panorama`.
    pub pagina: Option<String>,
}

/// O andamento que a tela mostra, na ordem em que acontece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Andamento {
    Preparando,
    /// Fração de 0 a 1 das amostras já feitas.
    Renderizando(f32),
    Limpando,
    Gravando,
}

/// A foto gravada no destino.
#[derive(Debug, Clone, PartialEq)]
pub struct FotoPronta {
    pub caminho: PathBuf,
    /// Avisos da exportação (por exemplo, luz que ficou de fora).
    pub avisos: Vec<String>,
    pub duracao: Duration,
    /// A página da foto 360° (o `.html`): gravada, sem página, ou falhou (o JPG continua no destino).
    pub pagina: Pagina,
}

/// Por que a foto não saiu. O `Display` é a mensagem para a pessoa.
#[derive(Debug)]
pub enum Falha {
    /// O programa de render não está instalado.
    SemPrograma,
    /// A cena não pôde ser exportada.
    Cena(ErroDaFoto),
    /// O programa não pôde começar (por exemplo, sem permissão de executar).
    NaoComecou,
    /// O programa saiu com erro. `codigo` é `None` se ele foi encerrado por sinal ou por excesso de saída.
    Parou { codigo: Option<i32>, resumo: String },
    /// O programa terminou sem a imagem pedida (ausente ou de outro tamanho).
    SemImagem,
    /// Não deu para gravar no destino.
    Disco,
    /// A foto ficou pronta, mas não coube no destino: ela foi guardada em `caminho`. `avisos` são os da exportação.
    Guardada {
        caminho: PathBuf,
        avisos: Vec<String>,
    },
    /// A pessoa cancelou.
    Cancelada,
}

impl std::fmt::Display for Falha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SemPrograma => f.write_str(
                "A foto final precisa do componente Motor de render final (Cycles), que não está instalado. Para incluí-lo, desinstale e instale de novo com esse item marcado; seus projetos não são apagados.",
            ),
            Self::Cena(erro) => write!(f, "A foto não pôde ser preparada: {erro}."),
            Self::NaoComecou => f.write_str(
                "A foto final não começou: não foi possível abrir o programa de render. Tente de novo; se continuar, instale o componente de novo.",
            ),
            Self::Parou { codigo, resumo } => match codigo {
                Some(codigo) => write!(
                    f,
                    "A foto final parou no meio. Tente de novo. Detalhe: {resumo} (código {codigo})"
                ),
                None => write!(f, "A foto final parou no meio. Tente de novo. Detalhe: {resumo}"),
            },
            Self::SemImagem => f.write_str(
                "O programa de render terminou sem gerar a imagem pedida. Tente de novo.",
            ),
            Self::Disco => f.write_str(
                "Não foi possível gravar a foto no lugar escolhido. Confira se a pasta existe e se há espaço no disco, ou escolha outro arquivo.",
            ),
            Self::Guardada { caminho, .. } => write!(
                f,
                "Não foi possível gravar no lugar escolhido. A foto pronta ficou guardada em {}.",
                caminho.display()
            ),
            Self::Cancelada => f.write_str("Foto final cancelada."),
        }
    }
}

/// Onde está o programa de render instalado, se estiver. Só em debug, `AXIORDOS_RENDER` troca o caminho.
pub fn localizar() -> Option<PathBuf> {
    let caminho = caminho_do_programa()?;
    caminho.is_file().then_some(caminho)
}

fn caminho_do_programa() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(caminho) = std::env::var_os("AXIORDOS_RENDER") {
        return Some(PathBuf::from(caminho));
    }
    let pasta = std::env::current_exe().ok()?.parent()?.join("cycles");
    Some(if cfg!(windows) {
        pasta.join("axiordos-render.exe")
    } else {
        pasta.join("bin").join("axiordos-render")
    })
}

/// Os núcleos da máquina menos um, para o programa não travar o computador. Pelo menos um.
pub fn threads_padrao() -> u32 {
    let nucleos =
        thread::available_parallelism().map_or(1, |n| u32::try_from(n.get()).unwrap_or(u32::MAX));
    threads_para(nucleos)
}

pub(super) fn threads_para(nucleos: u32) -> u32 {
    nucleos.saturating_sub(1).max(1)
}

/// Faz a foto. Bloqueia até o fim: a tela chama numa thread de trabalho. `avisar` recebe o andamento
/// na thread que chamou. Com `cancelar` ligado, a foto para em até 20 ms e responde em até 500 ms, e isso vale até
/// o JPG ser gravado. A foto só vai para o destino no fim, conferida. Depois que o JPG está gravado, o cancelamento
/// não vale mais: a página termina, e a foto é dada como pronta.
pub fn tirar_foto(
    pedido: PedidoDaFoto,
    avisar: &mut dyn FnMut(Andamento),
    cancelar: &AtomicBool,
) -> Result<FotoPronta, Falha> {
    let base = pasta::pasta_base();
    tirar_foto_com(pedido, avisar, cancelar, base.as_deref(), &comando_direto)
}

/// O comando do programa, com os argumentos dados, sem nada a mais.
pub(super) fn comando_direto(programa: &Path, argumentos: &[OsString]) -> Command {
    let mut comando = Command::new(programa);
    comando.args(argumentos);
    comando
}

/// Como [`tirar_foto`], com a pasta base e o comando do programa dados (os testes trocam os dois).
pub(super) fn tirar_foto_com(
    pedido: PedidoDaFoto,
    avisar: &mut dyn FnMut(Andamento),
    cancelar: &AtomicBool,
    base: Option<&Path>,
    montar: &dyn Fn(&Path, &[OsString]) -> Command,
) -> Result<FotoPronta, Falha> {
    let inicio = Instant::now();
    if cancelar.load(Ordering::SeqCst) {
        return Err(Falha::Cancelada);
    }
    if !pedido.programa.is_file() {
        return Err(Falha::SemPrograma);
    }
    testar_escrita(&pedido.destino)?;
    let base = base.ok_or(Falha::NaoComecou)?;
    pasta::limpar_sobras_em(base);
    avisar(Andamento::Preparando);
    let pasta = PastaDaFoto::criar(base).map_err(|_| Falha::NaoComecou)?;
    if cancelar.load(Ordering::SeqCst) {
        return Err(Falha::Cancelada);
    }
    let exportada =
        exportar_para_pasta_cancelavel(&pedido.cena, &pedido.opcoes, pasta.caminho(), &|| {
            cancelar.load(Ordering::SeqCst)
        })
        .map_err(|erro| match erro {
            ErroDaFoto::Cancelada => Falha::Cancelada,
            outro => Falha::Cena(outro),
        })?;
    if cancelar.load(Ordering::SeqCst) {
        return Err(Falha::Cancelada);
    }
    let imagem = pasta.arquivo(NOME_DA_IMAGEM);
    let argumentos = linha_de_comando(&exportada.cena_json, &imagem, pedido.threads);
    let mut filho = Filho::iniciar(montar, &pedido.programa, &argumentos, &pasta)?;
    let status = filho.acompanhar(avisar, cancelar, &pasta)?;
    if status.code() == Some(STDIN_FECHADA) && cancelar.load(Ordering::SeqCst) {
        return Err(Falha::Cancelada);
    }
    if status.code() != Some(0) {
        return Err(Falha::Parou {
            codigo: status.code(),
            resumo: resumo_dos_erros(&pasta.arquivo(NOME_DOS_ERROS), pasta.caminho()),
        });
    }
    let bytes = fs::read(&imagem).map_err(|_| Falha::SemImagem)?;
    let tamanho_pedido = (pedido.opcoes.saida.largura, pedido.opcoes.saida.altura);
    if tamanho_do_png(&bytes) != Some(tamanho_pedido) {
        return Err(Falha::SemImagem);
    }
    if cancelar.load(Ordering::SeqCst) {
        return Err(Falha::Cancelada);
    }
    avisar(Andamento::Gravando);
    // Com `panorama`, o PNG fica na mão: a página é gerada dele, depois que o JPG já foi gravado.
    let (gravado, extensao, png_da_pagina) = if pedido.opcoes.panorama {
        let jpeg = jpeg_da_foto_360(&bytes).map_err(|_| Falha::SemImagem)?;
        if cancelar.load(Ordering::SeqCst) {
            return Err(Falha::Cancelada);
        }
        (jpeg, "jpg", Some(bytes))
    } else {
        (bytes, "png", None)
    };
    entregar_a_foto(
        &gravado,
        &pedido.destino,
        &base.join(NOME_DAS_GUARDADAS),
        exportada.avisos.clone(),
        |de, para| fs::rename(de, para),
        (
            imagem_ui::TENTATIVAS_DO_RENOMEIO,
            imagem_ui::ESPERA_ENTRE_TENTATIVAS,
        ),
        extensao,
    )?;
    // A página só sai depois do JPG e nunca derruba a foto: qualquer falha dela vira `Pagina::Falhou`.
    let pagina = match (png_da_pagina, pedido.pagina.as_deref()) {
        (Some(png), Some(titulo)) => pagina::gravar_a_pagina(
            &png,
            titulo,
            &pedido.destino,
            |de, para| fs::rename(de, para),
            (
                imagem_ui::TENTATIVAS_DO_RENOMEIO,
                imagem_ui::ESPERA_ENTRE_TENTATIVAS,
            ),
        ),
        _ => Pagina::Nenhuma,
    };
    Ok(FotoPronta {
        caminho: pedido.destino,
        avisos: exportada.avisos,
        duracao: inicio.elapsed(),
        pagina,
    })
}

/// Antes de o programa começar: o destino não pode ser uma pasta, e a pasta dele tem que aceitar um arquivo
/// novo (criado e apagado logo). Assim a falha aparece antes de a foto ser tirada, não depois.
fn testar_escrita(destino: &Path) -> Result<(), Falha> {
    if destino.is_dir() {
        return Err(Falha::Disco);
    }
    let pasta = destino
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let instante = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let teste = pasta.join(format!(
        ".axiordos-teste-de-escrita-{}-{instante}",
        std::process::id()
    ));
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&teste)
        .map_err(|_| Falha::Disco)?;
    let _ = fs::remove_file(&teste);
    Ok(())
}

/// Grava a foto no destino, com as tentativas e a espera do renomeio (num par, `(tentativas, espera)`). Se
/// mesmo assim não der, os bytes da foto (já em memória) vão para `guardadas`, com a extensão `extensao` (`png` ou
/// `jpg`), e a falha diz onde ficaram: a foto não se perde mesmo que a pasta da rodada seja apagada logo depois.
pub(super) fn entregar_a_foto(
    bytes: &[u8],
    destino: &Path,
    guardadas: &Path,
    avisos: Vec<String>,
    renomear: impl FnMut(&Path, &Path) -> io::Result<()>,
    (tentativas, espera): (u32, Duration),
    extensao: &str,
) -> Result<(), Falha> {
    let arquivos = [(destino.to_path_buf(), bytes.to_vec())];
    if imagem_ui::gravar_conjunto_com(&arquivos, renomear, tentativas, espera).is_ok() {
        return Ok(());
    }
    let caminho = guardar_a_foto(bytes, guardadas, extensao)?;
    Err(Falha::Guardada { caminho, avisos })
}

/// Grava os bytes em `guardadas`, com o nome de `nome_livre_da_guardada`. Nunca sobrescreve.
fn guardar_a_foto(bytes: &[u8], guardadas: &Path, extensao: &str) -> Result<PathBuf, Falha> {
    let segundos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    fs::create_dir_all(guardadas).map_err(|_| Falha::Disco)?;
    let caminho = nome_livre_da_guardada(guardadas, segundos, extensao).ok_or(Falha::Disco)?;
    let mut arquivo = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&caminho)
        .map_err(|_| Falha::Disco)?;
    std::io::Write::write_all(&mut arquivo, bytes).map_err(|_| Falha::Disco)?;
    Ok(caminho)
}

/// O nome da foto guardada: `foto-<segundos>.<extensao>` (`png` ou `jpg`); se já existe, `-2`, `-3`… até `-100`.
/// Nunca sobrescreve.
pub(super) fn nome_livre_da_guardada(
    guardadas: &Path,
    segundos: u64,
    extensao: &str,
) -> Option<PathBuf> {
    let base = format!("foto-{segundos}");
    std::iter::once(String::new())
        .chain((2..=100).map(|n| format!("-{n}")))
        .map(|sufixo| guardadas.join(format!("{base}{sufixo}.{extensao}")))
        .find(|caminho| !caminho.exists())
}

/// Os argumentos do programa, na ordem que ele espera.
fn linha_de_comando(cena_json: &Path, imagem: &Path, threads: u32) -> Vec<OsString> {
    vec![
        cena_json.as_os_str().to_os_string(),
        "--saida".into(),
        imagem.as_os_str().to_os_string(),
        "--threads".into(),
        threads.max(1).to_string().into(),
        "--andamento".into(),
        "--sair-com-o-pai".into(),
        "--silencioso".into(),
    ]
}

/// Largura e altura do PNG, lidas do primeiro bloco (IHDR). `None` se não é um PNG.
pub(super) fn tamanho_do_png(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || bytes[..8] != ASSINATURA_PNG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let largura = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let altura = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((largura, altura))
}

/// O processo do programa. No `Drop`, ele é morto (se ainda vive) e recolhido.
struct Filho {
    processo: Child,
    andamentos: Receiver<Andamento>,
    leitor: Option<JoinHandle<()>>,
    /// Sai (desconectado) quando o leitor acaba: é o que permite esperar com prazo.
    leitor_acabou: Receiver<()>,
}

impl Filho {
    fn iniciar(
        montar: &dyn Fn(&Path, &[OsString]) -> Command,
        programa: &Path,
        argumentos: &[OsString],
        pasta: &PastaDaFoto,
    ) -> Result<Self, Falha> {
        let erros =
            File::create_new(pasta.arquivo(NOME_DOS_ERROS)).map_err(|_| Falha::NaoComecou)?;
        let mut comando = montar(programa, argumentos);
        comando
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(erros);
        sem_janela(&mut comando);
        let mut processo = comando.spawn().map_err(|_| Falha::NaoComecou)?;
        let saida = processo.stdout.take().ok_or(Falha::NaoComecou)?;
        let (enviar, andamentos) = mpsc::channel();
        let (acabou, leitor_acabou) = mpsc::channel::<()>();
        let leitor = thread::spawn(move || {
            // Quando o leitor acaba, este `Sender` cai e quem espera vê o fim.
            let _acabou = acabou;
            ler_andamento(saida, enviar)
        });
        Ok(Self {
            processo,
            andamentos,
            leitor: Some(leitor),
            leitor_acabou,
        })
    }

    /// Espera o programa sair, entregando o andamento que chega. Cancelar encerra o programa.
    fn acompanhar(
        &mut self,
        avisar: &mut dyn FnMut(Andamento),
        cancelar: &AtomicBool,
        pasta: &PastaDaFoto,
    ) -> Result<ExitStatus, Falha> {
        loop {
            self.entregar_andamentos(avisar);
            if cancelar.load(Ordering::SeqCst) {
                self.encerrar();
                return Err(Falha::Cancelada);
            }
            match self.processo.try_wait() {
                Ok(Some(status)) => {
                    self.esperar_leitor();
                    self.entregar_andamentos(avisar);
                    return Ok(status);
                }
                Ok(None) => {}
                Err(erro) => {
                    self.encerrar();
                    return Err(Falha::Parou {
                        codigo: None,
                        resumo: format!("esperar o programa: {erro}"),
                    });
                }
            }
            if tamanho(&pasta.arquivo(NOME_DOS_ERROS)) > ERROS_MAXIMO {
                self.encerrar();
                return Err(Falha::Parou {
                    codigo: None,
                    resumo: "o programa escreveu demais na saída de erro".to_owned(),
                });
            }
            thread::sleep(INTERVALO);
        }
    }

    fn entregar_andamentos(&self, avisar: &mut dyn FnMut(Andamento)) {
        for andamento in self.andamentos.try_iter() {
            avisar(andamento);
        }
    }

    /// Fecha a entrada (o programa sai sozinho com 3). Se ele não sair em 500 ms, mata e recolhe.
    fn encerrar(&mut self) {
        drop(self.processo.stdin.take());
        let inicio = Instant::now();
        while inicio.elapsed() < ESPERA_PARA_SAIR {
            if matches!(self.processo.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(INTERVALO);
        }
        let _ = self.processo.kill();
        let _ = self.processo.wait();
    }

    /// Espera o leitor até `ESPERA_DO_LEITOR`. Se ele não acaba nesse prazo, o leitor fica solto.
    fn esperar_leitor(&mut self) {
        let _ = self.leitor_acabou.recv_timeout(ESPERA_DO_LEITOR);
        if let Some(leitor) = self.leitor.take().filter(JoinHandle::is_finished) {
            let _ = leitor.join();
        }
    }
}

impl Drop for Filho {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
    }
}

/// Lê a saída padrão linha a linha e manda para a tela o que for andamento. Cada linha tem no máximo
/// [`LINHA_MAXIMA`] bytes na memória; o resto de uma linha longa é descartado.
pub(super) fn ler_andamento<R: Read>(saida: R, enviar: Sender<Andamento>) {
    let mut leitor = BufReader::new(saida);
    let mut linha = Vec::new();
    loop {
        linha.clear();
        let lidos = match leitor
            .by_ref()
            .take(LINHA_MAXIMA as u64)
            .read_until(b'\n', &mut linha)
        {
            Ok(n) => n,
            Err(_) => return,
        };
        if lidos == 0 {
            return;
        }
        if linha.last() == Some(&b'\n') {
            let enviado = interpretar(&linha).map_or(Ok(()), |andamento| enviar.send(andamento));
            if enviado.is_err() {
                return;
            }
        } else if linha.len() >= LINHA_MAXIMA && descartar_ate_o_fim_da_linha(&mut leitor).is_err()
        {
            return;
        }
    }
}

fn descartar_ate_o_fim_da_linha<R: BufRead>(leitor: &mut R) -> io::Result<()> {
    let mut resto = Vec::new();
    loop {
        resto.clear();
        let lidos = leitor
            .by_ref()
            .take(LINHA_MAXIMA as u64)
            .read_until(b'\n', &mut resto)?;
        if lidos == 0 || resto.last() == Some(&b'\n') {
            return Ok(());
        }
    }
}

/// Uma linha da saída padrão: `andamento 0.ddd` (de 0.000 a 1.000, três casas) ou `limpando`. Qualquer
/// outra coisa, ou um número fora disso, é ignorado.
pub(super) fn interpretar(linha: &[u8]) -> Option<Andamento> {
    let linha = linha.trim_ascii();
    if linha == b"limpando" {
        return Some(Andamento::Limpando);
    }
    let resto = linha.strip_prefix(b"andamento ")?;
    let texto = std::str::from_utf8(resto).ok()?;
    let bytes = texto.as_bytes();
    if bytes.len() != 5 || bytes[1] != b'.' || !bytes[2..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let valor: f32 = texto.parse().ok()?;
    (valor.is_finite() && (0.0..=1.0).contains(&valor)).then_some(Andamento::Renderizando(valor))
}

/// O tamanho do arquivo agora (zero se ainda não existe).
fn tamanho(caminho: &Path) -> u64 {
    fs::metadata(caminho).map_or(0, |m| m.len())
}

/// A primeira linha com texto da saída de erro, cortada. Se não há, uma frase de padrão.
fn resumo_dos_erros(caminho: &Path, pasta: &Path) -> String {
    let mut texto = Vec::new();
    let _ = File::open(caminho).and_then(|a| a.take(ERROS_MAXIMO).read_to_end(&mut texto));
    let texto = String::from_utf8_lossy(&texto);
    let linha = texto
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("sem detalhe");
    tirar_pasta(linha, &pasta.to_string_lossy())
        .chars()
        .take(RESUMO_MAXIMO)
        .collect()
}

/// `linha` com o caminho da pasta da foto trocado por "…": a pasta temporária não aparece para a pessoa.
/// Pasta vazia não troca nada.
pub(super) fn tirar_pasta(linha: &str, pasta: &str) -> String {
    if pasta.is_empty() {
        linha.to_owned()
    } else {
        linha.replace(pasta, "…")
    }
}

/// No Windows, o programa não abre janela de console.
fn sem_janela(comando: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        comando.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = comando;
}
