//! Histórico de desfazer e refazer, em memória enquanto o projeto está aberto.

use std::collections::VecDeque;

use crate::erro::Erro;
use crate::projeto::Projeto;
use crate::registro::Registro;

/// Limite padrão de passos de desfazer.
pub const LIMITE_PADRAO: usize = 200;

/// Pilhas de desfazer e refazer feitas de [`Registro`]s. Só em memória (não é gravado);
/// navegar a câmera e selecionar não entram aqui.
#[derive(Clone, Debug)]
pub struct Historico {
    desfazer: VecDeque<Registro>,
    refazer: Vec<Registro>,
    limite: usize,
}

impl Default for Historico {
    fn default() -> Self {
        Self::novo(LIMITE_PADRAO)
    }
}

impl Historico {
    /// Histórico vazio com o limite de passos dado (zero = não guarda nada).
    pub fn novo(limite: usize) -> Self {
        Historico {
            desfazer: VecDeque::new(),
            refazer: Vec::new(),
            limite,
        }
    }

    pub fn limite(&self) -> usize {
        self.limite
    }

    /// Muda o limite; se houver passos demais, os mais antigos são descartados.
    pub fn definir_limite(&mut self, limite: usize) {
        self.limite = limite;
        self.cortar();
    }

    /// Guarda um passo novo. Registro vazio é ignorado. Registrar algo novo limpa a pilha de
    /// refazer; passando do limite, o passo mais antigo é descartado.
    pub fn registrar(&mut self, registro: Registro) {
        if registro.e_vazio() {
            return;
        }
        self.refazer.clear();
        self.desfazer.push_back(registro);
        self.cortar();
    }

    /// Junta o registro ao último passo (por exemplo, cada movimento de um arrasto depois do
    /// primeiro). Sem passo anterior, registra normalmente. Se a junção anular o passo, ele
    /// some. Limpa a pilha de refazer.
    pub fn fundir_com_ultimo(&mut self, registro: Registro) {
        if registro.e_vazio() {
            return;
        }
        self.refazer.clear();
        match self.desfazer.back_mut() {
            Some(ultimo) => {
                ultimo.fundir(registro);
                if ultimo.e_vazio() {
                    self.desfazer.pop_back();
                }
            }
            None => self.registrar(registro),
        }
    }

    pub fn pode_desfazer(&self) -> bool {
        !self.desfazer.is_empty()
    }

    pub fn pode_refazer(&self) -> bool {
        !self.refazer.is_empty()
    }

    /// Quantidade de passos que podem ser desfeitos.
    pub fn passos_desfazer(&self) -> usize {
        self.desfazer.len()
    }

    /// Quantidade de passos que podem ser refeitos.
    pub fn passos_refazer(&self) -> usize {
        self.refazer.len()
    }

    /// Nome do passo que `desfazer` desfaria.
    pub fn proximo_desfazer(&self) -> Option<&str> {
        self.desfazer.back().map(|r| r.nome.as_str())
    }

    /// Nome do passo que `refazer` refaria.
    pub fn proximo_refazer(&self) -> Option<&str> {
        self.refazer.last().map(|r| r.nome.as_str())
    }

    /// Desfaz o último passo. Devolve o nome do passo, ou `None` se não havia o que
    /// desfazer. Se o projeto não estiver no estado esperado, nada muda e o passo continua
    /// na pilha.
    pub fn desfazer(&mut self, projeto: &mut Projeto) -> Result<Option<String>, Erro> {
        let Some(registro) = self.desfazer.pop_back() else {
            return Ok(None);
        };
        match projeto.aplicar(&registro.inverso()) {
            Ok(_) => {
                let nome = registro.nome.clone();
                self.refazer.push(registro);
                Ok(Some(nome))
            }
            Err(e) => {
                self.desfazer.push_back(registro);
                Err(e)
            }
        }
    }

    /// Refaz o último passo desfeito. Devolve o nome do passo, ou `None` se não havia o que
    /// refazer. Se o projeto não estiver no estado esperado, nada muda.
    pub fn refazer(&mut self, projeto: &mut Projeto) -> Result<Option<String>, Erro> {
        let Some(registro) = self.refazer.pop() else {
            return Ok(None);
        };
        match projeto.aplicar(&registro) {
            Ok(_) => {
                let nome = registro.nome.clone();
                self.desfazer.push_back(registro);
                Ok(Some(nome))
            }
            Err(e) => {
                self.refazer.push(registro);
                Err(e)
            }
        }
    }

    /// Esquece tudo (por exemplo, ao abrir outro projeto).
    pub fn limpar(&mut self) {
        self.desfazer.clear();
        self.refazer.clear();
    }

    fn cortar(&mut self) {
        while self.desfazer.len() > self.limite {
            self.desfazer.pop_front();
        }
    }
}
