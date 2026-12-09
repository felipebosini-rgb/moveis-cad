//! Tudo o que toca o Windows, atrás de um trait, para o motor ser testado no Linux com a
//! implementação em memória ([`SistemaEmMemoria`]). No Windows a implementação real fica em
//! `sistema_windows` (registro, associação, atalhos, espaço livre, programa em uso).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::local::Escopo;

/// O valor de `.axarq` que aponta para o nosso programa (o ProgID da associação).
pub const PROGID: &str = "AxiordosArq.Projeto";

/// Os valores da entrada em "Programas e Recursos" (`Uninstall\AxiordosArq`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistroPrograma {
    pub nome: String,
    pub versao: String,
    pub editor: String,
    pub pasta: String,
    pub icone: String,
    pub desinstalar: String,
    pub modificar: String,
    pub tamanho_kb: u32,
}

impl RegistroPrograma {
    /// Os valores de uma instalação em `pasta`, na versão dada.
    pub fn para(pasta: &Path, versao: &str, tamanho_kb: u32) -> Self {
        let manutencao = pasta.join(crate::pacote::NOME_INSTALADOR);
        RegistroPrograma {
            nome: crate::pacote::PRODUTO.to_string(),
            versao: versao.to_string(),
            editor: "Axiordos".to_string(),
            pasta: pasta.display().to_string(),
            icone: pasta
                .join(crate::pacote::NOME_PROGRAMA)
                .display()
                .to_string(),
            desinstalar: format!("\"{}\" --acao desinstalar", manutencao.display()),
            modificar: format!("\"{}\"", manutencao.display()),
            tamanho_kb,
        }
    }
}

/// Um atalho `.lnk` a criar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atalho {
    pub caminho: PathBuf,
    pub alvo: PathBuf,
    pub descricao: String,
    pub pasta_de_trabalho: PathBuf,
    pub icone: PathBuf,
}

/// O que o instalador precisa do sistema. Cada operação devolve `io::Result` e o motor converte
/// o erro em [`crate::Erro`] com código.
pub trait Sistema {
    /// Espaço livre no volume da pasta dada.
    fn espaco_livre(&self, pasta: &Path) -> io::Result<u64>;
    /// Se o Windows é de 64 bits (o programa só roda assim).
    fn windows_de_64_bits(&self) -> bool;
    /// Um texto com a versão do Windows, para o registro de eventos.
    fn versao_do_windows(&self) -> String;
    /// Se o programa está aberto (o arquivo não pode ser trocado). Arquivo ausente vale `false`.
    fn programa_em_uso(&self, caminho: &Path) -> io::Result<bool>;
    /// A entrada atual em "Programas e Recursos" do escopo, se houver.
    fn registro_ler(&self, escopo: Escopo) -> io::Result<Option<RegistroPrograma>>;
    /// Grava (substitui) a entrada em "Programas e Recursos".
    fn registro_gravar(&self, escopo: Escopo, valores: &RegistroPrograma) -> io::Result<()>;
    /// Apaga a entrada em "Programas e Recursos".
    fn registro_remover(&self, escopo: Escopo) -> io::Result<()>;
    /// O valor atual de `.axarq` no escopo, se houver.
    fn associacao_ler(&self, escopo: Escopo) -> io::Result<Option<String>>;
    /// Associa `.axarq` ao programa (grava o valor e o ProgID).
    fn associacao_gravar(&self, escopo: Escopo, programa: &Path) -> io::Result<()>;
    /// Desfaz a associação: se `.axarq` aponta para o nosso ProgID, volta ao `anterior` (ou apaga
    /// o valor); e apaga o ProgID, se o `anterior` não for ele.
    fn associacao_restaurar(
        &self,
        escopo: Escopo,
        programa: &Path,
        anterior: Option<&str>,
    ) -> io::Result<()>;
    /// Cria o atalho `.lnk` (a pasta do atalho já existe).
    fn atalho_criar(&self, atalho: &Atalho) -> io::Result<()>;
}

/// Uma implementação em memória, para os testes e para o Linux (onde o instalador só compila).
/// Guarda o registro, a associação e os atalhos; os atalhos também viram arquivos no disco.
pub struct SistemaEmMemoria {
    pub espaco: Cell<u64>,
    pub windows_64: bool,
    registro: RefCell<HashMap<String, RegistroPrograma>>,
    associacoes: RefCell<HashMap<String, String>>,
    em_uso: RefCell<HashSet<PathBuf>>,
}

