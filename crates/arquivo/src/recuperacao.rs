//! Arquivo de recuperação (salvamento automático): `<projeto>.recuperacao`, em JSON Lines.
//!
//! A primeira linha é o cabeçalho: identificador do projeto e da gravação que serve de base
//! (o `id_gravacao` do manifesto), `id_sessao` (a sessão que escreve) e `versao_formato` (a
//! do formato do projeto, de que dependem os registros). Depois vem uma linha por [`Registro`] aplicado ao projeto
//! desde aquela gravação, com número de sequência (1, 2, 3...). Cada linha termina com a
//! soma de verificação CRC-32 do resto da linha:
//!
//! ```text
//! {"formato":"axiordos-arq-recuperacao","versao":2,...,"crc":"1a2b3c4d"}
//! {"seq":1,"registro":{...},"crc":"89abcdef"}
//! ```
//!
//! A soma cobre o JSON da linha sem o campo `crc` (o texto até antes de `,"crc":`, mais o
//! `}` final), e a linha inteira continua sendo JSON válido.
//!
//! Cada transação é escrita na hora (sem buffer); a sincronização com o disco (`fsync`)
//! acontece no máximo uma vez por intervalo (padrão 2 s), na escrita seguinte ou quando o
//! programa chama [`Documento::sincronizar_se_vencido`](crate::Documento::sincronizar_se_vencido).
//!
//! Ao ler: cabeçalho que não bate com o arquivo aberto nunca é aplicado; a última linha sem
//! fim de linha (gravação cortada) é ignorada; linha estragada no meio (soma errada, JSON
//! inválido, sequência fora de ordem) para a leitura ali, e valem os passos anteriores (o
//! arquivo original é sempre guardado de lado antes de ser regravado).
//!
//! # De quem é o arquivo
//!
//! O `id_sessao` do cabeçalho diz quem escreve. Nenhuma operação que apague, mova, trunque ou
//! substitua o arquivo ao lado do projeto acontece sem conferir antes que a trava ainda é
//! desta sessão e que o arquivo em disco é desta sessão (ver `documento`). A exceção é quem
//! **assume** a trava: ele herda o arquivo da sessão anterior como recuperação a oferecer.
//!
//! # Nomes
//!
//! Ao lado do projeto: `<arquivo>.recuperacao`. Em pasta configurada:
//! `<arquivo>.<16 hex do SHA-256 do caminho absoluto canônico>.recuperacao` (dois projetos de
//! mesmo nome em pastas diferentes não se misturam). Projeto sem arquivo:
//! `<id do projeto>.recuperacao`. Os bytes dos recursos adicionados e ainda não gravados
//! ficam em `<recuperação>.recursos/`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use modelo::{Projeto, Registro, Uuid};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ambiente::{Relogio, RelogioSistema};
use crate::conversao;
use crate::crc32::crc32;
use crate::data::DataHora;
use crate::disco::{self, Espera};
use crate::erro::{Erro, Operacao};
use crate::recursos::hash_sha256;
use crate::trava::{Aviso, Vida, com_sufixo, consultar_vida};

/// Nome do formato do arquivo de recuperação, no cabeçalho.
pub const FORMATO_RECUPERACAO: &str = "axiordos-arq-recuperacao";
/// Versão do formato do arquivo de recuperação.
pub const VERSAO_RECUPERACAO: u32 = 2;
/// Extensão do arquivo de recuperação (acrescentada ao nome do projeto).
pub const SUFIXO_RECUPERACAO: &str = ".recuperacao";

/// Cabeçalho do arquivo de recuperação.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cabecalho {
    pub formato: String,
    pub versao: u32,
    /// A versão do formato do projeto ([`modelo::VERSAO_FORMATO`]) de que dependem os
    /// registros.
    pub versao_formato: u32,
    pub id_projeto: Uuid,
    /// A gravação que serve de base; `None` para projeto ainda sem arquivo.
    pub id_gravacao: Option<Uuid>,
    /// A sessão que escreve este arquivo (o `id_sessao` da trava).
    pub id_sessao: Uuid,
    pub criado_em: DataHora,
    /// O projeto de partida, só para projeto ainda sem arquivo (não há outro lugar de onde
    /// tirar a base).
    pub projeto_base: Option<Projeto>,
}

impl Cabecalho {
    pub(crate) fn novo(
        id_projeto: Uuid,
        id_gravacao: Option<Uuid>,
        id_sessao: Uuid,
        criado_em: DataHora,
        projeto_base: Option<Projeto>,
    ) -> Self {
        Cabecalho {
            formato: FORMATO_RECUPERACAO.into(),
            versao: VERSAO_RECUPERACAO,
            versao_formato: modelo::VERSAO_FORMATO,
            id_projeto,
            id_gravacao,
            id_sessao,
            criado_em,
            projeto_base,
        }
    }

