//! Erros do instalador. Cada tipo tem um código curto e estável (`INST-001`...), que aparece na
//! tela de erro e no registro de eventos. O caminho envolvido e a mensagem do sistema vão junto,
//! para o "Copiar detalhes".

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// O resultado das operações do instalador.
pub type Resultado<T> = Result<T, Erro>;

/// O tipo de erro. O texto de cada código não muda entre versões (a tela e o suporte o citam).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codigo {
    /// Argumentos da linha de comando incorretos.
    Uso,
    /// Pacote com formato, manifesto ou arquivo inválido (inclui tamanho e SHA-256 errados).
    PacoteInvalido,
    /// Sem pacote embutido e sem `--pacote`.
    PacoteAusente,
    /// Caminho do pacote ou da instalação recusado (absoluto, `..`, nome reservado...).
    CaminhoNaoPermitido,
    /// Pasta de instalação recusada (raiz, pasta do Windows, rede, relativa...).
    PastaNaoPermitida,
    /// Pasta para instalar já tem conteúdo que não é do programa.
    PastaOcupada,
    /// Espaço livre insuficiente no disco.
    SemEspaco,
    /// O programa está aberto; os arquivos não podem ser trocados.
    ProgramaEmUso,
    /// Falha ao mexer num arquivo ou pasta.
    Arquivo,
    /// Falha ao falar com o Windows (registro, associação, atalho).
    Windows,
    /// A pasta não tem um registro de instalação legível, ou o registro não é nosso.
    Registro,
    /// O diário de uma operação interrompida não pôde ser desfeito.
    Recuperacao,
    /// A pessoa cancelou; tudo foi desfeito.
    Cancelado,
    /// A operação não condiz com o estado instalado (versão diferente, instalador diferente).
    Versao,
    /// Há um arquivo que não é do programa no lugar em que o programa quer colocar um arquivo.
    ArquivoDoUsuario,
    /// Falha injetada pelos testes (ponto de injeção do motor).
    FalhaInjetada,
    /// Morte simulada pelos testes: o motor para sem desfazer nada.
    MorteSimulada,
}

impl Codigo {
    /// O código como aparece na tela e no registro de eventos.
    pub const fn texto(self) -> &'static str {
        match self {
            Codigo::Uso => "INST-001",
            Codigo::PacoteInvalido => "INST-002",
            Codigo::PacoteAusente => "INST-003",
            Codigo::CaminhoNaoPermitido => "INST-004",
            Codigo::PastaNaoPermitida => "INST-005",
            Codigo::PastaOcupada => "INST-006",
            Codigo::SemEspaco => "INST-007",
            Codigo::ProgramaEmUso => "INST-008",
            Codigo::Arquivo => "INST-009",
            Codigo::Windows => "INST-010",
            Codigo::Registro => "INST-011",
            Codigo::Recuperacao => "INST-012",
            Codigo::Cancelado => "INST-013",
            Codigo::Versao => "INST-014",
            Codigo::ArquivoDoUsuario => "INST-015",
            Codigo::FalhaInjetada => "INST-090",
            Codigo::MorteSimulada => "INST-091",
        }
    }
}

/// Um erro do instalador: código, o que aconteceu, o caminho envolvido e a mensagem do sistema.
#[derive(Debug, Clone)]
pub struct Erro {
    pub codigo: Codigo,
    pub mensagem: String,
    pub caminho: Option<PathBuf>,
    pub do_sistema: Option<String>,
    /// O registro de eventos da operação, para a tela mostrar onde ele está.
    pub registro: Option<PathBuf>,
}

impl Erro {
    /// Um erro sem caminho nem mensagem do sistema.
    pub fn new(codigo: Codigo, mensagem: impl Into<String>) -> Self {
        Erro {
            codigo,
            mensagem: mensagem.into(),
            caminho: None,
            do_sistema: None,
            registro: None,
        }
    }

    /// Anota o registro de eventos da operação.
    pub fn com_registro(mut self, registro: PathBuf) -> Self {
        self.registro = Some(registro);
        self
    }

    /// Anota o caminho envolvido.
    pub fn em(mut self, caminho: impl Into<PathBuf>) -> Self {
        self.caminho = Some(caminho.into());
        self
    }

    /// Erro de sistema de arquivos num caminho, com a mensagem do sistema.
    pub fn arquivo(caminho: &Path, e: &io::Error) -> Self {
        Erro {
            codigo: Codigo::Arquivo,
            mensagem: "Não foi possível mexer neste arquivo ou pasta.".to_string(),
            caminho: Some(caminho.to_path_buf()),
            do_sistema: Some(e.to_string()),
            registro: None,
        }
    }

    /// Erro ao falar com o Windows (registro, associação, atalho).
    pub fn windows(mensagem: impl Into<String>, e: &io::Error) -> Self {
        Erro {
            codigo: Codigo::Windows,
            mensagem: mensagem.into(),
            caminho: None,
            do_sistema: Some(e.to_string()),
            registro: None,
        }
    }

    /// Texto com todos os detalhes, para o "Copiar detalhes" e para o registro de eventos.
    pub fn detalhes(&self) -> String {
        let mut texto = format!(
            "Código: {}\nMensagem: {}",
            self.codigo.texto(),
            self.mensagem
        );
        if let Some(c) = &self.caminho {
            texto.push_str(&format!("\nCaminho: {}", c.display()));
        }
        if let Some(s) = &self.do_sistema {
            texto.push_str(&format!("\nSistema: {s}"));
        }
        if let Some(r) = &self.registro {
            texto.push_str(&format!("\nRegistro de eventos: {}", r.display()));
        }
        texto
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [{}]", self.mensagem, self.codigo.texto())?;
        if let Some(c) = &self.caminho {
            write!(f, " ({})", c.display())?;
        }
        Ok(())
    }
}

impl std::error::Error for Erro {}
