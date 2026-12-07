//! O **orçamento de tempo** da luz indireta na vista (B3a, achado N1 da segunda revisão do PR 42).
//!
//! Com a câmera parada, cada quadro soma algumas passadas do caminho de luz (uma amostra por pixel
//! cada). Quantas cabem no quadro depende do custo de uma passada, que só se conhece **medindo**.
//! Este módulo reúne, sem GPU e sem relógio (funções puras, testáveis):
//!
//! - [`escolher_lote`]: o lote do quadro, a partir de [`MedidasDoQuadro`];
//! - [`peso_da_mistura`]: o peso da luz indireta na imagem enquanto a câmera acaba de parar (M2);
//! - [`DiagnosticoDaIndireta`]: o que o app e a bancada mostram (ms por passada, passadas no último
//!   quadro, amostras por segundo e **de onde veio a medida**).
//!
//! # As três medidas, da melhor para a pior
//!
//! 1. **Timestamp** (`Features::TIMESTAMP_QUERY`, `indireta/medidor.rs`): o tempo que a GPU gastou no
//!    passe de compute, lido num quadro seguinte sem bloquear. É o custo de verdade: com ele o lote é
//!    `⌊30 ms / custo⌋`.
//! 2. **Tempo de parede do quadro** (o intervalo entre dois quadros seguidos): sem timestamp, é o
//!    que sobra de honesto. Enquanto a GPU dá conta (o quadro dura o mesmo que o intervalo da tela,
//!    16,7 ms a 60 Hz) ele não diz o custo; o lote cresce. Quando o lote passa a pesar mais que o
//!    intervalo da tela, o quadro alonga e a parede passa a refletir `lote × custo`.
//!
//!    **A parede chega atrasada.** O Slint pede à superfície até 2 quadros em voo
//!    (`desired_maximum_frame_latency = 2`, Fifo): a parede do quadro `k` mostra o lote do quadro
//!    `k - 2` (e o `k - 3` em placas que enfileiram mais). Uma regra proporcional pura
//!    (`lote × orçamento / parede`) tem, nesse atraso, raízes sobre o círculo unitário: **oscila sem
//!    amortecer** (lotes de 1 a 22 e quadros de 100 ms a 60 Hz, na revisão do PR 45). Por isso a
//!    regra tem **memória** ([`EstadoDoLote`]) e uma **faixa morta**:
//!    - depois de **mudar** o lote, espera [`ESPERA_DEPOIS_DE_MUDAR`] quadros sem mexer (o tempo de o
//!      efeito aparecer na parede);
//!    - decide pela **média das duas últimas paredes** (a fila Fifo alterna quadros de 16,7 e 50 ms
//!      para o mesmo custo médio de 33,3 ms);
//!    - parede acima de [`PAREDE_CORTA_ACIMA`] × orçamento (1,05): corta na proporção do excesso;
//!    - abaixo de [`PAREDE_CRESCE_ABAIXO`] × orçamento (0,8): cresce (no máximo o dobro);
//!    - entre as duas: fica.
//!
//!    A faixa morta custa vazão num modelo sem quantização (o lote pode parar um pouco abaixo do
//!    ideal) e **não resolve** a tela de 30 Hz sem timestamp: a parede nunca fica abaixo de 33,3 ms,
//!    o que cai na faixa morta e o lote para onde está (1 a 4 passadas). Quem tem
//!    `TIMESTAMP_QUERY` (as duas placas do notebook do Felipe têm) não depende disto.
//!
//!    Com timestamp a parede também é uma **proteção** (M1): o lote é `⌊30 ms / custo⌋`, mas se o
//!    quadro estoura [`PAREDE_EXCESSO_COM_TIMESTAMP`] × orçamento de forma sustentada (composição,
//!    interface e CPU não entram no custo do compute; um timestamp com período errado pode dar um
//!    custo pequeno demais), o lote é cortado na proporção e esse corte vira um **teto**. Uma vblank
//!    perdida isolada não conta. O teto **se recupera** (N2): depois de
//!    [`QUADROS_PARA_SOLTAR_O_TETO`] (30) quadros sem excesso ele dobra, e some ao passar do máximo;
//!    se o excesso era real, a parede estoura de novo e a proteção corta outra vez. Sem isto um
//!    soluço de dois quadros (outro programa na GPU, a janela em segundo plano) prendia o lote até
//!    a câmera mexer.
//! 3. **Callback** de `on_submitted_work_done`: mede **latência** (o wgpu só o chama num `submit`
//!    depois de a GPU terminar), nunca o custo. Vale como **limite superior** do custo por passada:
//!    `⌊30 ms / medida⌋` é um lote que com certeza cabe. Só decide quando não há parede (os dois
//!    primeiros quadros depois do reinício): com parede ela não entra, porque desfazia a espera da
//!    regra acima. Sozinha ela prende o lote em 1 a 60 Hz (a medida é ~16,7 ms ÷ n), que era o
//!    defeito do N1.

//! # Faixas: quando uma passada não cabe no quadro (B3)
//!
//! Se **uma** passada custa mais que o orçamento (41 ms na cozinha a 1080p numa RTX 3050 de
//! notebook, 128 ms no apartamento, 820 ms no lavapipe), nenhum lote resolve: o menor lote já
//! estoura o quadro e a janela inteira fica presa à passada. A passada vira então **faixas**
//! (retângulos de linhas, [`plano_de_faixas`]) e o quadro faz só as faixas que cabem. A unidade da
//! política passa a ser a faixa: [`escolher_lote`] roda **igual**, com o custo, o lote anterior e o
//! que falta contados em faixas (uma passada inteira é uma faixa quando [`faixas_por_passada`]
//! devolve 1: o caso de antes). A amostra só entra no acumulador quando a imagem inteira a recebeu
//! (ver `gpu.rs`).
//!
//! O custo que decide as faixas é sempre o de uma **passada inteira**: o timestamp já vem
//! normalizado pelas linhas (e inclui a fusão da amostra), e o limite superior da parede ou do
//! callback medido em faixas é reescalado (`parede × faixas ÷ lote`). A divisão tem **histerese**:
//! liga acima de [`ORCAMENTO_MS`] e só desliga abaixo de [`ORCAMENTO_PARA_VOLTAR_MS`]; sem timestamp,
//! um limite superior que cabe no orçamento **prova** que a passada cabe, e vale para desligar (I1 da
//! revisão do PR 51). Com timestamp numa placa lenta, a faixa custa pelo menos
//! [`FAIXA_SOBRE_O_FIXO`] vezes o custo fixo do quadro ([`custo_alvo_da_faixa`]): faixas menores só
//! pagariam a composição várias vezes por amostra (I5).

/// Tempo de GPU por quadro para a luz indireta (ms), quando o custo é conhecido (timestamp).
pub const ORCAMENTO_MS: f64 = 30.0;
/// O quadro inteiro pode durar até isto (ms) sem que o lote seja cortado: um quadro a 30 Hz. Um
/// pouco acima de [`ORCAMENTO_MS`] porque a parede inclui, além do compute, a composição e a
/// interface (e o ciclo de 30 ms exatos já estouraria por uma fração).
pub const ORCAMENTO_DA_PAREDE_MS: f64 = 1000.0 / 30.0;
/// Sem timestamp: a parede acima de `PAREDE_CORTA_ACIMA × ORCAMENTO_DA_PAREDE_MS` corta o lote na
/// proporção do excesso. A folga de 5 % existe porque o orçamento são exatamente 2 vblanks a 60 Hz e
/// 0,1 ms de ruído já tirava uma passada (`⌊n × 33,33 / 33,43⌋ = n - 1`).
pub const PAREDE_CORTA_ACIMA: f64 = 1.05;
/// Sem timestamp: a parede abaixo de `PAREDE_CRESCE_ABAIXO × ORCAMENTO_DA_PAREDE_MS` mostra folga e o
/// lote cresce. Entre este limite e [`PAREDE_CORTA_ACIMA`] o lote fica (faixa morta).
pub const PAREDE_CRESCE_ABAIXO: f64 = 0.8;
/// Quadros que a regra da parede espera, sem mexer no lote, depois de o mudar: a parede de hoje
/// mostra o lote de 2 quadros atrás (3 em algumas placas).
pub const ESPERA_DEPOIS_DE_MUDAR: u32 = 3;
/// Com timestamp: a parede acima de `PAREDE_EXCESSO_COM_TIMESTAMP × ORCAMENTO_DA_PAREDE_MS` (46,7 ms:
/// a 60 Hz, 3 vblanks e não 2) conta como excesso do quadro.
pub const PAREDE_EXCESSO_COM_TIMESTAMP: f64 = 1.4;
/// Pontos de excesso para a proteção da parede cortar o lote com timestamp: cada quadro em excesso
/// soma 2, cada quadro bom tira 1. Uma vblank perdida isolada (a 60 Hz acontece com ruído) nunca
/// chega lá; dois quadros em excesso seguidos, ou três a cada quatro, chegam.
pub const EXCESSOS_PARA_CORTAR: u32 = 4;
/// Quadros sem excesso, com um teto da proteção valendo, para o teto **dobrar** (N2 da segunda
/// revisão do PR 45): um transitório de fora (outro programa na GPU, a janela em segundo plano, um
/// soluço do sistema) cortava o lote até a câmera mexer. Se o excesso era real (o resto do quadro é
/// grande), a parede estoura de novo e a proteção corta outra vez, em poucos quadros.
pub const QUADROS_PARA_SOLTAR_O_TETO: u32 = 30;
/// Intervalos mais longos que isto (ms) não são "o quadro seguinte": a janela foi minimizada ou a
/// vista ficou parada sem pedir quadros, e o tempo não diz nada do custo. Um quadro lento de
/// verdade (placa fraca a 1080p chega a mais de 500 ms) ainda vale: é ele que corta o lote.
pub const PAREDE_VELHA_MS: f64 = 2000.0;
/// Máximo de amostras somadas num quadro.
pub const PASSADAS_MAXIMAS_POR_QUADRO: u32 = 64;
/// Amostras para a luz indireta tomar o lugar da fase A por inteiro (mistura no tempo).
pub const AMOSTRAS_DA_MISTURA: u32 = 8;
/// Tempo, desde a câmera parar, para a luz indireta tomar o lugar da fase A por inteiro (ms): numa
/// placa rápida as 8 amostras chegam em dois quadros e a imagem "piscava" (M2).
pub const TEMPO_DA_MISTURA_MS: f64 = 300.0;

/// Pixels por faixa quando ainda não há **nenhuma** medida do custo (o primeiro quadro de tudo): sem
/// saber o custo, supõe-se que um quarto de megapixel de passada cabe num quadro (no lavapipe, de 25
/// a 100 ms; numa placa de verdade, muito menos). Quadros pequenos fazem a passada inteira, como
/// antes; a 1080p são [`FAIXAS_SEM_MEDIDA_MAXIMAS`] faixas, o que mantém o primeiro quadro curto
/// mesmo onde a passada leva 1 s.
pub const PIXELS_POR_FAIXA_SEM_MEDIDA: u32 = 262_144;
/// O máximo de faixas por passada sem medida.
pub const FAIXAS_SEM_MEDIDA_MAXIMAS: u32 = 8;

/// Faixas por passada para um quadro de `pixels` sem nenhuma medida do custo (função pura).
pub fn faixas_sem_medida(pixels: u64) -> u32 {
    pixels
        .div_ceil(u64::from(PIXELS_POR_FAIXA_SEM_MEDIDA))
        .clamp(1, u64::from(FAIXAS_SEM_MEDIDA_MAXIMAS)) as u32
}
/// O máximo de faixas por passada (e de faixas por quadro: [`PASSADAS_MAXIMAS_POR_QUADRO`]).
pub const FAIXAS_MAXIMAS: u32 = 64;
/// Cada faixa tem pelo menos isto de linhas (e um múltiplo disto): o grupo de trabalho tem até 8
/// linhas, e faixas menores deixariam grupos quase vazios.
pub const LINHAS_MINIMAS_DA_FAIXA: u32 = 8;
/// Uma faixa deve custar cerca de `ORCAMENTO_MS / FAIXAS_POR_ORCAMENTO`: o quadro cabe 4 delas, e o
/// que sobra do orçamento (menos de uma faixa) é pouco.
pub const FAIXAS_POR_ORCAMENTO: f64 = 4.0;