    fn valido(&self) -> bool {
        self.formato == FORMATO_RECUPERACAO && self.versao == VERSAO_RECUPERACAO
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct LinhaPasso {
    pub(crate) seq: u64,
    pub(crate) registro: Registro,
}

/// Situação da recuperação encontrada ao abrir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SituacaoRecuperacao {
    /// Nada a recuperar.
    Nenhuma,
    /// Há `passos` alterações não gravadas que podem ser aplicadas
    /// ([`RecuperacaoPendente::aplicar`](crate::RecuperacaoPendente::aplicar)) ou descartadas.
    Disponivel {
        passos: usize,
        problema: Option<ProblemaRecuperacao>,
    },
    /// O arquivo de recuperação é de outra gravação ou de outro projeto (ou o cabeçalho está
    /// ilegível): nunca é aplicado. Foi renomeado para `movido_para`.
    DeOutraGravacao {
        id_projeto: Option<Uuid>,
        id_gravacao: Option<Uuid>,
        movido_para: PathBuf,
    },
    /// O arquivo de recuperação foi escrito para outra versão do formato do projeto
    /// (`versao_formato`), e os registros dele não valem para esta (mais nova que o programa, ou
    /// antiga sem conversão de diário, ou com conversão que falhou). Foi renomeado para
    /// `movido_para`, intacto. Diário da versão anterior **com** conversão (3 para 4) não cai
    /// aqui: é convertido e oferecido como [`Disponivel`](Self::Disponivel), com o original
    /// guardado ao lado.
    DeOutraVersaoDoFormato {
        versao_formato: u32,
        movido_para: PathBuf,
    },
}

/// Defeito encontrado na leitura dos passos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemaRecuperacao {
    /// A última linha estava cortada (sem fim de linha) e foi ignorada.
    UltimaLinhaCortada,
    /// A linha `linha` (contando o cabeçalho como 1) está estragada; a leitura parou ali.
    LinhaEstragada { linha: usize },
}

/// O que se leu de um arquivo de recuperação.
#[derive(Debug)]
pub(crate) struct Lida {
    pub cabecalho: Option<Cabecalho>,
    pub registros: Vec<Registro>,
    pub problema: Option<ProblemaRecuperacao>,
}

/// Fim fixo de toda linha: `,"crc":"xxxxxxxx"}`.
const TAMANHO_FIM: usize = 18;

/// Codifica uma linha (com o `\n`).
pub(crate) fn codificar<T: Serialize>(valor: &T) -> io::Result<Vec<u8>> {
    let json = serde_json::to_vec(valor).map_err(io::Error::other)?;
    if json.len() < 2 || json.last() != Some(&b'}') {
        return Err(io::Error::other("linha de recuperação precisa ser objeto"));
    }
    let soma = crc32(&json);
    let mut linha = json;
    linha.pop();
    linha.extend_from_slice(format!(",\"crc\":\"{soma:08x}\"}}\n").as_bytes());
    Ok(linha)
}

/// Decodifica uma linha (sem o `\n`), conferindo a soma.
fn decodificar<T: DeserializeOwned>(linha: &[u8]) -> Option<T> {
    if linha.len() < TAMANHO_FIM + 2 {
        return None;
    }
    let (corpo, fim) = linha.split_at(linha.len() - TAMANHO_FIM);
    let fim = std::str::from_utf8(fim).ok()?;
    let hex = fim.strip_prefix(",\"crc\":\"")?.strip_suffix("\"}")?;
    if hex.len() != 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let soma = u32::from_str_radix(hex, 16).ok()?;
    let mut json = corpo.to_vec();
    json.push(b'}');
    if crc32(&json) != soma {
        return None;
    }
    serde_json::from_slice(&json).ok()
}

/// Lê o conteúdo de um arquivo de recuperação.
pub(crate) fn ler(bytes: &[u8]) -> Lida {
    let mut pedacos: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    // Depois do último `\n` vem o pedaço cortado (vazio se o arquivo termina certo).
    let cortado = pedacos.pop().filter(|p| !p.is_empty());
    let mut linhas = pedacos.into_iter();
    let Some(primeira) = linhas.next() else {
        return Lida {
            cabecalho: None,
            registros: Vec::new(),
            problema: cortado.map(|_| ProblemaRecuperacao::UltimaLinhaCortada),
        };
    };
    let cabecalho = decodificar::<Cabecalho>(primeira).filter(Cabecalho::valido);
    let mut registros = Vec::new();
    let mut problema = None;
    for (i, linha) in linhas.enumerate() {
        match decodificar::<LinhaPasso>(linha) {
            Some(p) if p.seq == registros.len() as u64 + 1 => registros.push(p.registro),
            _ => {
                problema = Some(ProblemaRecuperacao::LinhaEstragada { linha: i + 2 });
                break;
            }
        }
    }
    if problema.is_none() && cortado.is_some() {
        problema = Some(ProblemaRecuperacao::UltimaLinhaCortada);
    }
    Lida {
        cabecalho,
        registros,
        problema,
    }
}

/// O que se leu de um arquivo de recuperação, com a conversão do diário de versões antigas do
/// formato (ver [`conversao::CONVERSOES_DE_DIARIO`](crate::conversao::CONVERSOES_DE_DIARIO)).
#[derive(Debug)]
pub(crate) enum Leitura {
    /// Diário da versão atual do formato (ou de cabeçalho ilegível: `lida.cabecalho` é `None`).
    Atual(Lida),
    /// Diário de versão antiga, **convertido na memória** para a atual: o cabeçalho, o projeto de
    /// partida e os registros já estão na versão atual. O arquivo em disco continua como estava,
    /// na versão `de`; quem oferece a recuperação guarda uma cópia dele ao lado antes de regravar.
    Convertida { lida: Lida, de: u32 },
    /// Diário de versão antiga que a conversão não conseguiu levar para a atual (o motivo diz o
    /// que não confere). O arquivo não foi tocado.
    ConversaoFalhou { de: u32, motivo: String },
    /// Diário de outra versão do formato para a qual não há conversão (mais nova que o programa,
    /// ou antiga demais). `lida.cabecalho` pode ser `None` mesmo com o cabeçalho legível (o
    /// projeto de partida de outra versão não se lê como o desta).
    SemConversao { versao_formato: u32 },
}

