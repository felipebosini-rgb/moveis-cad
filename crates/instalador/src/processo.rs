//! Processos e coisas do Windows que o instalador faz fora da transação: relançar elevado (UAC),
//! autocópia para desinstalar, abrir o programa no fim, copiar texto para a área de transferência,
//! ver a placa de vídeo e o "reduzir movimento" do sistema.
//!
//! As funções **puras** (montar e separar a linha de comando, os argumentos dos relançamentos, o
//! código de saída do filho, a escolha do adaptador) valem em qualquer sistema e são testadas no
//! Linux. As que tocam o Windows têm a implementação real atrás de `#[cfg(windows)]` e um stub no
//! outro sistema, com a mesma assinatura, que não faz nada e devolve erro (ou o valor neutro).
//!
//! Código de saída combinado entre o pai (usuário normal) e o filho elevado: ver
//! [`CODIGO_CONCLUIDO`], [`CODIGO_CONCLUIDO_ABRIR_PROGRAMA`] e [`CODIGO_ERRO`]. Quem abre o
//! programa ao fim é sempre o **pai**, nunca o filho elevado.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::diario::{Trava, caminho_do_diario};
use crate::instalacao::{ArquivoInstalado, Instalacao};
use crate::local::PASTA_DA_MARCA;
use crate::pacote::{NOME_INSTALACAO, NOME_INSTALADOR, sha256_de_arquivo};
use crate::transacao::{e_link, tirar_pasta_da_marca_se_vazia};

/// Opção do relançamento elevado: o filho roda a operação e abre direto na tela de andamento.
pub const OPCAO_ELEVADO: &str = "--elevado";
/// Opção da autocópia (desinstalar a partir de uma cópia em %TEMP%).
pub const OPCAO_COPIA_TEMPORARIA: &str = "--copia-temporaria";
/// Opção que diz a operação (`instalar`, `atualizar`, `reparar`, `desinstalar`).
pub const OPCAO_ACAO: &str = "--acao";
/// Opção que diz a pasta da instalação.
pub const OPCAO_PASTA: &str = "--pasta";

/// Código de saída do filho: concluiu e não há nada a abrir.
pub const CODIGO_CONCLUIDO: u32 = 0;
/// Código de saída do filho: concluiu, e o **pai** deve abrir o programa.
pub const CODIGO_CONCLUIDO_ABRIR_PROGRAMA: u32 = 10;
/// Código de saída do filho: falhou (a mensagem já foi mostrada na tela do filho).
pub const CODIGO_ERRO: u32 = 1;
/// Código de saída do filho: fechou sem a operação concluir (Cancelar, Fechar sem operação ou o
/// X fora de uma operação). O pai não apaga nada e não abre o programa.
pub const CODIGO_FECHADO_SEM_CONCLUIR: u32 = 2;

/// Erro de processo do Windows. A recusa do UAC é um caso próprio, porque não é falha: quem chama
/// volta à tela anterior e mostra um aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroProcesso {
    /// O usuário recusou a elevação no aviso do Windows (controle de conta de usuário).
    UacRecusado,
    /// Outra falha, com o código do Windows (0 quando não há código) e o texto do sistema.
    Falha { codigo: u32, detalhe: String },
}

impl fmt::Display for ErroProcesso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroProcesso::UacRecusado => write!(
                f,
                "A permissão de administrador não foi dada (o aviso do Windows foi recusado)."
            ),
            ErroProcesso::Falha { codigo, detalhe } if *codigo == 0 => write!(f, "{detalhe}"),
            ErroProcesso::Falha { codigo, detalhe } => {
                write!(f, "Falha do Windows ({codigo}): {detalhe}")
            }
        }
    }
}

impl std::error::Error for ErroProcesso {}

/// O resultado das funções deste módulo.
pub type Resultado<T> = std::result::Result<T, ErroProcesso>;

#[cfg(windows)]
fn falha_io(e: io::Error) -> ErroProcesso {
    ErroProcesso::Falha {
        codigo: e.raw_os_error().unwrap_or(0) as u32,
        detalhe: e.to_string(),
    }
}

/// Como o pai entende o fim do filho elevado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FimDoFilho {
    /// Concluiu, sem abrir o programa.
    Concluido,
    /// Concluiu; o pai abre o programa (sem elevação).
    ConcluidoAbrirPrograma,
    /// Fechou sem a operação concluir (nada foi apagado nem aberto).
    FechadoSemConcluir,
    /// Falhou, com o código de saída.
    Falhou(u32),
}

/// Traduz o código de saída do filho para [`FimDoFilho`].
pub fn fim_do_filho(codigo: u32) -> FimDoFilho {
    match codigo {
        CODIGO_CONCLUIDO => FimDoFilho::Concluido,
        CODIGO_CONCLUIDO_ABRIR_PROGRAMA => FimDoFilho::ConcluidoAbrirPrograma,
        CODIGO_FECHADO_SEM_CONCLUIR => FimDoFilho::FechadoSemConcluir,
        outro => FimDoFilho::Falhou(outro),
    }
}

/// Monta a linha de comando do Windows para os argumentos dados, com as aspas do
/// `CommandLineToArgvW` (o que o programa filho lê de volta com [`separar_linha_de_comando`]).
/// Argumento vazio, com espaço, tabulação ou aspa vira um argumento entre aspas; barras invertidas
/// antes de aspa são duplicadas, e as do fim também (porque a aspa de fechamento vem depois).
pub fn montar_linha_de_comando<S: AsRef<str>>(argumentos: &[S]) -> String {
    argumentos
        .iter()
        .map(|a| citar_argumento(a.as_ref()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn citar_argumento(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut saida = String::from('"');
    let mut barras = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => barras += 1,
            '"' => {
                saida.extend(std::iter::repeat_n('\\', barras * 2 + 1));
                saida.push('"');
                barras = 0;
            }
            _ => {
                saida.extend(std::iter::repeat_n('\\', barras));
                barras = 0;
                saida.push(c);
            }
        }
    }
    saida.extend(std::iter::repeat_n('\\', barras * 2));
    saida.push('"');
    saida
}

/// Separa uma linha de comando do Windows nos argumentos, pelas mesmas regras do
/// `CommandLineToArgvW` (o inverso de [`montar_linha_de_comando`]). Não inclui o nome do programa:
/// quem chama passa só o que vem depois dele.
pub fn separar_linha_de_comando(linha: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut atual = String::new();
    let mut em_argumento = false;
    let mut entre_aspas = false;
    let mut chars = linha.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' if !entre_aspas => {
                if em_argumento {
                    args.push(std::mem::take(&mut atual));
                    em_argumento = false;
                }
            }
            '\\' => {
                let mut n = 1;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    n += 1;
                }
                if chars.peek() == Some(&'"') {
                    chars.next();
                    atual.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        atual.push('"');
                    } else {
                        entre_aspas = !entre_aspas;
                    }
                } else {
                    atual.extend(std::iter::repeat_n('\\', n));
                }
                em_argumento = true;
            }
            '"' => {
                if entre_aspas && chars.peek() == Some(&'"') {
                    chars.next();
                    atual.push('"');
                } else {
                    entre_aspas = !entre_aspas;
                }
                em_argumento = true;
            }
            _ => {
                atual.push(c);
                em_argumento = true;
            }
        }
    }
    if em_argumento {
        args.push(atual);
    }
    args
}

