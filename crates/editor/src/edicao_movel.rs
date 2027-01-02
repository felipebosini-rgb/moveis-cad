//! A **edição do móvel**: a elevação frontal 2D do móvel selecionado, em que o clique escolhe
//! uma chapa. Só seleção e realce: nada aqui muda o projeto, o motor, o `.axarq` ou o
//! desfazer. A seleção é a **mesma** do 3D ([`Selecao`], com o contexto do móvel): escolher na
//! elevação realça no 3D e escolher no 3D realça na elevação ([`EdicaoDaElevacao::chapas_realcadas`]).
//!
//! # Escolher no desenho
//!
//! A tabela de peças da frontal ([`FrontalDeEdicao`]) diz o retângulo de cada chapa (em mm, no
//! sistema do desenho) e a profundidade dela. O clique pega a chapa **mais à frente** sob o
//! ponto; clicando de novo no mesmo ponto (dentro da tolerância) com as mesmas candidatas, passa
//! para a de trás, e no fim volta ao início (o **ciclo**), como se faz no CAD para peças
//! sobrepostas. Ctrl soma, Shift alterna e Ctrl+Shift tira (sem ciclo).
//!
//! Sem GPU e sem janela: o pacote `app` só traduz o clique em pixels para o ponto `(h, v)` do
//! desenho e a tolerância em mm.
//!
//! Atenção ao nome: [`crate::movel::EdicaoDoMovel`] é outra coisa (a edição das medidas pelos
//! painéis); esta é a da elevação, por isso se chama [`EdicaoDaElevacao`].
//!
//! # Inserir pela elevação (PR B)
//!
//! Com uma ferramenta de inserir ativa ([`FerramentaDaElevacao`]), o mouse realça o **vão livre**
//! sob o cursor e a peça-fantasma mostra onde a chapa nova ficaria; os campos Abaixo/Acima
//! (Esquerda/Direita na vertical) mostram as distâncias livres e aceitam uma medida digitada;
//! Ctrl+clique junta vãos para aplicar a ferramenta em todos de uma vez. Este módulo guarda esse
//! estado (a ferramenta, o vão alvo, a medida digitada, os vãos escolhidos) e o lê contra a
//! lista de vãos da elevação ([`VaoNaElevacao`]); **quem muda o móvel é a
//! [`Sessao`](crate::Sessao)**, com uma [`crate::EdicaoDoMovel`] por ação.
//!
//! - [`visao`]: o enquadramento (pan e zoom) da elevação na tela, em pixels e mm.
//! - [`desenho`]: a conversão da frontal e do realce para o renderizador 2D.
//! - [`insercao`]: as ferramentas, os vãos na elevação, a peça-fantasma e os limites.

pub mod desenho;
pub mod insercao;
pub mod visao;

use std::collections::BTreeSet;

use cad2d::vistas::{FrontalDeEdicao, ParametrosVista, gerar_frontal_de_edicao_do_trecho};
use modelo::{Chapa, Id, Medida, Movel, Projeto, Transformacao};

use insercao::{
    CamposDaElevacao, Entrada, Fantasma, FerramentaDaElevacao, Lado, RealceDeInsercao,
    VaoNaElevacao, texto_da_medida, vao_sob,
};

use crate::selecao::{Contexto, Item, ModoSelecao, Selecao};

/// O último clique (para o ciclo): onde foi, quem estava sob ele e qual foi a escolhida.
#[derive(Clone, Debug, PartialEq)]
struct Ciclo {
    ponto: (f64, f64),
    candidatas: Vec<Id<Chapa>>,
    indice: usize,
}

/// Um vão com o ponto do mouse (em mm, no desenho) em que ele foi achado: o que está sob o
/// mouse agora ([`EdicaoDaElevacao::mover_em`]) ou o que ficou fixado como alvo.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Alvo {
    no: u32,
    ponto: (f64, f64),
}

/// Quanto tempo o mouse precisa ficar parado sobre um vão (ms) para ele virar o alvo dos
/// campos. Passar por cima, a caminho dos campos, nunca para o mouse por tanto tempo.
pub const PAUSA_PARA_FIXAR_O_ALVO_MS: u64 = 250;

