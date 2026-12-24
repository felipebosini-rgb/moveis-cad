//! O espelho em memória e a fila de gravação do armazenamento do iPad (T0-c3). Sem web_sys: a
//! ponte com o worker de OPFS fica em [`crate::opfs`], e aqui se decide o que pode ser gravado, a
//! ordem e o número de cada operação.
//!
//! - O espelho (um [`ArmazenamentoMemoria`]) tem só os arquivos das bases que esta aba tem em posse.
//!   Eles entram depois que o worker concede a posse ([`Guarda::abrir_base`]), para a leitura
//!   sair do aparelho e não de uma foto velha de outra aba. As leituras saem dele.
//! - Uma gravação só passa se a base tem posse nesta aba: de escrita, ou `PermissionDenied` (outra
//!   janela tem o projeto e aqui ele é só de leitura).
//! - Cada operação entra na fila com um número, e conta como pendente desde então. O worker
//!   confirma o número quando a operação está no aparelho.
//! - A primeira falha (do worker, ou do envio) **para a guarda**: `erro` fica preenchido e toda
//!   gravação seguinte devolve `Err`. O worker também recusa o que vem depois, então o disco fica
//!   num prefixo das operações, que o diário sabe recuperar. Só recarregar a página desfaz isso.

use std::collections::BTreeMap;
use std::fmt;
use std::io;

use arquivo::{Armazenamento, ArmazenamentoMemoria, validar_nome_local};

use crate::projetos::base_do_arquivo;

/// O que a tela precisa saber sobre a gravação: quantas operações ainda não chegaram ao aparelho e,
/// se a gravação parou, o motivo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Situacao {
    pub pendentes: u64,
    pub erro: Option<String>,
}

/// `true` se a operação de número `ultima` de uma aba ainda não está no aparelho: o worker não a
/// confirmou (`confirmadas` é o número da última confirmada, em ordem).
pub fn sem_confirmacao(ultima: u64, confirmadas: u64) -> bool {
    ultima > confirmadas
}

/// `true` se a alteração de uma aba só existe na memória: a gravação parou (`parou`) e a aba tem
/// alteração não salva, ou uma operação que o aparelho não confirmou. Sem a parada, a operação ainda
/// não confirmada está a caminho (o rodapé diz "Guardando…") e não conta como só na memória.
pub fn so_na_memoria(
    parou: bool,
    alteracao_nao_salva: bool,
    ultima: u64,
    confirmadas: u64,
) -> bool {
    parou && (alteracao_nao_salva || sem_confirmacao(ultima, confirmadas))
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

/// Contagem das operações: `ultimo` é o número da última enfileirada; `confirmadas`, as que o
/// worker confirmou. `erro` guarda a primeira falha (e para tudo depois dela).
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
}

/// O espelho e a fila. Implementa [`Armazenamento`]: é o que o `arquivo` usa, por meio de
/// [`crate::opfs::ArmazenamentoOpfs`].
pub struct Guarda {
    espelho: ArmazenamentoMemoria,
    /// As bases com posse nesta aba: `true` se podem ser escritas, `false` se só lidas.
    posses: BTreeMap<String, bool>,
    fila: Fila,
    saida: Box<dyn Saida>,
}

impl fmt::Debug for Guarda {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Guarda")
            .field("espelho", &self.espelho)
            .field("posses", &self.posses)
            .field("fila", &self.fila)
            .field("saida", &self.saida)
            .finish_non_exhaustive()
    }
}

impl Guarda {
    /// Uma guarda vazia (sem posse nenhuma) que manda as operações para `saida`.
    pub fn nova(saida: Box<dyn Saida>) -> Self {
        Guarda {
            espelho: ArmazenamentoMemoria::default(),
            posses: BTreeMap::new(),
            fila: Fila::default(),
            saida,
        }
    }

    /// Dá a posse da base a esta aba, com os arquivos dela (lidos do aparelho depois da posse). Se
    /// a base já tinha arquivos no espelho, eles saem antes. `escreve` é `false` quando outra aba
    /// tem o projeto: aí os arquivos servem só para ler.
    pub fn abrir_base(&mut self, base: &str, escreve: bool, arquivos: &[(String, Vec<u8>)]) {
        self.limpar_base(base);
        for (nome, bytes) in arquivos {
            if base_do_arquivo(nome) == base {
                // Um nome que o espelho recusa não deveria existir no OPFS: fica de fora.
                let _ = self.espelho.gravar(nome, bytes);
            }
        }
        self.posses.insert(base.to_owned(), escreve);
    }