/// Os argumentos de um relançamento: `[--elevado] [--copia-temporaria] --acao <op> --pasta <p>` e,
/// depois, os `extras` (opções que a tela já sabe, como o atalho da área de trabalho).
pub fn argumentos_do_relancamento(
    acao: &str,
    pasta: &Path,
    elevado: bool,
    copia_temporaria: bool,
    extras: &[String],
) -> Vec<String> {
    let mut args = Vec::new();
    if elevado {
        args.push(OPCAO_ELEVADO.to_string());
    }
    if copia_temporaria {
        args.push(OPCAO_COPIA_TEMPORARIA.to_string());
    }
    args.push(OPCAO_ACAO.to_string());
    args.push(acao.to_string());
    args.push(OPCAO_PASTA.to_string());
    args.push(pasta.to_string_lossy().into_owned());
    args.extend(extras.iter().cloned());
    args
}

/// O que um relançamento pediu, lido da linha de comando (o inverso de
/// [`argumentos_do_relancamento`]). `extras` são os argumentos que não são deste módulo, na ordem.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relancamento {
    pub elevado: bool,
    pub copia_temporaria: bool,
    pub acao: Option<String>,
    pub pasta: Option<PathBuf>,
    pub extras: Vec<String>,
}

/// Lê os argumentos de um relançamento. Passe só o que vem depois do nome do programa. Um
/// `--acao` ou `--pasta` sem valor fica como argumento extra.
pub fn interpretar_relancamento(args: &[String]) -> Relancamento {
    let mut r = Relancamento::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            OPCAO_ELEVADO => r.elevado = true,
            OPCAO_COPIA_TEMPORARIA => r.copia_temporaria = true,
            OPCAO_ACAO if i + 1 < args.len() => {
                r.acao = Some(args[i + 1].clone());
                i += 1;
            }
            OPCAO_PASTA if i + 1 < args.len() => {
                r.pasta = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            outro => r.extras.push(outro.to_string()),
        }
        i += 1;
    }
    r
}

/// Prefixo da pasta privada que a desinstalação elevada cria em `%ProgramFiles%\Axiordos\` para o
/// `manutencao.exe` sair da pasta da instalação (ver `mover_para_privada`). Só essa pasta é
/// apagada junto.
pub const PREFIXO_PASTA_DO_DESINSTALADOR: &str = ".desinstalador-";

/// Nome da pasta privada, com um número aleatório em hexadecimal.
pub fn nome_da_pasta_do_desinstalador(semente: u64) -> String {
    format!("{PREFIXO_PASTA_DO_DESINSTALADOR}{semente:016x}")
}

/// Onde está a imagem deste processo (o `manutencao.exe`) quando a desinstalação elevada a tirou
/// da pasta da instalação. Enquanto não foi movida, `atual` é igual a `original`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imagem {
    /// De onde a imagem saiu: o caminho dentro da pasta da instalação.
    pub original: PathBuf,
    /// Onde a imagem está agora: `original`, ou dentro da pasta privada.
    pub atual: PathBuf,
    /// A pasta privada criada para a imagem movida, se houver.
    pub privada: Option<PathBuf>,
}

impl Imagem {
    /// A imagem no seu lugar, antes de qualquer movimento.
    pub fn nova(original: PathBuf) -> Self {
        Imagem {
            atual: original.clone(),
            original,
            privada: None,
        }
    }

    /// Se a imagem saiu da pasta da instalação.
    pub fn movida(&self) -> bool {
        self.atual != self.original
    }
}

/// O que fazer com a imagem. Decidido por função pura, antes de tocar em arquivo (R1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcaoNaImagem {
    /// Nada a fazer.
    Nada,
    /// Mover para a pasta privada, antes da transação.
    Mover,
    /// Devolver para a pasta da instalação: a desinstalação não terminou com sucesso.
    Devolver,
    /// Apagar a cópia movida: a desinstalação terminou com sucesso (o processo apaga ao sair).
    Apagar,
}

/// Ao começar a desinstalação: move só se a imagem ainda não estiver movida. Uma nova tentativa
/// depois de uma falha não move de novo.
pub fn acao_ao_comecar(movida: bool) -> AcaoNaImagem {
    if movida {
        AcaoNaImagem::Nada
    } else {
        AcaoNaImagem::Mover
    }
}

/// Ao terminar: sem movimento, nada; movida e concluída, apagar; movida e não concluída, devolver.
pub fn acao_ao_terminar(movida: bool, concluiu: bool) -> AcaoNaImagem {
    match (movida, concluiu) {
        (false, _) => AcaoNaImagem::Nada,
        (true, true) => AcaoNaImagem::Apagar,
        (true, false) => AcaoNaImagem::Devolver,
    }
}

/// Move a imagem para `privada\<NOME_INSTALADOR>`. Cria a pasta `privada` (que herda a ACL da pasta
/// de cima); se o movimento falhar, tira a pasta vazia e devolve o erro.
pub fn mover_imagem(imagem: &mut Imagem, privada: &Path) -> io::Result<()> {
    fs::create_dir(privada)?;
    let destino = privada.join(crate::pacote::NOME_INSTALADOR);
    if let Err(erro) = fs::rename(&imagem.atual, &destino) {
        let _ = fs::remove_dir(privada);
        return Err(erro);
    }
    imagem.atual = destino;
    imagem.privada = Some(privada.to_path_buf());
    Ok(())
}

/// Devolve a imagem movida para `original` e tira a pasta privada (vazia). Sem movimento, não faz nada.
pub fn devolver_imagem(imagem: &mut Imagem) -> io::Result<()> {
    if !imagem.movida() {
        return Ok(());
    }
    fs::rename(&imagem.atual, &imagem.original)?;
    if let Some(privada) = imagem.privada.take() {
        let _ = fs::remove_dir(privada);
    }
    imagem.atual = imagem.original.clone();
    Ok(())
}

/// Os argumentos do `cmd.exe` que apaga o próprio executável depois de uns segundos (o `ping` faz
/// a espera, porque o programa ainda está aberto quando a linha roda). Se o executável está numa
/// pasta privada de desinstalação (ver [`PREFIXO_PASTA_DO_DESINSTALADOR`]), a pasta também sai
/// (`rd` sem `/s`: só sai se estiver vazia). Com `tirar_marca`, e se a pasta de cima dela é a da
/// marca (`...\Axiordos`), essa também sai, com `rd` sem `/s`. Quem chama confere que a marca não é
/// link: no Windows, `rd` numa junção tira a junção mesmo com o alvo cheio. Vai por `raw_arg`, sem
/// as aspas que o Rust colocaria.
///
/// Com `%` ou `!` no caminho, não se apaga nada, só se espera: o `cmd` expande `%VAR%` mesmo entre
/// aspas, e o caminho sairia diferente do que o instalador tem. A cópia fica, o que é aceitável.
/// `/v:off` desliga a expansão `!VAR!`.
pub fn argumentos_para_apagar_depois(exe: &Path, tirar_marca: bool) -> String {
    let texto = exe.to_string_lossy();
    if texto.contains(['%', '!']) {
        return "/d /v:off /c ping -n 3 127.0.0.1 >nul".to_string();
    }
    let mut linha = format!("/d /v:off /c ping -n 3 127.0.0.1 >nul & del \"{texto}\"");
    // Texto, e não `Path::parent`: o caminho é do Windows (`\`), também nos testes do Linux.
    if let Some((pasta, _)) = texto.rsplit_once(['\\', '/'])
        && let Some((de_cima, nome)) = pasta.rsplit_once(['\\', '/'])
        && nome.starts_with(PREFIXO_PASTA_DO_DESINSTALADOR)
    {
        linha.push_str(&format!(" & rd \"{pasta}\""));
        let nome_de_cima = de_cima.rsplit(['\\', '/']).next().unwrap_or("");
        if tirar_marca && nome_de_cima.eq_ignore_ascii_case(PASTA_DA_MARCA) {
            linha.push_str(&format!(" & rd \"{de_cima}\""));
        }
    }
    linha
}

