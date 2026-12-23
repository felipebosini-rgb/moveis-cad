//! O pacote do programa: um ZIP com `manifesto.json` na raiz e os arquivos do programa.
//!
//! Tudo é validado antes de qualquer arquivo ser usado: caminhos (relativos, sem `..`, sem
//! unidade, sem UNC, sem fluxo alternativo NTFS, sem nomes reservados do Windows, sem duplicados
//! sem diferenciar maiúsculas), limites contra ZIP hostil e, na extração, tamanho e SHA-256 de
//! cada arquivo. Uma conferência que não bate é erro, e nada é usado.
//!
//! A leitura e a extração funcionam em partes (streaming com buffer fixo), para suportar pacotes
//! grandes (como o acervo de materiais) sem carregar o conteúdo inteiro na memória.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::erro::{Codigo, Erro, Resultado};

/// Versão do formato do manifesto. Só a 1 existe.
pub const FORMATO: u32 = 1;
/// Nome do produto, conferido no manifesto.
pub const PRODUTO: &str = "Axiordos Arq";
/// Nome do manifesto na raiz do ZIP.
pub const NOME_MANIFESTO: &str = "manifesto.json";
/// O programa em si (o que o atalho e a associação abrem).
pub const NOME_PROGRAMA: &str = "axiordos-arq.exe";
/// A cópia do próprio instalador, que vai para a pasta de instalação como `manutencao.exe`.
pub const NOME_INSTALADOR: &str = "manutencao.exe";
/// O único componente obrigatório.
pub const COMPONENTE_OBRIGATORIO: &str = "programa";
/// Componente opcional do motor de render final (Cycles).
pub const COMPONENTE_CYCLES: &str = "cycles";
/// Componente opcional do acervo de materiais, céus e objetos.
pub const COMPONENTE_ACERVO: &str = "acervo";
/// Componente opcional dos objetos 3D da biblioteca (`acervo-objetos/`), marcado por padrão.
pub const COMPONENTE_OBJETOS: &str = "acervo-objetos";
/// Componente opcional dos modelos extras com crédito obrigatório (`acervo-extra/`, CC BY 4.0),
/// desmarcado por padrão.
pub const COMPONENTE_EXTRA: &str = "acervo-extra";
/// O registro de instalação, na pasta de instalação (ver `instalacao`).
pub const NOME_INSTALACAO: &str = "instalacao.json";
/// Prefixo reservado para os arquivos temporários e o diário do instalador.
pub const PREFIXO_RESERVADO: &str = ".instalador";

/// Tamanho do bloco usado na leitura, gravação e conferência em partes (256 KiB).
pub const TAMANHO_BUFFER: usize = 256 * 1024;

/// Extensão dos projetos do usuário. Um `.axarq` nunca é do programa: o pacote o recusa e o motor
/// nunca move, apaga nem sobrescreve um.
pub const EXTENSAO_PROJETO: &str = ".axarq";

/// Se o nome (ou o caminho) é de um projeto do usuário: termina em `.axarq`, sem diferenciar
/// maiúsculas.
pub fn e_projeto(nome: &str) -> bool {
    nome.to_ascii_lowercase().ends_with(EXTENSAO_PROJETO)
}

/// Tamanho máximo do manifesto (JSON).
pub const MAX_MANIFESTO: u64 = 1 << 20;
/// Quantidade máxima de arquivos no pacote.
pub const MAX_ARQUIVOS: usize = 2_000;
/// Tamanho máximo descompactado, somado de todos os arquivos (4 GiB).
pub const MAX_TOTAL: u64 = 4 << 30;
/// Razão máxima entre o descompactado e o compactado, para arquivos grandes.
pub const MAX_RAZAO: u64 = 1000;
/// Só arquivos a partir deste tamanho são conferidos pela razão.
pub const TAMANHO_MINIMO_PARA_RAZAO: u64 = 1 << 20;

