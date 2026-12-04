//! O que vem de fora do programa e precisa ser trocado nos testes: o relógio e a identidade
//! de quem abre (usuário, máquina, processo).

use std::fmt;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// O relógio e a espera do programa. O padrão é [`RelogioSistema`]; os testes usam um
/// relógio falso.
///
/// - [`agora`](Self::agora): relógio de parede. Serve ao manifesto (datas), à trava (hora de
///   abertura, sinal de vida) e a escolher nomes. Se andar para trás, os intervalos contam
///   como zero (nada é tido por abandonado por causa disso).
/// - [`instante`](Self::instante): relógio **monotônico**, que nunca anda para trás nem muda
///   com o ajuste da hora. Serve ao intervalo de sincronização do arquivo de recuperação.
/// - [`dormir`](Self::dormir): a espera entre as novas tentativas de renomear e apagar
///   arquivos (antivírus e indexadores seguram arquivos por instantes no Windows).
pub trait Relogio: Send + Sync + fmt::Debug {
    fn agora(&self) -> SystemTime;

    /// Tempo desde uma origem qualquer, que só anda para frente. O padrão deriva de
    /// [`agora`](Self::agora) (suficiente para os relógios falsos dos testes);
    /// [`RelogioSistema`] usa o relógio monotônico do sistema.
    fn instante(&self) -> Duration {
        self.agora()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
    }

    /// Espera `duracao`. O padrão dorme de verdade; os testes trocam por algo que só registra.
    fn dormir(&self, duracao: Duration) {
        std::thread::sleep(duracao);
    }
}

/// O relógio do sistema operacional.
#[derive(Clone, Copy, Debug, Default)]
pub struct RelogioSistema;

impl Relogio for RelogioSistema {
    fn agora(&self) -> SystemTime {
        SystemTime::now()
    }

    fn instante(&self) -> Duration {
        static ORIGEM: OnceLock<Instant> = OnceLock::new();
        ORIGEM.get_or_init(Instant::now).elapsed()
    }
}

/// Quem está abrindo o projeto: vai para a trava.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identidade {
    pub usuario: String,
    pub maquina: String,
    pub pid: u32,
}

impl Identidade {
    /// Identidade do processo atual: usuário de `USERNAME` (Windows) ou `USER`; máquina de
    /// `COMPUTERNAME` (Windows) ou `HOSTNAME`, ou do arquivo `/etc/hostname`; o pid do
    /// processo. O que faltar fica como texto vazio.
    pub fn do_sistema() -> Self {
        Self::de(
            |nome| std::env::var(nome).ok(),
            || std::fs::read_to_string("/etc/hostname").ok(),
            std::process::id(),
        )
    }

    /// Monta a identidade com as fontes injetadas (variáveis de ambiente e leitura de
    /// `/etc/hostname`). Valores só com espaços contam como ausentes.
    pub fn de(
        variavel: impl Fn(&str) -> Option<String>,
        ler_hostname: impl FnOnce() -> Option<String>,
        pid: u32,
    ) -> Self {
        let limpo = |v: Option<String>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        let usuario = limpo(variavel("USERNAME"))
            .or_else(|| limpo(variavel("USER")))
            .unwrap_or_default();
        let maquina = limpo(variavel("COMPUTERNAME"))
            .or_else(|| limpo(variavel("HOSTNAME")))
            .or_else(|| limpo(ler_hostname()))
            .unwrap_or_default();
        Identidade {
            usuario,
            maquina,
            pid,
        }
    }

    /// Se a máquina é a mesma (sem diferenciar maiúsculas: o Windows não diferencia). Nome
    /// vazio nunca é "a mesma máquina".
    pub fn mesma_maquina(&self, maquina: &str) -> bool {
        !self.maquina.is_empty() && self.maquina.eq_ignore_ascii_case(maquina)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn vars(pares: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pares: Vec<(String, String)> = pares
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect();
        move |nome| {
            pares
                .iter()
                .find(|(n, _)| n == nome)
                .map(|(_, v)| v.clone())
        }
    }

    #[test]
    fn windows_tem_prioridade() {
        let id = Identidade::de(
            vars(&[
                ("USERNAME", "ana"),
                ("USER", "root"),
                ("COMPUTERNAME", "OFICINA-01"),
                ("HOSTNAME", "linux"),
            ]),
            || Some("arquivo".into()),
            42,
        );
        assert_eq!(
            id,
            Identidade {
                usuario: "ana".into(),
                maquina: "OFICINA-01".into(),
                pid: 42
            }
        );
    }

    #[test]
    fn linux_e_alternativa_do_hostname() {
        let id = Identidade::de(
            vars(&[("USER", "bia"), ("HOSTNAME", " ")]),
            || Some("bancada\n".into()),
            7,
        );
        assert_eq!(id.usuario, "bia");
        assert_eq!(id.maquina, "bancada");
        let nada = Identidade::de(vars(&[]), || None, 1);
        assert_eq!(nada.usuario, "");
        assert_eq!(nada.maquina, "");
    }

    #[test]
    fn mesma_maquina_sem_diferenciar_maiusculas() {
        let id = Identidade::de(vars(&[("COMPUTERNAME", "Oficina")]), || None, 1);
        assert!(id.mesma_maquina("OFICINA"));
        assert!(!id.mesma_maquina("outra"));
        let sem = Identidade::de(vars(&[]), || None, 1);
        assert!(!sem.mesma_maquina(""));
    }
}