/// Recupera o que uma desinstalação elevada que morreu no meio (queda de energia, travamento)
/// deixou para trás. Antes da transação, `mover_para_privada` tira o `manutencao.exe` da pasta da
/// instalação para `marca\.desinstalador-<hex>\`. Se o processo morre antes de devolver ou apagar,
/// sobra um de dois casos:
///
/// - (A) a instalação ainda existe (`instalacao.json`), mas sem `manutencao.exe`: a órfã cujo
///   executável confere com o registro (tamanho e SHA-256) volta para a pasta, e a órfã sai;
/// - (B) a instalação já saiu, ou já tem `manutencao.exe`: as órfãs que sobraram são apagadas.
///
/// `pasta` é a pasta da instalação (`...\Axiordos\Arq`). `propria` é a pasta privada do próprio
/// processo, se ele já se moveu: essa nunca é tocada. Não entra em pânico nem devolve erro: cada
/// falha vira um aviso no retorno. Com a trava da pasta tomada por outra operação, não faz nada.
/// Só sai o que é do desinstalador: `remove_file` no executável e `remove_dir` (pasta vazia), nunca
/// `remove_dir_all`. Se a pasta da instalação saiu, tira a marca junto, se ficou vazia.
///
/// Só age se a pasta de cima de `pasta` é a marca `Axiordos` (sem diferenciar maiúsculas); outra
/// pasta de cima não é mexida. Com diário pendente (uma operação que caiu e não foi recuperada),
/// também não mexe em nada: quem chama recupera o diário antes, com `transacao::recuperar_se_preciso`.
pub fn recuperar_desinstalador_esquecido(pasta: &Path, propria: Option<&Path>) -> Vec<String> {
    let mut avisos = Vec::new();
    let Some(marca) = pasta.parent() else {
        return avisos;
    };
    let e_a_marca = marca
        .file_name()
        .and_then(|nome| nome.to_str())
        .is_some_and(|nome| nome.eq_ignore_ascii_case(PASTA_DA_MARCA));
    if !e_a_marca {
        return avisos;
    }
    // A marca que não existe, não é pasta ou é link não é mexida.
    if !fs::symlink_metadata(marca).is_ok_and(|meta| meta.is_dir() && !e_link(&meta)) {
        return avisos;
    }
    let existe = match fs::symlink_metadata(pasta) {
        Ok(meta) if e_link(&meta) => {
            avisos.push(format!(
                "Não recuperei o desinstalador: a pasta {} é um link.",
                pasta.display()
            ));
            return avisos;
        }
        Ok(_) => true,
        Err(_) => false,
    };
    // A trava segura a pasta até o fim: outra operação nela espera, e aqui nada é mexido.
    let _trava = if existe {
        match Trava::tomar(pasta) {
            Ok(trava) => Some(trava),
            Err(erro) => {
                avisos.push(format!("Não recuperei o desinstalador esquecido: {erro}"));
                return avisos;
            }
        }
    } else {
        None
    };
    // Com diário, a operação que caiu ainda não foi recuperada: a instalação e a órfã podem estar no
    // meio de uma transação, e a órfã pode ser a única cópia do que o desfazer repõe. Nada é mexido.
    if fs::symlink_metadata(caminho_do_diario(pasta)).is_ok() {
        avisos.push(format!(
            "Não recuperei o desinstalador esquecido em {}: há um diário de operação ainda não recuperada.",
            pasta.display()
        ));
        return avisos;
    }
    let mut orfas = match orfas_do_desinstalador(marca, propria, &mut avisos) {
        Ok(orfas) => orfas,
        Err(erro) => {
            avisos.push(format!(
                "Não consegui ver as pastas .desinstalador em {}: {erro}",
                marca.display()
            ));
            return avisos;
        }
    };
    let instalacao_existe = fs::symlink_metadata(pasta.join(NOME_INSTALACAO)).is_ok();
    let exe_existe = fs::symlink_metadata(pasta.join(NOME_INSTALADOR)).is_ok();
    if existe && instalacao_existe && !exe_existe {
        // Caso A. Sem registro legível não há como conferir a órfã: nada é apagado.
        let registro = match Instalacao::ler(pasta) {
            Ok(Some(registro)) => registro,
            _ => {
                avisos.push(format!(
                    "A instalação está sem o desinstalador e o registro não se lê; não mexi nas pastas .desinstalador em {}.",
                    marca.display()
                ));
                return avisos;
            }
        };
        let esperado = registro
            .arquivos
            .iter()
            .find(|a| a.caminho == NOME_INSTALADOR);
        let achada = esperado.and_then(|e| {
            orfas
                .iter()
                .position(|(_, exe)| confere_com_o_registro(exe, e))
        });
        // Sem cópia que confira, pode ser a única: nenhuma órfã é apagada.
        let Some(indice) = achada else {
            avisos.push(format!(
                "A instalação está sem o desinstalador e nenhuma pasta .desinstalador em {} confere com o registro; não apaguei nada.",
                marca.display()
            ));
            return avisos;
        };
        let (pasta_orfa, exe) = orfas.remove(indice);
        if let Err(erro) = fs::rename(&exe, pasta.join(NOME_INSTALADOR)) {
            avisos.push(format!(
                "Não devolvi o desinstalador para {}: {erro}",
                pasta.display()
            ));
            return avisos;
        }
        if let Err(erro) = fs::remove_dir(&pasta_orfa) {
            avisos.push(format!(
                "Não apaguei a pasta {}: {erro}",
                pasta_orfa.display()
            ));
        }
    }
    // Caso B, ou o caso A já resolvido: o que sobrou é de uma desinstalação que não chegou a apagar.
    for (pasta_orfa, exe) in orfas {
        if let Err(erro) = fs::remove_file(&exe) {
            avisos.push(format!("Não apaguei {}: {erro}", exe.display()));
            continue;
        }
        if let Err(erro) = fs::remove_dir(&pasta_orfa) {
            avisos.push(format!(
                "Não apaguei a pasta {}: {erro}",
                pasta_orfa.display()
            ));
        }
    }
    if fs::symlink_metadata(pasta).is_err() {
        tirar_pasta_da_marca_se_vazia(pasta);
    }
    avisos
}

/// As pastas `.desinstalador-<hex>` da marca que são de verdade (não links) e têm um
/// `manutencao.exe` que é arquivo comum, com o caminho dos dois, em ordem. A pasta `propria` fica de
/// fora. Uma entrada que não se lê é ignorada. Um executável que não abre para escrita está em uso
/// (no Windows, uma imagem em execução não é renomeada nem apagada): não entra na lista, e há um aviso.
/// Abrir não trunca nem escreve; só se confere.
fn orfas_do_desinstalador(
    marca: &Path,
    propria: Option<&Path>,
    avisos: &mut Vec<String>,
) -> io::Result<Vec<(PathBuf, PathBuf)>> {
    let mut orfas = Vec::new();
    for entrada in fs::read_dir(marca)? {
        let Ok(entrada) = entrada else {
            continue;
        };
        let nome = entrada.file_name();
        let Some(texto) = nome.to_str() else {
            continue;
        };
        if !texto.starts_with(PREFIXO_PASTA_DO_DESINSTALADOR) {
            continue;
        }
        let pasta_orfa = entrada.path();
        if propria.is_some_and(|p| p == pasta_orfa || p.file_name() == Some(nome.as_os_str())) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&pasta_orfa) else {
            continue;
        };
        if !meta.is_dir() || e_link(&meta) {
            continue;
        }
        let exe = pasta_orfa.join(NOME_INSTALADOR);
        if !fs::symlink_metadata(&exe).is_ok_and(|m| m.is_file() && !e_link(&m)) {
            continue;
        }
        if fs::OpenOptions::new().write(true).open(&exe).is_err() {
            avisos.push(format!(
                "Não mexi em {}: o desinstalador está em uso ou sem permissão de escrita.",
                pasta_orfa.display()
            ));
            continue;
        }
        orfas.push((pasta_orfa, exe));
    }
    orfas.sort();
    Ok(orfas)
}