/// O manifesto `manifesto.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifesto {
    pub formato: u32,
    pub produto: String,
    pub versao: String,
    pub componentes: Vec<Componente>,
}

/// Um componente do pacote (`programa` é o obrigatório; `acervo` e `cycles` são opcionais).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Componente {
    pub id: String,
    pub obrigatorio: bool,
    pub arquivos: Vec<ArquivoDoPacote>,
}

/// Um arquivo do pacote: caminho relativo com `/`, tamanho e SHA-256 em hexadecimal minúsculo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArquivoDoPacote {
    pub caminho: String,
    pub tamanho: u64,
    pub sha256: String,
}

/// Converte um resumo SHA-256 de 32 bytes para hexadecimal minúsculo.
pub(crate) fn resumo_para_hex(resumo: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let mut texto = String::with_capacity(resumo.len() * 2);
    for b in resumo {
        texto.push(char::from(DIGITOS[usize::from(b >> 4)]));
        texto.push(char::from(DIGITOS[usize::from(b & 0x0f)]));
    }
    texto
}

/// O SHA-256 de um conteúdo, em hexadecimal minúsculo.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let resumo = Sha256::digest(bytes);
    resumo_para_hex(&resumo)
}

/// Calcula tamanho e SHA-256 lendo em partes (buffer fixo de [`TAMANHO_BUFFER`]).
pub fn sha256_de_leitor(mut leitor: impl Read) -> io::Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; TAMANHO_BUFFER];
    let mut total = 0u64;
    loop {
        let lidos = leitor.read(&mut buffer)?;
        if lidos == 0 {
            break;
        }
        hasher.update(&buffer[..lidos]);
        total = total.saturating_add(lidos as u64);
    }
    Ok((total, resumo_para_hex(&hasher.finalize())))
}

/// Calcula tamanho e SHA-256 de um arquivo no disco, em partes (sem carregar tudo na memória).
pub fn sha256_de_arquivo(caminho: &Path) -> Resultado<(u64, String)> {
    let arquivo = File::open(caminho).map_err(|e| Erro::arquivo(caminho, &e))?;
    sha256_de_leitor(arquivo).map_err(|e| Erro::arquivo(caminho, &e))
}

/// Se o nome (a parte antes do primeiro ponto) é reservado pelo Windows: `CON`, `PRN`, `AUX`,
/// `NUL`, `CONIN$`, `CONOUT$` e `CLOCK$` e `COM0`-`COM9`/`LPT0`-`LPT9` (com os superescritos ¹²³
/// também).
pub fn nome_reservado_windows(segmento: &str) -> bool {
    let base = segmento
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) {
        return true;
    }
    let letras: Vec<char> = base.chars().collect();
    letras.len() == 4
        && (letras[..3] == ['C', 'O', 'M'] || letras[..3] == ['L', 'P', 'T'])
        && "0123456789¹²³".contains(letras[3])
}

/// Confere um caminho relativo do pacote (ou do registro de instalação). Devolve o motivo da
/// recusa, em português, se não for aceitável.
pub fn validar_caminho_relativo(texto: &str) -> std::result::Result<(), String> {
    if texto.is_empty() {
        return Err("caminho vazio".into());
    }
    if texto.len() > 240 {
        return Err("caminho longo demais".into());
    }
    if texto
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err("caracteres não permitidos (\\, :, <, >, \", |, ?, *)".into());
    }
    if texto.starts_with('/') {
        return Err("caminho absoluto".into());
    }
    for segmento in texto.split('/') {
        if segmento.is_empty() {
            return Err("segmento vazio".into());
        }
        if segmento == "." || segmento == ".." {
            return Err("\".\" ou \"..\" no caminho".into());
        }
        if segmento.ends_with('.') || segmento.ends_with(' ') {
            return Err("nome termina com ponto ou espaço".into());
        }
        if segmento.len() > 200 {
            return Err("nome longo demais".into());
        }
        let minusculo = segmento.to_lowercase();
        if minusculo.starts_with(PREFIXO_RESERVADO) || minusculo == NOME_INSTALACAO {
            return Err("nome reservado do instalador".into());
        }
        if nome_reservado_windows(segmento) {
            return Err("nome reservado pelo Windows".into());
        }
        // Nome curto (8.3) como `PROJET~1.AXA`: pode apontar para um arquivo que já existe na pasta.
        if segmento
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'~' && w[1].is_ascii_digit())
        {
            return Err("nome curto (8.3) não é aceito".into());
        }
        if e_projeto(segmento) {
            return Err("projeto .axarq não pode ir no pacote".into());
        }
    }
    Ok(())
}