/// Lê um arquivo de recuperação e, se ele é de uma versão antiga do formato para a qual há
/// conversão de diário, converte linha por linha (cabeçalho, projeto de partida e registros) e
/// lê o resultado como se tivesse sido escrito na versão atual. Linha que a leitura já
/// rejeitaria (soma errada, JSON inválido) e a última linha cortada ficam como estão, então os
/// problemas aparecem como em [`ler`].
pub(crate) fn ler_com_conversao(bytes: &[u8]) -> Leitura {
    let lida = ler(bytes);
    if lida
        .cabecalho
        .as_ref()
        .is_some_and(|c| c.versao_formato == modelo::VERSAO_FORMATO)
    {
        return Leitura::Atual(lida);
    }
    // A primeira linha como JSON qualquer: diz a versão mesmo quando o projeto de partida não
    // se lê como o da versão atual.
    let (primeira, resto) = match bytes.iter().position(|&b| b == b'\n') {
        Some(i) => (&bytes[..i], &bytes[i + 1..]),
        None => return Leitura::Atual(lida),
    };
    let Some(mut cabecalho) = decodificar::<serde_json::Value>(primeira) else {
        return Leitura::Atual(lida);
    };
    let formato_ok =
        cabecalho["formato"] == FORMATO_RECUPERACAO && cabecalho["versao"] == VERSAO_RECUPERACAO;
    let Some(de) = cabecalho["versao_formato"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|_| formato_ok)
    else {
        return Leitura::Atual(lida);
    };
    if de == modelo::VERSAO_FORMATO {
        return Leitura::Atual(lida);
    }
    let Some(cadeia) = conversao::cadeia_de_diario(de, modelo::VERSAO_FORMATO) else {
        return Leitura::SemConversao { versao_formato: de };
    };
    let falha = |motivo: String| Leitura::ConversaoFalhou { de, motivo };
    // Converte o cabeçalho: o projeto de partida (se há) e a versão.
    if let Some(base) = cabecalho.get_mut("projeto_base").filter(|b| !b.is_null()) {
        for c in &cadeia {
            if let Err(m) = (c.base)(base) {
                return falha(format!("projeto de partida: {m}"));
            }
        }
    }
    cabecalho["versao_formato"] = serde_json::Value::from(modelo::VERSAO_FORMATO);
    let mut saida = Vec::with_capacity(bytes.len() + 256);
    match codificar(&cabecalho) {
        Ok(l) => saida.extend_from_slice(&l),
        Err(e) => return falha(e.to_string()),
    }
    // Os registros: cada linha com a soma certa e `seq` esperado é convertida; a primeira que a
    // leitura rejeitaria e tudo o que vem depois seguem como estão (a leitura para ali).
    let mut resto = resto;
    let mut esperado = 1u64;
    while let Some(i) = resto.iter().position(|&b| b == b'\n') {
        let linha = &resto[..i];
        let Some(mut v) = decodificar::<serde_json::Value>(linha)
            .filter(|v| v["seq"].as_u64() == Some(esperado) && v["registro"].is_object())
        else {
            break;
        };
        for c in &cadeia {
            if let Err(m) = (c.registro)(&mut v["registro"]) {
                return falha(format!("passo {esperado}: {m}"));
            }
        }
        match codificar(&v) {
            Ok(l) => saida.extend_from_slice(&l),
            Err(e) => return falha(e.to_string()),
        }
        resto = &resto[i + 1..];
        esperado += 1;
    }
    saida.extend_from_slice(resto);
    let convertida = ler(&saida);
    if convertida.cabecalho.is_none() {
        return falha("o cabeçalho convertido não é lido como o da versão atual".into());
    }
    Leitura::Convertida {
        lida: convertida,
        de,
    }
}

/// Caminho do arquivo de recuperação de um projeto com arquivo. Sem `pasta`: ao lado do
/// projeto, `<arquivo>.recuperacao`. Com `pasta`:
/// `<pasta>/<arquivo>.<16 hex do SHA-256 do caminho absoluto canônico>.recuperacao`, para
/// projetos de mesmo nome em pastas diferentes nunca dividirem o arquivo.
pub fn caminho_da_recuperacao(projeto: &Path, pasta: Option<&Path>) -> PathBuf {
    let ao_lado = com_sufixo(projeto, SUFIXO_RECUPERACAO);
    let (Some(pasta), Some(nome)) = (pasta, projeto.file_name()) else {
        return ao_lado;
    };
    let canonico = disco::caminho_canonico(projeto);
    let hash = hash_sha256(canonico.to_string_lossy().as_bytes());
    let mut arquivo = nome.to_os_string();
    arquivo.push(format!(".{}{SUFIXO_RECUPERACAO}", &hash[..16]));
    pasta.join(arquivo)
}

/// Caminho do arquivo de recuperação de um projeto ainda sem arquivo:
/// `<pasta>/<id do projeto>.recuperacao`.
pub fn caminho_da_recuperacao_sem_arquivo(pasta: &Path, id_projeto: Uuid) -> PathBuf {
    pasta.join(format!("{}{SUFIXO_RECUPERACAO}", id_projeto.hyphenated()))
}