/// `true` se o arquivo tem o tamanho e o SHA-256 que o registro dá ao `manutencao.exe` instalado.
fn confere_com_o_registro(exe: &Path, esperado: &ArquivoInstalado) -> bool {
    matches!(
        sha256_de_arquivo(exe),
        Ok((tamanho, sha256)) if tamanho == esperado.tamanho && sha256 == esperado.sha256
    )
}

/// O que o processo faz ao fim de uma operação que pediu para abrir o programa instalado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AberturaDoPrograma {
    /// Não é administrador: abre o programa aqui, sem elevação.
    AbrirAqui,
    /// É administrador e tem pai (`--elevado`): devolve [`CODIGO_CONCLUIDO_ABRIR_PROGRAMA`] para o
    /// pai abrir o programa sem elevação.
    DevolverAoPai,
    /// É administrador sem pai (rodou como administrador direto): não abre nada.
    NaoAbrir,
}

/// Decide como abrir o programa ao fim (I6): nunca como administrador. `administrador` é
/// `sou_administrador()`; `tem_pai` é `true` no filho elevado relançado pelo pai.
pub fn decidir_abertura(administrador: bool, tem_pai: bool) -> AberturaDoPrograma {
    match (administrador, tem_pai) {
        (false, _) => AberturaDoPrograma::AbrirAqui,
        (true, true) => AberturaDoPrograma::DevolverAoPai,
        (true, false) => AberturaDoPrograma::NaoAbrir,
    }
}

/// Nome da cópia temporária do `manutencao.exe`, com um número aleatório em hexadecimal.
pub fn nome_da_copia_temporaria(semente: u64) -> String {
    format!("AxiordosArq-manutencao-{semente:016x}.exe")
}

/// O nome da placa, lido do nome UTF-16 do adaptador DXGI (até o primeiro zero, sem aspas nem
/// espaços sobrando).
pub fn nome_da_placa(descricao: &[u16]) -> String {
    let fim = descricao
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(descricao.len());
    String::from_utf16_lossy(&descricao[..fim])
        .trim()
        .to_string()
}

/// Um adaptador de vídeo, já lido do sistema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adaptador {
    pub nome: String,
    /// Adaptador de software (renderização na CPU), que não conta como placa.
    pub software: bool,
    /// Se criou um dispositivo DirectX 12 no nível de recurso 11_0.
    pub directx12: bool,
}

/// Escolhe a placa para mostrar: a primeira de hardware que tem DirectX 12 (nível 11_0); se
/// nenhuma tem, a primeira de hardware. Adaptador de software nunca é escolhido.
pub fn escolher_adaptador(lista: &[Adaptador]) -> Option<&Adaptador> {
    lista
        .iter()
        .find(|a| !a.software && a.directx12)
        .or_else(|| lista.iter().find(|a| !a.software))
}

/// O que o computador tem de gráfico para o instalador mostrar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SuporteGrafico {
    /// Nome da placa escolhida, se houver.
    pub adaptador: Option<String>,
    /// Se a placa escolhida tem DirectX 12 (nível 11_0).
    pub directx12: bool,
    /// Se o Vulkan está instalado (`vulkan-1.dll` pode ser carregada).
    pub vulkan: bool,
}

