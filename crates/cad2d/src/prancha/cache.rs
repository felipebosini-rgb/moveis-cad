//! O cache das vistas geradas, por vista e por versão do modelo.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use modelo::{DefinicaoDeVista, Id, Projeto};

use super::vista::{VistaDaPrancha, gerar_vista};
use crate::exibicao::OpcoesExibicao;
use crate::vistas::LimitesDaVista;

/// Quantas vistas o cache guarda por padrão.
pub const MAX_VISTAS_NO_CACHE: usize = 16;

/// O teto de memória do cache por padrão, em bytes **estimados** (128 MiB). A estimativa conta as
/// primitivas guardadas ([`VistaDaPrancha::bytes_estimados`]) e fica abaixo do que o processo
/// ocupa de fato: o alocador e o que as primitivas compartilham ficam de fora, e a geração
/// deixa o heap fragmentado (o `Documento2D` gerado, que não é guardado, existe durante a geração).
/// Medido com a planta da meta da etapa (500 paredes e 5 000 móveis, 1:200): 113 724 primitivas,
/// estimadas em 23 MB, ocupam de 50 a 65 MB de memória residente a mais por vista guardada
/// (antes de guardar só as primitivas eram cerca de 187 MB). Então 128 MiB estimados são, no
/// pior caso, uns 300 a 350 MB residentes (cinco plantas dessas), contra 3 GB do teto antigo
/// (16 vistas de 187 MB). Uma única vista maior que o teto fica guardada sozinha (a prancha
/// precisa dela montada).
pub const MAX_BYTES_DO_CACHE: usize = 128 * 1024 * 1024;

static PROXIMA_IDENTIDADE: AtomicU64 = AtomicU64::new(1);

/// Quem é o projeto a que o cache serve: um número por **instância** do projeto aberto (uma
/// sessão do editor, uma janela, uma abertura do arquivo), não por obra. "Salvar como", duas
/// janelas da mesma obra e reabrir descartando as mudanças são instâncias diferentes, que têm o
/// mesmo `Id` de vista e podem estar na mesma versão (a contagem recomeça em cada sessão):
/// sem a identidade, uma serviria à outra a vista que não é dela.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IdentidadeDoProjeto(u64);

impl IdentidadeDoProjeto {
    /// Uma identidade nova, diferente de todas as já dadas neste processo. Quem abre ou cria um
    /// projeto (a sessão do editor) pede uma e a guarda enquanto o projeto viver.
    pub fn nova() -> Self {
        IdentidadeDoProjeto(PROXIMA_IDENTIDADE.fetch_add(1, Ordering::Relaxed))
    }

    /// A identidade de número `n`, para quem já tem um jeito próprio de numerar as instâncias
    /// (e para os testes). Dois projetos que convivem **não** podem receber o mesmo número.
    pub const fn de_numero(n: u64) -> Self {
        IdentidadeDoProjeto(n)
    }
}

/// A versão do modelo para o cache: de que instância do projeto é, e o número que sobe a cada
/// mudança dele.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VersaoDoModelo {
    pub projeto: IdentidadeDoProjeto,
    pub numero: u64,
}

impl VersaoDoModelo {
    pub const fn nova(projeto: IdentidadeDoProjeto, numero: u64) -> Self {
        VersaoDoModelo { projeto, numero }
    }
}

struct Entrada {
    versao: VersaoDoModelo,
    definicao: Option<DefinicaoDeVista>,
    limites: LimitesDaVista,
    opcoes: OpcoesExibicao,
    vista: Arc<VistaDaPrancha>,
    bytes: usize,
    uso: u64,
}