/// A passada que já está em faixas só volta a ser inteira quando o custo dela cai abaixo disto (ms):
/// 0,8 do orçamento. Entra-se em faixas acima de [`ORCAMENTO_MS`] e sai-se abaixo desta marca, de
/// modo que um custo perto dos 30 ms (a cauda de cada despacho e a fusão entram na medida em
/// faixas) não faz a divisão ligar e desligar.
pub const ORCAMENTO_PARA_VOLTAR_MS: f64 = 0.8 * ORCAMENTO_MS;
/// Uma faixa custa pelo menos isto vezes o custo fixo do quadro (composição, vidro, tom, final): com
/// faixas menores o quadro gasta mais tempo no que não é compute do que no compute (I5 da revisão do
/// PR 51), e a proteção pela parede ainda encolhe o lote. Com 3, o compute é pelo menos 3/4 do
/// quadro de uma faixa só.
pub const FAIXA_SOBRE_O_FIXO: f64 = 3.0;
/// Uma faixa nunca é planejada para custar mais que isto (ms), por maior que seja o custo fixo.
pub const FAIXA_MAXIMA_MS: f64 = 3.0 * ORCAMENTO_MS;
/// Abaixo deste intervalo entre quadros (ms) a tela, e não o trabalho, é o que limita o quadro: a
/// diferença entre a parede e o compute não é custo fixo (é espera pela tela).
pub const PAREDE_LIMITADA_PELA_TELA_MS: f64 = 0.75 * ORCAMENTO_DA_PAREDE_MS;

/// O custo fixo do quadro (ms): o que a parede tem além do compute do lote que ela mostra. Só vale
/// quando o quadro é mais longo que a tela ([`PAREDE_LIMITADA_PELA_TELA_MS`]); abaixo disso o resto
/// é espera pela tela e conta como zero. Função pura.
pub fn custo_fixo_do_quadro(parede_ms: f64, compute_ms: f64) -> Option<f64> {
    if !parede_ms.is_finite() || !compute_ms.is_finite() || parede_ms <= 0.0 {
        return None;
    }
    Some(if parede_ms <= PAREDE_LIMITADA_PELA_TELA_MS {
        0.0
    } else {
        (parede_ms - compute_ms).max(0.0)
    })
}

/// O custo de uma faixa que a divisão mira (ms): [`ORCAMENTO_MS`] ÷ [`FAIXAS_POR_ORCAMENTO`], ou
/// [`FAIXA_SOBRE_O_FIXO`] vezes o custo fixo do quadro se for maior (até [`FAIXA_MAXIMA_MS`]).
pub fn custo_alvo_da_faixa(fixo_ms: f64) -> f64 {
    let fixo = if fixo_ms.is_finite() {
        fixo_ms.max(0.0)
    } else {
        0.0
    };
    (ORCAMENTO_MS / FAIXAS_POR_ORCAMENTO)
        .max(FAIXA_SOBRE_O_FIXO * fixo)
        .min(FAIXA_MAXIMA_MS)
}

/// Em quantas faixas dividir a passada (função pura). `custo_ms` é o custo de uma passada **inteira**
/// (o do timestamp; senão o limite superior da parede ou do callback, **reescalado para a passada
/// inteira** mesmo medido em faixas, e então `exato` é falso), `altura` as linhas do quadro, `pixels` a
/// área dele, `atual` as faixas de agora e `fixo_ms` o custo fixo do quadro (0 se não se sabe).
///
/// - sem medida: [`faixas_sem_medida`] (pelo tamanho do quadro, `pixels`);
/// - passada que cabe: 1 (a passada inteira, como antes). **Histerese**: entra-se em faixas acima de
///   [`ORCAMENTO_MS`] e só se volta à passada inteira abaixo de [`ORCAMENTO_PARA_VOLTAR_MS`];
/// - senão `⌈custo / `[`custo_alvo_da_faixa`]`⌉`, no máximo [`FAIXAS_MAXIMAS`] e as que as linhas
///   permitem (`altura / `[`LINHAS_MINIMAS_DA_FAIXA`]).
///
/// Um limite superior (não exato) **diminui** só até a passada inteira (e só quando prova que ela
/// cabe, `custo <= `[`ORCAMENTO_PARA_VOLTAR_MS`]: um limite superior que cabe no orçamento prova que
/// a passada cabe); entre as duas marcas, ou acima, nunca diminui o número de faixas (a parede
/// mistura o custo da passada com o do resto do quadro, e dividir de novo por ela faria a divisão
/// oscilar).
pub fn faixas_por_passada(
    custo_ms: Option<f64>,
    exato: bool,
    altura: u32,
    pixels: u64,
    atual: u32,
    fixo_ms: f64,
) -> u32 {
    let teto = (altura / LINHAS_MINIMAS_DA_FAIXA).clamp(1, FAIXAS_MAXIMAS);
    let atual = atual.clamp(1, teto);
    let novo = match valida(custo_ms) {
        None => faixas_sem_medida(pixels).min(teto),
        Some(c) if c <= ORCAMENTO_PARA_VOLTAR_MS => 1,
        Some(c) if c <= ORCAMENTO_MS && atual == 1 => 1,
        Some(c) => ((c / custo_alvo_da_faixa(fixo_ms)).ceil() as u32).clamp(2.min(teto), teto),
    };
    if exato || custo_ms.is_none() || novo == 1 {
        novo
    } else {
        novo.max(atual)
    }
}

/// Como uma passada se divide em faixas: as linhas de cada faixa e quantas faixas dá (a última pode
/// ter menos linhas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanoDeFaixas {
    /// Linhas de cada faixa (a passada inteira, `altura`, quando é uma faixa só).
    pub linhas: u32,
    /// Faixas que cobrem as `altura` linhas (`⌈altura / linhas⌉`): a unidade de [`escolher_lote`].
    pub faixas: u32,
}

/// Divide `altura` linhas em `faixas_pedidas` faixas (função pura): 1 faixa = a passada inteira; senão
/// `⌈altura / faixas⌉` linhas arredondadas para cima a um múltiplo de [`LINHAS_MINIMAS_DA_FAIXA`], de
/// modo que as faixas são grupos de trabalho completos. O arredondamento pode dar menos faixas que
/// as pedidas: `faixas` é o que de fato cobre a altura.
pub fn plano_de_faixas(altura: u32, faixas_pedidas: u32) -> PlanoDeFaixas {
    let altura = altura.max(1);
    if faixas_pedidas <= 1 {
        return PlanoDeFaixas {
            linhas: altura,
            faixas: 1,
        };
    }
    let linhas = altura
        .div_ceil(faixas_pedidas)
        .next_multiple_of(LINHAS_MINIMAS_DA_FAIXA)
        .min(altura);
    PlanoDeFaixas {
        linhas,
        faixas: altura.div_ceil(linhas),
    }
}

/// Quantas faixas faltam (`⌈linhas que faltam / linhas da faixa⌉`) até `maximo` amostras completas,
/// com `amostras` completas e `linhas_feitas` da amostra em curso (função pura). É o `restantes` de
/// [`escolher_lote`] em faixas.
pub fn faixas_restantes(
    amostras: u32,
    maximo: u32,
    linhas_feitas: u32,
    altura: u32,
    linhas_da_faixa: u32,
) -> u32 {
    let total = u64::from(maximo.saturating_sub(amostras)) * u64::from(altura);
    let faltam = total.saturating_sub(u64::from(linhas_feitas));
    faltam.div_ceil(u64::from(linhas_da_faixa.max(1))) as u32
}

/// As linhas do quadro: `faixas` faixas de `linhas_da_faixa`, sem passar das que faltam até o teto.
pub fn linhas_do_quadro(
    faixas: u32,
    linhas_da_faixa: u32,
    amostras: u32,
    maximo: u32,
    linhas_feitas: u32,
    altura: u32,
) -> u32 {
    let faltam = u64::from(maximo.saturating_sub(amostras)) * u64::from(altura);
    let faltam = faltam.saturating_sub(u64::from(linhas_feitas));
    (u64::from(faixas) * u64::from(linhas_da_faixa)).min(faltam) as u32
}

impl EstadoDoLote {
    /// A unidade do lote mudou de `de` para `para` faixas por passada: os tetos guardados valem na
    /// nova unidade (um lote de 1 passada inteira = 6 faixas de 1/6).
    pub fn reescalar(mut self, de: u32, para: u32) -> Self {
        let f = |n: u32| {
            ((u64::from(n) * u64::from(para.max(1))).div_ceil(u64::from(de.max(1)))) as u32
        };
        self.teto_da_parede = self.teto_da_parede.map(|t| f(t).max(1));
        self
    }
}

/// De onde veio a medida que decidiu o lote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OrigemDaMedida {
    /// Ainda não há medida (o primeiro quadro depois de reiniciar).
    #[default]
    Nenhuma,
    /// Consulta de tempo da GPU: o custo exato do passe de compute.
    Timestamp,
    /// Tempo de parede do quadro: só um limite superior do custo.
    Parede,
    /// Callback de `on_submitted_work_done`: latência, só um limite superior.
    Callback,
}

impl OrigemDaMedida {
    /// A medida é o custo de verdade (e não só um limite superior).
    pub fn e_exata(self) -> bool {
        self == OrigemDaMedida::Timestamp
    }

    /// Nome curto, para o diagnóstico.
    pub fn nome(self) -> &'static str {
        match self {
            OrigemDaMedida::Nenhuma => "sem medida",
            OrigemDaMedida::Timestamp => "timestamp",
            OrigemDaMedida::Parede => "parede",
            OrigemDaMedida::Callback => "callback",
        }
    }
}

/// O que se sabe do custo, no começo de um quadro. Cada campo é opcional: `None` (ou um valor que
/// não seja finito e positivo) quer dizer "não medido".
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MedidasDoQuadro {
    /// Custo de **uma** passada na GPU, por consulta de tempo (ms).
    pub gpu_ms_por_passada: Option<f64>,
    /// Latência de uma leva dividida pelo número de passadas, do callback (ms): limite superior.
    pub callback_ms_por_passada: Option<f64>,
    /// Intervalo entre o começo do quadro anterior e o deste (ms), com o lote anterior no meio.
    pub parede_ms: Option<f64>,
}

/// O que a política do lote lembra de um quadro para o outro (a parede chega com atraso; ver o
/// cabeçalho). Começa em [`Default`] e volta a ele quando a acumulação reinicia.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EstadoDoLote {
    /// Quadros que ainda faltam esperar antes de a parede poder mexer de novo no lote.
    pub espera: u32,
    /// A parede do quadro anterior, desde a última mudança do lote (sem timestamp): a regra decide
    /// pela média das duas últimas. A fila Fifo alterna quadros de 16,7 e 50 ms para o mesmo custo
    /// médio (33,3 ms), e uma parede só faria o lote subir e descer nesse ritmo.
    pub parede_anterior: Option<f64>,
    /// Teto que a parede impôs ao lote com timestamp (M1): dobra depois de
    /// [`QUADROS_PARA_SOLTAR_O_TETO`] quadros sem excesso (N2) e some no reinício.
    pub teto_da_parede: Option<u32>,
    /// Pontos de excesso da parede com timestamp (ver [`EXCESSOS_PARA_CORTAR`]).
    pub excessos: u32,
    /// Quadros seguidos sem excesso desde que o teto passou a valer (ver
    /// [`QUADROS_PARA_SOLTAR_O_TETO`]).
    pub quadros_bons: u32,
    /// Quadros bons que o próximo soltar do teto exige (0 = [`QUADROS_PARA_SOLTAR_O_TETO`]). Dobra
    /// toda vez que o corte vem **logo depois de o teto subir** (o excesso era real): sem isto,
    /// um resto grande e fixo faria o lote subir e descer a cada 30 quadros.
    pub quadros_para_soltar: u32,
    /// O teto acabou de subir e ainda não aguentou [`QUADROS_PARA_SOLTAR_O_TETO`] quadros: um corte
    /// agora conta como o excesso voltando.
    pub recem_solto: bool,
}

/// O lote escolhido, a medida que o decidiu e a memória para o próximo quadro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lote {
    pub passadas: u32,
    pub origem: OrigemDaMedida,
    /// O estado a passar a [`escolher_lote`] no quadro seguinte.
    pub estado: EstadoDoLote,
}

fn valida(x: Option<f64>) -> Option<f64> {
    x.filter(|v| v.is_finite() && *v > 0.0)
}