/// A pasta de um caminho relativo com `/`, no formato do sistema (cada segmento vira um
/// componente, então funciona em qualquer separador).
pub fn caminho_no_disco(pasta: &Path, relativo: &str) -> std::path::PathBuf {
    relativo
        .split('/')
        .fold(pasta.to_path_buf(), |acc, s| acc.join(s))
}

fn invalido(mensagem: impl Into<String>) -> Erro {
    Erro::new(Codigo::PacoteInvalido, mensagem)
}

fn hostil(mensagem: impl Into<String>) -> Erro {
    Erro::new(
        Codigo::PacoteInvalido,
        format!("Pacote recusado: {}", mensagem.into()),
    )
}

fn caminho_invalido(caminho: &str, motivo: &str) -> Erro {
    Erro::new(
        Codigo::CaminhoNaoPermitido,
        format!("Caminho do pacote recusado ({motivo})"),
    )
    .em(caminho)
}

fn id_valido(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn versao_valida(versao: &str) -> bool {
    !versao.is_empty()
        && versao.len() <= 32
        && versao
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

fn hex_minusculo_64(texto: &str) -> bool {
    texto.len() == 64
        && texto
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Confere um manifesto por inteiro: formato, produto, versão, componentes, caminhos, hashes,
/// limites e conflitos entre caminhos (inclusive um arquivo e uma pasta com o mesmo nome).
pub fn validar_manifesto(m: &Manifesto) -> Resultado<()> {
    if m.formato != FORMATO {
        return Err(invalido(format!("formato {} desconhecido", m.formato)));
    }
    if m.produto != PRODUTO {
        return Err(invalido("o pacote é de outro produto"));
    }
    if !versao_valida(&m.versao) {
        return Err(invalido("versão do pacote inválida"));
    }
    if m.componentes.is_empty() {
        return Err(invalido("o pacote não tem componentes"));
    }
    let mut ids = HashSet::new();
    let mut programa_ok = false;
    let mut arquivos: HashMap<String, String> = HashMap::new();
    let mut pastas: HashSet<String> = HashSet::new();
    let mut total: u64 = 0;
    let mut quantidade = 0usize;
    for c in &m.componentes {
        if !id_valido(&c.id) || !ids.insert(c.id.clone()) {
            return Err(invalido(format!(
                "componente \"{}\" inválido ou repetido",
                c.id
            )));
        }
        if c.id == COMPONENTE_OBRIGATORIO {
            if !c.obrigatorio {
                return Err(invalido("o componente programa tem de ser obrigatório"));
            }
            programa_ok = c.arquivos.iter().any(|a| a.caminho == NOME_PROGRAMA);
        } else if c.obrigatorio {
            return Err(invalido("só o componente programa pode ser obrigatório"));
        }
        for a in &c.arquivos {
            validar_caminho_relativo(&a.caminho)
                .map_err(|motivo| caminho_invalido(&a.caminho, &motivo))?;
            let minusculo = a.caminho.to_lowercase();
            if !a.caminho.contains('/')
                && (minusculo == NOME_MANIFESTO || minusculo == NOME_INSTALADOR)
            {
                return Err(invalido(format!(
                    "\"{}\" é nome reservado da raiz",
                    a.caminho
                )));
            }
            if !hex_minusculo_64(&a.sha256) {
                return Err(invalido(format!("SHA-256 inválido em {}", a.caminho)));
            }
            if a.tamanho > MAX_TOTAL {
                return Err(hostil(format!("arquivo grande demais: {}", a.caminho)));
            }
            total = total
                .checked_add(a.tamanho)
                .filter(|t| *t <= MAX_TOTAL)
                .ok_or_else(|| hostil("tamanho total grande demais"))?;
            quantidade += 1;
            if quantidade > MAX_ARQUIVOS {
                return Err(hostil("arquivos demais"));
            }
            if arquivos.contains_key(&minusculo) || pastas.contains(&minusculo) {
                return Err(invalido(format!(
                    "caminho repetido (sem diferenciar maiúsculas): {}",
                    a.caminho
                )));
            }
            // Um arquivo não pode ser pasta de outro, e nenhum prefixo pode ser arquivo.
            let partes: Vec<&str> = minusculo.split('/').collect();
            for i in 1..partes.len() {
                let prefixo = partes[..i].join("/");
                if arquivos.contains_key(&prefixo) {
                    return Err(invalido(format!("conflito de nome em {}", a.caminho)));
                }
                pastas.insert(prefixo);
            }
            arquivos.insert(minusculo, a.caminho.clone());
        }
    }
    if !programa_ok {
        return Err(invalido(format!(
            "o componente {COMPONENTE_OBRIGATORIO} precisa existir e incluir {NOME_PROGRAMA}"
        )));
    }
    Ok(())
}

/// Origem de leitura do ZIP: arquivo no disco (em partes), fatia estática embutida no executável
/// (sem cópia para o heap) ou buffer em memória (usado nos testes).
enum LeitorPacote {
    Arquivo(BufReader<File>),
    Estatico(Cursor<&'static [u8]>),
    Memoria(Cursor<Vec<u8>>),
}

impl Read for LeitorPacote {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            LeitorPacote::Arquivo(r) => r.read(buf),
            LeitorPacote::Estatico(c) => c.read(buf),
            LeitorPacote::Memoria(c) => c.read(buf),
        }
    }
}

impl Seek for LeitorPacote {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            LeitorPacote::Arquivo(r) => r.seek(pos),
            LeitorPacote::Estatico(c) => c.seek(pos),
            LeitorPacote::Memoria(c) => c.seek(pos),
        }
    }
}