/// O relógio dos movimentos do mouse, em ms desde a primeira vez que foi lido (só a diferença
/// entre dois movimentos conta). Os testes passam o tempo à mão ([`EdicaoDaElevacao::mover_em`]).
pub fn agora_ms() -> u64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static INICIO: OnceLock<Instant> = OnceLock::new();
    u64::try_from(INICIO.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// A edição do móvel aberta: qual móvel, qual trecho, se as frentes estão ocultas, o ciclo
/// do último clique e o estado da inserção (ferramenta, vão alvo, medida digitada, vãos
/// escolhidos).
///
/// # O vão alvo dos campos e do Enter
///
/// A regra, simples e previsível: o campo age no vão **que está realçado** (sob o mouse) e, se o
/// mouse não está sobre nenhum, no vão **fixado**. O vão fica fixado quando
///
/// 1. a pessoa **clica** nele (clique que aplica, que a medida recusa ou Ctrl+clique);
/// 2. o mouse **para** sobre ele por [`PAUSA_PARA_FIXAR_O_ALVO_MS`] (ela olhou e decidiu); ou
/// 3. a pessoa **começa a digitar** num campo com ele realçado.
///
/// Os vãos que o mouse só atravessa a caminho dos campos (que ficam fora do desenho) não são
/// fixados: o realce e a peça-fantasma os seguem, mas o alvo continua sendo o vão em que o mouse
/// estava parado antes. Sem nenhum vão fixado nem realçado, o Enter não tem alvo e diz isso.
///
/// O vão fixado **aparece no desenho** (contorno tracejado, [`RealceDeInsercao::alvo_fixado`])
/// quando não é o realçado e não há vãos escolhidos (que o Enter usa no lugar dele): a pessoa vê
/// onde o Enter vai agir antes de digitar.
///
/// **A própria ação não esquece o alvo**: dois Enter seguidos no mesmo vão funcionam. Só
/// desfazer, refazer, uma edição pelo painel, a troca de trecho ou de ferramenta o esquecem
/// (o número de nó pode ser de outro vão) e, depois da ação, o alvo que **deixou de existir**
/// (o vão que a divisória dividiu).
///
/// # Limitação: o instante é o do tratamento do evento
///
/// A pausa de [`PAUSA_PARA_FIXAR_O_ALVO_MS`] é medida pelo relógio monotônico no momento em que
/// o app **trata** o movimento, porque o `PointerEvent` do Slint não traz o instante em que o
/// evento aconteceu. Se o laço da interface ficar parado 250 ms ou mais enquanto o mouse
/// atravessa um vão (quadro lento, sistema ocupado), o primeiro movimento depois da parada
/// fixa o vão atravessado. O contorno tracejado do alvo fixado mostra o que aconteceu antes de
/// a pessoa digitar; o clique fixa sem depender do tempo.
#[derive(Clone, Debug, PartialEq)]
pub struct EdicaoDaElevacao {
    movel: Id<Movel>,
    trecho: usize,
    ocultar_frentes: bool,
    /// As portas de correr do móvel estão abertas na vista 3D? (Só a vista: ver
    /// [`crate::portas_na_vista`].)
    portas_de_correr_abertas: bool,
    /// As portas de correr do móvel estão ocultas na vista 3D?
    portas_de_correr_ocultas: bool,
    ciclo: Option<Ciclo>,
    ferramenta: FerramentaDaElevacao,
    /// O vão fixado como alvo (ver acima).
    alvo: Option<Alvo>,
    /// O vão sob o mouse agora.
    ao_vivo: Option<Alvo>,
    /// O vão livre sob o último clique na elevação (com Selecionar, ou com uma ferramenta de
    /// inserir). É o que o botão do cabideiro da barra põe ou tira quando não há alvo. **Não**
    /// muda a seleção das chapas. Some quando o projeto muda (a ação que o muda o refixa) e na
    /// troca de trecho.
    vao_escolhido: Option<u32>,
    /// Quando (ms) foi o último movimento do mouse sobre a elevação; `None` depois que ele sai.
    ultimo_movimento_ms: Option<u64>,
    digitado: Option<Entrada>,
    // O fantasma mantém a última medida boa enquanto o texto está incompleto.
    pub(crate) erro_digitado: Option<crate::ErroMedida>,
    escolhidos: BTreeSet<u32>,
    /// A versão do projeto que o estado da inserção conhece: se o projeto mudou por outro
    /// caminho (desfazer, refazer, o painel), os vãos escolhidos e o alvo perdem o sentido (o
    /// número de nó pode ser de outro vão) e são esquecidos.
    versao_vista: Option<u64>,
}

impl EdicaoDaElevacao {
    /// Abre a edição do móvel, no primeiro trecho e com as frentes à mostra.
    pub fn nova(movel: Id<Movel>) -> Self {
        EdicaoDaElevacao {
            movel,
            trecho: 0,
            ocultar_frentes: false,
            portas_de_correr_abertas: false,
            portas_de_correr_ocultas: false,
            ciclo: None,
            ferramenta: FerramentaDaElevacao::Selecionar,
            alvo: None,
            ao_vivo: None,
            vao_escolhido: None,
            ultimo_movimento_ms: None,
            digitado: None,
            erro_digitado: None,
            escolhidos: BTreeSet::new(),
            versao_vista: None,
        }
    }

    pub fn movel(&self) -> Id<Movel> {
        self.movel
    }

    /// Os nomes dos trechos da receita do móvel (as abas da elevação): "A", "B", "C". Móvel sem
    /// receita (livre) ou que não existe mais tem um trecho só: `["A"]`.
    pub fn trechos(&self, projeto: &Projeto) -> Vec<String> {
        let n = projeto
            .obter(self.movel)
            .and_then(|m| m.receita.as_ref())
            .map_or(1, |r| r.trechos.len().max(1));
        (0..n).map(modelo::nome_do_trecho).collect()
    }

    /// O índice do trecho mostrado.
    pub fn trecho(&self) -> usize {
        self.trecho
    }

    /// Escolhe o trecho `i`. Só aceita índice válido, conferido contra o número real de trechos
    /// do móvel no `projeto` (devolve se aceitou).
    pub fn escolher_trecho(&mut self, projeto: &Projeto, i: usize) -> bool {
        if i < self.trechos(projeto).len() {
            self.trecho = i;
            self.ciclo = None;
            // Os vãos são do trecho mostrado: nada do outro vale aqui.
            self.limpar_a_insercao();
            self.vao_escolhido = None;
            true
        } else {
            false
        }
    }

    /// As frentes (portas, frentes de gaveta e fixas) estão ocultas?
    pub fn ocultar_frentes(&self) -> bool {
        self.ocultar_frentes
    }

    /// Alterna a visibilidade das frentes e zera o ciclo (as candidatas mudam).
    pub fn alternar_frentes(&mut self) {
        self.ocultar_frentes = !self.ocultar_frentes;
        self.ciclo = None;
    }

    /// As portas de correr estão abertas na vista 3D?
    pub fn portas_de_correr_abertas(&self) -> bool {
        self.portas_de_correr_abertas
    }

    /// Abre ou fecha as portas de correr na vista 3D (só a vista; nada no projeto).
    pub fn alternar_portas_de_correr_abertas(&mut self) {
        self.portas_de_correr_abertas = !self.portas_de_correr_abertas;
    }

    /// As portas de correr estão ocultas na vista 3D?
    pub fn portas_de_correr_ocultas(&self) -> bool {
        self.portas_de_correr_ocultas
    }

    /// Mostra ou oculta as portas de correr na vista 3D (só a vista; nada no projeto).
    pub fn alternar_portas_de_correr_ocultas(&mut self) {
        self.portas_de_correr_ocultas = !self.portas_de_correr_ocultas;
    }

    // ------------------------------------------------- inserir pela elevação

    /// A ferramenta da faixa.
    pub fn ferramenta(&self) -> FerramentaDaElevacao {
        self.ferramenta
    }

    /// Escolhe a ferramenta. Trocar de ferramenta zera o que era da anterior (vão alvo, medida
    /// digitada, vãos escolhidos) e o ciclo do clique. Devolve se mudou.
    pub fn escolher_ferramenta(&mut self, ferramenta: FerramentaDaElevacao) -> bool {
        if self.ferramenta == ferramenta {
            return false;
        }
        self.ferramenta = ferramenta;
        self.ciclo = None;
        self.limpar_a_insercao();
        true
    }

    fn limpar_a_insercao(&mut self) {
        self.alvo = None;
        self.ao_vivo = None;
        self.ultimo_movimento_ms = None;
        self.digitar(None);
        self.escolhidos.clear();
    }

    /// O projeto está na versão `versao`: se mudou desde a última vez (desfazer, refazer, o
    /// painel do móvel, a própria ação), esquece o alvo, a medida digitada e os vãos escolhidos
    /// (o número de nó que valia antes pode ser de outro vão agora). Devolve se esqueceu.
    pub fn esquecer_se_o_projeto_mudou(&mut self, versao: u64) -> bool {
        let mudou = self.versao_vista.is_some_and(|v| v != versao);
        self.versao_vista = Some(versao);
        if mudou {
            self.limpar_a_insercao();
            self.vao_escolhido = None;
        }
        mudou
    }

    /// Esc com uma ferramenta de inserir ativa: volta para Selecionar (e zera o estado dela).
    /// Devolve se havia ferramenta para largar; sem ela, não faz nada (o Esc segue o caminho do
    /// PR A).
    pub fn largar_a_ferramenta(&mut self) -> bool {
        if !self.ferramenta.e_de_insercao() {
            return false;
        }
        self.escolher_ferramenta(FerramentaDaElevacao::Selecionar)
    }

    /// O alvo de agora: o vão realçado (sob o mouse) ou, se o mouse não está sobre nenhum, o
    /// fixado.
    fn alvo_de_agora(&self) -> Option<Alvo> {
        self.ao_vivo.or(self.alvo)
    }

    /// Onde o mouse está, se está sobre um vão (`(h, v)` em mm).
    pub fn ponto_sob_o_mouse(&self) -> Option<(f64, f64)> {
        self.ao_vivo.map(|a| a.ponto)
    }

    /// O número de nó do vão alvo (o realçado ou, sem ele, o fixado), se há.
    pub fn alvo(&self) -> Option<u32> {
        self.alvo_de_agora().map(|a| a.no)
    }

    /// O vão fixado como alvo (número de nó e último ponto do mouse nele), se há; o realçado
    /// não conta. Para a sessão o devolver depois de uma ação
    /// ([`EdicaoDaElevacao::refixar_o_alvo`]).
    pub(crate) fn alvo_fixado(&self) -> Option<(u32, (f64, f64))> {
        self.alvo.map(|a| (a.no, a.ponto))
    }

    /// Depois de uma ação que mudou o projeto: fixa de novo o alvo de antes, **se o vão ainda
    /// existe** (livre) em `vaos`; senão fica sem alvo. A ação esquece o alvo (o projeto
    /// mudou), mas a própria ação não deve esquecê-lo.
    pub(crate) fn refixar_o_alvo(
        &mut self,
        alvo: Option<(u32, (f64, f64))>,
        vaos: &[VaoNaElevacao],
    ) {
        self.alvo = alvo
            .filter(|(no, _)| vaos.iter().any(|v| v.no == *no))
            .map(|(no, ponto)| Alvo { no, ponto });
    }

    /// O vão livre escolhido pelo último clique na elevação (ver o campo), se há.
    pub fn vao_escolhido(&self) -> Option<u32> {
        self.vao_escolhido
    }

    /// Guarda o vão sob o clique na elevação (`None`: o clique não caiu num vão livre).
    pub(crate) fn escolher_vao(&mut self, no: Option<u32>) {
        self.vao_escolhido = no;
    }

    /// Depois de uma ação que mudou o projeto: o vão escolhido de antes volta, **se ainda existe**
    /// (livre) em `vaos`; senão fica sem escolha. Como o `refixar_o_alvo`.
    pub(crate) fn refixar_o_vao_escolhido(&mut self, no: Option<u32>, vaos: &[VaoNaElevacao]) {
        self.vao_escolhido = no.filter(|n| vaos.iter().any(|v| v.no == *n));
    }

    /// Fixa como alvo o vão que está realçado (o clique, ou a primeira tecla digitada).
    pub fn fixar_o_alvo(&mut self) {
        if let Some(vivo) = self.ao_vivo {
            self.alvo = Some(vivo);
        }
    }

    /// Os vãos escolhidos com Ctrl+clique, em ordem de número de nó.
    pub fn escolhidos(&self) -> Vec<u32> {
        self.escolhidos.iter().copied().collect()
    }

    /// Junta o vão `no` à escolha ou o tira dela (Ctrl+clique).
    pub fn alternar_escolhido(&mut self, no: u32) {
        if !self.escolhidos.remove(&no) {
            self.escolhidos.insert(no);
        }
    }

    /// Esquece os vãos escolhidos e a medida digitada (depois de aplicar).
    pub fn encerrar_a_acao(&mut self) {
        self.escolhidos.clear();
        self.digitar(None);
    }

    /// A medida digitada que vale no lugar da do cursor, se há.
    pub fn digitado(&self) -> Option<Entrada> {
        self.digitado
    }

    /// Guarda (ou, com `None`, esquece) a medida digitada num dos campos: o outro campo se
    /// ajusta e a peça-fantasma vai para lá. Vale até o mouse voltar a andar sobre a elevação.
    ///
    /// Começar a digitar fixa o vão realçado como alvo (se há): é o vão que a pessoa estava
    /// olhando.
    pub fn digitar(&mut self, entrada: Option<Entrada>) {
        if entrada.is_some() {
            self.fixar_o_alvo();
        }
        self.digitado = entrada;
        self.erro_digitado = None;
    }

    /// O mouse andou sobre a elevação em `ponto` `(h, v)` (`None`: saiu dela), agora. Ver
    /// [`EdicaoDaElevacao::mover_em`].
    pub fn mover(&mut self, vaos: &[VaoNaElevacao], ponto: Option<(f64, f64)>, tolerancia: f64) {
        self.mover_em(vaos, ponto, tolerancia, agora_ms());
    }

    /// O mouse andou sobre a elevação em `ponto` `(h, v)` (`None`: saiu dela) no instante
    /// `agora_ms`. Só conta com uma ferramenta de inserir: o vão livre sob o cursor (ou o mais
    /// perto, dentro da `tolerancia`) fica **realçado**, com a peça-fantasma; o mouse que volta a
    /// andar também descarta a medida digitada (o cursor volta a mandar). Fora de um vão (na
    /// divisória, por exemplo) não há realce.
    ///
    /// O vão realçado **não vira o alvo** só por ser atravessado: o alvo é o fixado (ver a regra
    /// em [`EdicaoDaElevacao`]). Aqui o mouse fixa o vão em que **parou**: se entre o movimento
    /// anterior e este se passaram [`PAUSA_PARA_FIXAR_O_ALVO_MS`] ou mais, o mouse ficou parado
    /// sobre o vão em que estava, e ele vira o alvo.
    pub fn mover_em(
        &mut self,
        vaos: &[VaoNaElevacao],
        ponto: Option<(f64, f64)>,
        tolerancia: f64,
        agora_ms: u64,
    ) {
        if !self.ferramenta.e_de_insercao() {
            return;
        }
        if let (Some(antes), Some(vivo)) = (self.ultimo_movimento_ms, self.ao_vivo)
            && agora_ms.saturating_sub(antes) >= PAUSA_PARA_FIXAR_O_ALVO_MS
        {
            self.alvo = Some(vivo);
        }
        let Some(ponto) = ponto else {
            self.ao_vivo = None;
            self.ultimo_movimento_ms = None;
            return;
        };
        self.digitar(None);
        self.ultimo_movimento_ms = Some(agora_ms);
        self.ao_vivo = vao_sob(vaos, ponto, tolerancia).map(|v| Alvo { no: v.no, ponto });
    }

    /// Realça o vão sob `ponto` sem contar tempo: o que a sessão faz depois de uma ação, com o
    /// mouse onde estava (a divisão feita fica realçada). Não registra o instante do movimento,
    /// então não fabrica uma pausa para o movimento seguinte.
    pub(crate) fn realcar_sem_relogio(
        &mut self,
        vaos: &[VaoNaElevacao],
        ponto: (f64, f64),
        tolerancia: f64,
    ) {
        if !self.ferramenta.e_de_insercao() {
            return;
        }
        self.ultimo_movimento_ms = None;
        self.ao_vivo = vao_sob(vaos, ponto, tolerancia).map(|v| Alvo { no: v.no, ponto });
    }

    /// O vão alvo (se ainda existe) e a medida livre abaixo/à esquerda da chapa nele: a digitada,
    /// se há, senão a do último ponto do mouse (arredondada a 1 mm).
    pub fn posicao<'a>(&self, vaos: &'a [VaoNaElevacao]) -> Option<(&'a VaoNaElevacao, Medida)> {
        let alvo = self.alvo_de_agora()?;
        let vao = vaos.iter().find(|v| v.no == alvo.no)?;
        let primeira = match self.digitado {
            Some(e) => vao.primeira_da_entrada(self.ferramenta, e),
            None => vao.primeira_no_ponto(self.ferramenta, alvo.ponto),
        };
        Some((vao, primeira))
    }

    /// A medida que os campos pedem para o lote: a digitada, ou a do primeiro campo de agora
    /// (a do último ponto do mouse). `None` sem uma nem outra.
    pub fn entrada_dos_campos(&self, vaos: &[VaoNaElevacao]) -> Option<Entrada> {
        if let Some(e) = self.digitado {
            return Some(e);
        }
        let (_, primeira) = self.posicao(vaos)?;
        Some(Entrada {
            lado: Lado::Primeiro,
            medida: primeira,
        })
    }

    /// O que os campos da faixa mostram; `None` com Selecionar.
    pub fn campos(&self, vaos: &[VaoNaElevacao]) -> Option<CamposDaElevacao> {
        if !self.ferramenta.e_de_insercao() {
            return None;
        }
        let mut campos = CamposDaElevacao {
            ferramenta: self.ferramenta,
            rotulos: self.ferramenta.rotulos(),
            textos: (String::new(), String::new()),
            digitando: self.digitado.map(|e| e.lado),
            valido: true,
            dica: self.ferramenta.dica().to_owned(),
            escolhidos: self.escolhidos_em(vaos).len(),
        };
        if self.ferramenta.tem_medida()
            && let Some((vao, primeira)) = self.posicao(vaos)
        {
            let (a, b) = vao.distancias(self.ferramenta, primeira);
            campos.textos = (texto_da_medida(a), texto_da_medida(b));
            if let Err(e) = vao.conferir(self.ferramenta, primeira) {
                campos.valido = false;
                campos.dica = capitalizada(&e.to_string());
            }
        }
        Some(campos)
    }

    /// Os vãos escolhidos que ainda existem na lista de vãos (o móvel pode ter mudado).
    pub fn escolhidos_em(&self, vaos: &[VaoNaElevacao]) -> Vec<u32> {
        self.escolhidos
            .iter()
            .copied()
            .filter(|n| vaos.iter().any(|v| v.no == *n))
            .collect()
    }

    /// O que desenhar por cima da frontal: o vão sob o mouse, os escolhidos e a peça-fantasma.
    /// Com Selecionar só se desenha o vão escolhido pelo clique (o contorno do botão do cabideiro).
    pub fn realce(&self, vaos: &[VaoNaElevacao]) -> RealceDeInsercao {
        let vao_escolhido = self.vao_escolhido.and_then(|no| {
            vaos.iter()
                .find(|v| v.no == no)
                .map(VaoNaElevacao::retangulo)
        });
        if !self.ferramenta.e_de_insercao() {
            return RealceDeInsercao {
                vao_escolhido,
                ..RealceDeInsercao::default()
            };
        }
        let sob_o_mouse = self.ao_vivo.and_then(|a| {
            vaos.iter()
                .find(|v| v.no == a.no)
                .map(VaoNaElevacao::retangulo)
        });
        let escolhidos = vaos
            .iter()
            .filter(|v| self.escolhidos.contains(&v.no))
            .map(VaoNaElevacao::retangulo)
            .collect();
        let mostra_a_peca = self.ao_vivo.is_some() || self.digitado.is_some();
        let fantasma = if self.ferramenta.tem_medida() && mostra_a_peca {
            self.posicao(vaos).map(|(vao, primeira)| Fantasma {
                no: vao.no,
                ferramenta: self.ferramenta,
                retangulo: vao.retangulo_da_peca(self.ferramenta, primeira),
                valido: vao.conferir(self.ferramenta, primeira).is_ok(),
            })
        } else {
            None
        };
        // Onde o Enter vai agir, quando não é o que já está realçado: o fixado, se não há
        // vãos escolhidos (esses têm a precedência).
        let alvo_fixado = self
            .alvo
            .filter(|a| self.escolhidos.is_empty() && self.ao_vivo.is_none_or(|v| v.no != a.no))
            .and_then(|a| {
                vaos.iter()
                    .find(|v| v.no == a.no)
                    .map(VaoNaElevacao::retangulo)
            });
        RealceDeInsercao {
            sob_o_mouse,
            escolhidos,
            alvo_fixado,
            fantasma,
            vao_escolhido,
        }
    }

    /// O móvel ainda existe no projeto?
    pub fn valida(&self, projeto: &Projeto) -> bool {
        projeto.obter(self.movel).is_some()
    }

    /// A frontal do trecho escolhido (desenho e tabela de peças), do cad2d: só as peças do
    /// trecho (pela chave; as manuais aparecem no A).
    pub fn frontal(&self, projeto: &Projeto, parametros: &ParametrosVista) -> FrontalDeEdicao {
        let mut f = gerar_frontal_de_edicao_do_trecho(
            projeto,
            self.movel,
            parametros,
            self.ocultar_frentes,
            self.trecho,
        );
        f.tubos = tubos_do_cabideiro(projeto, self.movel, self.trecho, f.origem);
        f
    }

    /// As chapas cujo retângulo, ampliado pela `tolerancia` (mm), contém o `ponto` `(h, v)`, da
    /// mais à frente para a de trás (empate por `Id`). Ponto que não é finito dá lista vazia;
    /// tolerância negativa ou que não é finita vale 0.
    pub fn pecas_sob(
        frontal: &FrontalDeEdicao,
        ponto: (f64, f64),
        tolerancia: f64,
    ) -> Vec<Id<Chapa>> {
        if !(ponto.0.is_finite() && ponto.1.is_finite()) {
            return Vec::new();
        }
        let tol = if tolerancia.is_finite() && tolerancia > 0.0 {
            tolerancia
        } else {
            0.0
        };
        let mut sob: Vec<(f64, Id<Chapa>)> = frontal
            .pecas
            .iter()
            .filter(|p| {
                ponto.0 >= p.min.0 - tol
                    && ponto.0 <= p.max.0 + tol
                    && ponto.1 >= p.min.1 - tol
                    && ponto.1 <= p.max.1 + tol
            })
            .map(|p| (p.profundidade, p.chapa))
            .collect();
        sob.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        sob.into_iter().map(|(_, c)| c).collect()
    }

    /// Um clique na elevação em `ponto` `(h, v)`.
    ///
    /// - `Substituir`: escolhe a chapa mais à frente sob o ponto; clique repetido no mesmo
    ///   ponto (dentro da `tolerancia`) com as mesmas candidatas passa para a próxima de trás,
    ///   voltando ao início no fim. No vazio, limpa a seleção e **mantém** o contexto do móvel.
    /// - `Somar`, `Alternar` e `Tirar`: agem na chapa mais à frente (sem ciclo); no vazio, nada.
    ///
    /// Sempre deixa a seleção no contexto do móvel.
    pub fn clicar(
        &mut self,
        frontal: &FrontalDeEdicao,
        ponto: (f64, f64),
        tolerancia: f64,
        modo: ModoSelecao,
        selecao: &mut Selecao,
    ) {
        let candidatas = Self::pecas_sob(frontal, ponto, tolerancia);
        // O ciclo só continua se a seleção ainda é exatamente a chapa que ele escolheu (Esc, outra
        // chapa no 3D, Ctrl/Shift: tudo isso recomeça pela da frente). Confere antes de entrar no
        // contexto, que tira os itens de fora dele.
        let ainda_a_do_ciclo = self.ciclo.as_ref().is_some_and(|c| {
            selecao.contexto() == Contexto::Movel(self.movel)
                && selecao.len() == 1
                && selecao.contem(Item::Chapa(c.candidatas[c.indice]))
        });
        selecao.entrar_no_movel(self.movel);
        if candidatas.is_empty() {
            self.ciclo = None;
            if modo == ModoSelecao::Substituir {
                selecao.limpar();
            }
            return;
        }
        if modo != ModoSelecao::Substituir {
            self.ciclo = None;
            selecao.combinar([Item::Chapa(candidatas[0])], modo);
            return;
        }
        let tol = if tolerancia.is_finite() && tolerancia > 0.0 {
            tolerancia
        } else {
            0.0
        };
        let indice = match &self.ciclo {
            Some(c)
                if ainda_a_do_ciclo
                    && c.candidatas == candidatas
                    && (c.ponto.0 - ponto.0).hypot(c.ponto.1 - ponto.1) <= tol =>
            {
                (c.indice + 1) % candidatas.len()
            }
            _ => 0,
        };
        selecao.selecionar_chapa(self.movel, candidatas[indice]);
        self.ciclo = Some(Ciclo {
            ponto,
            candidatas,
            indice,
        });
    }

    /// As chapas selecionadas deste móvel (o que a elevação realça), em ordem de `Id`. Vazio se a
    /// seleção não está no contexto do móvel.
    pub fn chapas_realcadas(&self, selecao: &Selecao) -> Vec<Id<Chapa>> {
        if selecao.contexto() != Contexto::Movel(self.movel) {
            return Vec::new();
        }
        selecao
            .itens()
            .filter_map(|i| match i {
                Item::Chapa(c) => Some(c),
                _ => None,
            })
            .collect()
    }
}