/// O que há numa pasta de recuperações de projetos sem arquivo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListagemSemArquivo {
    /// Recuperações que ninguém está usando: podem ser abertas
    /// ([`Documento::abrir_recuperacao_sem_arquivo`](crate::Documento::abrir_recuperacao_sem_arquivo)),
    /// em ordem de nome.
    pub disponiveis: Vec<PathBuf>,
    /// Recuperações de projetos que **outra janela tem abertos agora** (o bloqueio do sistema
    /// está seguro): não se abrem nem se descartam.
    pub em_uso: Vec<PathBuf>,
    /// Avisos da listagem (sistema de arquivos sem bloqueio: o que parece disponível pode
    /// estar em uso).
    pub avisos: Vec<Aviso>,
}

/// Caminho do arquivo de vida (bloqueio) de uma recuperação de projeto sem arquivo.
pub(crate) fn caminho_da_vida_sem_arquivo(diario: &Path) -> PathBuf {
    com_sufixo(diario, ".viva")
}

/// Se `nome` é o de um arquivo de vida de recuperação de projeto sem arquivo:
/// `<uuid>.recuperacao.viva`.
pub(crate) fn e_vida_sem_arquivo(nome: &str) -> bool {
    nome.strip_suffix(".recuperacao.viva")
        .is_some_and(|id| id.len() == 36 && Uuid::parse_str(id).is_ok())
}

/// Limpa, na pasta das recuperações de projetos sem arquivo, o que uma queda largou há mais
/// de um dia: temporários de recuperação e arquivos de vida mortos (bloqueio obtido).
pub(crate) fn limpar_pasta_sem_arquivo(
    espera: Espera<'_>,
    pasta: &Path,
    agora: std::time::SystemTime,
) {
    disco::limpar_velhos(espera, pasta, disco::e_temporario_sem_arquivo, agora);
    crate::trava::limpar_vidas_mortas(espera, pasta, e_vida_sem_arquivo, agora);
}

/// Pasta dos bytes dos recursos ainda não gravados de uma recuperação.
pub(crate) fn pasta_dos_recursos(diario: &Path) -> PathBuf {
    com_sufixo(diario, ".recursos")
}

/// Arquivos de recuperação de projetos sem arquivo numa pasta (nome `<uuid>.recuperacao`),
/// separados em disponíveis e em uso por outra janela. Pasta inexistente dá listagem vazia.
pub fn listar_recuperacoes_sem_arquivo(pasta: &Path) -> Result<ListagemSemArquivo, Erro> {
    let entradas = match fs::read_dir(pasta) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(ListagemSemArquivo::default()),
        Err(e) => return Err(Erro::io(Operacao::Ler, pasta, e)),
    };
    let mut lista = ListagemSemArquivo::default();
    let espera = Espera::nova(&RelogioSistema, Duration::from_secs(3));
    for entrada in entradas {
        let entrada = entrada.map_err(|e| Erro::io(Operacao::Ler, pasta, e))?;
        let nome = entrada.file_name();
        let Some(nome) = nome.to_str() else { continue };
        let Some(id) = nome.strip_suffix(SUFIXO_RECUPERACAO) else {
            continue;
        };
        if Uuid::parse_str(id).is_err() {
            continue;
        }
        let caminho = entrada.path();
        match consultar_vida(espera, &caminho_da_vida_sem_arquivo(&caminho))? {
            Some(Vida::Viva) => lista.em_uso.push(caminho),
            Some(Vida::Desconhecida) => {
                lista.avisos.push(Aviso::BloqueioNaoSuportado {
                    caminho: caminho_da_vida_sem_arquivo(&caminho),
                });
                lista.disponiveis.push(caminho);
            }
            // Livre (dono morto) ou sem arquivo de vida: ninguém segura.
            Some(Vida::Morta) | None => lista.disponiveis.push(caminho),
        }
    }
    lista.disponiveis.sort();
    lista.em_uso.sort();
    Ok(lista)
}

/// Renomeia o arquivo para um nome livre `<arquivo>.<rotulo>-<data>` (com `-2`, `-3`... se
/// já existir). Devolve o caminho novo.
pub(crate) fn mover_de_lado(
    espera: Espera<'_>,
    caminho: &Path,
    rotulo: &str,
    agora: DataHora,
) -> Result<PathBuf, Erro> {
    let base = format!(".{rotulo}-{}", agora.para_nome_de_arquivo());
    for n in 1..1000 {
        let sufixo = if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let destino = com_sufixo(caminho, &sufixo);
        if destino.exists() {
            continue;
        }
        disco::renomear(espera, caminho, &destino)
            .map_err(|e| Erro::io(Operacao::Renomear, caminho, e))?;
        // Os recursos acompanham o arquivo (melhor esforço: o arquivo já está guardado).
        let recursos = pasta_dos_recursos(caminho);
        if recursos.is_dir() {
            let _ = disco::renomear(espera, &recursos, &pasta_dos_recursos(&destino));
        }
        return Ok(destino);
    }
    Err(Erro::io(
        Operacao::Renomear,
        caminho,
        io::Error::from(io::ErrorKind::AlreadyExists),
    ))
}

