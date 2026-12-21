//! Armazenamento trocável do documento local: onde ficam os bytes do `.axarq` e o diário de
//! alterações (`.recuperacao`) quando o projeto não está numa pasta do disco. O iPad guarda
//! no armazenamento privado do navegador (OPFS); os testes usam a memória; o desktop pode usar
//! uma pasta ([`ArmazenamentoPasta`]).
//!
//! O trait é deliberadamente pequeno: nomes planos (ver [`validar_nome_local`]), leitura
//! inteira, troca inteira, acréscimo, apagar e listar. Não há trava, renomear nem caminho do
//! sistema de arquivos: nada disso existe no navegador.
//!
//! # O que cada implementação garante
//!
//! - [`ArmazenamentoMemoria`]: um mapa em memória. Não sobrevive ao programa. Tem
//!   [`falhar_em`](ArmazenamentoMemoria::falhar_em) para simular falha na próxima chamada.
//! - [`ArmazenamentoPasta`] (fora do wasm): `gravar` escreve um temporário na mesma pasta,
//!   sincroniza com o disco e troca pelo nome com `rename`; depois de uma queda vale o
//!   conteúdo antigo inteiro ou o novo inteiro. `acrescentar` usa `OpenOptions::append` **sem**
//!   sincronizar a cada chamada: uma queda do sistema pode perder as últimas linhas do diário
//!   (a leitura do diário já tolera linha cortada); uma queda do programa não perde nada
//!   que tenha retornado.
//!
//! # O que a implementação de OPFS precisa cumprir (próximo PR, `crates/web`)
//!
//! - `gravar`: `createWritable()` escreve num arquivo de troca e só substitui o original no
//!   `close()`; uma queda antes do `close()` deixa o conteúdo antigo. Não usar
//!   `createWritable({ keepExistingData: true })` aqui.
//! - `acrescentar`: `createWritable({ keepExistingData: true })`, `seek` até o tamanho atual,
//!   escrever e `close()`. Cada chamada vale inteira ou não vale; o leitor do diário trata a
//!   última linha cortada que sobrar.
//! - `apagar` de nome inexistente não é erro (`removeEntry` com a ausência tratada).
//! - `listar` devolve os nomes ordenados; ignorar as entradas que não são arquivos.
//! - Nomes validados por [`validar_nome_local`] antes de qualquer chamada ao navegador.
//! - **Posse exclusiva por documento**: um documento só é escrito por uma aba (ou janela) de
//!   cada vez. Duas abas com o mesmo documento duplicam o `seq` do diário e um `salvar` de uma
//!   sobrescreve o `.axarq` da outra. Usar Web Locks (`navigator.locks.request(<base>,
//!   { ifAvailable: true })`) ou o bloqueio do `createSyncAccessHandle`; a segunda aba abre só
//!   para leitura ou recusa. Isto é requisito, não melhoria.
//! - Sem `Send`: os handles do OPFS não são.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;

/// Operação do armazenamento, para dizer em erros e na simulação de falha qual chamada falhou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperacaoArmazenamento {
    Ler,
    Gravar,
    Acrescentar,
    Apagar,
    Listar,
}

impl std::fmt::Display for OperacaoArmazenamento {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            OperacaoArmazenamento::Ler => "ler",
            OperacaoArmazenamento::Gravar => "gravar",
            OperacaoArmazenamento::Acrescentar => "acrescentar ao",
            OperacaoArmazenamento::Apagar => "apagar",
            OperacaoArmazenamento::Listar => "listar",
        })
    }
}

/// Onde o documento local guarda os bytes: pasta do disco, memória (testes) ou OPFS (iPad).
/// Nomes planos (sem barra, sem "..", sem vazio): o chamador usa só nomes de arquivo.
///
/// Requisito para quem implementa: um documento tem de ser escrito por um só dono de cada vez
/// (no OPFS, Web Locks ou `createSyncAccessHandle`). Duas abas no mesmo aparelho quebram o
/// diário, porque cada uma numera os passos a partir do próprio `seq`. Ver o módulo.
pub trait Armazenamento: std::fmt::Debug {
    /// Os bytes do arquivo, ou `None` se ele não existe.
    fn ler(&self, nome: &str) -> io::Result<Option<Vec<u8>>>;
    /// Troca o conteúdo inteiro. Depois de uma queda no meio, vale o conteúdo antigo
    /// inteiro ou o novo inteiro, nunca uma mistura (implementações: temporário + troca).
    fn gravar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()>;
    /// Acrescenta no fim (diário). Uma queda pode deixar a última linha cortada: o leitor
    /// do diário já trata isso.
    fn acrescentar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()>;
    /// Apaga o arquivo. Inexistente não é erro.
    fn apagar(&mut self, nome: &str) -> io::Result<()>;
    /// Os nomes dos arquivos, ordenados.
    fn listar(&self) -> io::Result<Vec<String>>;
}

