//! O espelho em memória e a fila de gravação do armazenamento do iPad (T0-c3). Sem web_sys: a
//! ponte com o worker de OPFS fica em [`crate::opfs`], e aqui só se decide a ordem e o número de
//! cada operação.
//!
//! - As leituras saem do espelho (um [`ArmazenamentoMemoria`]), então são síncronas, como o trait
//!   pede. Uma gravação altera o espelho na hora e entra na fila com um número.
//! - Cada operação vai para a [`Saida`] com o seu número; o worker responde com o número quando
//!   a operação está no aparelho. Pendentes = as que ainda não responderam.
//! - Com a posse do projeto em outra aba, a guarda fica só de leitura: qualquer gravação falha
//!   com `PermissionDenied` antes de mexer no espelho.

use std::collections::BTreeMap;
use std::fmt;
use std::io;

use arquivo::{Armazenamento, ArmazenamentoMemoria};

/// O que a tela precisa saber sobre a gravação: quantas operações faltam e o último erro.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Situacao {
    pub pendentes: u64,
    pub erro: Option<String>,
}

/// Uma operação de gravação no aparelho.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operacao {
    /// Troca o arquivo inteiro (tudo-ou-nada).
    Gravar { nome: String, bytes: Vec<u8> },
    /// Acrescenta no fim (diário).
    Acrescentar { nome: String, bytes: Vec<u8> },
    /// Apaga o arquivo (inexistente não é erro).
    Apagar { nome: String },
}

/// Para onde vão as operações: o worker de OPFS no navegador, uma lista nos testes.
pub trait Saida: fmt::Debug {
    /// Envia a operação de número `n`. `Err` quer dizer que nem chegou ao worker.
    fn enviar(&self, n: u64, operacao: &Operacao) -> Result<(), String>;
}

/// Contagem das operações: `ultimo` é o número da última enfileirada; `confirmadas` as que já
/// responderam (com sucesso ou erro).
#[derive(Debug, Default)]
struct Fila {
    ultimo: u64,
    confirmadas: u64,
    erro: Option<String>,
}

impl Fila {
    fn pendentes(&self) -> u64 {
        self.ultimo - self.confirmadas
    }

    fn confirmar(&mut self, n: u64) {
        self.confirmadas = self.confirmadas.max(n.min(self.ultimo));
    }

    fn falhar(&mut self, n: u64, motivo: String) {
        self.confirmar(n);
        self.erro = Some(motivo);
    }
}

/// O espelho e a fila. Implementa [`Armazenamento`]: é o que o `arquivo` usa, por meio de
/// [`crate::opfs::ArmazenamentoOpfs`].
pub struct Guarda {
    espelho: ArmazenamentoMemoria,
    /// Data (em ms) da última gravação de cada arquivo, para a lista de projetos.
    datas: BTreeMap<String, f64>,
    fila: Fila,
    somente_leitura: bool,
    agora: Box<dyn Fn() -> f64>,
    saida: Box<dyn Saida>,
}

impl fmt::Debug for Guarda {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Guarda")
            .field("espelho", &self.espelho)
            .field("datas", &self.datas)
            .field("fila", &self.fila)
            .field("somente_leitura", &self.somente_leitura)
            .field("saida", &self.saida)
            .finish_non_exhaustive()
    }
}

impl Guarda {
    /// Uma guarda vazia que manda as operações para `saida`. `agora` dá a data em ms.
    pub fn nova(saida: Box<dyn Saida>, agora: Box<dyn Fn() -> f64>) -> Self {
        Guarda {
            espelho: ArmazenamentoMemoria::default(),
            datas: BTreeMap::new(),
            fila: Fila::default(),
            somente_leitura: false,
            agora,
            saida,
        }
    }

    /// Põe no espelho um arquivo que já está no aparelho (carga na abertura). Não entra na fila.
    pub fn carregar(&mut self, nome: &str, bytes: &[u8], data: f64) -> io::Result<()> {
        self.espelho.gravar(nome, bytes)?;
        self.datas.insert(nome.to_owned(), data);
        Ok(())
    }

    /// Liga ou desliga a leitura apenas (a posse do projeto está com outra aba).
    pub fn definir_somente_leitura(&mut self, valor: bool) {
        self.somente_leitura = valor;
    }

    pub fn somente_leitura(&self) -> bool {
        self.somente_leitura
    }