/// Copia o arquivo para um nome livre `<arquivo>.<rotulo>-<data>` (com `-2`, `-3`... se já
/// existir), sem tocar no original, e sincroniza a cópia com o disco. Os recursos ficam onde
/// estão (a cópia só guarda o diário). Devolve o caminho da cópia.
pub(crate) fn copiar_de_lado(caminho: &Path, rotulo: &str, agora: DataHora) -> io::Result<PathBuf> {
    let base = format!(".{rotulo}-{}", agora.para_nome_de_arquivo());
    for n in 1..1000 {
        let sufixo = if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let destino = com_sufixo(caminho, &sufixo);
        let mut saida = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destino)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let copiado = File::open(caminho)
            .and_then(|mut origem| io::copy(&mut origem, &mut saida))
            .and_then(|_| saida.sync_all());
        if let Err(e) = copiado {
            drop(saida);
            let _ = fs::remove_file(&destino);
            return Err(e);
        }
        return Ok(destino);
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// De quem é o arquivo de recuperação que está em disco.
#[derive(Debug)]
pub(crate) enum DonoDoDiario {
    /// Não existe.
    Ausente,
    /// Existe e o cabeçalho (a primeira linha) é legível.
    Cabecalho(Box<Cabecalho>),
    /// Existe, mas a primeira linha não é um cabeçalho válido.
    Ilegivel,
}

/// Lê só a primeira linha do arquivo de recuperação (até `limite` bytes) para saber de quem
/// é, sem carregar os passos.
pub(crate) fn ler_dono(caminho: &Path, limite: u64) -> io::Result<DonoDoDiario> {
    let arquivo = match File::open(caminho) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(DonoDoDiario::Ausente),
        Err(e) => return Err(e),
    };
    let mut linha = Vec::new();
    BufReader::new(arquivo.take(limite)).read_until(b'\n', &mut linha)?;
    if linha.last() != Some(&b'\n') {
        return Ok(DonoDoDiario::Ilegivel);
    }
    linha.pop();
    Ok(
        match decodificar::<Cabecalho>(&linha).filter(Cabecalho::valido) {
            Some(c) => DonoDoDiario::Cabecalho(Box::new(c)),
            None => DonoDoDiario::Ilegivel,
        },
    )
}

/// Guarda os bytes de um recurso na pasta de recursos da recuperação `diario` (temporário
/// sincronizado + `rename`; o nome é o hash, então se já existe não há o que fazer).
pub(crate) fn guardar_recurso(
    espera: Espera<'_>,
    diario: &Path,
    nome: &str,
    bytes: &[u8],
) -> io::Result<()> {
    let pasta = pasta_dos_recursos(diario);
    let destino = pasta.join(nome);
    if destino.exists() {
        return Ok(());
    }
    fs::create_dir_all(&pasta)?;
    let temporario = pasta.join(format!(".{nome}.{}.tmp", Uuid::new_v4().simple()));
    let escrever = || -> io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporario)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        disco::renomear(espera, &temporario, &destino)
    };
    escrever().inspect_err(|_| disco::remover_sem_erro(espera, &temporario))?;
    disco::sincronizar_pasta(&destino);
    Ok(())
}

/// Lê um recurso guardado na pasta de recursos da recuperação `diario`; `None` se não existe,
/// não é arquivo comum ou passa de `limite` bytes. O nome vem de linha da tabela já
/// conferida pelo chamador.
pub(crate) fn ler_recurso_guardado(diario: &Path, nome: &str, limite: u64) -> Option<Vec<u8>> {
    let caminho = pasta_dos_recursos(diario).join(nome);
    let meta = fs::symlink_metadata(&caminho).ok()?;
    if !meta.is_file() || meta.len() > limite {
        return None;
    }
    fs::read(caminho).ok()
}

/// Apaga o arquivo de recuperação e a pasta de recursos dele.
pub(crate) fn remover_diario(espera: Espera<'_>, caminho: &Path) -> io::Result<()> {
    disco::remover(espera, caminho)?;
    let recursos = pasta_dos_recursos(caminho);
    match fs::remove_dir_all(&recursos) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// O arquivo de recuperação aberto para escrita.
#[derive(Debug)]
pub(crate) struct Diario {
    caminho: PathBuf,
    arquivo: File,
    /// Passos já escritos.
    seq: u64,
    relogio: Arc<dyn Relogio>,
    intervalo: Duration,
    /// Instante monotônico ([`Relogio::instante`]) da última sincronização.
    ultima_sincronizacao: Duration,
    pendente: bool,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) sincronizacoes: u64,
}

/// Por que a troca do arquivo de recuperação foi recusada na última conferência.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motivo {
    /// A trava não é mais desta sessão.
    TravaPerdida,
    /// O arquivo que está no lugar é de outra sessão.
    DiarioAlheio,
}

/// A decisão tomada **imediatamente antes** de trocar o arquivo: `Ok(rotulo)` autoriza (com
/// `Some(rotulo)` o arquivo que está no lugar é guardado de lado antes), `Err` recusa.
pub(crate) type Decisao = Result<Option<&'static str>, Motivo>;

/// O que o [`Diario`] precisa do ambiente: relógio, intervalo entre sincronizações e
/// orçamento de novas tentativas.
#[derive(Clone, Debug)]
pub(crate) struct Ajustes {
    pub relogio: Arc<dyn Relogio>,
    pub intervalo: Duration,
    pub orcamento: Duration,
}

/// O que [`Diario::criar_conferindo`] fez.
pub(crate) enum Criacao {
    Feita(Diario),
    /// A conferência de posse recusou a troca: nada foi mexido e o temporário foi apagado.
    Recusada(Motivo),
}