/// A frase com a primeira letra maiúscula (a dica da faixa é uma frase solta).
pub(crate) fn capitalizada(frase: &str) -> String {
    let mut letras = frase.chars();
    match letras.next() {
        Some(c) => c.to_uppercase().chain(letras).collect(),
        None => String::new(),
    }
}
/// Um tubo de cabideiro no sistema **reto** do trecho (o do motor e o da elevação), em mm (X para
/// a direita, Y da frente para o fundo, Z para cima). O comprimento é o da regra (com o desconto),
/// a seção é a da regra. Para a cena, o trecho é levado ao móvel por
/// `Receita::transformacao_do_trecho` (ver [`ferragens_para_cena`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TuboDoMovel {
    /// O nó do vão do cabideiro.
    pub(crate) no: u32,
    pub(crate) min: [f64; 3],
    pub(crate) max: [f64; 3],
}

/// Os tubos de cabideiro do trecho `trecho` do móvel, no sistema reto do trecho (o do motor). O
/// tubo vai de um lado a outro do vão (com o desconto da regra), no eixo que fica a `distancia do
/// topo` abaixo da face de baixo da peça de cima, centrado na profundidade do vão. Sem geometria
/// do vão (a receita que o motor não gera), não há o que desenhar.
pub(crate) fn tubos_do_movel(
    projeto: &Projeto,
    movel: Id<Movel>,
    trecho: usize,
) -> Vec<TuboDoMovel> {
    use modelo::{Conteudo, Item, RegraFuracao, Vao};
    fn cabideiros(v: &Vao, saida: &mut Vec<(u32, Item)>) {
        match &v.conteudo {
            Conteudo::Livre(itens) => saida.extend(
                itens
                    .iter()
                    .filter(|i| matches!(i, Item::Cabideiro { .. }))
                    .map(|i| (v.no, i.clone())),
            ),
            Conteudo::Dividido { partes, .. } => {
                partes.iter().for_each(|p| cabideiros(&p.vao, saida))
            }
        }
    }
    let Some(receita) = projeto.obter(movel).and_then(|m| m.receita.as_ref()) else {
        return Vec::new();
    };
    let mut itens = Vec::new();
    if let Some(t) = receita.trechos.get(trecho) {
        cabideiros(&t.interior, &mut itens);
    }
    if itens.is_empty() {
        return Vec::new();
    }
    let Ok(vaos) = chapas::motor::geometria_dos_vaos(receita, projeto) else {
        return Vec::new();
    };
    let mut tubos = Vec::new();
    for (no, item) in itens {
        let Item::Cabideiro {
            tubo,
            distancia_topo,
            ..
        } = item
        else {
            continue;
        };
        let Some(RegraFuracao::TuboCabideiro(regra)) = projeto.obter(tubo).map(|i| &i.regra) else {
            continue;
        };
        let Some(g) = vaos.iter().find(|g| g.no == no) else {
            continue;
        };
        let eixo = g.z.1 - distancia_topo.unwrap_or(regra.distancia_topo);
        let (meio_altura, meio_largura) = (
            regra.altura_secao.mm() / 2.0,
            regra.largura_secao.mm() / 2.0,
        );
        let centro_y = (g.y.0.mm() + g.y.1.mm()) / 2.0;
        // O tubo tem o comprimento real (com o desconto da regra), não a largura do vão.
        let (x0, x1) = chapas::motor::interior::trecho_do_tubo((g.x.0, g.x.1), regra);
        tubos.push(TuboDoMovel {
            no,
            min: [x0.mm(), centro_y - meio_largura, eixo.mm() - meio_altura],
            max: [x1.mm(), centro_y + meio_largura, eixo.mm() + meio_altura],
        });
    }
    tubos
}

