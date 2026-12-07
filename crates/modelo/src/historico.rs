//! Histórico de desfazer e refazer, em memória enquanto o projeto está aberto.

use std::collections::VecDeque;

use crate::erro::Erro;
use crate::projeto::Projeto;
use crate::registro::Registro;

/// Limite padrão de passos de desfazer.
pub const LIMITE_PADRAO: usize = 200;

/// Limite padrão de memória da pilha de desfazer: 256 MiB (estimados, ver
/// [`Registro::bytes_estimados`]).
pub const LIMITE_BYTES_PADRAO: usize = 256 * 1024 * 1024;

/// Um passo guardado e o que ele pesa (estimado uma vez, quando entra na pilha).
#[derive(Clone, Debug)]
struct Passo {
    registro: Registro,
    bytes: usize,
    /// Identidade do passo (única no histórico; desfazer e refazer não a mudam).
    id: u64,
}

impl Passo {
    fn novo(registro: Registro, id: u64) -> Self {
        let bytes = registro.bytes_estimados();
        Passo {
            registro,
            bytes,
            id,
        }
    }
}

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
///
/// # Limites: passos e bytes
///
/// A pilha de desfazer tem **dois** limites, e vale o que estourar primeiro:
///
/// - **passos** ([`limite`](Self::limite), padrão [`LIMITE_PADRAO`] = 200);
/// - **memória** ([`limite_bytes`](Self::limite_bytes), padrão [`LIMITE_BYTES_PADRAO`] = 256 MiB):
///   cada passo pesa [`Registro::bytes_estimados`], estimado **uma vez**, quando entra na pilha.
///
/// Passando de qualquer um, os passos **mais antigos** são descartados (e só eles). Regras do
/// limite em bytes:
///
/// 1. nunca se descarta o **passo mais novo** (o próximo a desfazer): um passo sozinho maior que
///    o limite continua aceito, e leva consigo o descarte de **todos os anteriores** (a pilha fica
///    com ele só). A memória então passa do limite pelo tamanho desse passo; é a escolha de
///    não perder o trabalho que o usuário acabou de fazer (desfazer o último passo sempre
///    funciona);
/// 2. o **grupo aberto** não conta nem é descartado: só entra na conta quando se encerra e vira
///    passo (um arrasto de mil movimentos pesa o que a diferença fundida pesa, não mil vezes);
/// 3. a pilha de **refazer** não entra na conta: ela só tem passos que saíram da de desfazer, que
///    já respeitava o limite, e é esvaziada ao registrar algo novo. Por isso desfazer + refazer
///    nunca passam do que a pilha de desfazer já pesou. (Baixar o limite com
///    [`definir_limite_bytes`](Self::definir_limite_bytes) só corta a de desfazer.)
///
/// Quantos passos o limite em bytes já levou fica em
/// [`passos_descartados_por_memoria`](Self::passos_descartados_por_memoria), para a tela avisar
/// "o histórico foi cortado". O histórico não é gravado no `.axarq`.
#[derive(Clone, Debug)]
pub struct Historico {
    desfazer: VecDeque<Passo>,
    refazer: Vec<Passo>,
    limite: usize,
    limite_bytes: usize,
    /// Soma dos `bytes` de `desfazer` (mantida junto, nunca recalculada).
    bytes_desfazer: usize,
    /// Soma dos `bytes` de `refazer`.
    bytes_refazer: usize,
    /// Passos que o limite em bytes já descartou (não conta o corte por número de passos).
    descartados_por_memoria: usize,
    /// O grupo aberto, com os registros já fundidos.
    grupo: Option<Registro>,
    /// Próxima identidade de passo (só cresce; ver [`Historico::id_do_topo`]).
    proximo_id: u64,
}

impl Default for Historico {
    fn default() -> Self {
        Self::novo(LIMITE_PADRAO)
    }
}

impl Historico {
    /// Histórico vazio com o limite de passos dado (zero = não guarda nada) e o limite de bytes
    /// padrão ([`LIMITE_BYTES_PADRAO`]).
    pub fn novo(limite: usize) -> Self {
        Self::com_limites(limite, LIMITE_BYTES_PADRAO)
    }

    /// Histórico vazio com o limite de passos e o de bytes dados. Bytes zero: guarda só o passo
    /// mais novo (ver as regras do limite em bytes na descrição do tipo).
    pub fn com_limites(limite: usize, limite_bytes: usize) -> Self {
        Historico {
            desfazer: VecDeque::new(),
            refazer: Vec::new(),
            limite,
            limite_bytes,
            bytes_desfazer: 0,
            bytes_refazer: 0,
            descartados_por_memoria: 0,
            grupo: None,
            proximo_id: 0,
        }
    }

    /// A identidade do passo que `desfazer` desfaria agora, ou `None` se não há passo (ou se há
    /// um grupo aberto que já mudou algo, que ainda não é um passo). A identidade é única no
    /// histórico e **não muda** com desfazer e refazer: quem guarda o que um fluxo gravou (a
    /// planta, num comando de vários passos) confere por ela se o topo ainda é seu, mesmo que
    /// outro caminho (a barra, a vista 3D) tenha desfeito ou refeito passos no meio.
    pub fn id_do_topo(&self) -> Option<u64> {
        if self.limite == 0 || self.grupo.as_ref().is_some_and(|g| !g.e_vazio()) {
            return None;
        }
        self.desfazer.back().map(|p| p.id)
    }