/// As vistas já geradas, por [`Id<DefinicaoDeVista>`].
///
/// # A chave
///
/// O projeto não tem contador de versão (o `Historico` só tem a identidade do passo do topo,
/// que não cobre grupo aberto nem mudança por fora dele), então a chave é a [`VersaoDoModelo`]
/// que quem chama informa: a **identidade da instância do projeto** ([`IdentidadeDoProjeto`],
/// uma por projeto aberto) e um número que sobe a cada mudança dele (aplicar, desfazer, refazer,
/// abrir). A sessão do editor já mantém esse número (`Sessao::versao_do_projeto`) e usa nos
/// caches da planta. A entrada vale se a identidade e o número são os mesmos, **a definição da
/// vista é a mesma** e os limites da geração e as opções da exibição são os mesmos (essas
/// conferências são baratas e pegam quem esqueceu de subir a versão ao mudar a vista). Vista
/// **e** versão iguais: as primitivas são reaproveitadas, sem tocar no projeto.
///
/// O contrato: **um cache por sessão**, criado com a sessão e com `limpar()` se a sessão passa a
/// outro projeto. Compartilhar o cache entre projetos é seguro (a identidade na chave impede
/// que um sirva ao outro), mas eles se despejam um ao outro.
///
/// # Os limites
///
/// A mesma vista em várias janelas (da mesma prancha ou de outras) é gerada uma vez. O cache
/// guarda no máximo [`CacheDeVistas::max_entradas`] vistas **e** [`CacheDeVistas::max_bytes`]
/// bytes estimados; passando de um dos dois sai a menos usada recentemente. Uma prancha com mais
/// vistas que a capacidade não pode ficar sem acerto nenhum (o despejo em ciclo gera todas de novo
/// a cada montagem): [`comecar_montagem`](CacheDeVistas::comecar_montagem) /
/// [`encerrar_montagem`](CacheDeVistas::encerrar_montagem) seguram o despejo durante a montagem
/// (que de outro modo tiraria justo as vistas que ela ainda vai pedir), e a capacidade em número de vistas passa a ser, no mínimo, a das vistas da
/// prancha atual. O teto de bytes **não** é elástico: terminada a montagem, o que passa dele sai
/// (as menos usadas; durante a montagem o cache pode passar do teto, até as vistas da prancha), então uma prancha cujas vistas somam mais que o teto acerta só as que
/// couberem.
pub struct CacheDeVistas {
    entradas: HashMap<Id<DefinicaoDeVista>, Entrada>,
    max_entradas: usize,
    max_bytes: usize,
    bytes: usize,
    /// Vistas da prancha em montagem (ou da última montada): o piso da capacidade em número.
    minimo_de_entradas: usize,
    /// Há uma prancha em montagem: nada é despejado até ela terminar.
    em_montagem: bool,
    relogio: u64,
    geradas: u64,
    acertos: u64,
}

impl Default for CacheDeVistas {
    fn default() -> Self {
        Self::novo()
    }
}

impl CacheDeVistas {
    pub fn novo() -> Self {
        Self::com_limites(MAX_VISTAS_NO_CACHE, MAX_BYTES_DO_CACHE)
    }

    /// Cache de até `max_entradas` vistas (no mínimo uma) e [`MAX_BYTES_DO_CACHE`] bytes.
    pub fn com_capacidade(max_entradas: usize) -> Self {
        Self::com_limites(max_entradas, MAX_BYTES_DO_CACHE)
    }

    /// Cache de até `max_entradas` vistas (no mínimo uma) e `max_bytes` bytes estimados.
    pub fn com_limites(max_entradas: usize, max_bytes: usize) -> Self {
        CacheDeVistas {
            entradas: HashMap::new(),
            max_entradas: max_entradas.max(1),
            max_bytes,
            bytes: 0,
            minimo_de_entradas: 0,
            em_montagem: false,
            relogio: 0,
            geradas: 0,
            acertos: 0,
        }
    }

    pub fn max_entradas(&self) -> usize {
        self.max_entradas
    }

    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Quantas vistas estão guardadas.
    pub fn len(&self) -> usize {
        self.entradas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entradas.is_empty()
    }

    /// Os bytes estimados das vistas guardadas.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Quantas vezes uma vista foi gerada (cache frio ou versão nova), desde que o cache nasceu.
    pub fn geradas(&self) -> u64 {
        self.geradas
    }

    /// Quantas vezes o cache respondeu sem gerar.
    pub fn acertos(&self) -> u64 {
        self.acertos
    }