/// Um pacote aberto. Os arquivos são lidos sob demanda em partes (streaming), sempre conferidos
/// contra o manifesto (tamanho e SHA-256).
pub struct Pacote {
    pub manifesto: Manifesto,
    zip: ZipArchive<LeitorPacote>,
}

impl std::fmt::Debug for Pacote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pacote")
            .field("versao", &self.manifesto.versao)
            .finish_non_exhaustive()
    }
}

impl Pacote {
    /// Abre e valida um pacote a partir dos bytes do ZIP em memória.
    pub fn abrir(bytes: Vec<u8>) -> Resultado<Pacote> {
        Pacote::abrir_leitor(LeitorPacote::Memoria(Cursor::new(bytes)))
    }

    /// Abre e valida um pacote a partir de bytes estáticos embutidos no executável, sem copiar
    /// o pacote inteiro para a memória dinâmica.
    pub fn abrir_estatico(bytes: &'static [u8]) -> Resultado<Pacote> {
        Pacote::abrir_leitor(LeitorPacote::Estatico(Cursor::new(bytes)))
    }

    /// Abre e valida um pacote diretamente de um arquivo `.zip` no disco (ou de um executável com
    /// ZIP anexado no final como overlay), em partes (sem carregar o arquivo inteiro na memória).
    pub fn abrir_arquivo(caminho: &Path) -> Resultado<Pacote> {
        let arquivo = File::open(caminho).map_err(|e| Erro::arquivo(caminho, &e))?;
        Pacote::abrir_leitor(LeitorPacote::Arquivo(BufReader::with_capacity(
            TAMANHO_BUFFER,
            arquivo,
        )))
    }