/// Confere um nome de arquivo plano: não vazio, não `.` nem `..` (nem com `..` no meio), sem
/// barra, contrabarra, dois-pontos (caminho de unidade no Windows) ou caractere nulo.
pub fn validar_nome_local(nome: &str) -> io::Result<()> {
    if nome.is_empty()
        || nome == "."
        || nome.contains("..")
        || nome.contains(['/', '\\', ':', '\0'])
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("nome de arquivo inválido: {nome:?}"),
        ));
    }
    Ok(())
}

/// Quando a falha simulada acontece: antes da operação (ela não muda nada) ou depois (ela fica
/// feita e só a resposta é erro, como uma resposta perdida).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quando {
    Antes,
    Depois,
}

/// Armazenamento em memória, para testes. Não é persistente: ver a documentação do módulo.
#[derive(Debug, Default)]
pub struct ArmazenamentoMemoria {
    arquivos: BTreeMap<String, Vec<u8>>,
    /// `RefCell` para que `ler` e `listar` (que recebem `&self`) também disparem a falha.
    falha: RefCell<Option<(OperacaoArmazenamento, String, Quando)>>,
}

impl ArmazenamentoMemoria {
    /// Faz a próxima chamada da operação `operacao` sobre `nome` devolver erro, sem mexer em
    /// nada (uma vez só). Para `Listar` o nome é ignorado, use `""`.
    pub fn falhar_em(&mut self, operacao: OperacaoArmazenamento, nome: &str) {
        self.armar(operacao, nome, Quando::Antes);
    }

    /// Como [`falhar_em`](Self::falhar_em), mas a escrita acontece e só a resposta é erro: é o
    /// caso de um `gravar` que chegou ao armazenamento e cuja confirmação se perdeu. Vale para
    /// `gravar` e `acrescentar`.
    pub fn falhar_depois_de(&mut self, operacao: OperacaoArmazenamento, nome: &str) {
        self.armar(operacao, nome, Quando::Depois);
    }

    fn armar(&mut self, operacao: OperacaoArmazenamento, nome: &str, quando: Quando) {
        *self.falha.get_mut() = Some((operacao, nome.to_owned(), quando));
    }

    /// Se a falha armada é para esta chamada, consome a falha e devolve quando ela acontece.
    fn falha_para(&self, operacao: OperacaoArmazenamento, nome: &str) -> Option<Quando> {
        let mut armada = self.falha.borrow_mut();
        let casa = matches!(&*armada, Some((op, n, _))
            if *op == operacao && (operacao == OperacaoArmazenamento::Listar || n == nome));
        if !casa {
            return None;
        }
        armada.take().map(|(_, _, quando)| quando)
    }
}

/// O erro simulado de uma chamada que falhou de propósito.
fn falha_simulada(operacao: OperacaoArmazenamento, nome: &str) -> io::Error {
    io::Error::other(format!("falha simulada ao {operacao} {nome:?}"))
}

impl Armazenamento for ArmazenamentoMemoria {
    fn ler(&self, nome: &str) -> io::Result<Option<Vec<u8>>> {
        validar_nome_local(nome)?;
        if self.falha_para(OperacaoArmazenamento::Ler, nome).is_some() {
            return Err(falha_simulada(OperacaoArmazenamento::Ler, nome));
        }
        Ok(self.arquivos.get(nome).cloned())
    }

    fn gravar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        validar_nome_local(nome)?;
        let quando = self.falha_para(OperacaoArmazenamento::Gravar, nome);
        if quando != Some(Quando::Antes) {
            self.arquivos.insert(nome.to_owned(), bytes.to_vec());
        }
        match quando {
            Some(_) => Err(falha_simulada(OperacaoArmazenamento::Gravar, nome)),
            None => Ok(()),
        }
    }

    fn acrescentar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        validar_nome_local(nome)?;
        let quando = self.falha_para(OperacaoArmazenamento::Acrescentar, nome);
        if quando != Some(Quando::Antes) {
            self.arquivos
                .entry(nome.to_owned())
                .or_default()
                .extend_from_slice(bytes);
        }
        match quando {
            Some(_) => Err(falha_simulada(OperacaoArmazenamento::Acrescentar, nome)),
            None => Ok(()),
        }
    }

    fn apagar(&mut self, nome: &str) -> io::Result<()> {
        validar_nome_local(nome)?;
        if self
            .falha_para(OperacaoArmazenamento::Apagar, nome)
            .is_some()
        {
            return Err(falha_simulada(OperacaoArmazenamento::Apagar, nome));
        }
        self.arquivos.remove(nome);
        Ok(())
    }

    fn listar(&self) -> io::Result<Vec<String>> {
        if self.falha_para(OperacaoArmazenamento::Listar, "").is_some() {
            return Err(falha_simulada(OperacaoArmazenamento::Listar, ""));
        }
        Ok(self.arquivos.keys().cloned().collect())
    }
}