    /// A vista está guardada e [`obter`](Self::obter) com os mesmos argumentos responderia do
    /// cache, sem gerar? Confere o mesmo que `obter`: a versão (com a identidade do projeto), os
    /// limites, as opções e a definição.
    pub fn vale(
        &self,
        projeto: &Projeto,
        id: Id<DefinicaoDeVista>,
        versao: VersaoDoModelo,
        limites: LimitesDaVista,
        opcoes: &OpcoesExibicao,
    ) -> bool {
        self.entradas
            .get(&id)
            .is_some_and(|e| e.confere(projeto.obter(id), versao, limites, opcoes))
    }

    /// Esquece uma vista.
    pub fn esquecer(&mut self, id: Id<DefinicaoDeVista>) {
        if let Some(e) = self.entradas.remove(&id) {
            self.bytes -= e.bytes;
        }
    }

    /// Esquece tudo.
    pub fn limpar(&mut self) {
        self.entradas.clear();
        self.bytes = 0;
    }

    /// Começa a montagem de uma prancha que pede `vistas` vistas: até
    /// [`encerrar_montagem`](Self::encerrar_montagem) nada sai do cache, e a capacidade em número
    /// de vistas é, no mínimo, `vistas`. [`montar_prancha`]
    /// (super::montar_prancha) faz isso sozinha.
    pub fn comecar_montagem(&mut self, vistas: usize) {
        self.minimo_de_entradas = vistas;
        self.em_montagem = true;
    }

    /// Termina a montagem: a proteção acaba e o que passa dos limites sai (as menos usadas).
    pub fn encerrar_montagem(&mut self) {
        self.em_montagem = false;
        self.aparar(None);
    }

    fn limite_de_entradas(&self) -> usize {
        self.max_entradas.max(self.minimo_de_entradas)
    }

    /// Despeja as menos usadas enquanto o cache passa dos limites, menos a `poupar`. Durante uma
    /// montagem não despeja nada: as vistas da prancha estão todas em uso (e o despejo em ciclo,
    /// da mais antiga, tiraria justo as que a montagem ainda vai pedir); quem apara é
    /// [`encerrar_montagem`](Self::encerrar_montagem).
    fn aparar(&mut self, poupar: Option<Id<DefinicaoDeVista>>) {
        if self.em_montagem {
            return;
        }
        while self.entradas.len() > self.limite_de_entradas() || self.bytes > self.max_bytes {
            let Some(antiga) = self
                .entradas
                .iter()
                .filter(|(k, _)| Some(**k) != poupar)
                .min_by_key(|(_, e)| e.uso)
                .map(|(k, _)| *k)
            else {
                break;
            };
            self.esquecer(antiga);
        }
    }

    /// A vista pronta para a `versao` do projeto: do cache, ou gerada agora (e guardada).
    pub fn obter(
        &mut self,
        projeto: &Projeto,
        id: Id<DefinicaoDeVista>,
        versao: VersaoDoModelo,
        limites: LimitesDaVista,
        opcoes: &OpcoesExibicao,
    ) -> Arc<VistaDaPrancha> {
        self.relogio += 1;
        let definicao = projeto.obter(id);
        if let Some(e) = self.entradas.get_mut(&id)
            && e.confere(definicao, versao, limites, opcoes)
        {
            e.uso = self.relogio;
            self.acertos += 1;
            return e.vista.clone();
        }
        self.geradas += 1;
        let vista = Arc::new(gerar_vista(projeto, id, limites, opcoes));
        let bytes = vista.bytes_estimados();
        self.esquecer(id);
        self.entradas.insert(
            id,
            Entrada {
                versao,
                definicao: definicao.cloned(),
                limites,
                opcoes: opcoes.clone(),
                vista: vista.clone(),
                bytes,
                uso: self.relogio,
            },
        );
        self.bytes += bytes;
        self.aparar(Some(id));
        vista
    }
}

impl Entrada {
    fn confere(
        &self,
        definicao: Option<&DefinicaoDeVista>,
        versao: VersaoDoModelo,
        limites: LimitesDaVista,
        opcoes: &OpcoesExibicao,
    ) -> bool {
        self.versao == versao
            && self.limites == limites
            && self.opcoes == *opcoes
            && self.definicao.as_ref() == definicao
    }
}