impl Diario {
    /// Como [`criar_conferindo`](Self::criar_conferindo) com uma decisão fixa: com `guardar`
    /// (rótulo e data), o arquivo que já existe é guardado de lado.
    #[cfg(test)]
    pub(crate) fn criar(
        caminho: &Path,
        cabecalho: &Cabecalho,
        passos: &[Registro],
        relogio: Arc<dyn Relogio>,
        intervalo: Duration,
        guardar: Option<&'static str>,
    ) -> Result<Diario, Erro> {
        let ajustes = Ajustes {
            relogio,
            intervalo,
            orcamento: Duration::from_secs(3),
        };
        match Self::criar_conferindo(
            caminho,
            cabecalho,
            passos,
            ajustes,
            DataHora::de_segundos(0),
            &|| Ok(Ok(guardar)),
        )? {
            Criacao::Feita(d) => Ok(d),
            Criacao::Recusada(m) => unreachable!("{m:?}"),
        }
    }

    /// Cria (ou substitui) o arquivo com o cabeçalho e os passos dados, de forma atômica
    /// (temporário sincronizado + `rename`), e o deixa aberto para acrescentar.
    ///
    /// Escrever o temporário leva tempo (e a sessão pode perder a trava nesse intervalo):
    /// por isso `decidir` só é chamada **depois** de o temporário estar inteiro e
    /// imediatamente antes de mexer no que está no lugar. Recusando, nada é tocado e o
    /// temporário some ([`Criacao::Recusada`]).
    ///
    /// Autorizada com um rótulo, o arquivo que existe é guardado de lado (`agora` no nome,
    /// [`mover_de_lado`]) **depois** de o novo estar inteiro em temporário e **antes** do
    /// `rename`; se o `rename` falhar, o original volta ao lugar. Assim nenhuma falha deixa
    /// o projeto sem o original nem sem o novo.
    pub(crate) fn criar_conferindo(
        caminho: &Path,
        cabecalho: &Cabecalho,
        passos: &[Registro],
        ajustes: Ajustes,
        agora: DataHora,
        decidir: &dyn Fn() -> Result<Decisao, Erro>,
    ) -> Result<Criacao, Erro> {
        let Ajustes {
            relogio,
            intervalo,
            orcamento,
        } = ajustes;
        let espera = Espera::nova(relogio.as_ref(), orcamento);
        let temporario = com_sufixo(caminho, &format!(".{}.tmp", Uuid::new_v4().simple()));
        let escrever = || -> io::Result<()> {
            let mut conteudo = codificar(cabecalho)?;
            for (i, registro) in passos.iter().enumerate() {
                conteudo.extend(codificar(&LinhaPasso {
                    seq: i as u64 + 1,
                    registro: registro.clone(),
                })?);
            }
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporario)?;
            f.write_all(&conteudo)?;
            f.sync_all()
        };
        if let Err(e) = escrever() {
            disco::remover_sem_erro(espera, &temporario);
            return Err(Erro::io(Operacao::Criar, caminho, e));
        }
        // A posse, conferida de novo agora: a escrita acima levou tempo.
        let rotulo = match decidir() {
            Ok(Ok(rotulo)) => rotulo,
            Ok(Err(motivo)) => {
                disco::remover_sem_erro(espera, &temporario);
                return Ok(Criacao::Recusada(motivo));
            }
            Err(e) => {
                disco::remover_sem_erro(espera, &temporario);
                return Err(e);
            }
        };
        let mut guardado = None;
        if let Some(rotulo) = rotulo
            && caminho.exists()
        {
            match mover_de_lado(espera, caminho, rotulo, agora) {
                Ok(destino) => guardado = Some(destino),
                Err(e) => {
                    disco::remover_sem_erro(espera, &temporario);
                    return Err(e);
                }
            }
        }
        if let Err(e) = disco::renomear(espera, &temporario, caminho) {
            // Desfaz: o original volta ao lugar e o temporário some.
            if let Some(g) = &guardado {
                let _ = disco::renomear(espera, g, caminho);
                let recursos = pasta_dos_recursos(g);
                if recursos.is_dir() {
                    let _ = disco::renomear(espera, &recursos, &pasta_dos_recursos(caminho));
                }
            }
            disco::remover_sem_erro(espera, &temporario);
            return Err(Erro::io(Operacao::Criar, caminho, e));
        }
        disco::sincronizar_pasta(caminho);
        // Aberto com acesso de escrita (e a posição levada ao fim), não só com `append`:
        // no Windows `FlushFileBuffers` (o `sync_data`) exige o direito de escrita no
        // handle. Só esta sessão escreve neste arquivo.
        let abrir = || -> io::Result<File> {
            let mut f = OpenOptions::new().write(true).open(caminho)?;
            f.seek(SeekFrom::End(0))?;
            Ok(f)
        };
        let arquivo = abrir().map_err(|e| Erro::io(Operacao::Criar, caminho, e))?;
        let agora = relogio.instante();
        let diario = Diario {
            caminho: caminho.to_owned(),
            arquivo,
            seq: passos.len() as u64,
            relogio,
            intervalo,
            ultima_sincronizacao: agora,
            pendente: false,
            sincronizacoes: 0,
        };
        Ok(Criacao::Feita(diario))
    }

    /// Acrescenta um passo e sincroniza se o intervalo venceu.
    pub(crate) fn registrar(&mut self, registro: &Registro) -> Result<(), Erro> {
        let linha = codificar(&LinhaPasso {
            seq: self.seq + 1,
            registro: registro.clone(),
        })
        .map_err(|e| Erro::io(Operacao::Gravar, &self.caminho, e))?;
        self.arquivo
            .write_all(&linha)
            .map_err(|e| Erro::io(Operacao::Gravar, &self.caminho, e))?;
        self.seq += 1;
        self.pendente = true;
        self.sincronizar_se_vencido()
    }

    /// Sincroniza se há escrita pendente e o intervalo já passou desde a última vez.
    pub(crate) fn sincronizar_se_vencido(&mut self) -> Result<(), Erro> {
        let agora = self.relogio.instante();
        // Instante que andou para trás (só relógio falso) conta como vencido.
        let passou = agora
            .checked_sub(self.ultima_sincronizacao)
            .is_none_or(|d| d >= self.intervalo);
        if self.pendente && passou {
            self.sincronizar()?;
        }
        Ok(())
    }

    /// Sincroniza agora, se há escrita pendente.
    pub(crate) fn sincronizar(&mut self) -> Result<(), Erro> {
        if !self.pendente {
            return Ok(());
        }
        self.arquivo
            .sync_data()
            .map_err(|e| Erro::io(Operacao::Sincronizar, &self.caminho, e))?;
        self.pendente = false;
        self.ultima_sincronizacao = self.relogio.instante();
        self.sincronizacoes += 1;
        Ok(())
    }
}