/// Armazenamento numa pasta do disco. Não existe no wasm (o navegador não tem caminhos).
#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Debug)]
pub struct ArmazenamentoPasta {
    pasta: std::path::PathBuf,
}

#[cfg(not(target_family = "wasm"))]
impl ArmazenamentoPasta {
    /// A pasta `pasta`, criada se não existe.
    pub fn abrir(pasta: impl Into<std::path::PathBuf>) -> io::Result<Self> {
        let pasta = pasta.into();
        std::fs::create_dir_all(&pasta)?;
        Ok(ArmazenamentoPasta { pasta })
    }

    /// O caminho de um arquivo dentro da pasta (o nome é validado antes).
    pub fn caminho(&self, nome: &str) -> io::Result<std::path::PathBuf> {
        validar_nome_local(nome)?;
        Ok(self.pasta.join(nome))
    }
}

#[cfg(not(target_family = "wasm"))]
impl Armazenamento for ArmazenamentoPasta {
    fn ler(&self, nome: &str) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(self.caminho(nome)?) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn gravar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        let destino = self.caminho(nome)?;
        let temporario = self
            .pasta
            .join(format!(".{nome}.{}.tmp", uuid::Uuid::new_v4().simple()));
        let escrever = || -> io::Result<()> {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporario)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&temporario, &destino)
        };
        let resultado = escrever();
        if resultado.is_err() {
            let _ = std::fs::remove_file(&temporario);
        }
        resultado?;
        crate::disco::sincronizar_pasta(&destino);
        Ok(())
    }

    fn acrescentar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.caminho(nome)?)?;
        f.write_all(bytes)
    }

    fn apagar(&mut self, nome: &str) -> io::Result<()> {
        match std::fs::remove_file(self.caminho(nome)?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn listar(&self) -> io::Result<Vec<String>> {
        let mut nomes = Vec::new();
        for entrada in std::fs::read_dir(&self.pasta)? {
            let entrada = entrada?;
            if !entrada.file_type()?.is_file() {
                continue;
            }
            if let Ok(nome) = entrada.file_name().into_string() {
                nomes.push(nome);
            }
        }
        nomes.sort();
        Ok(nomes)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_perigosos_sao_recusados() {
        for ruim in ["", ".", "..", "a/b", "a\\b", "c:x", "a\0b", "a..b", "../x"] {
            assert_eq!(
                validar_nome_local(ruim).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "{ruim:?}"
            );
        }
        for bom in ["obra.axarq", "cozinha-silva.recuperacao", ".oculto"] {
            validar_nome_local(bom).unwrap();
        }
    }

    #[test]
    fn falha_simulada_vale_uma_vez() {
        let mut m = ArmazenamentoMemoria::default();
        m.gravar("a", b"1").unwrap();
        m.falhar_em(OperacaoArmazenamento::Gravar, "a");
        assert!(m.gravar("a", b"2").is_err());
        assert_eq!(m.ler("a").unwrap(), Some(b"1".to_vec()), "a falha não mexe");
        m.gravar("a", b"3").unwrap();
        assert_eq!(m.ler("a").unwrap(), Some(b"3".to_vec()));
    }

    #[test]
    fn falha_em_ler_e_listar_dispara_uma_vez() {
        let mut m = ArmazenamentoMemoria::default();
        m.gravar("a", b"1").unwrap();
        m.falhar_em(OperacaoArmazenamento::Ler, "a");
        assert!(m.ler("a").is_err());
        assert_eq!(m.ler("a").unwrap(), Some(b"1".to_vec()));
        m.falhar_em(OperacaoArmazenamento::Listar, "");
        assert!(m.listar().is_err());
        assert_eq!(m.listar().unwrap(), vec!["a".to_owned()]);
    }

    #[test]
    fn falha_depois_de_grava_e_devolve_erro() {
        let mut m = ArmazenamentoMemoria::default();
        m.falhar_depois_de(OperacaoArmazenamento::Gravar, "a");
        assert!(m.gravar("a", b"novo").is_err());
        assert_eq!(m.ler("a").unwrap(), Some(b"novo".to_vec()));
        m.gravar("a", b"depois").unwrap();
    }
}