    /// A operação de número `n` chegou ao aparelho.
    pub fn confirmar(&mut self, n: u64) {
        self.fila.confirmar(n);
    }

    /// A operação de número `n` falhou no aparelho.
    pub fn falhar(&mut self, n: u64, motivo: String) {
        self.fila.falhar(n, motivo);
    }

    pub fn situacao(&self) -> Situacao {
        Situacao {
            pendentes: self.fila.pendentes(),
            erro: self.fila.erro.clone(),
        }
    }

    /// A data da última gravação do arquivo (ms), se ele está guardado.
    pub fn data_de(&self, nome: &str) -> Option<f64> {
        self.datas.get(nome).copied()
    }

    fn recusar_se_somente_leitura(&self) -> io::Result<()> {
        if self.somente_leitura {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "o projeto está aberto em outra janela; aqui ele é só de leitura",
            ))
        } else {
            Ok(())
        }
    }

    fn enviar(&mut self, operacao: Operacao) {
        self.fila.ultimo += 1;
        let n = self.fila.ultimo;
        if let Err(motivo) = self.saida.enviar(n, &operacao) {
            self.fila.falhar(n, motivo);
        }
    }
}

impl Armazenamento for Guarda {
    fn ler(&self, nome: &str) -> io::Result<Option<Vec<u8>>> {
        self.espelho.ler(nome)
    }

    fn gravar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        self.recusar_se_somente_leitura()?;
        self.espelho.gravar(nome, bytes)?;
        self.datas.insert(nome.to_owned(), (self.agora)());
        self.enviar(Operacao::Gravar {
            nome: nome.to_owned(),
            bytes: bytes.to_vec(),
        });
        Ok(())
    }

    fn acrescentar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        self.recusar_se_somente_leitura()?;
        self.espelho.acrescentar(nome, bytes)?;
        self.datas.insert(nome.to_owned(), (self.agora)());
        self.enviar(Operacao::Acrescentar {
            nome: nome.to_owned(),
            bytes: bytes.to_vec(),
        });
        Ok(())
    }

    fn apagar(&mut self, nome: &str) -> io::Result<()> {
        self.recusar_se_somente_leitura()?;
        self.espelho.apagar(nome)?;
        self.datas.remove(nome);
        self.enviar(Operacao::Apagar {
            nome: nome.to_owned(),
        });
        Ok(())
    }

    fn listar(&self) -> io::Result<Vec<String>> {
        self.espelho.listar()
    }
}

#[cfg(test)]
mod testes {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// Saída de teste: guarda as operações numa lista compartilhada, e pode recusar envios.
    #[derive(Clone, Debug, Default)]
    struct Gravada {
        enviadas: Rc<RefCell<Vec<(u64, Operacao)>>>,
        recusar: Rc<RefCell<bool>>,
    }

    impl Saida for Gravada {
        fn enviar(&self, n: u64, operacao: &Operacao) -> Result<(), String> {
            if *self.recusar.borrow() {
                return Err("canal fechado".into());
            }
            self.enviadas.borrow_mut().push((n, operacao.clone()));
            Ok(())
        }
    }

    fn guarda() -> (Guarda, Gravada) {
        let saida = Gravada::default();
        let g = Guarda::nova(Box::new(saida.clone()), Box::new(|| 42.0));
        (g, saida)
    }

    #[test]
    fn gravar_vai_ao_espelho_e_a_saida_com_numero() {
        let (mut g, saida) = guarda();
        g.gravar("obra.axarq", b"um").unwrap();
        g.gravar("obra.axarq", b"dois").unwrap();
        assert_eq!(g.ler("obra.axarq").unwrap(), Some(b"dois".to_vec()));
        let enviadas = saida.enviadas.borrow();
        assert_eq!(enviadas.len(), 2);
        assert_eq!(enviadas[0].0, 1);
        assert_eq!(enviadas[1].0, 2);
        assert_eq!(
            enviadas[1].1,
            Operacao::Gravar {
                nome: "obra.axarq".into(),
                bytes: b"dois".to_vec()
            }
        );
        assert_eq!(g.data_de("obra.axarq"), Some(42.0));
    }

