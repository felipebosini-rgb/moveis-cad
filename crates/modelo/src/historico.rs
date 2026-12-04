//! Histórico de desfazer e refazer, em memória enquanto o projeto está aberto.

use std::collections::VecDeque;

use crate::erro::Erro;
use crate::projeto::Projeto;
use crate::registro::Registro;

/// Limite padrão de passos de desfazer.
pub const LIMITE_PADRAO: usize = 200;

/// Pilhas de desfazer e refazer feitas de [`Registro`]s. Só em memória (não é gravado);
/// navegar a câmera e selecionar não entram aqui.
///
/// # Grupos
///
/// Uma ação feita de várias transações (o arrasto: uma transação por movimento do mouse)
/// vira **um passo só, com o nome do grupo**:
///
/// ```text
/// historico.iniciar_grupo("Mover balcão");
/// // a cada movimento: let (_, r) = projeto.transacao(...)?; historico.registrar_no_grupo(r)?;
/// historico.encerrar_grupo();
/// ```
///
/// Os registros do grupo são fundidos entre si ([`Registro::fundir`], que confere que cada um
/// continua o anterior), nunca com o passo anterior ao grupo, mesmo que o primeiro registro
/// seja vazio ou que o grupo comece logo depois de um desfazer. Grupo que termina sem mudar
/// nada não vira passo. Enquanto o grupo está aberto ele já conta como o próximo passo a
/// desfazer; `registrar`, `desfazer` e `refazer` encerram o grupo aberto antes de agir.
#[derive(Clone, Debug)]
pub struct Historico {
    desfazer: VecDeque<Registro>,
    refazer: Vec<Registro>,
    limite: usize,
    /// O grupo aberto, com os registros já fundidos.
    grupo: Option<Registro>,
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
            grupo: None,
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
    /// refazer; passando do limite, o passo mais antigo é descartado. Encerra o grupo aberto,
    /// se houver, antes.
    pub fn registrar(&mut self, registro: Registro) {
        self.encerrar_grupo();
        if registro.e_vazio() {
            return;
        }
        self.refazer.clear();
        self.empilhar(registro);
    }

    /// Abre um grupo: os registros passados a [`registrar_no_grupo`](Self::registrar_no_grupo)
    /// até [`encerrar_grupo`](Self::encerrar_grupo) viram um passo só, com este nome. Se já
    /// havia grupo aberto, ele é encerrado antes.
    pub fn iniciar_grupo(&mut self, nome: impl Into<String>) {
        self.encerrar_grupo();
        self.grupo = Some(Registro::vazio(nome));
    }

    /// Junta o registro ao grupo aberto. Registro vazio é ignorado; o primeiro registro não
    /// vazio limpa a pilha de refazer. Sem grupo aberto, é o mesmo que
    /// [`registrar`](Self::registrar).
    ///
    /// Se o registro não continua o grupo (o "antes" de algum objeto não é o "depois" do
    /// grupo, por exemplo porque outra transação mudou o objeto no meio do arrasto), devolve
    /// [`Erro::RegistrosDesconexos`] e o histórico fica como estava; o projeto já mudou, e
    /// quem chama decide (por exemplo encerrar o grupo e registrar este como passo próprio).
    pub fn registrar_no_grupo(&mut self, registro: Registro) -> Result<(), Erro> {
        let Some(grupo) = &mut self.grupo else {
            self.registrar(registro);
            return Ok(());
        };
        if registro.e_vazio() {
            return Ok(());
        }
        grupo.fundir(registro)?;
        self.refazer.clear();
        Ok(())
    }

    /// Fecha o grupo aberto: se ele mudou alguma coisa, vira um passo. Sem grupo aberto, não
    /// faz nada.
    pub fn encerrar_grupo(&mut self) {
        if let Some(grupo) = self.grupo.take()
            && !grupo.e_vazio()
        {
            self.empilhar(grupo);
        }
    }

    /// Nome do grupo aberto, se houver.
    pub fn grupo_aberto(&self) -> Option<&str> {
        self.grupo.as_ref().map(|g| g.nome.as_str())
    }

    pub fn pode_desfazer(&self) -> bool {
        self.passos_desfazer() > 0
    }

    pub fn pode_refazer(&self) -> bool {
        !self.refazer.is_empty()
    }

    /// Quantidade de passos que podem ser desfeitos (o grupo aberto que já mudou algo conta
    /// como um, até o limite).
    pub fn passos_desfazer(&self) -> usize {
        let grupo = usize::from(self.grupo.as_ref().is_some_and(|g| !g.e_vazio()));
        (self.desfazer.len() + grupo).min(self.limite)
    }

    /// Quantidade de passos que podem ser refeitos.
    pub fn passos_refazer(&self) -> usize {
        self.refazer.len()
    }

    /// Nome do passo que `desfazer` desfaria.
    pub fn proximo_desfazer(&self) -> Option<&str> {
        if self.limite == 0 {
            return None;
        }
        match &self.grupo {
            Some(g) if !g.e_vazio() => Some(g.nome.as_str()),
            _ => self.desfazer.back().map(|r| r.nome.as_str()),
        }
    }

    /// Nome do passo que `refazer` refaria.
    pub fn proximo_refazer(&self) -> Option<&str> {
        self.refazer.last().map(|r| r.nome.as_str())
    }

    /// Desfaz o último passo. Devolve o [`Registro`] **efetivamente aplicado** ao projeto (o
    /// inverso do passo, com o nome do passo em [`Registro::nome`]), ou `None` se não havia o
    /// que desfazer. Quem salva o trabalho aos poucos (o arquivo de recuperação do pacote
    /// `arquivo`) entrega este registro, não o passo original. Se o projeto não estiver no
    /// estado esperado, nada muda e o passo continua na pilha. Encerra o grupo aberto antes.
    pub fn desfazer(&mut self, projeto: &mut Projeto) -> Result<Option<Registro>, Erro> {
        self.encerrar_grupo();
        let Some(registro) = self.desfazer.pop_back() else {
            return Ok(None);
        };
        match projeto.aplicar(&registro.inverso()) {
            Ok(aplicado) => {
                self.refazer.push(registro);
                Ok(Some(aplicado))
            }
            Err(e) => {
                self.desfazer.push_back(registro);
                Err(e)
            }
        }
    }

    /// Refaz o último passo desfeito. Devolve o [`Registro`] **efetivamente aplicado** ao
    /// projeto (com o nome do passo em [`Registro::nome`]), ou `None` se não havia o que
    /// refazer. Se o projeto não estiver no estado esperado, nada muda. Respeita o limite:
    /// passando dele, o passo mais antigo de desfazer é descartado. Encerra o grupo aberto
    /// antes (um grupo que mudou algo limpa a pilha de refazer, e então não há o que refazer).
    pub fn refazer(&mut self, projeto: &mut Projeto) -> Result<Option<Registro>, Erro> {
        self.encerrar_grupo();
        let Some(registro) = self.refazer.pop() else {
            return Ok(None);
        };
        match projeto.aplicar(&registro) {
            Ok(aplicado) => {
                self.empilhar(registro);
                Ok(Some(aplicado))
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
        self.grupo = None;
    }

    /// Põe o passo no topo de desfazer e corta pelo limite.
    fn empilhar(&mut self, registro: Registro) {
        self.desfazer.push_back(registro);
        self.cortar();
    }

    fn cortar(&mut self) {
        while self.desfazer.len() > self.limite {
            self.desfazer.pop_front();
        }
    }
}