/// Quantas passadas somar neste quadro (função pura).
///
/// `anterior` é o lote do quadro anterior (0 conta como 1), `restantes` quantas amostras faltam
/// para o teto e `estado` o que a política lembra (o `estado` do [`Lote`] anterior). O resultado
/// fica entre 1 e [`PASSADAS_MAXIMAS_POR_QUADRO`], **no máximo o dobro** de `anterior` (a medida
/// pode estar errada ou velha: o crescimento é gradual) e sem passar de `restantes`. A ordem das
/// medidas é a do cabeçalho:
///
/// 1. com timestamp: `⌊ORCAMENTO_MS / custo⌋`, limitado pelo teto que a proteção da parede aprendeu
///    (M1; o teto dobra depois de [`QUADROS_PARA_SOLTAR_O_TETO`] quadros sem excesso, N2);
/// 2. com a parede do quadro e sem timestamp: a regra com espera e faixa morta do cabeçalho; o
///    callback **não** entra (é latência, e com parede ele só desfazia a espera);
/// 3. só com o callback: `⌊ORCAMENTO_MS / medida⌋`, que é seguro mas pessimista;
/// 4. sem nada: 1.
pub fn escolher_lote(
    m: &MedidasDoQuadro,
    restantes: u32,
    anterior: u32,
    estado: EstadoDoLote,
) -> Lote {
    let anterior = anterior.max(1);
    let limitar = |n: u32| {
        n.clamp(1, PASSADAS_MAXIMAS_POR_QUADRO)
            .min(anterior.saturating_mul(2))
            .min(restantes)
    };
    let parede = valida(m.parede_ms);
    let corte_da_parede =
        |w: f64| ((f64::from(anterior) * ORCAMENTO_DA_PAREDE_MS / w).floor() as u32).max(1);
    let mut e = estado;
    if let Some(ms) = valida(m.gpu_ms_por_passada) {
        let mut n = (ORCAMENTO_MS / ms).floor() as u32;
        // M1: a parede como proteção, sem tocar na medida exata enquanto o quadro cabe.
        if let Some(w) = parede {
            if e.espera > 0 {
                e.espera -= 1;
                e.excessos = 0;
            } else if w > PAREDE_EXCESSO_COM_TIMESTAMP * ORCAMENTO_DA_PAREDE_MS {
                e.excessos += 2;
                e.quadros_bons = 0;
            } else {
                e.excessos = e.excessos.saturating_sub(1);
                if e.teto_da_parede.is_some() {
                    e.quadros_bons += 1;
                    if e.recem_solto && e.quadros_bons >= QUADROS_PARA_SOLTAR_O_TETO {
                        // O teto novo aguentou: o excesso era passageiro, a espera volta ao normal.
                        e.recem_solto = false;
                        e.quadros_para_soltar = 0;
                    }
                }
            }
            if e.excessos >= EXCESSOS_PARA_CORTAR {
                let corte = corte_da_parede(w);
                if e.recem_solto {
                    // O excesso voltou logo depois de o teto subir: era real.
                    e.recem_solto = false;
                    let atual = if e.quadros_para_soltar == 0 {
                        QUADROS_PARA_SOLTAR_O_TETO
                    } else {
                        e.quadros_para_soltar
                    };
                    e.quadros_para_soltar =
                        atual.saturating_mul(2).min(QUADROS_PARA_SOLTAR_O_TETO * 16);
                }
                e.teto_da_parede = Some(e.teto_da_parede.map_or(corte, |t| t.min(corte)));
                e.excessos = 0;
                e.quadros_bons = 0;
                e.espera = ESPERA_DEPOIS_DE_MUDAR;
            } else if e.quadros_bons
                >= match e.quadros_para_soltar {
                    0 => QUADROS_PARA_SOLTAR_O_TETO,
                    n => n,
                }
            {
                // N2: o teto se recupera. Dobra (e some ao passar do máximo); se a parede estourar de
                // novo, a proteção corta outra vez.
                e.quadros_bons = 0;
                e.espera = ESPERA_DEPOIS_DE_MUDAR;
                e.teto_da_parede = e
                    .teto_da_parede
                    .map(|t| t.saturating_mul(2))
                    .filter(|&t| t < PASSADAS_MAXIMAS_POR_QUADRO);
                e.recem_solto = e.teto_da_parede.is_some();
            }
        }
        if let Some(t) = e.teto_da_parede {
            n = n.min(t);
        }
        return Lote {
            passadas: limitar(n),
            origem: OrigemDaMedida::Timestamp,
            estado: e,
        };
    }
    if let Some(parede) = parede {
        let w = e.parede_anterior.map_or(parede, |p| (p + parede) / 2.0);
        e.parede_anterior = Some(parede);
        let n = if e.espera > 0 {
            e.espera -= 1;
            anterior
        } else if w > PAREDE_CORTA_ACIMA * ORCAMENTO_DA_PAREDE_MS {
            corte_da_parede(w)
        } else if w < PAREDE_CRESCE_ABAIXO * ORCAMENTO_DA_PAREDE_MS {
            // Cresce, pelo menos um (a parede na cadência da tela não diz quanto cabe).
            corte_da_parede(w).max(anterior.saturating_add(1))
        } else {
            anterior
        };
        let n = limitar(n);
        if n != anterior {
            e.espera = ESPERA_DEPOIS_DE_MUDAR;
            e.parede_anterior = None;
        }
        return Lote {
            passadas: n,
            origem: OrigemDaMedida::Parede,
            estado: e,
        };
    }
    // O que cabe com certeza: o custo real não passa da medida do callback.
    if let Some(ms) = valida(m.callback_ms_por_passada) {
        return Lote {
            passadas: limitar((ORCAMENTO_MS / ms).floor() as u32),
            origem: OrigemDaMedida::Callback,
            estado: e,
        };
    }
    Lote {
        passadas: limitar(1),
        origem: OrigemDaMedida::Nenhuma,
        estado: e,
    }
}

/// Os lotes dos dois últimos quadros desenhados. A parede do quadro `k` mostra o lote do `k - 2`
/// (fila do Slint com 2 quadros em voo; ver o cabeçalho), então o diagnóstico (ms por passada e
/// amostras por segundo) tem de dividir por esse, e não pelo do `k - 1` (N6 da segunda revisão do
/// PR 45: com o lote crescendo, o "até X ms por passada" ficava abaixo do custo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoricoDeLotes {
    ultimo: u32,
    penultimo: u32,
}

impl Default for HistoricoDeLotes {
    fn default() -> Self {
        HistoricoDeLotes {
            ultimo: 1,
            penultimo: 1,
        }
    }
}

impl HistoricoDeLotes {
    /// Um quadro foi desenhado com `passadas`.
    pub fn registrar(&mut self, passadas: u32) {
        self.penultimo = self.ultimo;
        self.ultimo = passadas.max(1);
    }

    /// A unidade passou de `de` para `para` faixas por passada: os dois lotes valem na nova unidade
    /// (arredondados para cima, no mínimo 1).
    pub fn reescalar(&mut self, de: u32, para: u32) {
        let f = |n: u32| {
            ((u64::from(n) * u64::from(para.max(1))).div_ceil(u64::from(de.max(1)))).max(1) as u32
        };
        self.ultimo = f(self.ultimo);
        self.penultimo = f(self.penultimo);
    }

    /// O lote do quadro anterior (o que a política passa a [`escolher_lote`]).
    pub fn ultimo(&self) -> u32 {
        self.ultimo
    }

    /// O lote que a parede do quadro de agora mostra (dois quadros atrás).
    pub fn na_parede(&self) -> u32 {
        self.penultimo
    }
}

/// Monta as medidas do quadro (função pura, M6 do PR 45): o que a vista sabe no começo de um quadro
/// que **reiniciou** (`reiniciou`: o quadro que zera o acumulador não tem medida que valha, ele
/// desenha a fase A três vezes) ou que continua. `gpu_ms` vem do timestamp, `callback_ms` do
/// `on_submitted_work_done` (0 = ainda não houve) e `ms_desde_o_anterior` é o intervalo até o
/// começo do quadro anterior que acumulou. O intervalo passa por [`parede_do_quadro`].
pub fn montar_medidas(
    reiniciou: bool,
    gpu_ms: Option<f64>,
    callback_ms: f64,
    ms_desde_o_anterior: Option<f64>,
) -> MedidasDoQuadro {
    if reiniciou {
        return MedidasDoQuadro::default();
    }
    MedidasDoQuadro {
        gpu_ms_por_passada: gpu_ms,
        callback_ms_por_passada: (callback_ms > 0.0).then_some(callback_ms),
        parede_ms: parede_do_quadro(ms_desde_o_anterior),
    }
}

/// O intervalo entre dois quadros (ms), ou `None` se não vale como medida: não houve quadro
/// anterior (`None`: o primeiro, ou o que reiniciou, que desenha a fase A três vezes), ou passou de
/// [`PAREDE_VELHA_MS`].
pub fn parede_do_quadro(anterior_a_agora_ms: Option<f64>) -> Option<f64> {
    anterior_a_agora_ms.filter(|ms| ms.is_finite() && *ms > 0.0 && *ms <= PAREDE_VELHA_MS)
}

/// Amostras por segundo que um lote de `passadas` rendeu num intervalo de `parede_ms`.
pub fn amostras_por_segundo(passadas: u32, parede_ms: f64) -> Option<f64> {
    (parede_ms.is_finite() && parede_ms > 0.0 && passadas > 0)
        .then(|| f64::from(passadas) * 1000.0 / parede_ms)
}

/// Como [`amostras_por_segundo`] para um lote em faixas: `faixas` faixas, `faixas_por_passada` por
/// amostra.
pub fn amostras_por_segundo_em_faixas(
    faixas: u32,
    faixas_por_passada: u32,
    parede_ms: f64,
) -> Option<f64> {
    (parede_ms.is_finite() && parede_ms > 0.0 && faixas > 0)
        .then(|| f64::from(faixas) / f64::from(faixas_por_passada.max(1)) * 1000.0 / parede_ms)
}

/// A média móvel das amostras por segundo (cada medida pesa 1/4), para o número não pular.
pub fn suavizar(anterior: Option<f64>, novo: f64) -> f64 {
    match anterior {
        Some(a) if a.is_finite() => 0.75 * a + 0.25 * novo,
        _ => novo,
    }
}

/// O peso da luz indireta na imagem (0 = a fase A; 1 = só a luz indireta), a partir de quantas
/// amostras já há e de quanto tempo passou desde que a câmera parou: `min(amostras / 8, ms / 300)`.
/// A mistura só termina quando **as duas** condições valem, a que demorar mais (M2): numa placa
/// rápida 8 amostras vêm em dois quadros, e só pelas amostras a imagem trocaria de brilho (+10 % na
/// cozinha) de um quadro para o outro.
pub fn peso_da_mistura(amostras: u32, ms_desde_o_reinicio: f64) -> f32 {
    let por_amostras = (amostras as f32 / AMOSTRAS_DA_MISTURA as f32).min(1.0);
    // Um relógio sem sentido (NaN) não pode prender a imagem em meia mistura para sempre.
    let por_tempo = if ms_desde_o_reinicio.is_nan() {
        1.0
    } else {
        (ms_desde_o_reinicio / TEMPO_DA_MISTURA_MS).clamp(0.0, 1.0) as f32
    };
    por_amostras.min(por_tempo)
}

/// A mistura com a fase A terminou: passou o tempo e há amostras (as 8 da mistura, ou todas as do
/// teto quando o teto é menor que 8). É o que faz a vista continuar pedindo quadros depois do teto
/// de amostras até a imagem acabar de trocar (M2).
pub fn mistura_terminou(amostras: u32, maximo: u32, ms_desde_o_reinicio: f64) -> bool {
    let tempo = ms_desde_o_reinicio.is_nan() || ms_desde_o_reinicio >= TEMPO_DA_MISTURA_MS;
    tempo && (amostras >= AMOSTRAS_DA_MISTURA || (amostras >= maximo && maximo > 0))
}

/// A mediana (o elemento do meio da lista ordenada; nos tamanhos pares, o de cima), ou `None` se a
/// lista é vazia. Valores `NaN` não entram. Para a bancada da placa real.
pub fn mediana(xs: &[f64]) -> Option<f64> {
    percentil(xs, 0.5)
}

/// O percentil `p` (0 a 1) pelo posto mais próximo, ou `None` sem valores. `NaN` não entra.
pub fn percentil(xs: &[f64], p: f64) -> Option<f64> {
    let mut o: Vec<f64> = xs.iter().copied().filter(|x| !x.is_nan()).collect();
    if o.is_empty() {
        return None;
    }
    o.sort_by(f64::total_cmp);
    let i = ((o.len() - 1) as f64 * p.clamp(0.0, 1.0)).round() as usize;
    Some(o[i.min(o.len() - 1)])
}

/// O que o app e a bancada mostram da acumulação.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiagnosticoDaIndireta {
    /// De onde veio a medida do custo.
    pub origem: OrigemDaMedida,
    /// Custo de uma passada (ms): exato com `Timestamp`; um **limite superior** nas outras origens
    /// (a parede do quadro dividida pelo lote, ou o callback).
    pub ms_por_passada: Option<f64>,
    /// Passadas somadas no último quadro.
    pub passadas_no_quadro: u32,
    /// Amostras por pixel por segundo (média móvel).
    pub amostras_por_segundo: Option<f64>,
    /// O intervalo entre os dois últimos quadros (ms).
    pub parede_ms: Option<f64>,
    /// Faixas em que a passada se divide (0 ou 1: passadas inteiras). Com mais de 1, o "lote" é em
    /// faixas e `ms_por_passada` continua sendo o de uma passada inteira.
    pub faixas_por_passada: u32,
}