#[cfg(windows)]
mod windows_impl {
    use std::ffi::c_void;
    use std::fs;
    use std::io;
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::ptr;
    use std::sync::{Mutex, MutexGuard};

    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_CANCELLED, FreeLibrary, GlobalFree, HANDLE,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW, SetDefaultDllDirectories,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken,
        WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MessageBoxW, SPI_GETCLIENTAREAANIMATION, SW_SHOWNORMAL,
        SystemParametersInfoW,
    };

    use super::{
        AcaoNaImagem, Adaptador, ErroProcesso, FimDoFilho, Imagem, Resultado, SuporteGrafico,
        acao_ao_comecar, acao_ao_terminar, argumentos_para_apagar_depois, devolver_imagem,
        escolher_adaptador, falha_io, fim_do_filho, montar_linha_de_comando, mover_imagem,
        nome_da_copia_temporaria, nome_da_pasta_do_desinstalador, nome_da_placa,
    };

    /// Texto UTF-16 terminado em zero, como o Windows quer.
    fn wide(texto: &str) -> Vec<u16> {
        texto.encode_utf16().chain(once(0)).collect()
    }

    fn caminho_wide(caminho: &Path) -> Vec<u16> {
        caminho.as_os_str().encode_wide().chain(once(0)).collect()
    }

    fn semente() -> u64 {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        let mut h = RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        h.write_u32(std::process::id());
        h.finish()
    }

    /// Pede a este executável a elevação (verbo `runas`) com os argumentos dados e devolve o
    /// handle do processo, que quem chama deve fechar. Recusa do UAC vira
    /// [`ErroProcesso::UacRecusado`].
    fn iniciar_elevado(exe: &Path, args: &[String]) -> Resultado<HANDLE> {
        let arquivo = caminho_wide(exe);
        let verbo = wide("runas");
        let parametros = wide(&montar_linha_de_comando(args));
        // SAFETY: a struct é zerada e depois preenchida só com campos que o ShellExecuteExW lê; os
        // vetores UTF-16 ficam vivos até a chamada voltar.
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verbo.as_ptr();
        info.lpFile = arquivo.as_ptr();
        info.lpParameters = parametros.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        // SAFETY: `info` é válida e vive até o fim desta chamada.
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            let erro = io::Error::last_os_error();
            return Err(if erro.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                ErroProcesso::UacRecusado
            } else {
                falha_io(erro)
            });
        }
        if info.hProcess.is_null() {
            return Err(ErroProcesso::Falha {
                codigo: 0,
                detalhe: "o Windows não devolveu o processo elevado".into(),
            });
        }
        Ok(info.hProcess)
    }

    /// Relança `exe` elevado com os argumentos dados, espera o filho terminar e devolve como ele
    /// terminou. Quem chama passa o executável a elevar (o da própria pasta de instalação, quando
    /// o processo que pede é uma cópia temporária). Recusa do UAC vira
    /// [`ErroProcesso::UacRecusado`].
    pub fn relancar_elevado(exe: &Path, args: &[String]) -> Resultado<FimDoFilho> {
        let processo = iniciar_elevado(exe, args)?;
        let mut codigo: u32 = 0;
        // SAFETY: o handle veio do ShellExecuteExW e é fechado logo abaixo.
        unsafe {
            WaitForSingleObject(processo, INFINITE);
            let ok = GetExitCodeProcess(processo, &mut codigo);
            CloseHandle(processo);
            if ok == 0 {
                return Err(falha_io(io::Error::last_os_error()));
            }
        }
        Ok(fim_do_filho(codigo))
    }

    /// `true` quando este processo tem o token elevado (administrador com o UAC aprovado).
    pub fn sou_administrador() -> bool {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: GetCurrentProcess devolve pseudo-handle; OpenProcessToken grava o handle do token
        // em `token`, que é fechado logo abaixo quando a chamada deu certo.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevacao = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut tamanho: u32 = 0;
            // SAFETY: o ponteiro aponta para um TOKEN_ELEVATION e o tamanho informado é o dele.
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                (&mut elevacao as *mut TOKEN_ELEVATION).cast::<c_void>(),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut tamanho,
            );
            CloseHandle(token);
            ok != 0 && elevacao.TokenIsElevated != 0
        }
    }

    /// Copia este executável para `pasta` com um nome aleatório e devolve o caminho da cópia.
    fn copiar_para(pasta: &Path) -> io::Result<PathBuf> {
        let origem = std::env::current_exe()?;
        let destino = pasta.join(nome_da_copia_temporaria(semente()));
        fs::copy(&origem, &destino)?;
        Ok(destino)
    }

    /// Autocópia para desinstalar **sem elevação** (Só para mim): copia este executável para
    /// %TEMP% e o relança com `--copia-temporaria --acao <acao> --pasta <p>` e os `extras` (por
    /// exemplo, `--apagar-config`), sem esperar. Quem chama deve sair logo em seguida; a cópia faz
    /// o trabalho e se apaga ao fim (ver [`apagar_ao_sair`]). Não serve para instalação de todos
    /// os usuários: essa usa [`iniciar_copia_elevada`], numa pasta protegida.
    ///
    /// **Código de saída 0 deste processo significa "cópia lançada", não "desinstalação
    /// concluída".** O processo sai logo depois de lançar a cópia e não espera por ela. Automação
    /// (winget, scripts) que rodar o `UninstallString` não deve confiar nesse código; deve conferir
    /// o resultado pelo registro de eventos ou pela ausência da instalação.
    pub fn iniciar_copia_temporaria(pasta: &Path, acao: &str, extras: &[String]) -> Resultado<()> {
        let temporario = std::env::temp_dir();
        let copia = copiar_para(&temporario).map_err(falha_io)?;
        let args = super::argumentos_do_relancamento(acao, pasta, false, true, extras);
        Command::new(&copia)
            .args(&args)
            .current_dir(&temporario)
            .spawn()
            .map_err(falha_io)?;
        Ok(())
    }

    /// Estado deste processo para a desinstalação elevada: onde está a imagem (movida ou não) e se a
    /// desinstalação terminou com sucesso. Quem decide o que fazer é [`acao_ao_comecar`] e
    /// [`acao_ao_terminar`]; aqui só se guarda o resultado.
    struct Estado {
        imagem: Option<Imagem>,
        concluiu: bool,
    }

    static ESTADO: Mutex<Estado> = Mutex::new(Estado {
        imagem: None,
        concluiu: false,
    });

    fn estado() -> MutexGuard<'static, Estado> {
        ESTADO.lock().unwrap_or_else(|erro| erro.into_inner())
    }

    /// Desinstalação de todos os usuários, já elevada e com este executável **dentro** da pasta da
    /// instalação: move o próprio executável para `%ProgramFiles%\Axiordos\.desinstalador-<aleatório>\`
    /// (pasta que herda a ACL de só administradores) e a desinstalação segue daí. Assim nenhum
    /// processo com imagem dentro da pasta da instalação fica vivo quando os arquivos saem (N4).
    /// Se a desinstalação não terminar com sucesso, [`devolver_copia_movida`] traz o executável de
    /// volta antes do erro aparecer (R1); se terminar, [`apagar_copia_movida`] apaga a cópia ao sair.
    /// Uma nova tentativa não move de novo enquanto a imagem estiver movida. Se o estado já diz que a
    /// imagem está movida, esta função não faz nada.
    pub fn mover_para_privada(pasta: &Path) -> Resultado<()> {
        let exe = std::env::current_exe().map_err(falha_io)?;
        let mut estado = estado();
        let imagem = estado.imagem.get_or_insert_with(|| Imagem::nova(exe));
        if acao_ao_comecar(imagem.movida()) == AcaoNaImagem::Nada {
            return Ok(());
        }
        let base = pasta.parent().ok_or_else(|| ErroProcesso::Falha {
            codigo: 0,
            detalhe: "a pasta da instalação não tem pasta de cima".into(),
        })?;
        let privada = base.join(nome_da_pasta_do_desinstalador(semente()));
        mover_imagem(imagem, &privada).map_err(falha_io)?;
        // N4: o processo não pode continuar com a pasta de trabalho dentro da instalação (um
        // processo com diretório atual ali segura a pasta e o `rd` não sai). Vai para System32.
        if let Ok(sistema) = pasta_do_sistema() {
            let _ = std::env::set_current_dir(sistema);
        }
        Ok(())
    }

    /// A pasta privada onde está a imagem deste processo, se ela foi movida para lá. `None` se a
    /// imagem está no lugar ou já voltou. Quem chama passa para `recuperar_desinstalador_esquecido`,
    /// que nunca toca nessa pasta.
    pub fn pasta_privada_atual() -> Option<PathBuf> {
        estado()
            .imagem
            .as_ref()
            .filter(|imagem| imagem.movida())
            .and_then(|imagem| imagem.privada.clone())
    }

    /// Marca que a desinstalação terminou com sucesso (quem chama é a janela, no `Evento::Concluido`).
    pub fn registrar_desinstalacao_concluida() {
        estado().concluiu = true;
    }

    /// Devolve o executável à pasta da instalação quando a desinstalação não terminou com sucesso
    /// (erro, cancelamento, programa em uso). Quem chama é a janela, antes de mostrar o erro (R1).
    pub fn devolver_copia_movida() -> Resultado<()> {
        let mut estado = estado();
        match estado.imagem.as_mut() {
            Some(imagem) if acao_ao_terminar(imagem.movida(), false) == AcaoNaImagem::Devolver => {
                devolver_imagem(imagem).map_err(falha_io)
            }
            _ => Ok(()),
        }
    }

    /// Ao fechar o processo: apaga a cópia movida se a desinstalação terminou com sucesso; se não
    /// terminou, devolve o executável (o que sobrar da decisão de [`acao_ao_terminar`]).
    pub fn apagar_copia_movida() {
        let mut estado = estado();
        let concluiu = estado.concluiu;
        let Some(imagem) = estado.imagem.as_mut() else {
            return;
        };
        match acao_ao_terminar(imagem.movida(), concluiu) {
            AcaoNaImagem::Apagar => {
                let _ = apagar_ao_sair(&imagem.atual);
            }
            AcaoNaImagem::Devolver => {
                let _ = devolver_imagem(imagem);
            }
            AcaoNaImagem::Nada | AcaoNaImagem::Mover => {}
        }
    }

    /// Caminho absoluto da pasta System32 (`%SystemRoot%\System32`), para não buscar um `cmd.exe`
    /// plantado na pasta do programa ou no PATH, e para a pasta de trabalho do `cmd` não ser a
    /// pasta que ele vai apagar.
    fn pasta_do_sistema() -> io::Result<PathBuf> {
        let mut pasta = [0u16; 260];
        // SAFETY: o buffer tem `pasta.len()` UTF-16 e a função devolve o tamanho gravado (sem o
        // zero final), ou zero em caso de erro.
        let tamanho = unsafe { GetSystemDirectoryW(pasta.as_mut_ptr(), pasta.len() as u32) };
        if tamanho == 0 || tamanho as usize >= pasta.len() {
            return Err(io::Error::other("não achei a pasta System32"));
        }
        Ok(PathBuf::from(String::from_utf16_lossy(
            &pasta[..tamanho as usize],
        )))
    }

    /// Se a pasta de cima da privada (a marca, `...\Axiordos`) pode sair junto: existe, é pasta e
    /// não é link. Um link ou junção fica como está, porque o `rd` nele tiraria só o link, e o
    /// alvo não é do instalador.
    fn marca_pode_sair(exe: &Path) -> bool {
        exe.parent()
            .and_then(Path::parent)
            .and_then(|marca| fs::symlink_metadata(marca).ok())
            .is_some_and(|meta| meta.is_dir() && !crate::transacao::e_link(&meta))
    }

    /// Agenda o apagamento de `exe` em segundo plano (sem janela) e volta na hora. O `cmd` roda da
    /// System32: assim o `rd` da pasta privada funciona (o `cmd` não segura a pasta que apaga). Se
    /// falhar, a cópia fica em %TEMP% ou na pasta privada, o que é aceitável.
    pub fn apagar_ao_sair(exe: &Path) -> Resultado<()> {
        let sistema = pasta_do_sistema().map_err(falha_io)?;
        let tirar_marca = marca_pode_sair(exe);
        Command::new(sistema.join("cmd.exe"))
            .current_dir(&sistema)
            .raw_arg(argumentos_para_apagar_depois(exe, tirar_marca))
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(falha_io)?;
        Ok(())
    }

    /// Abre o programa instalado e não espera por ele. Quem chama é o processo **sem**
    /// elevação.
    pub fn abrir_programa(exe: &Path) -> Resultado<()> {
        Command::new(exe)
            .current_dir(exe.parent().unwrap_or(Path::new("\\")))
            .spawn()
            .map_err(falha_io)?;
        Ok(())
    }

    /// Copia `texto` para a área de transferência como texto Unicode.
    pub fn copiar_texto(texto: &str) -> Resultado<()> {
        let utf16 = wide(texto);
        let bytes = utf16.len() * std::mem::size_of::<u16>();
        // SAFETY: a memória global é alocada, preenchida e liberada só em caso de falha; depois de
        // SetClipboardData bem-sucedido o sistema passa a ser dono dela.
        unsafe {
            let memoria = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if memoria.is_null() {
                return Err(falha_io(io::Error::last_os_error()));
            }
            let destino = GlobalLock(memoria) as *mut u16;
            if destino.is_null() {
                let erro = io::Error::last_os_error();
                GlobalFree(memoria);
                return Err(falha_io(erro));
            }
            ptr::copy_nonoverlapping(utf16.as_ptr(), destino, utf16.len());
            GlobalUnlock(memoria);
            if OpenClipboard(ptr::null_mut()) == 0 {
                let erro = io::Error::last_os_error();
                GlobalFree(memoria);
                return Err(falha_io(erro));
            }
            EmptyClipboard();
            let dado = SetClipboardData(CF_UNICODETEXT as u32, memoria);
            CloseClipboard();
            if dado.is_null() {
                let erro = io::Error::last_os_error();
                GlobalFree(memoria);
                return Err(falha_io(erro));
            }
        }
        Ok(())
    }

    /// Lista os adaptadores DXGI, e para cada um vê se cria um dispositivo DirectX 12 no nível 11_0.
    /// Sem DXGI (sistema sem driver), a lista sai vazia.
    fn adaptadores_dxgi() -> Vec<Adaptador> {
        let mut lista = Vec::new();
        // SAFETY: chamadas da API DXGI/D3D12 sem ponteiros próprios; o dispositivo criado é só
        // testado e solto (ppDevice nulo: a função só diz se criaria).
        unsafe {
            let Ok(fabrica) = CreateDXGIFactory1::<IDXGIFactory1>() else {
                return lista;
            };
            let mut indice = 0;
            while let Ok(adaptador) = fabrica.EnumAdapters1(indice) {
                indice += 1;
                let Ok(desc) = adaptador.GetDesc1() else {
                    continue;
                };
                let directx12 = D3D12CreateDevice(
                    &adaptador,
                    D3D_FEATURE_LEVEL_11_0,
                    ptr::null_mut::<Option<ID3D12Device>>(),
                )
                .is_ok();
                lista.push(Adaptador {
                    nome: nome_da_placa(&desc.Description),
                    software: desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
                    directx12,
                });
            }
        }
        lista
    }

    /// `true` se `vulkan-1.dll` carrega (só pela presença do Vulkan, sem criar nada).
    fn vulkan_instalado() -> bool {
        let nome = wide("vulkan-1.dll");
        // SAFETY: o nome é UTF-16 terminado em zero; o módulo carregado é liberado logo depois.
        // Só a pasta System32 é procurada (sem a pasta do exe, que o usuário pode escrever).
        unsafe {
            let modulo =
                LoadLibraryExW(nome.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if modulo.is_null() {
                return false;
            }
            FreeLibrary(modulo);
        }
        true
    }

    /// A placa para mostrar e se o Vulkan existe.
    pub fn suporte_grafico() -> SuporteGrafico {
        let adaptadores = adaptadores_dxgi();
        let escolhido = escolher_adaptador(&adaptadores);
        SuporteGrafico {
            adaptador: escolhido.map(|a| a.nome.clone()),
            directx12: escolhido.is_some_and(|a| a.directx12),
            vulkan: vulkan_instalado(),
        }
    }

    /// Só carrega DLLs de System32 a partir daqui (o início do `main`). As importações estáticas
    /// já carregadas antes do `main` ficam de fora: ver o `build.rs` (`/DEPENDENTLOADFLAG`).
    pub fn endurecer_busca_de_dlls() {
        // SAFETY: função sem ponteiros; só muda a lista de pastas de busca deste processo.
        unsafe {
            SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        }
    }

    /// Liga a saída ao terminal que chamou (quando há um), porque o `.exe` é do subsistema de
    /// janela e não tem console próprio. Sem terminal, não faz nada.
    pub fn anexar_ao_terminal() {
        // SAFETY: sem ponteiros; falha (sem terminal pai) só deixa a saída sem console.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }

    /// Mostra um erro numa caixa do Windows (o processo de janela não tem console para escrever).
    pub fn mostrar_erro(texto: &str) {
        let titulo = wide("Axiordos Arq");
        let corpo = wide(texto);
        // SAFETY: os vetores UTF-16 terminados em zero vivem até a chamada voltar; janela nula.
        unsafe {
            MessageBoxW(
                ptr::null_mut(),
                corpo.as_ptr(),
                titulo.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    /// `true` se o Windows pede para reduzir o movimento (animações de janela desligadas em
    /// "Efeitos de animação" ou em "Mostrar animações"). Se a consulta falhar, mantém as animações.
    pub fn reduzir_movimento() -> bool {
        let mut animacoes_ligadas: i32 = 1;
        // SAFETY: SPI_GETCLIENTAREAANIMATION grava um BOOL (4 bytes) no ponteiro dado.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut animacoes_ligadas as *mut i32 as *mut c_void,
                0,
            )
        };
        ok != 0 && animacoes_ligadas == 0
    }
}

#[cfg(windows)]
pub use windows_impl::{
    abrir_programa, anexar_ao_terminal, apagar_ao_sair, apagar_copia_movida, copiar_texto,
    devolver_copia_movida, endurecer_busca_de_dlls, iniciar_copia_temporaria, mostrar_erro,
    mover_para_privada, pasta_privada_atual, reduzir_movimento, registrar_desinstalacao_concluida,
    relancar_elevado, sou_administrador, suporte_grafico,
};

#[cfg(not(windows))]
fn so_no_windows() -> ErroProcesso {
    ErroProcesso::Falha {
        codigo: 0,
        detalhe: "esta operação só existe no Windows".into(),
    }
}

/// Stub fora do Windows: não há elevação, então o instalador de teste roda direto (é como se
/// fosse administrador).
#[cfg(not(windows))]
pub fn sou_administrador() -> bool {
    true
}

/// Stub fora do Windows: relançar elevado não acontece (devolve erro).
#[cfg(not(windows))]
pub fn relancar_elevado(_exe: &Path, _args: &[String]) -> Resultado<FimDoFilho> {
    Err(so_no_windows())
}

/// Stub fora do Windows: não copia nada.
#[cfg(not(windows))]
pub fn iniciar_copia_temporaria(_pasta: &Path, _acao: &str, _extras: &[String]) -> Resultado<()> {
    Err(so_no_windows())
}

/// Stub fora do Windows: não move nada.
#[cfg(not(windows))]
pub fn mover_para_privada(_pasta: &Path) -> Resultado<()> {
    Err(so_no_windows())
}

/// Stub fora do Windows: não há executável movido para devolver.
#[cfg(not(windows))]
pub fn devolver_copia_movida() -> Resultado<()> {
    Ok(())
}

/// Stub fora do Windows: não há estado de desinstalação a registrar.
#[cfg(not(windows))]
pub fn registrar_desinstalacao_concluida() {}

/// Stub fora do Windows: a imagem nunca sai da pasta, então não há pasta privada.
#[cfg(not(windows))]
pub fn pasta_privada_atual() -> Option<PathBuf> {
    None
}

/// Stub fora do Windows: não há cópia movida para apagar.
#[cfg(not(windows))]
pub fn apagar_copia_movida() {}

/// Stub fora do Windows: não há DLLs a endurecer.
#[cfg(not(windows))]
pub fn endurecer_busca_de_dlls() {}

/// Stub fora do Windows: a saída já vai para o terminal.
#[cfg(not(windows))]
pub fn anexar_ao_terminal() {}

/// Stub fora do Windows: o erro vai para a saída de erro.
#[cfg(not(windows))]
pub fn mostrar_erro(texto: &str) {
    eprintln!("{texto}");
}

/// Stub fora do Windows: não apaga nada.
#[cfg(not(windows))]
pub fn apagar_ao_sair(_exe: &Path) -> Resultado<()> {
    Err(so_no_windows())
}

/// Stub fora do Windows: não abre nada.
#[cfg(not(windows))]
pub fn abrir_programa(_exe: &Path) -> Resultado<()> {
    Err(so_no_windows())
}

/// Stub fora do Windows: não copia nada para a área de transferência.
#[cfg(not(windows))]
pub fn copiar_texto(_texto: &str) -> Resultado<()> {
    Err(so_no_windows())
}

/// Stub fora do Windows: sem placa, sem DirectX 12, sem Vulkan.
#[cfg(not(windows))]
pub fn suporte_grafico() -> SuporteGrafico {
    SuporteGrafico::default()
}

/// Stub fora do Windows: as animações ficam ligadas.
#[cfg(not(windows))]
pub fn reduzir_movimento() -> bool {
    false
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ida_e_volta(args: &[&str]) -> Vec<String> {
        separar_linha_de_comando(&montar_linha_de_comando(args))
    }

    #[test]
    fn argumento_simples_fica_sem_aspas() {
        assert_eq!(
            montar_linha_de_comando(&["--acao", "reparar"]),
            "--acao reparar"
        );
    }

    #[test]
    fn pasta_com_espaco_e_acento_vai_entre_aspas() {
        let linha = montar_linha_de_comando(&["--pasta", "C:\\Program Files\\Axiordos\\Açaí"]);
        assert_eq!(linha, "--pasta \"C:\\Program Files\\Axiordos\\Açaí\"");
        assert_eq!(
            separar_linha_de_comando(&linha),
            vec!["--pasta", "C:\\Program Files\\Axiordos\\Açaí"]
        );
    }

    #[test]
    fn barra_do_fim_e_aspa_dentro_do_argumento() {
        // Uma barra no fim, antes da aspa de fechamento, tem de ser dobrada.
        assert_eq!(
            montar_linha_de_comando(&["C:\\Minha Pasta\\"]),
            "\"C:\\Minha Pasta\\\\\""
        );
        // Aspa dentro do argumento vira \" e a barra antes dela também é dobrada.
        assert_eq!(montar_linha_de_comando(&["a\"b"]), "\"a\\\"b\"");
        assert_eq!(montar_linha_de_comando(&["x\\\"y z"]), "\"x\\\\\\\"y z\"");
    }

    #[test]
    fn argumento_vazio_vira_par_de_aspas() {
        assert_eq!(montar_linha_de_comando(&[""]), "\"\"");
        assert_eq!(ida_e_volta(&["", "x"]), vec!["", "x"]);
    }

    #[test]
    fn ida_e_volta_com_casos_dificeis() {
        let casos = [
            "C:\\Program Files\\Axiordos\\Arq",
            "C:\\Minha Pasta\\",
            "C:\\pasta\\\\com dupla\\",
            "a\"b",
            "\\\"",
            "x\\\\\"y z",
            "tab\there",
            "ação com acento e ç",
            "só\\barras\\",
        ];
        for caso in casos {
            assert_eq!(ida_e_volta(&[caso]), vec![caso.to_string()], "{caso}");
        }
    }

    #[test]
    fn separar_aceita_espacos_repetidos_e_aspas_no_meio() {
        assert_eq!(
            separar_linha_de_comando("  a   \"b c\"  d "),
            vec!["a", "b c", "d"]
        );
        assert_eq!(separar_linha_de_comando(""), Vec::<String>::new());
    }

    #[test]
    fn argumentos_do_relancamento_e_a_volta() {
        let pasta = PathBuf::from("C:\\Program Files\\Axiordos\\Arq");
        let extras = vec!["--atalho-area".to_string()];
        let args = argumentos_do_relancamento("instalar", &pasta, true, false, &extras);
        assert_eq!(
            args,
            vec![
                "--elevado",
                "--acao",
                "instalar",
                "--pasta",
                "C:\\Program Files\\Axiordos\\Arq",
                "--atalho-area",
            ]
        );
        let lido =
            interpretar_relancamento(&separar_linha_de_comando(&montar_linha_de_comando(&args)));
        assert_eq!(
            lido,
            Relancamento {
                elevado: true,
                copia_temporaria: false,
                acao: Some("instalar".into()),
                pasta: Some(pasta),
                extras,
            }
        );
    }

    #[test]
    fn copia_temporaria_sem_elevacao() {
        let args = argumentos_do_relancamento(
            "desinstalar",
            Path::new("D:\\Marcenaria\\Arq"),
            false,
            true,
            &[],
        );
        assert_eq!(args[0], OPCAO_COPIA_TEMPORARIA);
        let lido = interpretar_relancamento(&args);
        assert!(lido.copia_temporaria);
        assert!(!lido.elevado);
        assert_eq!(lido.acao.as_deref(), Some("desinstalar"));
    }

    #[test]
    fn opcao_sem_valor_vira_extra() {
        // Opção no fim, sem valor: não é lida, vai para os extras.
        let args: Vec<String> = ["--elevado", "--acao"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let lido = interpretar_relancamento(&args);
        assert!(lido.elevado);
        assert_eq!(lido.acao, None);
        assert_eq!(lido.pasta, None);
        assert_eq!(lido.extras, vec!["--acao"]);
    }

    #[test]
    fn fim_do_filho_pelo_codigo_combinado() {
        assert_eq!(fim_do_filho(CODIGO_CONCLUIDO), FimDoFilho::Concluido);
        assert_eq!(
            fim_do_filho(CODIGO_CONCLUIDO_ABRIR_PROGRAMA),
            FimDoFilho::ConcluidoAbrirPrograma
        );
        assert_eq!(
            fim_do_filho(CODIGO_FECHADO_SEM_CONCLUIR),
            FimDoFilho::FechadoSemConcluir
        );
        assert_eq!(fim_do_filho(CODIGO_ERRO), FimDoFilho::Falhou(1));
        assert_eq!(fim_do_filho(99), FimDoFilho::Falhou(99));
    }

    #[test]
    fn decisoes_da_imagem_movem_uma_vez_e_so_apagam_com_sucesso() {
        // Antes: move só se ainda não estiver movida (uma nova tentativa não move de novo).
        assert_eq!(acao_ao_comecar(false), AcaoNaImagem::Mover);
        assert_eq!(acao_ao_comecar(true), AcaoNaImagem::Nada);
        // Depois: sem movimento, nada; movida e concluída, apagar; movida e não concluída, devolver.
        assert_eq!(acao_ao_terminar(false, true), AcaoNaImagem::Nada);
        assert_eq!(acao_ao_terminar(false, false), AcaoNaImagem::Nada);
        assert_eq!(acao_ao_terminar(true, true), AcaoNaImagem::Apagar);
        assert_eq!(acao_ao_terminar(true, false), AcaoNaImagem::Devolver);
    }

    #[test]
    fn imagem_vai_e_volta_e_a_pasta_privada_sai() {
        let raiz = tempfile::tempdir().unwrap();
        let pasta = raiz.path().join("Arq");
        fs::create_dir(&pasta).unwrap();
        let original = pasta.join(crate::pacote::NOME_INSTALADOR);
        fs::write(&original, b"exe").unwrap();
        let privada = raiz.path().join(nome_da_pasta_do_desinstalador(0xab));
        let mut imagem = Imagem::nova(original.clone());
        assert!(!imagem.movida());

        mover_imagem(&mut imagem, &privada).unwrap();
        assert!(imagem.movida());
        assert!(!original.exists());
        assert!(privada.join(crate::pacote::NOME_INSTALADOR).is_file());

        devolver_imagem(&mut imagem).unwrap();
        assert!(!imagem.movida());
        assert!(original.is_file());
        assert!(!privada.exists());
    }

    #[test]
    fn movimento_que_falha_nao_deixa_pasta_privada() {
        let raiz = tempfile::tempdir().unwrap();
        let privada = raiz.path().join(nome_da_pasta_do_desinstalador(0xcd));
        // A imagem não existe, então o movimento falha.
        let mut imagem = Imagem::nova(raiz.path().join("sumiu.exe"));
        assert!(mover_imagem(&mut imagem, &privada).is_err());
        assert!(!privada.exists());
        assert!(!imagem.movida());
    }

    #[test]
    fn apagar_depois_leva_a_pasta_privada_de_desinstalacao() {
        let exe = Path::new(
            "C:\\Program Files\\Axiordos\\.desinstalador-00000000000000ab\\manutencao.exe",
        );
        assert_eq!(
            argumentos_para_apagar_depois(exe, true),
            "/d /v:off /c ping -n 3 127.0.0.1 >nul & del \"C:\\Program Files\\Axiordos\\.desinstalador-00000000000000ab\\manutencao.exe\" & rd \"C:\\Program Files\\Axiordos\\.desinstalador-00000000000000ab\" & rd \"C:\\Program Files\\Axiordos\""
        );
        // Se a pasta de cima da privada não é a da marca, ela não sai.
        let outra = Path::new("D:\\Outros\\.desinstalador-00000000000000ab\\manutencao.exe");
        assert_eq!(
            argumentos_para_apagar_depois(outra, true),
            "/d /v:off /c ping -n 3 127.0.0.1 >nul & del \"D:\\Outros\\.desinstalador-00000000000000ab\\manutencao.exe\" & rd \"D:\\Outros\\.desinstalador-00000000000000ab\""
        );
        // A marca sai sem diferenciar maiúsculas.
        let caixa = Path::new(
            "C:\\Program Files\\AXIORDOS\\.desinstalador-00000000000000ab\\manutencao.exe",
        );
        assert!(
            argumentos_para_apagar_depois(caixa, true)
                .ends_with(" & rd \"C:\\Program Files\\AXIORDOS\"")
        );
        // Se a marca é link (`tirar_marca` false), a privada sai mas a marca não é tocada.
        assert_eq!(
            argumentos_para_apagar_depois(exe, false),
            "/d /v:off /c ping -n 3 127.0.0.1 >nul & del \"C:\\Program Files\\Axiordos\\.desinstalador-00000000000000ab\\manutencao.exe\" & rd \"C:\\Program Files\\Axiordos\\.desinstalador-00000000000000ab\""
        );
        // Uma pasta comum (ex.: %TEMP%) nunca é apagada junto.
        let temp = Path::new("C:\\Users\\ana\\AppData\\Local\\Temp\\AxiordosArq-manutencao-1.exe");
        assert!(!argumentos_para_apagar_depois(temp, true).contains(" rd "));
        assert_eq!(
            nome_da_pasta_do_desinstalador(0xab),
            ".desinstalador-00000000000000ab"
        );
    }

    #[test]
    fn decidir_abertura_nunca_abre_como_administrador() {
        assert_eq!(
            decidir_abertura(false, false),
            AberturaDoPrograma::AbrirAqui
        );
        assert_eq!(decidir_abertura(false, true), AberturaDoPrograma::AbrirAqui);
        assert_eq!(
            decidir_abertura(true, true),
            AberturaDoPrograma::DevolverAoPai
        );
        assert_eq!(decidir_abertura(true, false), AberturaDoPrograma::NaoAbrir);
    }

    #[test]
    fn comando_de_apagar_depois_e_nome_da_copia() {
        let exe = Path::new("C:\\Users\\ana\\AppData\\Local\\Temp\\AxiordosArq-manutencao-1.exe");
        assert_eq!(
            argumentos_para_apagar_depois(exe, true),
            "/d /v:off /c ping -n 3 127.0.0.1 >nul & del \"C:\\Users\\ana\\AppData\\Local\\Temp\\AxiordosArq-manutencao-1.exe\""
        );
        assert_eq!(
            nome_da_copia_temporaria(0x2a),
            "AxiordosArq-manutencao-000000000000002a.exe"
        );
    }

    #[test]
    fn caminho_com_percentual_ou_exclamacao_so_espera() {
        // O `cmd` expande `%VAR%` mesmo entre aspas: com `%` ou `!` no caminho não se apaga nada.
        let com_percentual = Path::new(
            "C:\\Program Files\\Axiordos\\.desinstalador-00000000000000ab\\%TEMP%\\manutencao.exe",
        );
        assert_eq!(
            argumentos_para_apagar_depois(com_percentual, true),
            "/d /v:off /c ping -n 3 127.0.0.1 >nul"
        );
        let com_exclamacao = Path::new(
            "C:\\Program Files\\Axiordos\\.desinstalador-00000000000000ab\\a!b\\manutencao.exe",
        );
        assert_eq!(
            argumentos_para_apagar_depois(com_exclamacao, false),
            "/d /v:off /c ping -n 3 127.0.0.1 >nul"
        );
    }

    #[test]
    fn nome_da_placa_para_no_zero() {
        let mut texto: Vec<u16> = "NVIDIA GeForce".encode_utf16().collect();
        texto.push(0);
        texto.extend("lixo".encode_utf16());
        assert_eq!(nome_da_placa(&texto), "NVIDIA GeForce");
        assert_eq!(nome_da_placa(&[]), "");
        assert_eq!(nome_da_placa(&[0x41, 0x42]), "AB");
    }

    #[test]
    fn escolhe_placa_de_hardware_com_directx12_e_ignora_software() {
        let a = |nome: &str, software: bool, directx12: bool| Adaptador {
            nome: nome.into(),
            software,
            directx12,
        };
        let lista = vec![
            a("Microsoft Basic Render", true, true),
            a("Intel UHD", false, false),
            a("RTX", false, true),
        ];
        assert_eq!(
            escolher_adaptador(&lista).map(|x| x.nome.as_str()),
            Some("RTX")
        );

        let so_antiga = vec![a("Intel UHD", false, false), a("WARP", true, true)];
        assert_eq!(
            escolher_adaptador(&so_antiga).map(|x| x.nome.as_str()),
            Some("Intel UHD")
        );

        let so_software = vec![a("WARP", true, true)];
        assert_eq!(escolher_adaptador(&so_software), None);
        assert_eq!(escolher_adaptador(&[]), None);
    }
}