    /// Solta a base: os arquivos dela saem do espelho e a posse acaba. As operações que já estão
    /// na fila continuam valendo (o worker as faz antes de soltar o lock).
    pub fn fechar_base(&mut self, base: &str) {
        self.limpar_base(base);
        self.posses.remove(base);
    }

    /// Põe um arquivo no espelho sem enfileirar nada: para conferir um temporário antes de trocá-lo
    /// pelo definitivo (ver [`crate::tela`]).
    pub fn espelhar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        self.espelho.gravar(nome, bytes)
    }

    /// A operação de número `n` chegou ao aparelho.
    pub fn confirmar(&mut self, n: u64) {
        self.fila.confirmar(n);
    }

    /// A gravação parou: `motivo` fica na situação e nada mais é gravado. Só a primeira falha conta.
    pub fn falhar(&mut self, motivo: String) {
        self.fila.erro.get_or_insert(motivo);
    }

    /// O motivo da parada, se a gravação parou.
    pub fn erro(&self) -> Option<&str> {
        self.fila.erro.as_deref()
    }

    pub fn situacao(&self) -> Situacao {
        Situacao {
            pendentes: self.fila.pendentes(),
            erro: self.fila.erro.clone(),
        }
    }

    /// O número da última operação enfileirada (0 se nenhuma). Uma aba guarda o número da sua última
    /// operação, para saber se o aparelho já confirmou o que ela mandou.
    pub fn ultima(&self) -> u64 {
        self.fila.ultimo
    }

    /// O número da última operação que o aparelho confirmou (as anteriores também estão no aparelho).
    pub fn confirmadas(&self) -> u64 {
        self.fila.confirmadas
    }

    fn limpar_base(&mut self, base: &str) {
        let nomes: Vec<String> = self
            .espelho
            .listar()
            .unwrap_or_default()
            .into_iter()
            .filter(|nome| base_do_arquivo(nome) == base)
            .collect();
        for nome in nomes {
            let _ = self.espelho.apagar(&nome);
        }
    }

    /// Recusa a gravação de `nome` antes de qualquer coisa: nome inválido, guarda parada, ou base
    /// sem posse de escrita nesta aba.
    fn recusar(&self, nome: &str) -> io::Result<()> {
        validar_nome_local(nome)?;
        if let Some(motivo) = &self.fila.erro {
            return Err(io::Error::other(format!(
                "o armazenamento parou ({motivo}); exporte o projeto antes de recarregar"
            )));
        }
        match self.posses.get(base_do_arquivo(nome)) {
            Some(true) => Ok(()),
            Some(false) => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "o projeto está aberto em outra janela; aqui ele é só de leitura",
            )),
            None => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "o projeto não está aberto nesta aba",
            )),
        }
    }

    /// Envia a operação. Se o envio falha, a guarda para e a chamada devolve `Err`: o espelho não
    /// muda, então ele continua igual ao que o aparelho recebeu.
    fn enviar(&mut self, operacao: &Operacao) -> io::Result<()> {
        self.fila.ultimo += 1;
        let n = self.fila.ultimo;
        if let Err(motivo) = self.saida.enviar(n, operacao) {
            self.falhar(format!("o navegador não aceitou a gravação ({motivo})"));
            return Err(io::Error::other(self.fila.erro.clone().unwrap_or_default()));
        }
        Ok(())
    }
}

impl Armazenamento for Guarda {
    fn ler(&self, nome: &str) -> io::Result<Option<Vec<u8>>> {
        self.espelho.ler(nome)
    }