    /// Abre o pacote embutido no próprio instalador.
    ///
    /// Tenta primeiro abrir o executável atual (`std::env::current_exe()`) via
    /// [`Pacote::abrir_arquivo`], suportando o ZIP anexado ao final do binário (overlay PE/ELF)
    /// para pacotes grandes que excederiam o limite do linker com `include_bytes!`. Se o
    /// executável não tiver ZIP anexado, faz fallback para o pacote estático embutido pelo
    /// `build.rs`.
    pub fn abrir_embutido() -> Resultado<Pacote> {
        let erro_overlay = match std::env::current_exe() {
            Ok(exe) => match Pacote::abrir_arquivo(&exe) {
                Ok(pacote) => return Ok(pacote),
                Err(erro) if erro.mensagem != "o arquivo não é um pacote ZIP" => Some(erro),
                Err(_) => None,
            },
            Err(_) => None,
        };
        match crate::pacote_embutido() {
            Some(bytes) => Pacote::abrir_estatico(bytes),
            None => Err(erro_overlay.unwrap_or_else(|| {
                Erro::new(
                    Codigo::PacoteAusente,
                    "Este instalador não tem o programa dentro. Use --pacote <zip>.",
                )
            })),
        }
    }

    fn abrir_leitor(leitor: LeitorPacote) -> Resultado<Pacote> {
        let mut zip =
            ZipArchive::new(leitor).map_err(|_| invalido("o arquivo não é um pacote ZIP"))?;
        if zip.len() > MAX_ARQUIVOS + 1 {
            return Err(hostil("entradas demais"));
        }
        let nomes: Vec<String> = zip
            .file_names()
            .map(|n| n.map(|c| c.into_owned()))
            .collect::<std::result::Result<_, _>>()
            .map_err(|_| invalido("nomes ilegíveis no pacote"))?;
        let mut vistos = HashSet::new();
        for nome in &nomes {
            if nome.ends_with('/') {
                return Err(invalido("o pacote não pode ter pastas vazias"));
            }
            if !vistos.insert(nome.to_lowercase()) {
                return Err(hostil(format!("nome repetido: {nome}")));
            }
            if nome != NOME_MANIFESTO {
                validar_caminho_relativo(nome).map_err(|motivo| caminho_invalido(nome, &motivo))?;
            }
        }
        let manifesto = ler_manifesto(&mut zip)?;
        validar_manifesto(&manifesto)?;

        let mut esperados: HashSet<&str> = HashSet::new();
        esperados.insert(NOME_MANIFESTO);
        for c in &manifesto.componentes {
            for a in &c.arquivos {
                esperados.insert(a.caminho.as_str());
            }
        }
        if nomes.len() != esperados.len() || nomes.iter().any(|n| !esperados.contains(n.as_str())) {
            return Err(invalido("o pacote tem entradas que o manifesto não lista"));
        }
        for c in &manifesto.componentes {
            for a in &c.arquivos {
                let entrada = zip
                    .by_name(&a.caminho)
                    .map_err(|_| invalido(format!("falta {} no pacote", a.caminho)))?;
                if entrada.size() != a.tamanho {
                    return Err(invalido(format!("tamanho de {} não confere", a.caminho)));
                }
                let (comp, desc) = (entrada.compressed_size(), entrada.size());
                if desc >= TAMANHO_MINIMO_PARA_RAZAO && comp.saturating_mul(MAX_RAZAO) < desc {
                    return Err(hostil(format!(
                        "razão de compressão suspeita em {}",
                        a.caminho
                    )));
                }
            }
        }
        Ok(Pacote { manifesto, zip })
    }