impl Drop for Diario {
    fn drop(&mut self) {
        let _ = self.sincronizar();
    }
}

#[cfg(test)]
mod testes {
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[derive(Debug)]
    struct Falso(Mutex<SystemTime>);

    impl Relogio for Falso {
        fn agora(&self) -> SystemTime {
            *self.0.lock().unwrap()
        }
    }

    fn registro(n: usize) -> Registro {
        Registro::vazio(format!("passo {n}"))
    }

    fn cabecalho() -> Cabecalho {
        Cabecalho::novo(
            Uuid::from_u128(1),
            Some(Uuid::from_u128(2)),
            Uuid::from_u128(3),
            DataHora::de_segundos(0),
            None,
        )
    }

    fn ajustes(relogio: &Arc<Falso>) -> Ajustes {
        Ajustes {
            relogio: relogio.clone(),
            intervalo: Duration::from_secs(2),
            orcamento: Duration::from_secs(3),
        }
    }

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!("arquivo-diario-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn linha_codificada_e_json_e_volta() {
        let linha = codificar(&LinhaPasso {
            seq: 3,
            registro: registro(3),
        })
        .unwrap();
        assert_eq!(linha.last(), Some(&b'\n'));
        let sem_fim = &linha[..linha.len() - 1];
        let v: serde_json::Value = serde_json::from_slice(sem_fim).unwrap();
        assert_eq!(v["seq"], 3);
        assert_eq!(v["crc"].as_str().unwrap().len(), 8);
        let p: LinhaPasso = decodificar(sem_fim).unwrap();
        assert_eq!(p.seq, 3);
        assert_eq!(p.registro, registro(3));
        // Qualquer byte trocado é percebido.
        for i in 0..sem_fim.len() {
            let mut v = sem_fim.to_vec();
            v[i] ^= 0x01;
            assert!(decodificar::<LinhaPasso>(&v).is_none(), "byte {i}");
        }
    }

    #[test]
    fn leitura_para_na_linha_estragada_e_ignora_a_cortada() {
        let mut bytes = codificar(&cabecalho()).unwrap();
        for i in 1..=3 {
            bytes.extend(
                codificar(&LinhaPasso {
                    seq: i,
                    registro: registro(i as usize),
                })
                .unwrap(),
            );
        }
        let lida = ler(&bytes);
        assert_eq!(lida.cabecalho, Some(cabecalho()));
        assert_eq!(lida.registros.len(), 3);
        assert_eq!(lida.problema, None);

        let lida = ler(&bytes[..bytes.len() - 5]);
        assert_eq!(lida.registros.len(), 2);
        assert_eq!(lida.problema, Some(ProblemaRecuperacao::UltimaLinhaCortada));

        // Sequência fora de ordem conta como estragada.
        let mut fora = codificar(&cabecalho()).unwrap();
        fora.extend(
            codificar(&LinhaPasso {
                seq: 2,
                registro: registro(2),
            })
            .unwrap(),
        );
        let lida = ler(&fora);
        assert_eq!(lida.registros.len(), 0);
        assert_eq!(
            lida.problema,
            Some(ProblemaRecuperacao::LinhaEstragada { linha: 2 })
        );

        // Vazio e cabeçalho cortado.
        assert!(ler(b"").cabecalho.is_none());
        let cab = codificar(&cabecalho()).unwrap();
        let lida = ler(&cab[..10]);
        assert!(lida.cabecalho.is_none());
        assert_eq!(lida.problema, Some(ProblemaRecuperacao::UltimaLinhaCortada));
    }

