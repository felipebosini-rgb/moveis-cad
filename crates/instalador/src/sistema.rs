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

/// A descrição do tipo de arquivo `.axarq`, como aparece no Explorador.
pub const DESCRICAO_TIPO: &str = "Projeto do Axiordos Arq";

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
    /// Os valores de uma instalação em `pasta`, na versão dada. As duas linhas de comando são
    /// as que `main.rs` aceita: `--acao desinstalar` e `--acao reparar`, sem `--pasta` (a pasta
    /// é a do próprio `manutencao.exe`).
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
            modificar: format!("\"{}\" --acao reparar", manutencao.display()),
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

/// Os valores do ProgID que o instalador grava (padrão, ícone e comando). `None` quer dizer que o
/// valor não existia antes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoProgid {
    pub descricao: Option<String>,
    pub icone: Option<String>,
    pub comando: Option<String>,
}

/// O estado da associação de `.axarq` antes de mexer nela: o valor da extensão e o ProgID inteiro
/// (`None` quer dizer que não existia). É guardado no diário para o desfazer voltar exatamente
/// ao que era.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoAssociacao {
    pub extensao: Option<String>,
    pub progid: Option<EstadoProgid>,
}

/// O ícone do ProgID para o programa (`"<exe>",0`).
pub fn icone_do_programa(programa: &Path) -> String {
    format!("\"{}\",0", programa.display())
}

/// O comando de abertura do ProgID para o programa (`"<exe>" "%1"`).
pub fn comando_do_programa(programa: &Path) -> String {
    format!("\"{}\" \"%1\"", programa.display())
}

/// O caminho do executável dentro de um comando (`"<exe>" "%1"` ou `<exe> "%1"`).
pub fn executavel_do_comando(comando: &str) -> Option<String> {
    let texto = comando.trim();
    match texto.strip_prefix('"') {
        Some(resto) => resto.split('"').next().map(str::to_string),
        None => texto.split_whitespace().next().map(str::to_string),
    }
}

/// Compara dois caminhos como o Windows: sem diferenciar maiúsculas, com barras normalizadas e
/// sem barra no fim.
pub fn mesmo_caminho(a: &str, b: &str) -> bool {
    normalizar_caminho(a) == normalizar_caminho(b)
}