    fn gravar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        self.recusar(nome)?;
        self.enviar(&Operacao::Gravar {
            nome: nome.to_owned(),
            bytes: bytes.to_vec(),
        })?;
        self.espelho.gravar(nome, bytes)
    }

    fn acrescentar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        self.recusar(nome)?;
        self.enviar(&Operacao::Acrescentar {
            nome: nome.to_owned(),
            bytes: bytes.to_vec(),
        })?;
        self.espelho.acrescentar(nome, bytes)
    }

    fn apagar(&mut self, nome: &str) -> io::Result<()> {
        self.recusar(nome)?;
        self.enviar(&Operacao::Apagar {
            nome: nome.to_owned(),
        })?;
        self.espelho.apagar(nome)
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

    /// Uma guarda com a base `obra` em posse de escrita, e a saída de teste.
    fn guarda() -> (Guarda, Gravada) {
        let saida = Gravada::default();
        let mut g = Guarda::nova(Box::new(saida.clone()));
        g.abrir_base("obra", true, &[]);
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
    }

    #[test]
    fn pendente_conta_desde_que_entra_na_fila() {
        // "Guardando…" tem de aparecer enquanto o worker ainda não respondeu (E).
        let (mut g, _saida) = guarda();
        assert_eq!(g.situacao().pendentes, 0);
        g.gravar("obra.axarq", b"1").unwrap();
        assert_eq!(g.situacao().pendentes, 1);
        g.acrescentar("obra.recuperacao", b"2\n").unwrap();
        assert_eq!(g.situacao().pendentes, 2);
    }

    #[test]
    fn pendentes_zeram_quando_o_worker_confirma_em_ordem() {
        let (mut g, _saida) = guarda();
        g.gravar("obra.axarq", b"1").unwrap();
        g.acrescentar("obra.recuperacao", b"2\n").unwrap();
        g.confirmar(1);
        assert_eq!(g.situacao().pendentes, 1);
        g.confirmar(2);
        assert_eq!(g.situacao(), Situacao::default());
    }

    #[test]
    fn confirmacao_repetida_ou_alem_do_fim_nao_conta_a_mais() {
        let (mut g, _saida) = guarda();
        g.gravar("obra.axarq", b"1").unwrap();
        g.confirmar(1);
        g.confirmar(1);
        g.confirmar(9);
        assert_eq!(g.situacao().pendentes, 0);
    }

    #[test]
    fn falha_do_worker_para_a_guarda_e_recusa_as_gravacoes_seguintes() {
        let (mut g, saida) = guarda();
        g.gravar("obra.axarq", b"1").unwrap();
        g.falhar("cota cheia".into());
        assert_eq!(g.situacao().erro.as_deref(), Some("cota cheia"));
        // Nenhuma gravação nova sai, e o espelho não muda.
        assert!(g.gravar("obra.axarq", b"2").is_err());
        assert!(g.acrescentar("obra.recuperacao", b"x").is_err());
        assert!(g.apagar("obra.axarq").is_err());
        assert_eq!(g.ler("obra.axarq").unwrap(), Some(b"1".to_vec()));
        assert_eq!(saida.enviadas.borrow().len(), 1);
        // Só a primeira falha fica no motivo.
        g.falhar("outra".into());
        assert_eq!(g.erro(), Some("cota cheia"));
    }

    #[test]
    fn envio_recusado_devolve_erro_e_nao_muda_o_espelho() {
        let (mut g, saida) = guarda();
        g.gravar("obra.axarq", b"antigo").unwrap();
        *saida.recusar.borrow_mut() = true;
        assert!(g.gravar("obra.axarq", b"novo").is_err());
        assert_eq!(g.ler("obra.axarq").unwrap(), Some(b"antigo".to_vec()));
        assert!(g.situacao().erro.unwrap().contains("canal fechado"));
    }

    #[test]
    fn sem_posse_de_escrita_recusa_sem_mexer_no_espelho_nem_na_fila() {
        let saida = Gravada::default();
        let mut g = Guarda::nova(Box::new(saida.clone()));
        g.abrir_base("obra", false, &[("obra.axarq".into(), b"antigo".to_vec())]);
        for r in [
            g.gravar("obra.axarq", b"novo"),
            g.acrescentar("obra.recuperacao", b"x"),
            g.apagar("obra.axarq"),
        ] {
            assert_eq!(r.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
        assert_eq!(g.ler("obra.axarq").unwrap(), Some(b"antigo".to_vec()));
        assert!(saida.enviadas.borrow().is_empty());
        assert_eq!(g.situacao(), Situacao::default());
    }

    #[test]
    fn armazenamento_parado_manda_exportar_antes_de_recarregar() {
        // D3: a alteração pode estar só na memória; recarregar a perderia, então o texto manda exportar.
        let (mut g, saida) = guarda();
        g.falhar("falha provocada".to_owned());
        let erro = g.gravar("obra.axarq", b"x").unwrap_err();
        let texto = erro.to_string();
        assert!(
            texto.contains("exporte o projeto antes de recarregar"),
            "{texto}"
        );
        assert!(!texto.contains("recarregue a página"), "{texto}");
        assert!(saida.enviadas.borrow().is_empty());
    }

    #[test]
    fn base_sem_posse_nenhuma_nao_grava() {
        let saida = Gravada::default();
        let mut g = Guarda::nova(Box::new(saida.clone()));
        let erro = g.gravar("outra.axarq", b"1").unwrap_err();
        assert_eq!(erro.kind(), io::ErrorKind::PermissionDenied);
        assert!(saida.enviadas.borrow().is_empty());
    }

    #[test]
    fn carga_da_base_nao_entra_na_fila_e_so_a_base_entra() {
        let saida = Gravada::default();
        let mut g = Guarda::nova(Box::new(saida.clone()));
        g.abrir_base(
            "obra",
            true,
            &[
                ("obra.axarq".into(), b"bytes".to_vec()),
                ("outra.axarq".into(), b"de outro".to_vec()),
            ],
        );
        assert!(saida.enviadas.borrow().is_empty());
        assert_eq!(g.situacao(), Situacao::default());
        assert_eq!(g.listar().unwrap(), vec!["obra.axarq".to_owned()]);
    }

    #[test]
    fn fechar_a_base_tira_o_espelho_e_a_posse() {
        let (mut g, _saida) = guarda();
        g.gravar("obra.axarq", b"1").unwrap();
        g.fechar_base("obra");
        assert_eq!(g.listar().unwrap(), Vec::<String>::new());
        assert!(g.gravar("obra.axarq", b"2").is_err());
    }

    #[test]
    fn abrir_de_novo_troca_o_espelho_da_base() {
        // O cenário de duas abas: a base já estava no espelho, e a posse é pedida de novo com os
        // bytes atuais do aparelho. Vale o que chegou agora, não a foto antiga.
        let (mut g, _saida) = guarda();
        g.gravar("obra.axarq", b"velho").unwrap();
        g.abrir_base("obra", true, &[("obra.axarq".into(), b"novo".to_vec())]);
        assert_eq!(g.ler("obra.axarq").unwrap(), Some(b"novo".to_vec()));
    }

    #[test]
    fn acrescentar_junta_no_espelho_e_na_saida() {
        let (mut g, saida) = guarda();
        g.acrescentar("obra.recuperacao", b"um\n").unwrap();
        g.acrescentar("obra.recuperacao", b"dois\n").unwrap();
        assert_eq!(
            g.ler("obra.recuperacao").unwrap(),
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
        g.gravar("obra.axarq", b"1").unwrap();
        g.apagar("obra.axarq").unwrap();
        assert_eq!(g.ler("obra.axarq").unwrap(), None);
        assert_eq!(
            saida.enviadas.borrow()[1].1,
            Operacao::Apagar {
                nome: "obra.axarq".into()
            }
        );
    }

    #[test]
    fn espelhar_nao_enfileira_nada() {
        let (mut g, saida) = guarda();
        g.espelhar("obra.axarq", b"temporario").unwrap();
        assert_eq!(g.ler("obra.axarq").unwrap(), Some(b"temporario".to_vec()));
        assert!(saida.enviadas.borrow().is_empty());
    }

    #[test]
    fn a_operacao_sem_confirmacao_e_a_que_passa_do_numero_confirmado() {
        assert!(!sem_confirmacao(0, 0));
        assert!(!sem_confirmacao(3, 3));
        assert!(
            !sem_confirmacao(2, 3),
            "confirmada antes do fim: nada pendente"
        );
        assert!(sem_confirmacao(4, 3));
    }

    #[test]
    fn so_na_memoria_exige_a_parada_e_alteracao_ou_operacao_nao_confirmada() {
        // Gravação boa: nada é só da memória, mesmo com operação a caminho.
        assert!(!so_na_memoria(false, true, 5, 3));
        assert!(!so_na_memoria(false, false, 5, 3));
        // Parada: alteração não salva conta, e operação não confirmada também.
        assert!(so_na_memoria(true, true, 0, 0));
        assert!(so_na_memoria(true, false, 5, 3));
        // Parada, mas tudo confirmado e salvo: nada a exportar.
        assert!(!so_na_memoria(true, false, 3, 3));
        assert!(!so_na_memoria(true, false, 0, 0));
    }

    #[test]
    fn ultima_e_confirmadas_acompanham_a_fila() {
        let (mut g, _saida) = guarda();
        assert_eq!((g.ultima(), g.confirmadas()), (0, 0));
        g.gravar("obra.axarq", b"1").unwrap();
        g.acrescentar("obra.recuperacao", b"2\n").unwrap();
        assert_eq!((g.ultima(), g.confirmadas()), (2, 0));
        g.confirmar(1);
        assert_eq!((g.ultima(), g.confirmadas()), (2, 1));
        // Uma recusa (envio falho) também conta como operação enfileirada, e nunca é confirmada.
        *_saida.recusar.borrow_mut() = true;
        assert!(g.gravar("obra.axarq", b"3").is_err());
        assert_eq!((g.ultima(), g.confirmadas()), (3, 1));
        assert!(sem_confirmacao(g.ultima(), g.confirmadas()));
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