    /// O limite de memória da pilha de desfazer, em bytes estimados.
    pub fn limite_bytes(&self) -> usize {
        self.limite_bytes
    }

    /// Muda o limite de memória; se a pilha de desfazer passar dele, os passos mais antigos são
    /// descartados (o mais novo fica sempre). `usize::MAX` desliga o limite em bytes.
    pub fn definir_limite_bytes(&mut self, limite_bytes: usize) {
        self.limite_bytes = limite_bytes;
        self.cortar();
    }

    /// Memória estimada dos passos de desfazer, em bytes (sem o grupo aberto).
    pub fn bytes_desfazer(&self) -> usize {
        self.bytes_desfazer
    }

    /// Memória estimada dos passos de refazer, em bytes.
    pub fn bytes_refazer(&self) -> usize {
        self.bytes_refazer
    }

    /// Memória estimada do grupo aberto, em bytes (calculada na hora: uma passada pelo grupo;
    /// zero sem grupo).
    pub fn bytes_do_grupo(&self) -> usize {
        self.grupo.as_ref().map_or(0, Registro::bytes_estimados)
    }

    /// Quantos passos o limite em bytes já descartou desde que o histórico foi criado (ou
    /// [`limpar`](Self::limpar)).
    pub fn passos_descartados_por_memoria(&self) -> usize {
        self.descartados_por_memoria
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
        self.limpar_refazer();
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
        self.limpar_refazer();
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
            _ => self.desfazer.back().map(|p| p.registro.nome.as_str()),
        }
    }

    /// Nome do passo que `refazer` refaria.
    pub fn proximo_refazer(&self) -> Option<&str> {
        self.refazer.last().map(|p| p.registro.nome.as_str())
    }

    /// Desfaz o último passo. Devolve o [`Registro`] **efetivamente aplicado** ao projeto (o
    /// inverso do passo, com o nome do passo em [`Registro::nome`]), ou `None` se não havia o
    /// que desfazer. Quem salva o trabalho aos poucos (o arquivo de recuperação do pacote
    /// `arquivo`) entrega este registro, não o passo original. Se o projeto não estiver no
    /// estado esperado, nada muda e o passo continua na pilha. Encerra o grupo aberto antes.
    pub fn desfazer(&mut self, projeto: &mut Projeto) -> Result<Option<Registro>, Erro> {
        self.encerrar_grupo();
        let Some(passo) = self.desfazer.pop_back() else {
            return Ok(None);
        };
        match projeto.aplicar(&passo.registro.inverso()) {
            Ok(aplicado) => {
                self.bytes_desfazer -= passo.bytes;
                self.bytes_refazer += passo.bytes;
                self.refazer.push(passo);
                Ok(Some(aplicado))
            }
            Err(e) => {
                self.desfazer.push_back(passo);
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
        let Some(passo) = self.refazer.pop() else {
            return Ok(None);
        };
        match projeto.aplicar(&passo.registro) {
            Ok(aplicado) => {
                self.bytes_refazer -= passo.bytes;
                self.empilhar_passo(passo);
                Ok(Some(aplicado))
            }
            Err(e) => {
                self.refazer.push(passo);
                Err(e)
            }
        }
    }

    /// Esquece tudo (por exemplo, ao abrir outro projeto).
    pub fn limpar(&mut self) {
        self.desfazer.clear();
        self.refazer.clear();
        self.bytes_desfazer = 0;
        self.bytes_refazer = 0;
        self.descartados_por_memoria = 0;
        self.grupo = None;
    }

    fn limpar_refazer(&mut self) {
        self.refazer.clear();
        self.bytes_refazer = 0;
    }

    /// Põe o passo no topo de desfazer e corta pelos limites.
    fn empilhar(&mut self, registro: Registro) {
        let id = self.proximo_id;
        self.proximo_id += 1;
        self.empilhar_passo(Passo::novo(registro, id));
    }

    fn empilhar_passo(&mut self, passo: Passo) {
        self.bytes_desfazer = self.bytes_desfazer.saturating_add(passo.bytes);
        self.desfazer.push_back(passo);
        self.cortar();
    }

    /// Descarta os passos mais antigos até caber nos dois limites. O limite em bytes nunca
    /// descarta o passo mais novo.
    fn cortar(&mut self) {
        while self.desfazer.len() > self.limite {
            if let Some(p) = self.desfazer.pop_front() {
                self.bytes_desfazer -= p.bytes;
            }
        }
        while self.bytes_desfazer > self.limite_bytes && self.desfazer.len() > 1 {
            if let Some(p) = self.desfazer.pop_front() {
                self.bytes_desfazer -= p.bytes;
                self.descartados_por_memoria += 1;
            }
        }
    }
}