    /// Os componentes do manifesto, na ordem do pacote.
    pub fn componentes(&self) -> &[Componente] {
        &self.manifesto.componentes
    }

    /// Procura os metadados de um arquivo no manifesto.
    pub fn arquivo_do_manifesto(&self, caminho: &str) -> Option<&ArquivoDoPacote> {
        self.manifesto
            .componentes
            .iter()
            .flat_map(|c| c.arquivos.iter())
            .find(|a| a.caminho == caminho)
    }

    /// Extrai um arquivo do pacote para `destino` em partes (buffer fixo de [`TAMANHO_BUFFER`]),
    /// conferindo tamanho e SHA-256 contra o manifesto durante a leitura.
    pub fn extrair_para(&mut self, caminho: &str, destino: &mut impl Write) -> Resultado<()> {
        let esperado = self
            .arquivo_do_manifesto(caminho)
            .cloned()
            .ok_or_else(|| invalido(format!("{caminho} não está no manifesto")))?;
        let entrada = self
            .zip
            .by_name(caminho)
            .map_err(|_| invalido(format!("falta {caminho} no pacote")))?;
        let mut leitor = entrada.take(esperado.tamanho.saturating_add(1));
        let mut buffer = vec![0u8; TAMANHO_BUFFER];
        let mut hasher = Sha256::new();
        let mut total = 0u64;
        loop {
            let lidos = leitor
                .read(&mut buffer)
                .map_err(|e| invalido(format!("não foi possível ler {caminho}: {e}")))?;
            if lidos == 0 {
                break;
            }
            total = total.saturating_add(lidos as u64);
            if total > esperado.tamanho {
                return Err(invalido(format!("tamanho de {caminho} não confere")));
            }
            hasher.update(&buffer[..lidos]);
            destino.write_all(&buffer[..lidos]).map_err(|e| {
                Erro::new(
                    Codigo::Arquivo,
                    format!("não foi possível gravar {caminho}: {e}"),
                )
            })?;
        }
        if total != esperado.tamanho {
            return Err(invalido(format!("tamanho de {caminho} não confere")));
        }
        if resumo_para_hex(&hasher.finalize()) != esperado.sha256 {
            return Err(invalido(format!("SHA-256 de {caminho} não confere")));
        }
        Ok(())
    }

    /// Lê um arquivo do pacote para a memória e confere tamanho e SHA-256 contra o manifesto.
    /// Para arquivos grandes, prefira [`Pacote::extrair_para`].
    pub fn ler(&mut self, caminho: &str) -> Resultado<Vec<u8>> {
        let mut bytes = Vec::new();
        self.extrair_para(caminho, &mut bytes)?;
        Ok(bytes)
    }
}

fn ler_manifesto(zip: &mut ZipArchive<LeitorPacote>) -> Resultado<Manifesto> {
    let entrada = zip
        .by_name(NOME_MANIFESTO)
        .map_err(|_| invalido("o pacote não tem manifesto.json"))?;
    if entrada.size() > MAX_MANIFESTO {
        return Err(hostil("manifesto grande demais"));
    }
    let mut bytes = Vec::new();
    entrada
        .take(MAX_MANIFESTO + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| invalido(format!("manifesto ilegível: {e}")))?;
    if bytes.len() as u64 > MAX_MANIFESTO {
        return Err(hostil("manifesto grande demais"));
    }
    serde_json::from_slice(&bytes).map_err(|e| invalido(format!("manifesto ilegível: {e}")))
}

/// Os arquivos de um componente, na ordem do pacote, para planejar uma operação.
pub fn arquivos_de(componentes: &[Componente], escolhidos: &[String]) -> Vec<ArquivoDoPacote> {
    componentes
        .iter()
        .filter(|c| escolhidos.contains(&c.id))
        .flat_map(|c| c.arquivos.iter().cloned())
        .collect()
}