impl Default for SistemaEmMemoria {
    fn default() -> Self {
        SistemaEmMemoria {
            espaco: Cell::new(u64::MAX),
            windows_64: true,
            registro: RefCell::new(HashMap::new()),
            associacoes: RefCell::new(HashMap::new()),
            em_uso: RefCell::new(HashSet::new()),
        }
    }
}

fn chave_escopo(escopo: Escopo) -> String {
    match escopo {
        Escopo::SoParaMim => "hkcu".to_string(),
        Escopo::TodosUsuarios => "hklm".to_string(),
    }
}

impl SistemaEmMemoria {
    /// Marca um arquivo como aberto (o programa está rodando).
    pub fn marcar_em_uso(&self, caminho: &Path) {
        self.em_uso.borrow_mut().insert(caminho.to_path_buf());
    }

    /// Um retrato do estado guardado (registro e associação), para comparar antes e depois.
    pub fn estado(&self) -> String {
        let mut linhas: Vec<String> = Vec::new();
        for (k, v) in self.registro.borrow().iter() {
            linhas.push(format!("registro {k}: {v:?}"));
        }
        for (k, v) in self.associacoes.borrow().iter() {
            linhas.push(format!("associacao {k}: {v}"));
        }
        linhas.sort();
        linhas.join("\n")
    }
}

impl Sistema for SistemaEmMemoria {
    fn espaco_livre(&self, _pasta: &Path) -> io::Result<u64> {
        Ok(self.espaco.get())
    }

    fn windows_de_64_bits(&self) -> bool {
        self.windows_64
    }

    fn versao_do_windows(&self) -> String {
        "Simulado".to_string()
    }

    fn programa_em_uso(&self, caminho: &Path) -> io::Result<bool> {
        Ok(self.em_uso.borrow().contains(caminho))
    }

    fn registro_ler(&self, escopo: Escopo) -> io::Result<Option<RegistroPrograma>> {
        Ok(self.registro.borrow().get(&chave_escopo(escopo)).cloned())
    }

    fn registro_gravar(&self, escopo: Escopo, valores: &RegistroPrograma) -> io::Result<()> {
        self.registro
            .borrow_mut()
            .insert(chave_escopo(escopo), valores.clone());
        Ok(())
    }

    fn registro_remover(&self, escopo: Escopo) -> io::Result<()> {
        self.registro.borrow_mut().remove(&chave_escopo(escopo));
        Ok(())
    }

    fn associacao_ler(&self, escopo: Escopo) -> io::Result<Option<String>> {
        Ok(self
            .associacoes
            .borrow()
            .get(&chave_escopo(escopo))
            .cloned())
    }

    fn associacao_gravar(&self, escopo: Escopo, _programa: &Path) -> io::Result<()> {
        self.associacoes
            .borrow_mut()
            .insert(chave_escopo(escopo), PROGID.to_string());
        Ok(())
    }

    fn associacao_restaurar(
        &self,
        escopo: Escopo,
        _programa: &Path,
        anterior: Option<&str>,
    ) -> io::Result<()> {
        let mut mapa = self.associacoes.borrow_mut();
        let chave = chave_escopo(escopo);
        if mapa.get(&chave).map(String::as_str) == Some(PROGID) {
            match anterior {
                Some(v) => mapa.insert(chave, v.to_string()),
                None => mapa.remove(&chave),
            };
        }
        Ok(())
    }

    fn atalho_criar(&self, atalho: &Atalho) -> io::Result<()> {
        // Como o Windows: não sobrescreve um atalho que já existe.
        let mut arquivo = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&atalho.caminho)?;
        use std::io::Write;
        arquivo.write_all(format!("atalho para {}", atalho.alvo.display()).as_bytes())
    }
}

/// O sistema deste computador: o real no Windows, a implementação em memória nos outros.
#[cfg(windows)]
pub fn padrao() -> Box<dyn Sistema> {
    Box::new(crate::sistema_windows::SistemaWindows)
}

/// O sistema deste computador: o real no Windows, a implementação em memória nos outros.
#[cfg(not(windows))]
pub fn padrao() -> Box<dyn Sistema> {
    Box::new(SistemaEmMemoria::default())
}