impl DiagnosticoDaIndireta {
    /// O custo por passada que o diagnóstico mostra: exato com timestamp; senão o menor limite
    /// superior que se tem (o callback e a parede ÷ lote anterior).
    pub fn custo_mostrado(
        m: &MedidasDoQuadro,
        origem: OrigemDaMedida,
        anterior: u32,
    ) -> Option<f64> {
        match origem {
            OrigemDaMedida::Timestamp => valida(m.gpu_ms_por_passada),
            OrigemDaMedida::Nenhuma => None,
            OrigemDaMedida::Parede | OrigemDaMedida::Callback => {
                let por_parede = valida(m.parede_ms).map(|w| w / f64::from(anterior.max(1)));
                match (por_parede, valida(m.callback_ms_por_passada)) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                }
            }
        }
    }

    /// Uma linha para colar num relatório ou mostrar discretamente na vista, em português
    /// (vírgula decimal): `GPU 3,2 ms por passada (timestamp), 8 passadas no quadro, 120 amostras/s`.
    pub fn texto(&self) -> String {
        let virgula = |x: f64, casas: usize| format!("{x:.casas$}").replace('.', ",");
        let custo = match (self.origem, self.ms_por_passada) {
            (OrigemDaMedida::Timestamp, Some(ms)) => {
                format!("GPU {} ms por passada", virgula(ms, 2))
            }
            (OrigemDaMedida::Nenhuma, _) | (_, None) => "custo ainda não medido".to_string(),
            (_, Some(ms)) => format!("até {} ms por passada", virgula(ms, 1)),
        };
        let mut s = if self.faixas_por_passada > 1 {
            format!(
                "{custo} ({}), {} de {} faixas por passada no quadro",
                self.origem.nome(),
                self.passadas_no_quadro,
                self.faixas_por_passada
            )
        } else {
            format!(
                "{custo} ({}), {} passadas no quadro",
                self.origem.nome(),
                self.passadas_no_quadro
            )
        };
        if let Some(a) = self.amostras_por_segundo {
            s.push_str(&format!(", {} amostras/s", virgula(a, 0)));
        }
        s
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A política sem memória (estado inicial): o que cada quadro decide sozinho.
    fn escolher(m: &MedidasDoQuadro, restantes: u32, anterior: u32) -> Lote {
        escolher_lote(m, restantes, anterior, EstadoDoLote::default())
    }

    fn so_gpu(ms: f64) -> MedidasDoQuadro {
        MedidasDoQuadro {
            gpu_ms_por_passada: Some(ms),
            ..Default::default()
        }
    }

    #[test]
    fn com_timestamp_o_lote_e_o_que_cabe_nos_30_ms_ate_o_teto_e_o_dobro() {
        let l = escolher(&so_gpu(3.0), 1024, 64);
        assert_eq!(l.passadas, 10);
        assert_eq!(l.origem, OrigemDaMedida::Timestamp);
        assert_eq!(escolher(&so_gpu(100.0), 1024, 64).passadas, 1);
        assert_eq!(
            escolher(&so_gpu(0.01), 1024, 64).passadas,
            PASSADAS_MAXIMAS_POR_QUADRO
        );
        assert_eq!(escolher(&so_gpu(1.0), 5, 64).passadas, 5);
        // No máximo o dobro do lote anterior (e o anterior 0 vale 1).
        assert_eq!(escolher(&so_gpu(0.01), 1024, 1).passadas, 2);
        assert_eq!(escolher(&so_gpu(0.01), 1024, 2).passadas, 4);
        assert_eq!(escolher(&so_gpu(0.01), 1024, 5).passadas, 10);
        assert_eq!(escolher(&so_gpu(0.01), 1024, 0).passadas, 2);
        assert_eq!(escolher(&so_gpu(10.0), 1024, 64).passadas, 3);
    }

    #[test]
    fn medida_sem_sentido_nao_conta() {
        for ruim in [f64::NAN, 0.0, -1.0, f64::INFINITY] {
            let m = MedidasDoQuadro {
                gpu_ms_por_passada: Some(ruim),
                callback_ms_por_passada: Some(ruim),
                parede_ms: Some(ruim),
            };
            let l = escolher(&m, 9, 64);
            assert_eq!(
                (l.passadas, l.origem),
                (1, OrigemDaMedida::Nenhuma),
                "{ruim}"
            );
        }
        assert_eq!(escolher(&MedidasDoQuadro::default(), 1024, 64).passadas, 1);
    }

    #[test]
    fn o_timestamp_manda_mesmo_havendo_parede_e_callback() {
        // Parede e callback dizem "estourou" e "1 só"; o timestamp diz que cabem 10.
        let m = MedidasDoQuadro {
            gpu_ms_por_passada: Some(3.0),
            callback_ms_por_passada: Some(16.7),
            parede_ms: Some(80.0),
        };
        let l = escolher(&m, 1024, 64);
        assert_eq!((l.passadas, l.origem), (10, OrigemDaMedida::Timestamp));
    }

    #[test]
    fn so_com_o_callback_o_lote_e_o_que_cabe_com_certeza_e_o_defeito_do_n1_aparece() {
        let cb = |ms| MedidasDoQuadro {
            callback_ms_por_passada: Some(ms),
            ..Default::default()
        };
        let l = escolher(&cb(3.0), 1024, 64);
        assert_eq!((l.passadas, l.origem), (10, OrigemDaMedida::Callback));
        // A 60 Hz o callback de uma passada só mede ~16,7 ms: o lote não sai de 1. É isto que a
        // parede do quadro resolve.
        assert_eq!(escolher(&cb(16.7), 1024, 1).passadas, 1);
        assert_eq!(escolher(&cb(16.7), 1024, 8).passadas, 1);
    }

    #[test]
    fn a_parede_abaixo_do_orcamento_faz_o_lote_crescer() {
        let parede = |w| MedidasDoQuadro {
            parede_ms: Some(w),
            ..Default::default()
        };
        // Parede na cadência da tela (16,7 ms), sem informação: cresce de um em um no mínimo...
        assert_eq!(escolher(&parede(16.7), 1024, 1).passadas, 2);
        // ...e na proporção quando ela dá mais: 3 x 33,3 / 16,7 = 5,99 -> 5, no máximo o dobro (6).
        assert_eq!(escolher(&parede(16.7), 1024, 3).passadas, 5);
        // Já informativa (25 ms com 5 passadas): 5 x 33,3 / 25 = 6,66 -> 6.
        let l = escolher(&parede(25.0), 1024, 5);
        assert_eq!((l.passadas, l.origem), (6, OrigemDaMedida::Parede));
        // No orçamento: fica.
        assert_eq!(escolher(&parede(33.0), 1024, 6).passadas, 6);
    }

    #[test]
    fn a_parede_acima_do_orcamento_corta_na_proporcao_do_excesso() {
        let parede = |w| MedidasDoQuadro {
            parede_ms: Some(w),
            ..Default::default()
        };
        // 8 passadas em 66,6 ms: a metade.
        assert_eq!(escolher(&parede(66.6), 1024, 8).passadas, 4);
        // 4 passadas em 56 ms (14 ms cada): 4 x 33,3 / 56 = 2,38 -> 2.
        assert_eq!(escolher(&parede(56.0), 1024, 4).passadas, 2);
        // Nunca abaixo de 1.
        assert_eq!(escolher(&parede(400.0), 1024, 2).passadas, 1);
    }

    #[test]
    fn com_a_parede_o_callback_nao_entra_porque_e_latencia_e_desfazia_a_espera() {
        // Parede 16,7 ms com o lote 3: cresce (a parede sozinha dá 5); o callback, que diz que 7
        // passadas (30 / 4) caberiam, não manda mais: a origem é a parede.
        let m = MedidasDoQuadro {
            callback_ms_por_passada: Some(4.0),
            parede_ms: Some(16.7),
            ..Default::default()
        };
        let l = escolher(&m, 1024, 3);
        assert_eq!((l.passadas, l.origem), (5, OrigemDaMedida::Parede));
        // Sem parede, o callback volta a valer (limite seguro).
        let so_cb = MedidasDoQuadro {
            parede_ms: None,
            ..m
        };
        let l = escolher(&so_cb, 1024, 3);
        assert_eq!((l.passadas, l.origem), (6, OrigemDaMedida::Callback));
        // Se o quadro estourou o orçamento (outra coisa pesada), a parede corta.
        let estourou = MedidasDoQuadro {
            parede_ms: Some(80.0),
            ..m
        };
        assert_eq!(escolher(&estourou, 1024, 4).passadas, 1);
    }

    #[test]
    fn depois_de_mudar_o_lote_a_parede_espera_antes_de_mexer_de_novo() {
        // Cresceu de 4 para 5 com a parede em 16,7 ms; nos 3 quadros seguintes a parede ainda
        // mostra o lote velho (a fila do Slint) e a regra não pode agir sobre ela.
        let leve = MedidasDoQuadro {
            parede_ms: Some(16.7),
            ..Default::default()
        };
        let pesada = MedidasDoQuadro {
            parede_ms: Some(80.0),
            ..Default::default()
        };
        let mut l = escolher_lote(&leve, 1024, 4, EstadoDoLote::default());
        assert_eq!(l.passadas, 7, "4 x 33,3 / 16,7");
        assert_eq!(l.estado.espera, ESPERA_DEPOIS_DE_MUDAR);
        let mut lote = l.passadas;
        for _ in 0..ESPERA_DEPOIS_DE_MUDAR {
            l = escolher_lote(&pesada, 1024, lote, l.estado);
            assert_eq!(l.passadas, lote, "dentro da espera o lote não muda");
            lote = l.passadas;
        }
        assert_eq!(l.estado.espera, 0);
        // Passada a espera, a parede volta a valer.
        let l = escolher_lote(&pesada, 1024, lote, l.estado);
        assert_eq!(l.passadas, 2, "7 x 33,3 / 80");
        assert_eq!(l.estado.espera, ESPERA_DEPOIS_DE_MUDAR);
    }

    #[test]
    fn a_faixa_morta_deixa_o_lote_onde_esta_e_tem_folga_de_5_por_cento() {
        let parede = |w| MedidasDoQuadro {
            parede_ms: Some(w),
            ..Default::default()
        };
        // Entre 0,8 e 1,05 x o orçamento (26,7 a 35 ms): fica, e sem espera nova.
        for w in [27.0, 30.0, 33.3, 33.43, 34.9] {
            let l = escolher(&parede(w), 1024, 6);
            assert_eq!(l.passadas, 6, "parede {w}");
            assert_eq!(l.estado.espera, 0, "parede {w}");
        }
        // 0,1 ms de ruído acima do orçamento não tira mais uma passada (a regra de antes dava 5).
        assert_eq!(escolher(&parede(33.43), 1024, 6).passadas, 6);
        // Fora da faixa: corta acima e cresce abaixo.
        assert_eq!(escolher(&parede(36.0), 1024, 6).passadas, 5);
        assert_eq!(escolher(&parede(26.0), 1024, 6).passadas, 7);
    }

    #[test]
    fn com_timestamp_um_quadro_estourado_isolado_nao_corta_mas_dois_seguidos_sim() {
        let m = |w| MedidasDoQuadro {
            gpu_ms_por_passada: Some(5.0),
            parede_ms: Some(w),
            ..Default::default()
        };
        // Uma vblank perdida a 60 Hz (50 ms) no meio de quadros bons: nada acontece.
        let mut e = EstadoDoLote::default();
        for w in [33.3, 50.0, 33.3, 33.3, 50.0, 33.3, 50.0, 33.3] {
            let l = escolher_lote(&m(w), 1024, 6, e);
            assert_eq!(l.passadas, 6, "parede {w}");
            assert_eq!(l.estado.teto_da_parede, None);
            e = l.estado;
        }
        // Dois quadros seguidos estourados: corta na proporção (6 x 33,3 / 50 = 4) e fixa o teto.
        let mut e = EstadoDoLote::default();
        let l = escolher_lote(&m(50.0), 1024, 6, e);
        assert_eq!(l.passadas, 6);
        e = l.estado;
        let l = escolher_lote(&m(50.0), 1024, 6, e);
        assert_eq!((l.passadas, l.origem), (4, OrigemDaMedida::Timestamp));
        assert_eq!(l.estado.teto_da_parede, Some(4));
        assert_eq!(l.estado.espera, ESPERA_DEPOIS_DE_MUDAR);
        // O teto fica: a parede volta ao normal e o timestamp continua dizendo 6, mas vale 4.
        let mut e = l.estado;
        for _ in 0..10 {
            let l = escolher_lote(&m(33.3), 1024, 4, e);
            assert_eq!(l.passadas, 4);
            e = l.estado;
        }
        // Sem a parede (primeiro quadro depois do reinício) o timestamp manda, mas o teto vale.
        let so_gpu = MedidasDoQuadro {
            gpu_ms_por_passada: Some(5.0),
            ..Default::default()
        };
        assert_eq!(escolher_lote(&so_gpu, 1024, 4, e).passadas, 4);
        // O reinício (estado novo) esquece o teto.
        assert_eq!(escolher(&so_gpu, 1024, 4).passadas, 6);
    }

    #[test]
    fn com_timestamp_o_teto_da_parede_dobra_depois_de_30_quadros_sem_excesso() {
        // N2: dois quadros estourados cortam o lote (6 -> 4), mas o teto não é para sempre.
        let m = |w| MedidasDoQuadro {
            gpu_ms_por_passada: Some(5.0),
            parede_ms: Some(w),
            ..Default::default()
        };
        let mut e = EstadoDoLote::default();
        for _ in 0..2 {
            e = escolher_lote(&m(50.0), 1024, 6, e).estado;
        }
        assert_eq!(e.teto_da_parede, Some(4));
        // A espera depois do corte não conta como quadro bom; 29 quadros bons seguram o teto.
        let mut bons = 0;
        while bons < QUADROS_PARA_SOLTAR_O_TETO - 1 {
            let l = escolher_lote(&m(33.3), 1024, 4, e);
            assert_eq!(l.passadas, 4, "quadro bom {bons}");
            if e.espera == 0 {
                bons += 1;
            }
            e = l.estado;
        }
        assert_eq!(e.teto_da_parede, Some(4), "{e:?}");
        // O 30o quadro bom dobra o teto (4 -> 8): o lote sobe (o dobro do anterior e o timestamp
        // dizem 6), e a espera segura a regra por 3 quadros.
        let l = escolher_lote(&m(33.3), 1024, 4, e);
        assert_eq!(l.estado.teto_da_parede, Some(8), "{:?}", l.estado);
        assert_eq!(l.passadas, 6);
        assert_eq!(l.estado.espera, ESPERA_DEPOIS_DE_MUDAR);
        assert_eq!(l.estado.quadros_bons, 0);
        // Se o excesso era real, a parede estoura de novo e o teto volta a cortar.
        let mut e = l.estado;
        for _ in 0..8 {
            e = escolher_lote(&m(60.0), 1024, 6, e).estado;
        }
        assert!(e.teto_da_parede.is_some_and(|t| t < 6), "{e:?}");
        // Um quadro estourado no meio zera a contagem.
        let mut e = EstadoDoLote {
            teto_da_parede: Some(4),
            ..Default::default()
        };
        for _ in 0..QUADROS_PARA_SOLTAR_O_TETO - 1 {
            e = escolher_lote(&m(33.3), 1024, 4, e).estado;
        }
        e = escolher_lote(&m(60.0), 1024, 4, e).estado;
        assert_eq!(e.quadros_bons, 0);
        let e = escolher_lote(&m(33.3), 1024, 4, e).estado;
        assert_eq!(e.teto_da_parede, Some(4));
        // Passando do máximo o teto some.
        let e = EstadoDoLote {
            teto_da_parede: Some(40),
            quadros_bons: QUADROS_PARA_SOLTAR_O_TETO - 1,
            ..Default::default()
        };
        let l = escolher_lote(&m(33.3), 1024, 6, e);
        assert_eq!(l.estado.teto_da_parede, None);
        // Sem teto, os quadros bons não contam (nem armam espera à toa).
        let l = escolher_lote(&m(33.3), 1024, 6, EstadoDoLote::default());
        assert_eq!((l.estado.quadros_bons, l.estado.espera), (0, 0));
    }

    #[test]
    fn o_teto_que_o_excesso_derruba_de_novo_espera_o_dobro_para_subir() {
        let m = |w| MedidasDoQuadro {
            gpu_ms_por_passada: Some(5.0),
            parede_ms: Some(w),
            ..Default::default()
        };
        // O primeiro corte (sem teto antes) não castiga.
        let e = EstadoDoLote {
            excessos: 2,
            ..Default::default()
        };
        let e = escolher_lote(&m(60.0), 1024, 6, e).estado;
        assert_eq!(e.teto_da_parede, Some(3));
        assert_eq!(e.quadros_para_soltar, 0);
        // Um corte com o teto já valendo (o excesso voltou depois de o teto subir): a espera para
        // soltar passa a 60 quadros, depois a 120, e para em 480.
        let mut e = EstadoDoLote {
            teto_da_parede: Some(6),
            excessos: 2,
            recem_solto: true,
            ..Default::default()
        };
        let mut esperas = Vec::new();
        for _ in 0..6 {
            e.excessos = 2;
            e.espera = 0;
            e = escolher_lote(&m(60.0), 1024, 6, e).estado;
            esperas.push(e.quadros_para_soltar);
            e.teto_da_parede = Some(6);
            e.recem_solto = true;
        }
        assert_eq!(esperas, [60, 120, 240, 480, 480, 480]);
        // Um segundo corte do MESMO episódio (sem o teto ter subido) não castiga.
        let e = EstadoDoLote {
            teto_da_parede: Some(5),
            excessos: 2,
            ..Default::default()
        };
        let e = escolher_lote(&m(100.0), 1024, 5, e).estado;
        assert_eq!((e.teto_da_parede, e.quadros_para_soltar), (Some(1), 0));
        // Se o teto novo aguenta 30 quadros, a espera volta ao normal.
        let mut e = EstadoDoLote {
            teto_da_parede: Some(6),
            quadros_para_soltar: 240,
            recem_solto: true,
            ..Default::default()
        };
        for _ in 0..QUADROS_PARA_SOLTAR_O_TETO {
            e = escolher_lote(&m(33.3), 1024, 6, e).estado;
        }
        // (e, com a espera normal, esses 30 quadros já bastam para soltar mais uma vez.)
        assert_eq!((e.quadros_para_soltar, e.teto_da_parede), (0, Some(12)));
        // E o teto só sobe quando passa essa espera.
        let mut e = EstadoDoLote {
            teto_da_parede: Some(3),
            quadros_para_soltar: 60,
            quadros_bons: QUADROS_PARA_SOLTAR_O_TETO,
            ..Default::default()
        };
        e = escolher_lote(&m(33.3), 1024, 3, e).estado;
        assert_eq!(e.teto_da_parede, Some(3), "30 quadros não bastam: {e:?}");
        e.quadros_bons = 59;
        e = escolher_lote(&m(33.3), 1024, 3, e).estado;
        assert_eq!(e.teto_da_parede, Some(6), "{e:?}");
    }

    #[test]
    fn o_historico_de_lotes_mostra_o_lote_de_dois_quadros_atras_para_a_parede() {
        let mut h = HistoricoDeLotes::default();
        assert_eq!((h.ultimo(), h.na_parede()), (1, 1));
        h.registrar(2);
        h.registrar(4);
        assert_eq!((h.ultimo(), h.na_parede()), (4, 2));
        h.registrar(0);
        assert_eq!((h.ultimo(), h.na_parede()), (1, 4));
        h = HistoricoDeLotes::default();
        assert_eq!((h.ultimo(), h.na_parede()), (1, 1));
    }

    #[test]
    fn dois_solucos_seguidos_no_fifo_nao_prendem_o_lote_ate_o_reinicio() {
        // N2, o cenário da sonda R2 da revisão: 5 ms por passada (ideal 6) e dois soluços de CPU de
        // 60 ms em quadros seguidos (100 e 101). Antes da correção o lote ficava em 3 pelo resto da
        // acumulação.
        let c = Cenario {
            timestamp: Some(5.0),
            quadros: 600,
            jitter_t: 0.5,
            solucos: &[100, 101],
            ..Cenario::novo(60.0, 5.0)
        };
        let s = simular(&c, &mut politica_atual());
        assert!(
            s.lotes[100..160].iter().any(|&n| n < 6),
            "o soluço devia cortar o lote: {:?}",
            &s.lotes[100..160]
        );
        assert!(
            s.lotes[300..].iter().all(|&n| n == 6),
            "o lote devia voltar ao ideal: {:?}",
            &s.lotes[300..]
        );
        // Um soluço isolado não deixa marca.
        let c = Cenario {
            solucos: &[100],
            ..c
        };
        let s = simular(&c, &mut politica_atual());
        assert!(
            s.lotes[100..].iter().all(|&n| n == 6),
            "{:?}",
            &s.lotes[100..]
        );
    }

    #[test]
    fn com_timestamp_a_espera_depois_do_corte_evita_cortar_duas_vezes_pela_mesma_parede() {
        // A parede de 100 ms ainda é a do lote velho nos quadros seguintes ao corte.
        let m = MedidasDoQuadro {
            gpu_ms_por_passada: Some(1.0),
            parede_ms: Some(100.0),
            ..Default::default()
        };
        let mut e = EstadoDoLote::default();
        let mut lote = 30;
        let mut lotes = Vec::new();
        for _ in 0..8 {
            let l = escolher_lote(&m, 1024, lote, e);
            lote = l.passadas;
            e = l.estado;
            lotes.push(lote);
        }
        // 30 x 33,3 / 100 = 10: um corte só, depois a espera (3 quadros) e só então outro, a partir
        // do 10 e não do 30.
        assert_eq!(&lotes[..2], &[30, 10], "{lotes:?}");
        assert!(
            lotes[2..5].iter().all(|&n| n == 10),
            "a espera segura o lote em 10: {lotes:?}"
        );
    }

    #[test]
    fn nao_passa_do_que_falta_para_o_teto() {
        let m = MedidasDoQuadro {
            parede_ms: Some(16.7),
            ..Default::default()
        };
        assert_eq!(escolher(&m, 1, 8).passadas, 1);
        assert_eq!(escolher(&m, 3, 8).passadas, 3);
    }

    // -------------------------------------------------------------------------------------------
    // A política numa fila de apresentação de verdade (N1 e I1 do PR 45): porta de
    // `simula_apresentacao.py` (sondas-pr45), que reproduz o teste do PR 45 no modelo antigo e
    // acrescenta a fila do Slint.
    // -------------------------------------------------------------------------------------------

    /// Ruído determinístico (xorshift64*), sem dependência.
    struct Ruido(u64);

    impl Ruido {
        fn uniforme(&mut self, a: f64, b: f64) -> f64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            let x = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
            a + (b - a) * (x as f64 / (1u64 << 53) as f64)
        }
    }

    /// Como o quadro chega à tela.
    #[derive(Clone, Copy)]
    enum Fila {
        /// O modelo do PR 45 (`t = max(t + P, gpu_livre - P)`): a CPU fica no máximo UM quadro à
        /// frente, a parede do quadro `k` mostra o lote do `k - 1` e a regra proporcional acerta de
        /// primeira.
        Pr,
        /// Fifo com `latencia` quadros em voo (o Slint pede 2): o quadro `k` só começa depois de o
        /// `k + 1 - latencia` ser exibido e a parede mostra o lote do `k - latencia`.
        Fifo { latencia: usize },
    }

    #[derive(Clone, Copy)]
    struct Cenario {
        /// Intervalo da tela (ms).
        periodo: f64,
        /// Custo real de uma passada (ms).
        real: f64,
        fila: Fila,
        /// Composição e interface na GPU (ms).
        base: f64,
        /// CPU por quadro (ms).
        cpu: f64,
        /// Ruído do custo (fração) e do despertar da CPU (ms).
        jitter: f64,
        jitter_t: f64,
        quadros: usize,
        /// O que o timestamp informa (chega 2 quadros depois do começo): o custo real, ou um valor
        /// errado de propósito.
        timestamp: Option<f64>,
        /// Quadros em que a CPU engasga (um soluço do sistema: outro programa, a janela em segundo
        /// plano) por `soluco_ms`, antes do `submit`.
        solucos: &'static [usize],
        soluco_ms: f64,
    }

    impl Cenario {
        fn novo(hz: f64, real: f64) -> Self {
            Cenario {
                periodo: 1000.0 / hz,
                real,
                fila: Fila::Fifo { latencia: 2 },
                base: 1.5,
                cpu: 4.0,
                jitter: 0.0,
                jitter_t: 0.0,
                quadros: 240,
                timestamp: None,
                solucos: &[],
                soluco_ms: 60.0,
            }
        }
        fn latencia(self, n: usize) -> Self {
            Cenario {
                fila: Fila::Fifo { latencia: n },
                ..self
            }
        }
        fn com_ruido(self) -> Self {
            Cenario {
                jitter: 0.1,
                jitter_t: 0.5,
                ..self
            }
        }
    }

    /// O resultado da simulação.
    struct Simulado {
        lotes: Vec<u32>,
        paredes: Vec<Option<f64>>,
        amostras: u64,
        total_ms: f64,
    }

    /// Quadros que contam como regime (os primeiros ainda estão crescendo).
    const REGIME: usize = 60;

    impl Simulado {
        fn regime(&self) -> &[u32] {
            &self.lotes[REGIME..]
        }
        fn parede_maxima(&self) -> f64 {
            self.paredes[REGIME..]
                .iter()
                .flatten()
                .copied()
                .fold(0.0, f64::max)
        }
        fn amostras_por_segundo(&self) -> f64 {
            self.amostras as f64 / (self.total_ms / 1000.0)
        }
        fn minimo_e_maximo(&self) -> (u32, u32) {
            let r = self.regime();
            (*r.iter().min().unwrap(), *r.iter().max().unwrap())
        }
    }

    /// A política de cada quadro: `(medidas, restantes, anterior) -> lote`.
    type Politica = dyn FnMut(&MedidasDoQuadro, u32, u32) -> u32;

    /// A política de hoje, com a memória que o laço da vista guarda.
    fn politica_atual() -> impl FnMut(&MedidasDoQuadro, u32, u32) -> u32 {
        let mut e = EstadoDoLote::default();
        move |m, restantes, anterior| {
            let l = escolher_lote(m, restantes, anterior, e);
            e = l.estado;
            l.passadas
        }
    }

    /// A regra de parede do B3a antes da correção do I1 (proporcional pura, o callback como piso e
    /// o crescimento de um em um abaixo de 18 ms), só para mostrar que o simulador reproduz a
    /// oscilação que a revisão mediu.
    fn regra_antiga(m: &MedidasDoQuadro, restantes: u32, anterior: u32) -> u32 {
        let anterior = anterior.max(1);
        let limitar = |n: u32| {
            n.clamp(1, PASSADAS_MAXIMAS_POR_QUADRO)
                .min(anterior * 2)
                .min(restantes)
        };
        if let Some(ms) = valida(m.gpu_ms_por_passada) {
            return limitar((ORCAMENTO_MS / ms).floor() as u32);
        }
        let seguro = valida(m.callback_ms_por_passada).map(|ms| (ORCAMENTO_MS / ms).floor() as u32);
        if let Some(w) = valida(m.parede_ms) {
            let proporcional =
                ((f64::from(anterior) * ORCAMENTO_DA_PAREDE_MS / w).floor() as u32).max(1);
            let mut n = if w < 18.0 && proporcional <= anterior {
                anterior + 1
            } else {
                proporcional
            };
            if w <= ORCAMENTO_DA_PAREDE_MS
                && let Some(s) = seguro
                && s > n
            {
                n = s;
            }
            return limitar(n);
        }
        limitar(seguro.unwrap_or(1))
    }

    fn simular(c: &Cenario, politica: &mut Politica) -> Simulado {
        let mut ruido = Ruido(0x9E37_79B9_7F4A_7C15);
        let (mut t, mut gpu_livre, mut gpu_fim_ant) = (0.0f64, 0.0f64, 0.0f64);
        let mut exibicoes: Vec<f64> = Vec::new();
        let mut pendentes: Vec<(f64, f64, u32)> = Vec::new(); // (fim do compute, submit, n)
        let mut callback: Option<f64> = None;
        let (mut anterior, mut amostras) = (1u32, 0u64);
        let mut t_anterior: Option<f64> = None;
        let (mut lotes, mut paredes) = (Vec::new(), Vec::new());
        // O callback de `on_submitted_work_done` dispara no primeiro submit depois de a GPU terminar.
        let disparar = |s: f64, pendentes: &mut Vec<(f64, f64, u32)>, cb: &mut Option<f64>| {
            pendentes.retain(|&(fim, submit, n)| {
                if fim <= s {
                    *cb = Some((s - submit) / f64::from(n));
                    false
                } else {
                    true
                }
            });
        };
        for k in 0..c.quadros {
            disparar(t, &mut pendentes, &mut callback);
            // O quadro 0 reinicia (lote 1, sem medida); o 1 tem uma parede que inclui o reinício.
            let parede = if k <= 1 {
                None
            } else {
                parede_do_quadro(t_anterior.map(|a| t - a))
            };
            let n = if k == 0 {
                1
            } else {
                let gpu = if k >= 3 { c.timestamp } else { None };
                politica(
                    &MedidasDoQuadro {
                        gpu_ms_por_passada: gpu,
                        callback_ms_por_passada: callback,
                        parede_ms: parede,
                    },
                    u32::MAX,
                    anterior,
                )
            };
            paredes.push(parede);
            lotes.push(n);
            amostras += u64::from(n);
            let ruido_do_custo = if c.jitter > 0.0 {
                ruido.uniforme(-c.jitter, c.jitter)
            } else {
                0.0
            };
            let custo = f64::from(n) * c.real * (1.0 + ruido_do_custo);
            anterior = n;
            t_anterior = Some(t);
            match c.fila {
                Fila::Pr => {
                    let inicio = t.max(gpu_livre);
                    let fim_compute = inicio + f64::from(n) * c.real;
                    gpu_livre = fim_compute + 0.3;
                    pendentes.push((fim_compute, t, n));
                    for s in [t + 0.2, t + 2.0] {
                        disparar(s, &mut pendentes, &mut callback);
                    }
                    t = (t + c.periodo).max(gpu_livre - c.periodo);
                }
                Fila::Fifo { latencia } => {
                    let soluco = if c.solucos.contains(&k) {
                        c.soluco_ms
                    } else {
                        0.0
                    };
                    let submit = t + 0.2 + soluco;
                    let fim_compute = submit.max(gpu_fim_ant) + custo;
                    let fim = fim_compute + c.base;
                    gpu_fim_ant = fim;
                    pendentes.push((fim_compute, submit, n));
                    for s in [t + 1.0, t + c.cpu] {
                        disparar(s, &mut pendentes, &mut callback);
                    }
                    // Exibição: a 1ª vblank depois do fim, uma imagem por vblank.
                    let mut v = (fim / c.periodo - 1e-9).ceil() * c.periodo;
                    if let Some(&ultima) = exibicoes.last()
                        && v <= ultima + 1e-9
                    {
                        v = ultima + c.periodo;
                    }
                    exibicoes.push(v);
                    // O próximo quadro: CPU livre e o acquire (o quadro k + 1 - latência já exibido).
                    let porta = (k + 1).checked_sub(latencia).map_or(0.0, |i| exibicoes[i]);
                    let acorda = if c.jitter_t > 0.0 {
                        ruido.uniforme(0.0, c.jitter_t)
                    } else {
                        0.0
                    };
                    t = (t + c.cpu + soluco).max(porta) + acorda;
                }
            }
        }
        Simulado {
            lotes,
            paredes,
            amostras,
            total_ms: t,
        }
    }

    /// O maior lote que cabe nos 30 ms (o que o timestamp diria).
    fn ideal(real: f64) -> u32 {
        ((ORCAMENTO_MS / real).floor() as u32).clamp(1, PASSADAS_MAXIMAS_POR_QUADRO)
    }

    #[test]
    fn o_simulador_reproduz_o_teste_do_pr_45_no_modelo_antigo_e_a_oscilacao_da_revisao() {
        // Modelo do PR (1 quadro na fila): a regra antiga converge, como o PR dizia.
        let pr = Cenario {
            fila: Fila::Pr,
            ..Cenario::novo(60.0, 5.0)
        };
        let s = simular(&pr, &mut regra_antiga);
        assert!(s.regime().iter().all(|&n| n == 6), "{:?}", s.regime());
        // Fila do Slint (2 quadros em voo): a mesma regra oscila e os quadros chegam a 100 ms.
        let slint = Cenario::novo(60.0, 5.0);
        let s = simular(&slint, &mut regra_antiga);
        let (mn, mx) = s.minimo_e_maximo();
        assert!(mx >= 4 * mn, "lotes de {mn} a {mx}: {:?}", s.regime());
        assert!(s.parede_maxima() > 80.0, "{}", s.parede_maxima());
        // Tela de 30 Hz: a regra antiga prende o lote em 1.
        let s = simular(&Cenario::novo(30.0, 2.0), &mut regra_antiga);
        assert!(s.regime().iter().all(|&n| n <= 2), "{:?}", s.regime());
    }

    #[test]
    fn sem_timestamp_o_lote_nao_oscila_nem_estoura_o_quadro_com_latencia_1_2_e_3() {
        let mut vistos = 0;
        for latencia in [1, 2, 3] {
            for hz in [30.0, 60.0, 144.0] {
                for real in [0.5, 2.0, 5.0, 10.0, 14.0] {
                    let c = Cenario::novo(hz, real).latencia(latencia).com_ruido();
                    let s = simular(&c, &mut politica_atual());
                    let nome = format!("{hz} Hz, {latencia} em voo, {real} ms por passada");
                    // O quadro não passa de ~2 x o orçamento (a regra antiga chegava a 100-133 ms).
                    assert!(
                        s.parede_maxima() <= 70.0,
                        "{nome}: parede de {:.1} ms, lotes {:?}",
                        s.parede_maxima(),
                        s.regime()
                    );
                    // E o lote não passa de 2 x o que cabe (a regra antiga chegava a 7 x).
                    let (_, mx) = s.minimo_e_maximo();
                    assert!(mx <= 2 * ideal(real) + 1, "{nome}: {:?}", s.regime());
                    // A vazão: a 60 Hz e a 144 Hz, mais da metade do ideal (30 Hz sem timestamp
                    // não tem como saber: fica no que a faixa morta deixa, e não estoura).
                    if hz >= 60.0 {
                        let ideal_por_s = f64::from(ideal(real)) * 1000.0 / ORCAMENTO_DA_PAREDE_MS;
                        assert!(
                            s.amostras_por_segundo() >= 0.55 * ideal_por_s,
                            "{nome}: {:.0} amostras/s contra ~{ideal_por_s:.0} ideais",
                            s.amostras_por_segundo()
                        );
                    }
                    vistos += 1;
                }
            }
        }
        assert_eq!(vistos, 45);
    }

    #[test]
    fn a_60_hz_na_fila_do_slint_o_lote_fica_em_poucos_valores_e_nao_vai_a_1_com_ruido() {
        // 5 ms por passada, latência 2, ruído: a regra antiga ia de 1 a 22; a nova fica entre
        // 4 e 12 (ideal 6) e a parede máxima cai de ~100-133 ms para ~67 ms.
        let c = Cenario::novo(60.0, 5.0).com_ruido();
        let s = simular(&c, &mut politica_atual());
        let (mn, mx) = s.minimo_e_maximo();
        assert!(
            mn >= 3 && mx <= 12,
            "lotes de {mn} a {mx}: {:?}",
            s.regime()
        );
        let antiga = simular(&c, &mut regra_antiga);
        assert!(antiga.parede_maxima() > s.parede_maxima());
        assert!(s.amostras_por_segundo() >= 0.9 * antiga.amostras_por_segundo());
    }

    #[test]
    fn a_tela_de_30_hz_sem_timestamp_nao_estoura_o_quadro_mas_nao_acha_o_ideal() {
        // Limitação conhecida (documentada no cabeçalho): a parede nunca fica abaixo de 33,3 ms, cai
        // na faixa morta e o lote para onde está. O que a política garante é não estourar.
        for latencia in [1, 2, 3] {
            let s = simular(
                &Cenario::novo(30.0, 5.0).latencia(latencia).com_ruido(),
                &mut politica_atual(),
            );
            assert!(s.parede_maxima() <= 36.0, "{:?}", s.regime());
            let (mn, mx) = s.minimo_e_maximo();
            assert!(mn >= 1 && mx <= 4, "{:?}", s.regime());
        }
    }

    #[test]
    fn no_modelo_do_pr_a_60_hz_com_5_10_e_14_ms_o_lote_fica_perto_de_6_3_e_2() {
        // O cenário do revisor do PR 42 (a política de antes dava 1): sem a quantização da fila do
        // Slint, a parede mostra o custo e o lote chega ao que cabe (6, 3 e 2).
        for (real, esperado) in [(5.0, 6u32), (10.0, 3), (14.0, 2)] {
            let c = Cenario {
                fila: Fila::Pr,
                ..Cenario::novo(60.0, real)
            };
            let s = simular(&c, &mut politica_atual());
            let fim = &s.lotes[s.lotes.len() - 10..];
            assert!(
                fim.iter().all(|&n| n == esperado),
                "passada de {real} ms: esperava {esperado}, lotes {:?}",
                s.lotes
            );
            for &n in &s.lotes {
                assert!(f64::from(n) * real <= 2.0 * ORCAMENTO_DA_PAREDE_MS + 1e-9);
            }
        }
    }

    #[test]
    fn a_144_hz_e_com_passadas_baratas_o_lote_respeita_o_maximo_e_o_crescimento() {
        // Passada de 0,5 ms: o lote sobe até o máximo por quadro (64).
        let s = simular(&Cenario::novo(60.0, 0.5), &mut politica_atual());
        assert_eq!(*s.lotes.last().unwrap(), PASSADAS_MAXIMAS_POR_QUADRO);
        // 25 ms por passada: não cabe mais de uma (a quantização da fila faz o lote espiar o 2 de
        // vez em quando, mas o quadro não passa de 70 ms).
        let s = simular(&Cenario::novo(60.0, 25.0), &mut politica_atual());
        assert!(s.regime().iter().all(|&n| n <= 2), "{:?}", s.regime());
        assert!(s.parede_maxima() <= 70.0, "{}", s.parede_maxima());
        // O lote cresce no máximo o dobro por quadro.
        for real in [0.5, 2.0, 5.0, 10.0, 14.0] {
            let s = simular(
                &Cenario::novo(60.0, real).com_ruido(),
                &mut politica_atual(),
            );
            for par in s.lotes.windows(2) {
                assert!(par[1] <= par[0] * 2, "passada de {real} ms: {:?}", s.lotes);
            }
        }
    }

    #[test]
    fn com_timestamp_o_lote_e_o_ideal_e_fica_sem_a_parede_interferir() {
        // O caminho que as placas do Felipe usam: o lote vai a ⌊30 / custo⌋ e fica lá, em qualquer
        // fila e frequência. A proteção da parede não pode tirar passada de quem cabe, mesmo com o
        // despertar da CPU variando.
        for latencia in [1, 2, 3] {
            // (A 30 Hz, com 1,5 ms de resto o quadro cabe em 33,3 ms e o lote também é o ideal, sem
            // corte: sonda R5 da segunda revisão do PR 45. Com um resto grande a proteção corta.)
            for hz in [30.0, 60.0, 144.0] {
                for real in [2.0, 5.0, 10.0, 14.0] {
                    for base in [0.5, 1.5] {
                        let c = Cenario {
                            timestamp: Some(real),
                            base,
                            jitter_t: 0.5,
                            ..Cenario::novo(hz, real).latencia(latencia)
                        };
                        let s = simular(&c, &mut politica_atual());
                        assert!(
                            s.regime().iter().all(|&n| n == ideal(real)),
                            "{hz} Hz, {latencia} em voo, {real} ms, resto {base}: {:?}",
                            s.regime()
                        );
                    }
                }
            }
        }
        // Com ruído no custo (3 %: uma GPU real é mais estável que isto) o orçamento de 30 ms, quase
        // uma vblank dupla, estoura de vez em quando de verdade, e a proteção pode cortar: no pior
        // caso, metade do ideal (o teto só dobra depois de 30 quadros bons ou no reinício, que a câmera
        // provoca a cada movimento).
        for latencia in [1, 2, 3] {
            for real in [2.0, 5.0, 10.0] {
                let c = Cenario {
                    timestamp: Some(real),
                    jitter: 0.03,
                    jitter_t: 0.5,
                    ..Cenario::novo(60.0, real).latencia(latencia)
                };
                let s = simular(&c, &mut politica_atual());
                let (mn, _) = s.minimo_e_maximo();
                assert!(
                    f64::from(mn) >= 0.5 * f64::from(ideal(real)),
                    "{latencia} em voo, {real} ms: {:?}",
                    s.regime()
                );
            }
        }
    }

    #[test]
    fn com_timestamp_e_o_quadro_estourando_por_causa_do_resto_a_parede_corta_e_o_lote_se_firma() {
        // M1: composição, G-buffer, interface e CPU somam 20 ms e não entram no timestamp do
        // compute. 6 passadas de 5 ms + 20 ms = 50 ms (3 vblanks) para sempre, se só o timestamp
        // mandasse. Com a proteção da parede o lote cai para o que cabe nas 2 vblanks (2) e fica.
        // (Com o teto que se recupera, N2, o lote sobe a 4 de vez em quando para conferir: o excesso
        // volta, a proteção corta de novo e a espera para soltar dobra, então as subidas rareiam.)
        let c = Cenario {
            timestamp: Some(5.0),
            base: 20.0,
            quadros: 900,
            ..Cenario::novo(60.0, 5.0).com_ruido()
        };
        let s = simular(&c, &mut politica_atual());
        let (mn, mx) = s.minimo_e_maximo();
        assert_eq!((mn, mx), (2, 4), "{:?}", s.regime());
        let altos = s.regime().iter().filter(|&&n| n > 2).count();
        assert!(altos * 8 <= s.regime().len(), "{altos}: {:?}", s.regime());
        assert!(
            s.lotes[s.lotes.len() - 300..]
                .iter()
                .filter(|&&n| n > 2)
                .count()
                <= 30,
            "{:?}",
            s.regime()
        );
        assert!(s.parede_maxima() <= 52.0, "{}", s.parede_maxima());
        // O exemplo do revisor (30 ms de compute e 3,4 ms de resto, que parecem 3 vblanks): com a GPU
        // em fila o quadro leva 33,6 ms de GPU e o Fifo entrega um por ~33,6 ms, com um 50 ms de vez
        // em quando. Não é excesso sustentado, e a proteção não pode tirar passada de quem cabe.
        let c = Cenario {
            timestamp: Some(5.0),
            base: 3.4,
            jitter_t: 0.5,
            ..Cenario::novo(60.0, 5.0)
        };
        let s = simular(&c, &mut politica_atual());
        assert!(s.regime().iter().all(|&n| n == 6), "{:?}", s.regime());
        // Sem a proteção (só o timestamp) o quadro fica em 50 ms.
        let c = Cenario { base: 20.0, ..c };
        let so_gpu = simular(&c, &mut |m, r, a| {
            escolher_lote(
                &MedidasDoQuadro {
                    parede_ms: None,
                    ..*m
                },
                r,
                a,
                EstadoDoLote::default(),
            )
            .passadas
        });
        assert!(so_gpu.parede_maxima() >= 49.0, "{}", so_gpu.parede_maxima());
    }

    #[test]
    fn um_timestamp_pequeno_demais_nao_leva_o_lote_a_64_para_sempre() {
        // O driver devolve um período errado: o timestamp diz 0,5 ms por passada, o custo real é
        // 5 ms. Sem a parede o lote iria a 64 (quadros de 300 ms); com ela é contido.
        let c = Cenario {
            timestamp: Some(0.5),
            ..Cenario::novo(60.0, 5.0).com_ruido()
        };
        let s = simular(&c, &mut politica_atual());
        assert!(s.parede_maxima() <= 70.0 * 2.0, "{}", s.parede_maxima());
        let (_, mx) = s.minimo_e_maximo();
        assert!(mx <= 12, "{:?}", s.regime());
        let sem = simular(&c, &mut |m, r, a| {
            escolher_lote(
                &MedidasDoQuadro {
                    parede_ms: None,
                    ..*m
                },
                r,
                a,
                EstadoDoLote::default(),
            )
            .passadas
        });
        assert_eq!(*sem.regime().last().unwrap(), 60, "30 / 0,5");
    }

    #[test]
    fn as_medidas_do_quadro_levam_a_parede_o_callback_e_o_timestamp_e_o_reinicio_zera_tudo() {
        let m = montar_medidas(false, Some(3.0), 9.0, Some(40.0));
        assert_eq!(
            m,
            MedidasDoQuadro {
                gpu_ms_por_passada: Some(3.0),
                callback_ms_por_passada: Some(9.0),
                parede_ms: Some(40.0),
            }
        );
        // Callback 0 = ainda não houve; intervalo velho demais não vale; sem quadro anterior, nada.
        let m = montar_medidas(false, None, 0.0, Some(PAREDE_VELHA_MS + 1.0));
        assert_eq!(m, MedidasDoQuadro::default());
        assert_eq!(
            montar_medidas(false, None, 0.0, None).parede_ms,
            None,
            "sem quadro anterior"
        );
        // O quadro que reinicia não tem medida nenhuma, mesmo havendo timestamp e intervalo.
        assert_eq!(
            montar_medidas(true, Some(3.0), 9.0, Some(40.0)),
            MedidasDoQuadro::default()
        );
        // E a parede escolhe o lote: sem ela, o quadro de 80 ms não cortaria nada.
        let com = montar_medidas(false, None, 4.0, Some(80.0));
        let sem = montar_medidas(false, None, 4.0, None);
        assert_eq!(escolher(&com, 1024, 8).passadas, 3);
        assert_eq!(escolher(&sem, 1024, 8).passadas, 7);
    }

    #[test]
    fn a_parede_so_vale_como_o_intervalo_do_quadro_seguinte() {
        assert_eq!(parede_do_quadro(None), None);
        assert_eq!(parede_do_quadro(Some(16.7)), Some(16.7));
        assert_eq!(
            parede_do_quadro(Some(PAREDE_VELHA_MS)),
            Some(PAREDE_VELHA_MS)
        );
        assert_eq!(parede_do_quadro(Some(PAREDE_VELHA_MS + 1.0)), None);
        assert_eq!(parede_do_quadro(Some(0.0)), None);
        assert_eq!(parede_do_quadro(Some(f64::NAN)), None);
    }

    #[test]
    fn amostras_por_segundo_e_a_media_movel() {
        assert_eq!(amostras_por_segundo(6, 100.0), Some(60.0));
        assert_eq!(amostras_por_segundo(0, 16.0), None);
        assert_eq!(amostras_por_segundo(4, 0.0), None);
        assert_eq!(amostras_por_segundo(4, f64::NAN), None);
        assert_eq!(suavizar(None, 80.0), 80.0);
        assert_eq!(suavizar(Some(80.0), 40.0), 70.0);
        assert_eq!(suavizar(Some(f64::NAN), 40.0), 40.0);
    }

    #[test]
    fn o_peso_da_mistura_so_chega_a_1_com_as_amostras_e_o_tempo() {
        // Sem tempo nenhum: 0, tenha as amostras que tiver.
        assert_eq!(peso_da_mistura(0, 0.0), 0.0);
        assert_eq!(peso_da_mistura(1024, 0.0), 0.0);
        // Pelas amostras (tempo de sobra): 1/8, 4/8, 8/8.
        assert_eq!(peso_da_mistura(1, 1e6), 0.125);
        assert_eq!(peso_da_mistura(4, 1e6), 0.5);
        assert_eq!(peso_da_mistura(8, 1e6), 1.0);
        assert_eq!(peso_da_mistura(1024, 1e6), 1.0);
        // Pelo tempo (amostras de sobra): 150 ms = metade, 300 ms = 1.
        assert_eq!(peso_da_mistura(64, 150.0), 0.5);
        assert_eq!(peso_da_mistura(64, 300.0), 1.0);
        assert_eq!(peso_da_mistura(64, 3000.0), 1.0);
        // O que demorar mais: 8 amostras aos 100 ms (1/3) e 3 amostras aos 300 ms (3/8).
        assert!((peso_da_mistura(8, 100.0) - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(peso_da_mistura(3, 300.0), 0.375);
        // Relógio sem sentido: não prende a imagem na metade.
        assert_eq!(peso_da_mistura(8, f64::NAN), 1.0);
        assert_eq!(peso_da_mistura(8, -5.0), 0.0);
    }

    #[test]
    fn a_mistura_termina_com_o_tempo_e_as_amostras_ou_o_teto_se_for_menor_que_8() {
        assert!(!mistura_terminou(1024, 1024, 299.0), "falta tempo");
        assert!(mistura_terminou(1024, 1024, 300.0));
        assert!(!mistura_terminou(7, 1024, 1e6), "faltam amostras");
        assert!(mistura_terminou(8, 1024, 300.0));
        // Teto menor que 8: o teto basta (senão nunca terminaria).
        assert!(mistura_terminou(4, 4, 300.0));
        assert!(!mistura_terminou(3, 4, 300.0));
        assert!(!mistura_terminou(0, 0, 1e6), "sem amostras nunca");
        assert!(mistura_terminou(8, 8, f64::NAN));
    }

    #[test]
    fn mediana_e_percentil_da_bancada() {
        assert_eq!(mediana(&[]), None);
        assert_eq!(mediana(&[3.0]), Some(3.0));
        assert_eq!(mediana(&[9.0, 1.0, 5.0]), Some(5.0));
        // Tamanho par: o de cima.
        assert_eq!(mediana(&[4.0, 1.0, 3.0, 2.0]), Some(3.0));
        assert_eq!(mediana(&[f64::NAN, 2.0, 8.0, f64::NAN, 4.0]), Some(4.0));
        let xs: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentil(&xs, 0.0), Some(1.0));
        assert_eq!(percentil(&xs, 1.0), Some(100.0));
        assert_eq!(percentil(&xs, 0.95), Some(95.0));
        assert_eq!(
            percentil(&xs, 7.0),
            Some(100.0),
            "p fora de [0, 1] é limitado"
        );
        assert_eq!(percentil(&[f64::NAN], 0.5), None);
    }

    #[test]
    fn o_diagnostico_diz_de_onde_veio_a_medida() {
        let d = DiagnosticoDaIndireta {
            origem: OrigemDaMedida::Timestamp,
            ms_por_passada: Some(3.25),
            passadas_no_quadro: 8,
            amostras_por_segundo: Some(480.4),
            parede_ms: Some(16.7),
            faixas_por_passada: 1,
        };
        assert_eq!(
            d.texto(),
            "GPU 3,25 ms por passada (timestamp), 8 passadas no quadro, 480 amostras/s"
        );
        let p = DiagnosticoDaIndireta {
            origem: OrigemDaMedida::Parede,
            ms_por_passada: Some(5.04),
            passadas_no_quadro: 6,
            amostras_por_segundo: None,
            parede_ms: Some(30.0),
            faixas_por_passada: 1,
        };
        assert_eq!(
            p.texto(),
            "até 5,0 ms por passada (parede), 6 passadas no quadro"
        );
        let n = DiagnosticoDaIndireta::default();
        assert_eq!(
            n.texto(),
            "custo ainda não medido (sem medida), 0 passadas no quadro"
        );
        assert!(OrigemDaMedida::Timestamp.e_exata());
        assert!(!OrigemDaMedida::Parede.e_exata() && !OrigemDaMedida::Callback.e_exata());
    }

    #[test]
    fn o_custo_mostrado_e_exato_com_timestamp_e_o_menor_limite_nas_outras_origens() {
        let m = MedidasDoQuadro {
            gpu_ms_por_passada: Some(2.0),
            callback_ms_por_passada: Some(9.0),
            parede_ms: Some(30.0),
        };
        let custo = DiagnosticoDaIndireta::custo_mostrado;
        assert_eq!(custo(&m, OrigemDaMedida::Timestamp, 5), Some(2.0));
        // Parede 30 ms com 5 passadas = 6 ms: menor que o callback (9).
        assert_eq!(custo(&m, OrigemDaMedida::Parede, 5), Some(6.0));
        // Com 2 passadas, 15 ms: o callback (9) é o menor.
        assert_eq!(custo(&m, OrigemDaMedida::Callback, 2), Some(9.0));
        assert_eq!(custo(&m, OrigemDaMedida::Nenhuma, 2), None);
        let so_parede = MedidasDoQuadro {
            parede_ms: Some(30.0),
            ..Default::default()
        };
        assert_eq!(custo(&so_parede, OrigemDaMedida::Parede, 3), Some(10.0));
    }

    // ---- Faixas (B3) ----

    #[test]
    fn a_passada_que_cabe_no_orcamento_nao_se_divide() {
        // Até 30 ms por passada: 1 faixa (a passada inteira, como antes do B3).
        assert_eq!(
            faixas_por_passada(Some(30.0), true, 1080, 2_000_000, 1, 0.0),
            1
        );
        assert_eq!(
            faixas_por_passada(Some(3.0), true, 1080, 2_000_000, 8, 0.0),
            1
        );
        // Acima, `⌈custo / 7,5⌉`: 41 ms (cozinha na RTX 3050) são 6 faixas de ~6,9 ms, e o quadro
        // faz 4 (27 ms); 128 ms (apartamento) são 18.
        assert_eq!(
            faixas_por_passada(Some(41.2), true, 1080, 2_000_000, 1, 0.0),
            6
        );
        assert_eq!(
            faixas_por_passada(Some(128.6), true, 1080, 2_000_000, 1, 0.0),
            18
        );
        assert_eq!(
            faixas_por_passada(Some(30.1), true, 1080, 2_000_000, 1, 0.0),
            5
        );
    }

    #[test]
    fn a_histerese_entra_acima_de_30_ms_e_so_volta_abaixo_de_24_ms() {
        let f = |c: f64, exato: bool, atual: u32| {
            faixas_por_passada(Some(c), exato, 1080, 2_000_000, atual, 0.0)
        };
        // Em passada inteira, 24 a 30 ms ficam inteiros; só acima de 30 divide.
        assert_eq!(f(27.0, true, 1), 1);
        assert_eq!(f(30.1, true, 1), 5);
        // Já em faixas, 24 a 30 ms continuam em faixas (a medida em faixas inclui a fusão e a cauda
        // de cada despacho); só abaixo de 24 ms volta à passada inteira.
        assert_eq!(f(27.0, true, 5), 4);
        assert_eq!(f(24.0, true, 5), 1);
        assert_eq!(f(23.9, true, 5), 1);
        // O limite superior (parede/callback) também volta, quando prova que a passada cabe...
        assert_eq!(f(10.0, false, 6), 1);
        assert_eq!(f(24.0, false, 6), 1);
        // ... e nunca diminui as faixas acima disso (só cresce).
        assert_eq!(f(27.0, false, 6), 6);
        assert_eq!(f(60.0, false, 2), 8);
        assert_eq!(f(30.1, false, 8), 8);
        // Sem medida o primeiro quadro grande já sai em faixas, e passada inteira que cabe fica.
        assert_eq!(f(10.0, false, 1), 1);
    }

    #[test]
    fn o_custo_fixo_do_quadro_so_conta_quando_a_parede_passa_da_tela() {
        // Quadro limitado pela tela (<= 25 ms): o resto é espera, não custo fixo.
        assert_eq!(custo_fixo_do_quadro(16.7, 3.0), Some(0.0));
        assert_eq!(custo_fixo_do_quadro(25.0, 3.0), Some(0.0));
        // Quadro longo: a parede menos o compute do lote que ela mostra.
        assert_eq!(custo_fixo_do_quadro(46.0, 12.0), Some(34.0));
        // Nunca negativo, e sem sentido não é medida.
        assert_eq!(custo_fixo_do_quadro(40.0, 50.0), Some(0.0));
        assert_eq!(custo_fixo_do_quadro(f64::NAN, 1.0), None);
        assert_eq!(custo_fixo_do_quadro(0.0, 1.0), None);
    }

    #[test]
    fn com_o_custo_fixo_alto_a_faixa_custa_o_triplo_dele_e_nao_um_quarto_do_orcamento() {
        // Sem custo fixo, ou pequeno: 7,5 ms por faixa (um quarto do orçamento).
        assert_eq!(custo_alvo_da_faixa(0.0), 7.5);
        assert_eq!(custo_alvo_da_faixa(2.0), 7.5);
        // A partir de 2,5 ms de custo fixo o triplo passa de 7,5 ms.
        assert_eq!(custo_alvo_da_faixa(3.0), 9.0);
        assert_eq!(custo_alvo_da_faixa(f64::NAN), 7.5);
        // Custo fixo de 10 ms: faixas de 30 ms. De 34 ms (o lavapipe a 1024 x 768): 102 ms, e o teto
        // de 90 ms (três vezes o orçamento) vale.
        assert_eq!(custo_alvo_da_faixa(10.0), 30.0);
        assert_eq!(custo_alvo_da_faixa(34.0), FAIXA_MAXIMA_MS);
        assert_eq!(FAIXA_MAXIMA_MS, 90.0);
        // A passada de 300 ms: 40 faixas sem o custo fixo (o defeito do I5), 4 com ele.
        let f = |fixo: f64| faixas_por_passada(Some(300.0), true, 768, 786_432, 1, fixo);
        assert_eq!(f(0.0), 40);
        assert_eq!(f(34.0), 4);
        // O custo fixo não divide passada que cabe.
        assert_eq!(
            faixas_por_passada(Some(20.0), true, 768, 786_432, 1, 34.0),
            1
        );
    }

    #[test]
    fn as_faixas_tem_teto_e_so_crescem_com_um_limite_superior() {
        // No máximo 64, e as que as linhas permitem (8 linhas cada).
        assert_eq!(
            faixas_por_passada(Some(5000.0), true, 1080, 2_000_000, 1, 0.0),
            64
        );
        assert_eq!(faixas_por_passada(Some(5000.0), true, 48, 3000, 1, 0.0), 6);
        assert_eq!(faixas_por_passada(Some(5000.0), true, 4, 100, 1, 0.0), 1);
        // Sem medida: pelo tamanho do quadro (1 faixa por 0,25 Mpx, no máximo 8).
        assert_eq!(faixas_por_passada(None, false, 120, 160 * 120, 1, 0.0), 1);
        assert_eq!(faixas_por_passada(None, false, 540, 960 * 540, 1, 0.0), 2);
        assert_eq!(
            faixas_por_passada(None, false, 1080, 1920 * 1080, 1, 0.0),
            8
        );
        assert_eq!(faixas_sem_medida(100), 1);
        assert_eq!(faixas_sem_medida(10_000_000), FAIXAS_SEM_MEDIDA_MAXIMAS);
        // Entre as marcas (24 a 30 ms) o limite superior mantém as faixas; o exato recalcula.
        assert_eq!(
            faixas_por_passada(Some(28.0), false, 1080, 2_000_000, 12, 0.0),
            12
        );
        assert_eq!(
            faixas_por_passada(Some(28.0), true, 1080, 2_000_000, 12, 0.0),
            4
        );
        // Valores sem sentido contam como sem medida.
        assert_eq!(
            faixas_por_passada(Some(f64::NAN), true, 1080, 2_000_000, 1, 0.0),
            8
        );
    }

    #[test]
    fn o_plano_de_faixas_cobre_a_altura_em_multiplos_de_8_linhas() {
        assert_eq!(
            plano_de_faixas(1080, 1),
            PlanoDeFaixas {
                linhas: 1080,
                faixas: 1
            }
        );
        // 6 faixas: ⌈1080 / 6⌉ = 180, arredondado a 184 (múltiplo de 8): 6 faixas (a última de 160).
        let p = plano_de_faixas(1080, 6);
        assert_eq!((p.linhas, p.faixas), (184, 6));
        assert!(u64::from(p.linhas) * u64::from(p.faixas) >= 1080);
        assert!(u64::from(p.linhas) * u64::from(p.faixas - 1) < 1080);
        assert_eq!(p.linhas % LINHAS_MINIMAS_DA_FAIXA, 0);
        // Altura pequena: nunca mais linhas que a altura.
        let p = plano_de_faixas(36, 8);
        assert_eq!((p.linhas, p.faixas), (8, 5));
        assert_eq!(plano_de_faixas(5, 64).linhas, 5);
        assert_eq!(plano_de_faixas(0, 3).faixas, 1);
    }

    #[test]
    fn as_faixas_e_as_linhas_que_faltam_ate_o_teto() {
        // 10 amostras, 3 completas e 100 linhas da 4ª, altura 1080, faixas de 184 linhas.
        assert_eq!(
            faixas_restantes(3, 10, 100, 1080, 184),
            (7 * 1080 - 100u32).div_ceil(184)
        );
        assert_eq!(faixas_restantes(10, 10, 0, 1080, 184), 0);
        assert_eq!(faixas_restantes(0, 1, 0, 1080, 1080), 1);
        // O quadro de 4 faixas não passa do que falta.
        assert_eq!(linhas_do_quadro(4, 184, 0, 10, 0, 1080), 736);
        assert_eq!(linhas_do_quadro(4, 184, 9, 10, 700, 1080), 380);
        assert_eq!(linhas_do_quadro(4, 184, 10, 10, 0, 1080), 0);
        // Passadas inteiras (1 faixa = altura): o lote são as passadas, como antes.
        assert_eq!(linhas_do_quadro(3, 120, 0, 1024, 0, 120), 360);
        assert_eq!(faixas_restantes(7, 1024, 0, 120, 120), 1017);
    }

    #[test]
    fn mudar_a_unidade_do_lote_reescala_os_lotes_e_o_teto_da_parede() {
        let mut h = HistoricoDeLotes::default();
        h.registrar(2);
        h.registrar(3);
        // 1 passada inteira = 6 faixas: os lotes sobem 6 vezes; ao voltar, arredondam para cima.
        h.reescalar(1, 6);
        assert_eq!((h.ultimo(), h.na_parede()), (18, 12));
        h.reescalar(6, 1);
        assert_eq!((h.ultimo(), h.na_parede()), (3, 2));
        let mut e = EstadoDoLote {
            teto_da_parede: Some(2),
            ..Default::default()
        };
        e = e.reescalar(1, 6);
        assert_eq!(e.teto_da_parede, Some(12));
        assert_eq!(e.reescalar(6, 1).teto_da_parede, Some(2));
        assert_eq!(
            EstadoDoLote::default().reescalar(1, 6),
            EstadoDoLote::default()
        );
    }

    #[test]
    fn a_politica_roda_em_faixas_com_o_custo_da_faixa() {
        // 41 ms por passada em 6 faixas: 6,9 ms por faixa, 4 faixas cabem em 30 ms (27 ms).
        let por_faixa = so_gpu(41.2 / 6.0);
        assert_eq!(escolher(&por_faixa, 6, 64).passadas, 4);
        // Crescendo do lote de 1 faixa (no máximo o dobro): 1, 2, 4.
        assert_eq!(escolher(&por_faixa, 60, 1).passadas, 2);
        assert_eq!(escolher(&por_faixa, 60, 2).passadas, 4);
        // E nunca passa das faixas que faltam.
        assert_eq!(escolher(&por_faixa, 3, 64).passadas, 3);
    }

    #[test]
    fn o_diagnostico_em_faixas_diz_as_faixas_e_as_amostras_por_segundo() {
        let d = DiagnosticoDaIndireta {
            origem: OrigemDaMedida::Timestamp,
            ms_por_passada: Some(41.2),
            passadas_no_quadro: 4,
            amostras_por_segundo: Some(20.0),
            parede_ms: Some(33.3),
            faixas_por_passada: 6,
        };
        assert_eq!(
            d.texto(),
            "GPU 41,20 ms por passada (timestamp), 4 de 6 faixas por passada no quadro, 20 amostras/s"
        );
        // 4 faixas de 6 em 33,3 ms: 0,67 amostra por quadro = 20 amostras/s.
        let a = amostras_por_segundo_em_faixas(4, 6, 33.3).expect("taxa");
        assert!((a - 20.02).abs() < 0.05, "{a}");
        assert_eq!(amostras_por_segundo_em_faixas(0, 6, 33.3), None);
        assert_eq!(amostras_por_segundo_em_faixas(3, 6, 0.0), None);
        assert_eq!(
            amostras_por_segundo_em_faixas(3, 1, 30.0),
            amostras_por_segundo(3, 30.0)
        );
    }
}