    #[test]
    fn pendentes_zeram_quando_o_worker_confirma_em_ordem() {
        let (mut g, _saida) = guarda();
        g.gravar("a.axarq", b"1").unwrap();
        g.acrescentar("a.recuperacao", b"2\n").unwrap();
        assert_eq!(g.situacao().pendentes, 2);
        g.confirmar(1);
        assert_eq!(g.situacao().pendentes, 1);
        g.confirmar(2);
        assert_eq!(
            g.situacao(),
            Situacao {
                pendentes: 0,
                erro: None
            }
        );
    }

    #[test]
    fn confirmacao_repetida_ou_alem_do_fim_nao_conta_a_mais() {
        let (mut g, _saida) = guarda();
        g.gravar("a.axarq", b"1").unwrap();
        g.confirmar(1);
        g.confirmar(1);
        g.confirmar(9);
        assert_eq!(g.situacao().pendentes, 0);
    }

    #[test]
    fn falha_do_worker_fica_na_situacao_e_nao_pendura() {
        let (mut g, _saida) = guarda();
        g.gravar("a.axarq", b"1").unwrap();
        g.falhar(1, "cota cheia".into());
        assert_eq!(
            g.situacao(),
            Situacao {
                pendentes: 0,
                erro: Some("cota cheia".into())
            }
        );
    }

    #[test]
    fn envio_recusado_conta_como_falha_imediata() {
        let (mut g, saida) = guarda();
        *saida.recusar.borrow_mut() = true;
        g.gravar("a.axarq", b"1").unwrap();
        // O espelho já tem o conteúdo (a leitura da sessão vale), mas nada fica pendente.
        assert_eq!(g.ler("a.axarq").unwrap(), Some(b"1".to_vec()));
        assert_eq!(
            g.situacao(),
            Situacao {
                pendentes: 0,
                erro: Some("canal fechado".into())
            }
        );
    }

    #[test]
    fn somente_leitura_recusa_sem_mexer_no_espelho_nem_na_fila() {
        let (mut g, saida) = guarda();
        g.carregar("a.axarq", b"antigo", 1.0).unwrap();
        g.definir_somente_leitura(true);
        for r in [
            g.gravar("a.axarq", b"novo").map(|_| ()),
            g.acrescentar("a.recuperacao", b"x").map(|_| ()),
            g.apagar("a.axarq").map(|_| ()),
        ] {
            assert_eq!(r.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
        assert_eq!(g.ler("a.axarq").unwrap(), Some(b"antigo".to_vec()));
        assert!(saida.enviadas.borrow().is_empty());
        assert_eq!(g.situacao().pendentes, 0);
    }

    #[test]
    fn carga_inicial_nao_entra_na_fila() {
        let (mut g, saida) = guarda();
        g.carregar("obra.axarq", b"bytes", 7.0).unwrap();
        assert!(saida.enviadas.borrow().is_empty());
        assert_eq!(g.situacao().pendentes, 0);
        assert_eq!(g.data_de("obra.axarq"), Some(7.0));
        assert_eq!(g.listar().unwrap(), vec!["obra.axarq".to_owned()]);
    }

    #[test]
    fn acrescentar_junta_no_espelho_e_na_saida() {
        let (mut g, saida) = guarda();
        g.acrescentar("d.recuperacao", b"um\n").unwrap();
        g.acrescentar("d.recuperacao", b"dois\n").unwrap();
        assert_eq!(
            g.ler("d.recuperacao").unwrap(),
            Some(b"um\ndois\n".to_vec())
        );
        assert!(matches!(
            saida.enviadas.borrow()[1].1,
            Operacao::Acrescentar { .. }
        ));
    }

    #[test]
    fn apagar_some_do_espelho_e_vai_a_saida() {
        let (mut g, saida) = guarda();
        g.carregar("a.axarq", b"1", 1.0).unwrap();
        g.apagar("a.axarq").unwrap();
        assert_eq!(g.ler("a.axarq").unwrap(), None);
        assert_eq!(g.data_de("a.axarq"), None);
        assert_eq!(
            saida.enviadas.borrow()[0].1,
            Operacao::Apagar {
                nome: "a.axarq".into()
            }
        );
    }

    #[test]
    fn nome_invalido_nao_chega_a_fila() {
        let (mut g, saida) = guarda();
        assert!(g.gravar("../x", b"1").is_err());
        assert!(g.gravar("a/b", b"1").is_err());
        assert!(saida.enviadas.borrow().is_empty());
        assert_eq!(g.situacao().pendentes, 0);
    }
}