    #[test]
    fn sincroniza_no_maximo_uma_vez_por_intervalo() {
        let relogio = Arc::new(Falso(Mutex::new(UNIX_EPOCH + Duration::from_secs(1000))));
        let dir = pasta();
        let caminho = dir.join("x.recuperacao");
        let mut d = Diario::criar(
            &caminho,
            &cabecalho(),
            &[],
            relogio.clone(),
            Duration::from_secs(2),
            None,
        )
        .unwrap();
        let avancar = |ms| *relogio.0.lock().unwrap() += Duration::from_millis(ms);

        d.registrar(&registro(1)).unwrap();
        assert_eq!(
            d.sincronizacoes, 0,
            "acabou de criar (o criar já sincronizou)"
        );
        avancar(1000);
        d.registrar(&registro(2)).unwrap();
        assert_eq!(d.sincronizacoes, 0);
        avancar(1000);
        d.registrar(&registro(3)).unwrap();
        assert_eq!(d.sincronizacoes, 1, "2 s depois");
        avancar(500);
        d.registrar(&registro(4)).unwrap();
        d.sincronizar_se_vencido().unwrap();
        assert_eq!(d.sincronizacoes, 1);
        avancar(1500);
        d.sincronizar_se_vencido().unwrap();
        assert_eq!(
            d.sincronizacoes, 2,
            "o chamador sincroniza o que ficou pendente"
        );
        d.sincronizar_se_vencido().unwrap();
        assert_eq!(d.sincronizacoes, 2, "nada pendente");
        // Relógio para trás: sincroniza (não fica preso esperando).
        *relogio.0.lock().unwrap() = UNIX_EPOCH;
        d.registrar(&registro(5)).unwrap();
        assert_eq!(d.sincronizacoes, 3);
        drop(d);

        let lida = ler(&fs::read(&caminho).unwrap());
        assert_eq!(lida.registros.len(), 5);
        let _ = fs::remove_dir_all(dir);
    }

    /// Relógio cuja hora de parede e cujo instante monotônico andam separados.
    #[derive(Debug)]
    struct Separado {
        parede: Mutex<SystemTime>,
        monotonico: Mutex<Duration>,
    }

    impl Relogio for Separado {
        fn agora(&self) -> SystemTime {
            *self.parede.lock().unwrap()
        }
        fn instante(&self) -> Duration {
            *self.monotonico.lock().unwrap()
        }
    }

    #[test]
    fn intervalo_de_sincronizacao_segue_o_relogio_monotonico_e_nao_o_de_parede() {
        let relogio = Arc::new(Separado {
            parede: Mutex::new(UNIX_EPOCH + Duration::from_secs(1000)),
            monotonico: Mutex::new(Duration::from_secs(50)),
        });
        let dir = pasta();
        let caminho = dir.join("x.recuperacao");
        let mut d = Diario::criar(
            &caminho,
            &cabecalho(),
            &[],
            relogio.clone(),
            Duration::from_secs(2),
            None,
        )
        .unwrap();
        // A hora de parede salta uma hora (alguém acertou o relógio): nada a sincronizar
        // ainda, porque o tempo real não passou.
        *relogio.parede.lock().unwrap() += Duration::from_secs(3600);
        d.registrar(&registro(1)).unwrap();
        assert_eq!(d.sincronizacoes, 0);
        // A hora de parede volta uma hora, mas o tempo real passou: sincroniza.
        *relogio.parede.lock().unwrap() -= Duration::from_secs(7200);
        *relogio.monotonico.lock().unwrap() += Duration::from_secs(3);
        d.registrar(&registro(2)).unwrap();
        assert_eq!(d.sincronizacoes, 1);
        drop(d);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn instante_do_sistema_nunca_anda_para_tras() {
        let r = crate::RelogioSistema;
        let a = r.instante();
        let b = r.instante();
        assert!(b >= a);
    }

    #[test]
    fn troca_recusada_na_conferencia_depois_do_temporario_nao_mexe_em_nada() {
        let relogio = Arc::new(Falso(Mutex::new(UNIX_EPOCH + Duration::from_secs(1000))));
        let dir = pasta();
        let caminho = dir.join("x.recuperacao");
        fs::write(&caminho, "do outro").unwrap();
        // A conferência de posse roda depois de o temporário estar escrito: a sessão que
        // assumiu nesse intervalo é dona do arquivo e nada é trocado nem guardado de lado.
        for motivo in [Motivo::TravaPerdida, Motivo::DiarioAlheio] {
            let r = Diario::criar_conferindo(
                &caminho,
                &cabecalho(),
                &[registro(1)],
                ajustes(&relogio),
                DataHora::de_segundos(0),
                &|| Ok(Err(motivo)),
            )
            .unwrap();
            assert!(matches!(r, Criacao::Recusada(m) if m == motivo));
            assert_eq!(fs::read_to_string(&caminho).unwrap(), "do outro");
            let nomes: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
            assert_eq!(
                nomes.len(),
                1,
                "sem temporário nem arquivo guardado de lado"
            );
        }
        // Erro ao conferir: propaga e também não deixa nada.
        let erro = Diario::criar_conferindo(
            &caminho,
            &cabecalho(),
            &[],
            ajustes(&relogio),
            DataHora::de_segundos(0),
            &|| Err(Erro::TravaMudou),
        );
        assert!(matches!(erro, Err(Erro::TravaMudou)));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn mover_de_lado_nao_sobrescreve() {
        let dir = pasta();
        let c = dir.join("a.recuperacao");
        let agora = DataHora::de_segundos(1_796_391_910);
        fs::write(&c, "1").unwrap();
        let relogio = Falso(Mutex::new(UNIX_EPOCH));
        let espera = Espera::nova(&relogio, Duration::from_secs(3));
        let d1 = mover_de_lado(espera, &c, "antiga", agora).unwrap();
        fs::write(&c, "2").unwrap();
        let d2 = mover_de_lado(espera, &c, "antiga", agora).unwrap();
        assert_ne!(d1, d2);
        assert_eq!(fs::read_to_string(&d1).unwrap(), "1");
        assert_eq!(fs::read_to_string(&d2).unwrap(), "2");
        assert!(
            d1.to_string_lossy()
                .ends_with("a.recuperacao.antiga-20261204T134510Z")
        );
        let _ = fs::remove_dir_all(dir);
    }
}