fn normalizar_caminho(texto: &str) -> String {
    texto
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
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
    /// Apaga a entrada em "Programas e Recursos". O motor deve conferir antes com
    /// [`Sistema::registro_e_nosso`].
    fn registro_remover(&self, escopo: Escopo) -> io::Result<()>;
    /// Se a entrada em "Programas e Recursos" do escopo é desta `pasta` (o `InstallLocation`
    /// aponta para ela, sem diferenciar maiúsculas). Sem entrada vale `false`.
    fn registro_e_nosso(&self, escopo: Escopo, pasta: &Path) -> io::Result<bool> {
        Ok(self
            .registro_ler(escopo)?
            .is_some_and(|r| mesmo_caminho(&r.pasta, &pasta.display().to_string())))
    }
    /// O valor atual de `.axarq` no escopo, se houver.
    fn associacao_ler(&self, escopo: Escopo) -> io::Result<Option<String>>;
    /// O estado completo da associação do escopo (valor de `.axarq` e ProgID), para guardar antes
    /// de mexer nela.
    fn associacao_estado(&self, escopo: Escopo) -> io::Result<EstadoAssociacao>;
    /// Volta a associação ao `estado` guardado, exatamente (valor de `.axarq` e valores do ProgID).
    fn associacao_restaurar_estado(
        &self,
        escopo: Escopo,
        estado: &EstadoAssociacao,
    ) -> io::Result<()>;
    /// Se o ProgID do escopo abre `programa` (o comando aponta para ele). Sem ProgID vale `false`.
    fn associacao_e_nossa(&self, escopo: Escopo, programa: &Path) -> io::Result<bool> {
        Ok(self
            .associacao_estado(escopo)?
            .progid
            .and_then(|p| p.comando)
            .and_then(|c| executavel_do_comando(&c))
            .is_some_and(|exe| mesmo_caminho(&exe, &programa.display().to_string())))
    }
    /// Associa `.axarq` ao programa (grava o valor e o ProgID).
    fn associacao_gravar(&self, escopo: Escopo, programa: &Path) -> io::Result<()>;
    /// Desfaz a associação: se `.axarq` aponta para o nosso ProgID, volta ao `anterior` (ou apaga
    /// o valor). O ProgID só sai se o `anterior` não for ele e se o comando dele abrir `programa`.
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
/// Guarda o registro, a associação (com o ProgID e o comando) e os atalhos; os atalhos também
/// viram arquivos no disco.
pub struct SistemaEmMemoria {
    pub espaco: Cell<u64>,
    pub windows_64: bool,
    registro: RefCell<HashMap<String, RegistroPrograma>>,
    extensoes: RefCell<HashMap<String, String>>,
    progids: RefCell<HashMap<String, EstadoProgid>>,
    em_uso: RefCell<HashSet<PathBuf>>,
}

impl Default for SistemaEmMemoria {
    fn default() -> Self {
        SistemaEmMemoria {
            espaco: Cell::new(u64::MAX),
            windows_64: true,
            registro: RefCell::new(HashMap::new()),
            extensoes: RefCell::new(HashMap::new()),
            progids: RefCell::new(HashMap::new()),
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

    /// Um retrato do estado guardado (registro, associação e ProgID), para comparar antes e
    /// depois. O comando do ProgID entra no retrato, então uma troca de programa aparece.
    pub fn estado(&self) -> String {
        let mut linhas: Vec<String> = Vec::new();
        for (k, v) in self.registro.borrow().iter() {
            linhas.push(format!("registro {k}: {v:?}"));
        }
        for (k, v) in self.extensoes.borrow().iter() {
            linhas.push(format!("associacao {k}: {v}"));
        }
        for (k, v) in self.progids.borrow().iter() {
            linhas.push(format!("progid {k}: {v:?}"));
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
        Ok(self.extensoes.borrow().get(&chave_escopo(escopo)).cloned())
    }

    fn associacao_estado(&self, escopo: Escopo) -> io::Result<EstadoAssociacao> {
        let chave = chave_escopo(escopo);
        Ok(EstadoAssociacao {
            extensao: self.extensoes.borrow().get(&chave).cloned(),
            progid: self.progids.borrow().get(&chave).cloned(),
        })
    }

    fn associacao_restaurar_estado(
        &self,
        escopo: Escopo,
        estado: &EstadoAssociacao,
    ) -> io::Result<()> {
        let chave = chave_escopo(escopo);
        match &estado.extensao {
            Some(v) => self.extensoes.borrow_mut().insert(chave.clone(), v.clone()),
            None => self.extensoes.borrow_mut().remove(&chave),
        };
        match &estado.progid {
            Some(p) => self.progids.borrow_mut().insert(chave, p.clone()),
            None => self.progids.borrow_mut().remove(&chave),
        };
        Ok(())
    }

    fn associacao_gravar(&self, escopo: Escopo, programa: &Path) -> io::Result<()> {
        let chave = chave_escopo(escopo);
        // O ProgID primeiro, depois a extensão (como no Windows).
        self.progids.borrow_mut().insert(
            chave.clone(),
            EstadoProgid {
                descricao: Some(DESCRICAO_TIPO.to_string()),
                icone: Some(icone_do_programa(programa)),
                comando: Some(comando_do_programa(programa)),
            },
        );
        self.extensoes
            .borrow_mut()
            .insert(chave, PROGID.to_string());
        Ok(())
    }

    fn associacao_restaurar(
        &self,
        escopo: Escopo,
        programa: &Path,
        anterior: Option<&str>,
    ) -> io::Result<()> {
        let chave = chave_escopo(escopo);
        let mut extensoes = self.extensoes.borrow_mut();
        if extensoes.get(&chave).map(String::as_str) == Some(PROGID) {
            match anterior {
                Some(v) => extensoes.insert(chave.clone(), v.to_string()),
                None => extensoes.remove(&chave),
            };
        }
        drop(extensoes);
        if anterior != Some(PROGID) && self.associacao_e_nossa(escopo, programa)? {
            self.progids.borrow_mut().remove(&chave);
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

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn caminhos_comparam_sem_maiusculas_nem_barra_final() {
        assert!(mesmo_caminho(r"C:\Arq\Pasta", r"c:\arq\pasta\"));
        assert!(mesmo_caminho("C:/Arq/Pasta", r"C:\Arq\Pasta"));
        assert!(!mesmo_caminho(r"C:\Arq\Pasta", r"C:\Arq\Outra"));
    }

    #[test]
    fn executavel_sai_do_comando_com_ou_sem_aspas() {
        assert_eq!(
            executavel_do_comando(r#""C:\Arq Um\axiordos-arq.exe" "%1""#).as_deref(),
            Some(r"C:\Arq Um\axiordos-arq.exe")
        );
        assert_eq!(
            executavel_do_comando(r"C:\Arq\x.exe %1").as_deref(),
            Some(r"C:\Arq\x.exe")
        );
    }

    #[test]
    fn desfazer_a_associacao_volta_o_progid_anterior_inteiro() {
        let s = SistemaEmMemoria::default();
        let antigo = Path::new(r"C:\Antiga\axiordos-arq.exe");
        let novo = Path::new(r"C:\Nova\axiordos-arq.exe");
        s.associacao_gravar(Escopo::SoParaMim, antigo).unwrap();
        let antes = s.associacao_estado(Escopo::SoParaMim).unwrap();

        s.associacao_gravar(Escopo::SoParaMim, novo).unwrap();
        assert!(s.associacao_e_nossa(Escopo::SoParaMim, novo).unwrap());
        assert!(!s.associacao_e_nossa(Escopo::SoParaMim, antigo).unwrap());

        s.associacao_restaurar_estado(Escopo::SoParaMim, &antes)
            .unwrap();
        assert_eq!(s.associacao_estado(Escopo::SoParaMim).unwrap(), antes);
        assert!(s.associacao_e_nossa(Escopo::SoParaMim, antigo).unwrap());
    }

    #[test]
    fn restaurar_nao_apaga_progid_que_abre_outro_programa() {
        let s = SistemaEmMemoria::default();
        let outro = Path::new(r"C:\Outra\axiordos-arq.exe");
        let nosso = Path::new(r"C:\Nossa\axiordos-arq.exe");
        s.associacao_gravar(Escopo::SoParaMim, outro).unwrap();
        s.associacao_restaurar(Escopo::SoParaMim, nosso, None)
            .unwrap();
        assert!(
            s.associacao_estado(Escopo::SoParaMim)
                .unwrap()
                .progid
                .is_some()
        );
    }

    #[test]
    fn registro_e_nosso_confere_a_pasta() {
        let s = SistemaEmMemoria::default();
        let pasta = Path::new(r"C:\Programas\Arq");
        let valores = RegistroPrograma::para(pasta, "1.0", 10);
        s.registro_gravar(Escopo::TodosUsuarios, &valores).unwrap();
        assert!(
            s.registro_e_nosso(Escopo::TodosUsuarios, Path::new(r"c:\programas\arq\"))
                .unwrap()
        );
        assert!(
            !s.registro_e_nosso(Escopo::TodosUsuarios, Path::new(r"C:\Outra"))
                .unwrap()
        );
        assert!(!s.registro_e_nosso(Escopo::SoParaMim, pasta).unwrap());
    }
}