/// Os tubos de cabideiro do trecho `trecho` do móvel, em `(h, v)` do desenho da frontal (a origem
/// é a da frontal): o tubo de um lado a outro do vão, na altura da seção da regra.
fn tubos_do_cabideiro(
    projeto: &Projeto,
    movel: Id<Movel>,
    trecho: usize,
    origem: (f64, f64),
) -> Vec<cad2d::vistas::TuboNaFrontal> {
    tubos_do_movel(projeto, movel, trecho)
        .into_iter()
        .map(|t| cad2d::vistas::TuboNaFrontal {
            min: (t.min[0] - origem.0, t.min[2] - origem.1),
            max: (t.max[0] - origem.0, t.max[2] - origem.1),
        })
        .collect()
}

/// As ferragens de todos os móveis do projeto para a cena 3D: hoje, o tubo de cada cabideiro, em
/// todos os trechos. Cada tubo sai reto do motor, no sistema do trecho: a transformação do trecho
/// (a do L e do U, que gira o trecho até o lugar dele; a identidade no trecho do canto) entra
/// aqui, como entra nas chapas. Ver [`vista3d::CenaVista::acrescentar_ferragens`].
pub fn ferragens_para_cena(projeto: &Projeto) -> Vec<vista3d::FerragemNaCena> {
    let mut saida = Vec::new();
    for (movel, m) in projeto.moveis().iter() {
        let Some(receita) = m.receita.as_ref() else {
            continue;
        };
        for trecho in 0..receita.trechos.len() {
            let do_trecho = receita.transformacao_do_trecho(trecho);
            for t in tubos_do_movel(projeto, movel, trecho) {
                let canto = Transformacao::translacao(t.min[0], t.min[1], t.min[2]);
                saida.push(vista3d::FerragemNaCena {
                    movel,
                    no: t.no,
                    local: do_trecho.compor(&canto),
                    tamanho: [
                        t.max[0] - t.min[0],
                        t.max[1] - t.min[1],
                        t.max[2] - t.min[2],
                    ],
                });
            }
        }
    }
    saida
}

/// Os desenhos 3D das ferragens de móvel (dobradiça, corrediça, puxador, minifix, trilho e as
/// demais) para a cena: o editor
/// converte o que `chapas::forma3d::desenhar_ferragens` devolve, porque a vista não depende da
/// furação. Ver [`vista3d::CenaVista::acrescentar_ferragens_desenhadas`].
pub fn ferragens_desenhadas_para_cena(
    desenhos: &[chapas::forma3d::DesenhoFerragem],
) -> Vec<vista3d::FerragemDesenhadaNaCena> {
    desenhos
        .iter()
        .map(|d| vista3d::FerragemDesenhadaNaCena {
            movel: d.movel,
            ferragem: d.ferragem,
            portadora: d.chapa,
            nome: d.nome.clone(),
            triangulos: d.triangulos.clone(),
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use cad2d::vistas::PecaNaFrontal;

    /// Uma frontal sintética só com a tabela (o desenho é o de um móvel inexistente).
    fn frontal_com(pecas: Vec<PecaNaFrontal>) -> FrontalDeEdicao {
        let mut f = cad2d::vistas::gerar_frontal_de_edicao(
            &Projeto::novo("t"),
            Id::novo(),
            &ParametrosVista::default(),
            false,
        );
        f.pecas = pecas;
        f
    }

    fn peca(min: (f64, f64), max: (f64, f64), profundidade: f64, frente: bool) -> PecaNaFrontal {
        PecaNaFrontal {
            chapa: Id::novo(),
            entidade: Id::novo(),
            min,
            max,
            profundidade,
            frente,
        }
    }

    /// Três peças sobrepostas em (500, 400): porta à frente, fundo atrás, uma no meio; e uma
    /// lateral que não cobre o ponto.
    fn cenario() -> (FrontalDeEdicao, [Id<Chapa>; 4]) {
        let porta = peca((0.0, 0.0), (1000.0, 800.0), -18.0, true);
        let meio = peca((100.0, 100.0), (900.0, 700.0), 100.0, false);
        let fundo = peca((0.0, 0.0), (1000.0, 800.0), 500.0, false);
        let lateral = peca((0.0, 0.0), (18.0, 800.0), 0.0, false);
        let ids = [porta.chapa, meio.chapa, fundo.chapa, lateral.chapa];
        // Fora de ordem de propósito: o picking ordena.
        (
            frontal_com(vec![fundo, lateral, meio, porta]),
            [ids[0], ids[1], ids[2], ids[3]],
        )
    }

    #[test]
    fn pecas_sob_dentro_fora_tolerancia_e_nao_finito() {
        let (f, [porta, meio, fundo, lateral]) = cenario();
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (500.0, 400.0), 0.0),
            vec![porta, meio, fundo]
        );
        // Perto da borda esquerda: a lateral entra.
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (10.0, 400.0), 0.0),
            vec![porta, lateral, fundo]
        );
        // Fora de tudo.
        assert!(EdicaoDaElevacao::pecas_sob(&f, (1100.0, 400.0), 0.0).is_empty());
        // A tolerância amplia o retângulo.
        assert!(EdicaoDaElevacao::pecas_sob(&f, (1005.0, 400.0), 0.0).is_empty());
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (1005.0, 400.0), 10.0),
            vec![porta, fundo]
        );
        // Na borda conta como dentro.
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (1000.0, 800.0), 0.0),
            vec![porta, fundo]
        );
        // Não finito (ponto) e tolerância hostil.
        for p in [
            (f64::NAN, 1.0),
            (1.0, f64::INFINITY),
            (f64::NEG_INFINITY, f64::NAN),
        ] {
            assert!(EdicaoDaElevacao::pecas_sob(&f, p, 5.0).is_empty());
        }
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (500.0, 400.0), f64::NAN).len(),
            3
        );
        assert!(EdicaoDaElevacao::pecas_sob(&f, (1005.0, 400.0), -50.0).is_empty());
    }

    #[test]
    fn clique_pega_a_da_frente_e_repetir_cicla_e_volta_ao_inicio() {
        let (f, [porta, meio, fundo, _]) = cenario();
        let m = Id::novo();
        let mut e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        let pt = (500.0, 400.0);
        let mut escolhidas = Vec::new();
        for _ in 0..4 {
            e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
            assert_eq!(sel.contexto(), Contexto::Movel(m));
            assert_eq!(sel.len(), 1);
            escolhidas.push(e.chapas_realcadas(&sel)[0]);
        }
        assert_eq!(escolhidas, vec![porta, meio, fundo, porta]);
        // O mesmo ponto continua o ciclo.
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![meio]);
        // Um clique mais longe que a tolerância recomeça pela da frente.
        e.clicar(&f, (600.0, 400.0), 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // Candidatas diferentes (ponto perto, mas outra lista) também recomeçam.
        e.clicar(&f, (601.0, 400.0), 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![meio]);
        e.clicar(&f, (601.0, 50.0), 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
    }

    #[test]
    fn o_ciclo_so_avanca_se_a_selecao_ainda_e_a_que_ele_escolheu() {
        let (f, [porta, meio, ..]) = cenario();
        let m = Id::novo();
        let mut e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        let pt = (500.0, 400.0);
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // O primeiro tempo do Esc limpa; o mesmo lugar dá a porta de novo, e não a de trás.
        sel.limpar();
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // Outra chapa escolhida por fora (o 3D) também recomeça.
        sel.selecionar_chapa(m, meio);
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // Uma chapa a mais na seleção (Ctrl no 3D) também.
        sel.combinar([Item::Chapa(meio)], ModoSelecao::Somar);
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // Intacta, a seleção deixa o ciclo seguir.
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![meio]);
    }

    #[test]
    fn ocultar_frentes_zera_o_ciclo() {
        let (f, [porta, ..]) = cenario();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        let mut sel = Selecao::default();
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        assert!(!e.ocultar_frentes());
        e.alternar_frentes();
        assert!(e.ocultar_frentes());
        // Mesma tabela de antes, só para ver que o ciclo recomeçou em vez de seguir.
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        e.alternar_frentes();
        assert!(!e.ocultar_frentes());
    }

    #[test]
    fn modificadores_somam_alternam_e_tiram_sem_ciclo() {
        let (f, [porta, _, _, lateral]) = cenario();
        let m = Id::novo();
        let mut e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Substituir, &mut sel);
        // Ctrl soma a da frente de outro ponto.
        e.clicar(&f, (10.0, 400.0), 1.0, ModoSelecao::Somar, &mut sel);
        let mut esperado = vec![porta];
        // No ponto (10, 400) a da frente é a porta (já selecionada): soma não muda nada.
        assert_eq!(e.chapas_realcadas(&sel), esperado);
        // Tirar a porta e, em seguida, alternar volta a pô-la.
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Tirar, &mut sel);
        assert!(e.chapas_realcadas(&sel).is_empty());
        assert_eq!(sel.contexto(), Contexto::Movel(m));
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Alternar, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), esperado);
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Alternar, &mut sel);
        assert!(e.chapas_realcadas(&sel).is_empty());
        // Somar duas diferentes: a lateral só aparece sem a porta na frente (ponto fora dela).
        let sem_porta = frontal_com(
            f.pecas
                .iter()
                .filter(|p| p.chapa != porta)
                .cloned()
                .collect(),
        );
        e.clicar(&sem_porta, (10.0, 400.0), 1.0, ModoSelecao::Somar, &mut sel);
        e.clicar(
            &sem_porta,
            (500.0, 400.0),
            1.0,
            ModoSelecao::Somar,
            &mut sel,
        );
        esperado = e.chapas_realcadas(&sel);
        assert_eq!(esperado.len(), 2);
        assert!(esperado.contains(&lateral));
        // Clique no vazio com modificador não limpa.
        e.clicar(&f, (5000.0, 5000.0), 1.0, ModoSelecao::Somar, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel).len(), 2);
    }

    #[test]
    fn clicar_no_vazio_limpa_mas_mantem_o_contexto() {
        let (f, _) = cenario();
        let m = Id::novo();
        let mut e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(sel.len(), 1);
        e.clicar(&f, (5000.0, 5000.0), 1.0, ModoSelecao::Substituir, &mut sel);
        assert!(sel.e_vazia());
        assert_eq!(sel.contexto(), Contexto::Movel(m));
    }

    #[test]
    fn realce_so_vale_no_contexto_do_movel() {
        let (_, [porta, ..]) = cenario();
        let m = Id::novo();
        let e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        assert!(e.chapas_realcadas(&sel).is_empty());
        sel.selecionar_chapa(m, porta);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        sel.selecionar_chapa(Id::novo(), porta);
        assert!(e.chapas_realcadas(&sel).is_empty());
    }

    #[test]
    fn movel_sem_receita_tem_so_o_trecho_a_e_so_aceita_indice_valido() {
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        let p = Projeto::novo("t");
        assert_eq!(e.trechos(&p), vec!["A".to_owned()]);
        assert_eq!(e.trecho(), 0);
        assert!(e.escolher_trecho(&p, 0));
        assert!(!e.escolher_trecho(&p, 1));
        assert_eq!(e.trecho(), 0);
    }

    #[test]
    fn valida_diz_se_o_movel_existe() {
        let e = EdicaoDaElevacao::nova(Id::novo());
        assert!(!e.valida(&Projeto::novo("t")));
    }

    // ------------------------------------------------- inserir pela elevação

    fn vao_de(no: u32, x: (f64, f64), z: (f64, f64)) -> VaoNaElevacao {
        let m = |v: f64| Medida::de_mm(v).unwrap();
        VaoNaElevacao {
            no,
            trecho: 0,
            min: (x.0, z.0),
            max: (x.1, z.1),
            largura: m(x.1 - x.0),
            altura: m(z.1 - z.0),
            espessura: m(18.0),
            itens: Default::default(),
        }
    }

    fn dois_vaos() -> Vec<VaoNaElevacao> {
        vec![
            vao_de(1, (0.0, 400.0), (0.0, 700.0)),
            vao_de(2, (418.0, 800.0), (0.0, 700.0)),
        ]
    }

    #[test]
    fn com_selecionar_o_mouse_nao_faz_nada_e_nao_ha_campos_nem_realce() {
        let vaos = dois_vaos();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        assert_eq!(e.ferramenta(), FerramentaDaElevacao::Selecionar);
        e.mover(&vaos, Some((100.0, 100.0)), 1.0);
        assert_eq!(e.alvo(), None);
        assert!(e.campos(&vaos).is_none());
        assert!(e.realce(&vaos).esta_vazio());
        assert!(!e.largar_a_ferramenta());
        assert!(!e.escolher_ferramenta(FerramentaDaElevacao::Selecionar));
    }

    fn medida(v: f64) -> Medida {
        Medida::de_mm(v).unwrap()
    }

    #[test]
    fn o_alvo_e_o_vao_em_que_o_mouse_parou_e_fica_quando_o_mouse_sai_ou_pisa_na_divisoria() {
        let vaos = dois_vaos();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Prateleira);
        e.mover_em(&vaos, Some((100.0, 300.0)), 0.0, 0);
        // Realçado agora: é o alvo enquanto o mouse está sobre ele.
        assert_eq!(e.alvo(), Some(1));
        assert_eq!(e.ponto_sob_o_mouse(), Some((100.0, 300.0)));
        assert!(e.realce(&vaos).sob_o_mouse.is_some());
        // O mouse ficou parado ali (1 s) e só então andou: o vão 1 fica fixado.
        // Na divisória (entre 400 e 418): sem realce, o alvo fixado fica.
        e.mover_em(&vaos, Some((409.0, 300.0)), 0.0, 1000);
        assert_eq!(e.alvo(), Some(1));
        assert!(e.realce(&vaos).sob_o_mouse.is_none());
        assert!(e.realce(&vaos).fantasma.is_none());
        // Dentro da tolerância, o vão mais perto fica realçado (e é o alvo enquanto está sob o
        // mouse).
        e.mover_em(&vaos, Some((412.0, 300.0)), 10.0, 1010);
        assert_eq!(e.alvo(), Some(2));
        // Sair da elevação logo depois (10 ms): o realce some e o alvo volta ao fixado (o 1),
        // porque o 2 foi só atravessado.
        e.mover_em(&vaos, None, 0.0, 1020);
        assert_eq!(e.alvo(), Some(1));
        assert_eq!(e.ponto_sob_o_mouse(), None);
        assert_eq!(e.posicao(&vaos).unwrap().0.no, 1);
        // Digitar dá o fantasma mesmo sem o mouse; andar o descarta.
        e.digitar(Some(Entrada {
            lado: Lado::Primeiro,
            medida: medida(200.0),
        }));
        assert!(e.realce(&vaos).fantasma.is_some());
        let (vao, primeira) = e.posicao(&vaos).unwrap();
        assert_eq!((vao.no, primeira), (1, medida(200.0)));
        e.mover_em(&vaos, Some((600.0, 100.0)), 0.0, 5000);
        assert_eq!(e.digitado(), None);
        // Um alvo que não existe mais (o móvel mudou) não quebra.
        assert!(e.posicao(&[]).is_none());
        assert!(e.realce(&[]).fantasma.is_none());
        assert_eq!(
            e.campos(&[]).unwrap().textos,
            (String::new(), String::new())
        );
    }

    /// O caminho do mouse até os campos (acima do desenho) atravessa outros vãos: só o vão em que
    /// o mouse ficou parado, o clicado ou o realçado ao começar a digitar é o alvo.
    #[test]
    fn atravessar_vaos_a_caminho_dos_campos_nao_troca_o_alvo() {
        let vaos = dois_vaos();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Prateleira);
        // Para sobre o vão 1 (300 ms, mais que a pausa), depois vai ao vão 2 passando
        // rápido (movimentos a cada 8 ms) e sai pelo topo.
        e.mover_em(&vaos, Some((100.0, 300.0)), 0.0, 0);
        e.mover_em(&vaos, Some((200.0, 500.0)), 0.0, 300);
        for (i, h) in [250.0, 300.0, 350.0, 420.0, 500.0, 600.0]
            .iter()
            .enumerate()
        {
            e.mover_em(&vaos, Some((*h, 600.0)), 0.0, 308 + 8 * i as u64);
        }
        assert_eq!(e.alvo(), Some(2), "sob o mouse, o realçado é o 2");
        e.mover_em(&vaos, None, 0.0, 360);
        assert_eq!(
            e.alvo(),
            Some(1),
            "o 2 foi só atravessado: o alvo é o que parou"
        );
        // Digitar e Enter valem no 1; os campos mostram as medidas do ponto onde ele parou.
        e.digitar(Some(Entrada {
            lado: Lado::Primeiro,
            medida: medida(200.0),
        }));
        assert_eq!(e.posicao(&vaos).unwrap().0.no, 1);
        // Sem nunca ter parado (só atravessou) e sem clique, não há alvo: não adivinha.
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Prateleira);
        e.mover_em(&vaos, Some((100.0, 300.0)), 0.0, 0);
        e.mover_em(&vaos, Some((500.0, 300.0)), 0.0, 10);
        e.mover_em(&vaos, None, 0.0, 20);
        assert_eq!(e.alvo(), None);
        assert!(e.posicao(&vaos).is_none());
    }

    #[test]
    fn o_clique_e_a_primeira_tecla_fixam_o_vao_realcado() {
        let vaos = dois_vaos();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Prateleira);
        // Clique: fixa o vão sob o mouse, sem pausa nenhuma.
        e.mover_em(&vaos, Some((100.0, 300.0)), 0.0, 0);
        e.fixar_o_alvo();
        e.mover_em(&vaos, Some((600.0, 300.0)), 0.0, 5);
        e.mover_em(&vaos, None, 0.0, 10);
        assert_eq!(e.alvo(), Some(1));
        // Primeira tecla com um vão realçado: fixa ele (e o clique em outro depois, o outro).
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Prateleira);
        e.mover_em(&vaos, Some((600.0, 300.0)), 0.0, 0);
        e.digitar(Some(Entrada {
            lado: Lado::Primeiro,
            medida: medida(150.0),
        }));
        e.mover_em(&vaos, None, 0.0, 5);
        assert_eq!(e.alvo(), Some(2));
        // Texto apagado (sem medida) não fixa nada.
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Prateleira);
        e.mover_em(&vaos, Some((600.0, 300.0)), 0.0, 0);
        e.digitar(None);
        e.mover_em(&vaos, None, 0.0, 5);
        assert_eq!(e.alvo(), None);
    }

    #[test]
    fn mudar_o_projeto_esquece_os_vaos_escolhidos_o_alvo_e_a_medida() {
        let vaos = dois_vaos();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Prateleira);
        // A primeira leitura da versão não esquece nada (não havia o que esquecer).
        assert!(!e.esquecer_se_o_projeto_mudou(4));
        e.mover_em(&vaos, Some((100.0, 300.0)), 0.0, 0);
        e.fixar_o_alvo();
        e.alternar_escolhido(1);
        e.digitar(Some(Entrada {
            lado: Lado::Primeiro,
            medida: medida(150.0),
        }));
        assert!(!e.esquecer_se_o_projeto_mudou(4), "mesma versão: nada muda");
        assert_eq!(e.escolhidos(), vec![1]);
        assert!(e.esquecer_se_o_projeto_mudou(5));
        assert!(e.escolhidos().is_empty());
        assert_eq!(e.alvo(), None);
        assert_eq!(e.ponto_sob_o_mouse(), None);
        assert_eq!(e.digitado(), None);
        // A ferramenta continua.
        assert_eq!(e.ferramenta(), FerramentaDaElevacao::Prateleira);
    }

    #[test]
    fn escolhidos_alternam_e_os_que_sumiram_do_movel_nao_contam() {
        let vaos = dois_vaos();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Distribuir);
        e.alternar_escolhido(2);
        e.alternar_escolhido(1);
        e.alternar_escolhido(9);
        assert_eq!(e.escolhidos(), vec![1, 2, 9]);
        assert_eq!(e.escolhidos_em(&vaos), vec![1, 2]);
        e.alternar_escolhido(1);
        assert_eq!(e.escolhidos(), vec![2, 9]);
        assert_eq!(e.realce(&vaos).escolhidos.len(), 1);
        e.encerrar_a_acao();
        assert!(e.escolhidos().is_empty());
        // Distribuir não tem medida: nada de fantasma nem de campos de texto.
        e.mover(&vaos, Some((100.0, 100.0)), 0.0);
        assert!(e.realce(&vaos).fantasma.is_none());
        let c = e.campos(&vaos).unwrap();
        assert_eq!(c.rotulos, None);
        assert_eq!(c.textos, (String::new(), String::new()));
    }

    #[test]
    fn largar_a_ferramenta_volta_a_selecionar_e_zera_o_estado() {
        let vaos = dois_vaos();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Vertical);
        e.mover(&vaos, Some((100.0, 100.0)), 0.0);
        e.alternar_escolhido(1);
        assert!(e.largar_a_ferramenta());
        assert_eq!(e.ferramenta(), FerramentaDaElevacao::Selecionar);
        assert_eq!(e.alvo(), None);
        assert!(e.escolhidos().is_empty());
        assert!(!e.largar_a_ferramenta());
    }

    #[test]
    fn a_dica_dos_campos_vira_a_frase_do_limite_com_maiuscula() {
        let vaos = dois_vaos();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        e.escolher_ferramenta(FerramentaDaElevacao::Vertical);
        e.mover(&vaos, Some((2.0, 100.0)), 0.0);
        let c = e.campos(&vaos).unwrap();
        assert!(!c.valido);
        assert!(c.dica.starts_with("A divisória"), "{}", c.dica);
        assert_eq!(c.textos.0, "-7");
        e.mover(&vaos, Some((200.0, 100.0)), 0.0);
        let c = e.campos(&vaos).unwrap();
        assert!(c.valido);
        assert_eq!(c.dica, FerramentaDaElevacao::Vertical.dica());
        assert_eq!(c.textos, ("191".to_owned(), "191".to_owned()));
        assert_eq!(c.digitando, None);
        assert_eq!(
            e.entrada_dos_campos(&vaos),
            Some(Entrada {
                lado: Lado::Primeiro,
                medida: Medida::de_mm(191.0).unwrap()
            })
        );
    }
}
