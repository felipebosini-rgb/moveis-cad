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
//!    intervalo da tela, o quadro alonga e o intervalo passa a ser `lote × custo`: a regra
//!    proporcional `lote × orçamento / parede` converge para o lote que cabe, sem oscilar.
//! 3. **Callback** de `on_submitted_work_done`: mede **latência** (o wgpu só o chama num `submit`
//!    depois de a GPU terminar), nunca o custo. Vale como **limite superior** do custo por passada:
//!    `⌊30 ms / medida⌋` é um lote que com certeza cabe, e serve de piso enquanto o quadro não
//!    estoura. Sozinha ela prende o lote em 1 a 60 Hz (a medida é ~16,7 ms ÷ n), que era o defeito.

/// Tempo de GPU por quadro para a luz indireta (ms), quando o custo é conhecido (timestamp).
pub const ORCAMENTO_MS: f64 = 30.0;
/// O quadro inteiro pode durar até isto (ms) sem que o lote seja cortado: um quadro a 30 Hz. Um
/// pouco acima de [`ORCAMENTO_MS`] porque a parede inclui, além do compute, a composição e a
/// interface (e o ciclo de 30 ms exatos já estouraria por uma fração).
pub const ORCAMENTO_DA_PAREDE_MS: f64 = 1000.0 / 30.0;
/// Abaixo desta parede (ms) o quadro está na cadência da tela e a medida não informa o custo: o lote
/// cresce de um em um se a regra proporcional não o fizer crescer.
pub const PAREDE_SEM_INFORMACAO_MS: f64 = 18.0;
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

/// O lote escolhido e a medida que o decidiu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lote {
    pub passadas: u32,
    pub origem: OrigemDaMedida,
}

fn valida(x: Option<f64>) -> Option<f64> {
    x.filter(|v| v.is_finite() && *v > 0.0)
}

/// Quantas passadas somar neste quadro (função pura).
///
/// `anterior` é o lote do quadro anterior (0 conta como 1) e `restantes` quantas amostras faltam
/// para o teto. O resultado fica entre 1 e [`PASSADAS_MAXIMAS_POR_QUADRO`], **no máximo o dobro**
/// de `anterior` (a medida pode estar errada ou velha: o crescimento é gradual) e sem passar de
/// `restantes`. A ordem das medidas é a do cabeçalho:
///
/// 1. com timestamp: `⌊ORCAMENTO_MS / custo⌋`;
/// 2. com a parede do quadro: `⌊anterior × ORCAMENTO_DA_PAREDE_MS / parede⌋` (cresce se a parede
///    está abaixo do orçamento, corta na proporção do excesso se passou; abaixo de
///    [`PAREDE_SEM_INFORMACAO_MS`] a parede não informa e o lote cresce de um em um no mínimo),
///    com o limite superior do callback como piso enquanto o quadro não estoura;
/// 3. só com o callback: `⌊ORCAMENTO_MS / medida⌋`, que é seguro mas pessimista;
/// 4. sem nada: 1.
pub fn escolher_lote(m: &MedidasDoQuadro, restantes: u32, anterior: u32) -> Lote {
    let anterior = anterior.max(1);
    let limitar = |n: u32| {
        n.clamp(1, PASSADAS_MAXIMAS_POR_QUADRO)
            .min(anterior.saturating_mul(2))
            .min(restantes)
    };
    if let Some(ms) = valida(m.gpu_ms_por_passada) {
        return Lote {
            passadas: limitar((ORCAMENTO_MS / ms).floor() as u32),
            origem: OrigemDaMedida::Timestamp,
        };
    }
    // O que cabe com certeza: o custo real não passa da medida do callback.
    let seguro = valida(m.callback_ms_por_passada).map(|ms| (ORCAMENTO_MS / ms).floor() as u32);
    if let Some(parede) = valida(m.parede_ms) {
        let proporcional =
            ((f64::from(anterior) * ORCAMENTO_DA_PAREDE_MS / parede).floor() as u32).max(1);
        let mut n = if parede < PAREDE_SEM_INFORMACAO_MS && proporcional <= anterior {
            anterior.saturating_add(1)
        } else {
            proporcional
        };
        let mut origem = OrigemDaMedida::Parede;
        if parede <= ORCAMENTO_DA_PAREDE_MS
            && let Some(s) = seguro
            && s > n
        {
            n = s;
            origem = OrigemDaMedida::Callback;
        }
        return Lote {
            passadas: limitar(n),
            origem,
        };
    }
    if let Some(s) = seguro {
        return Lote {
            passadas: limitar(s),
            origem: OrigemDaMedida::Callback,
        };
    }
    Lote {
        passadas: limitar(1),
        origem: OrigemDaMedida::Nenhuma,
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
        let mut s = format!(
            "{custo} ({}), {} passadas no quadro",
            self.origem.nome(),
            self.passadas_no_quadro
        );
        if let Some(a) = self.amostras_por_segundo {
            s.push_str(&format!(", {} amostras/s", virgula(a, 0)));
        }
        s
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn so_gpu(ms: f64) -> MedidasDoQuadro {
        MedidasDoQuadro {
            gpu_ms_por_passada: Some(ms),
            ..Default::default()
        }
    }

    #[test]
    fn com_timestamp_o_lote_e_o_que_cabe_nos_30_ms_ate_o_teto_e_o_dobro() {
        let l = escolher_lote(&so_gpu(3.0), 1024, 64);
        assert_eq!(l.passadas, 10);
        assert_eq!(l.origem, OrigemDaMedida::Timestamp);
        assert_eq!(escolher_lote(&so_gpu(100.0), 1024, 64).passadas, 1);
        assert_eq!(
            escolher_lote(&so_gpu(0.01), 1024, 64).passadas,
            PASSADAS_MAXIMAS_POR_QUADRO
        );
        assert_eq!(escolher_lote(&so_gpu(1.0), 5, 64).passadas, 5);
        // No máximo o dobro do lote anterior (e o anterior 0 vale 1).
        assert_eq!(escolher_lote(&so_gpu(0.01), 1024, 1).passadas, 2);
        assert_eq!(escolher_lote(&so_gpu(0.01), 1024, 2).passadas, 4);
        assert_eq!(escolher_lote(&so_gpu(0.01), 1024, 5).passadas, 10);
        assert_eq!(escolher_lote(&so_gpu(0.01), 1024, 0).passadas, 2);
        assert_eq!(escolher_lote(&so_gpu(10.0), 1024, 64).passadas, 3);
    }

    #[test]
    fn medida_sem_sentido_nao_conta() {
        for ruim in [f64::NAN, 0.0, -1.0, f64::INFINITY] {
            let m = MedidasDoQuadro {
                gpu_ms_por_passada: Some(ruim),
                callback_ms_por_passada: Some(ruim),
                parede_ms: Some(ruim),
            };
            let l = escolher_lote(&m, 9, 64);
            assert_eq!(
                (l.passadas, l.origem),
                (1, OrigemDaMedida::Nenhuma),
                "{ruim}"
            );
        }
        assert_eq!(
            escolher_lote(&MedidasDoQuadro::default(), 1024, 64).passadas,
            1
        );
    }

    #[test]
    fn o_timestamp_manda_mesmo_havendo_parede_e_callback() {
        // Parede e callback dizem "estourou" e "1 só"; o timestamp diz que cabem 10.
        let m = MedidasDoQuadro {
            gpu_ms_por_passada: Some(3.0),
            callback_ms_por_passada: Some(16.7),
            parede_ms: Some(80.0),
        };
        let l = escolher_lote(&m, 1024, 64);
        assert_eq!((l.passadas, l.origem), (10, OrigemDaMedida::Timestamp));
    }

    #[test]
    fn so_com_o_callback_o_lote_e_o_que_cabe_com_certeza_e_o_defeito_do_n1_aparece() {
        let cb = |ms| MedidasDoQuadro {
            callback_ms_por_passada: Some(ms),
            ..Default::default()
        };
        let l = escolher_lote(&cb(3.0), 1024, 64);
        assert_eq!((l.passadas, l.origem), (10, OrigemDaMedida::Callback));
        // A 60 Hz o callback de uma passada só mede ~16,7 ms: o lote não sai de 1. É isto que a
        // parede do quadro resolve.
        assert_eq!(escolher_lote(&cb(16.7), 1024, 1).passadas, 1);
        assert_eq!(escolher_lote(&cb(16.7), 1024, 8).passadas, 1);
    }

    #[test]
    fn a_parede_abaixo_do_orcamento_faz_o_lote_crescer() {
        let parede = |w| MedidasDoQuadro {
            parede_ms: Some(w),
            ..Default::default()
        };
        // Parede na cadência da tela (16,7 ms), sem informação: cresce de um em um no mínimo...
        assert_eq!(escolher_lote(&parede(16.7), 1024, 1).passadas, 2);
        // ...e na proporção quando ela dá mais: 3 x 33,3 / 16,7 = 5,99 -> 5, no máximo o dobro (6).
        assert_eq!(escolher_lote(&parede(16.7), 1024, 3).passadas, 5);
        // Já informativa (25 ms com 5 passadas): 5 x 33,3 / 25 = 6,66 -> 6.
        let l = escolher_lote(&parede(25.0), 1024, 5);
        assert_eq!((l.passadas, l.origem), (6, OrigemDaMedida::Parede));
        // No orçamento: fica.
        assert_eq!(escolher_lote(&parede(33.0), 1024, 6).passadas, 6);
    }

    #[test]
    fn a_parede_acima_do_orcamento_corta_na_proporcao_do_excesso() {
        let parede = |w| MedidasDoQuadro {
            parede_ms: Some(w),
            ..Default::default()
        };
        // 8 passadas em 66,6 ms: a metade.
        assert_eq!(escolher_lote(&parede(66.6), 1024, 8).passadas, 4);
        // 4 passadas em 56 ms (14 ms cada): 4 x 33,3 / 56 = 2,38 -> 2.
        assert_eq!(escolher_lote(&parede(56.0), 1024, 4).passadas, 2);
        // Nunca abaixo de 1.
        assert_eq!(escolher_lote(&parede(400.0), 1024, 2).passadas, 1);
    }

    #[test]
    fn o_callback_e_o_piso_do_lote_enquanto_o_quadro_nao_estoura() {
        // Parede 16,7 ms (a parede sozinha daria 5) e o callback diz que 7 passadas (30 / 4 = 7)
        // cabem com certeza: o lote sobe a 6, o dobro do anterior (3).
        let m = MedidasDoQuadro {
            callback_ms_por_passada: Some(4.0),
            parede_ms: Some(16.7),
            ..Default::default()
        };
        let l = escolher_lote(&m, 1024, 3);
        assert_eq!((l.passadas, l.origem), (6, OrigemDaMedida::Callback));
        // Um callback pior que a parede não atrapalha: vale o maior.
        let pior = MedidasDoQuadro {
            callback_ms_por_passada: Some(16.7),
            ..m
        };
        let l = escolher_lote(&pior, 1024, 3);
        assert_eq!((l.passadas, l.origem), (5, OrigemDaMedida::Parede));
        // Mas se o quadro estourou o orçamento (outra coisa pesada), a parede corta e o piso não vale.
        let estourou = MedidasDoQuadro {
            parede_ms: Some(80.0),
            ..m
        };
        assert_eq!(escolher_lote(&estourou, 1024, 4).passadas, 1);
    }

    #[test]
    fn nao_passa_do_que_falta_para_o_teto() {
        let m = MedidasDoQuadro {
            parede_ms: Some(16.7),
            ..Default::default()
        };
        assert_eq!(escolher_lote(&m, 1, 8).passadas, 1);
        assert_eq!(escolher_lote(&m, 3, 8).passadas, 3);
    }

    // -------------------------------------------------------------------------------------------
    // O cenário do revisor (N1): a política dentro do modelo de callback de `simula_orcamento.py`.
    // -------------------------------------------------------------------------------------------

    /// O resultado da simulação: o lote de cada quadro e as amostras feitas.
    struct Simulado {
        lotes: Vec<u32>,
        amostras: u32,
    }

    /// Porta de `simula_orcamento.py` (sondas-pr42-segunda): o quadro k começa em `t`, com a tela
    /// em `periodo` ms (Fifo, no máximo um quadro na fila). O compute de `n` passadas é submetido
    /// em `t` e a GPU o termina em `max(t, gpu_livre) + n × real`. Os submits que fazem o wgpu
    /// chamar o callback são o do começo do quadro, o da composição (`t + 0,2`) e o da interface
    /// (`t + 2`). A medida do callback é `(1º submit >= fim - início) / n`. A política recebe a
    /// medida do callback e a **parede** (o intervalo entre os dois últimos quadros); `com_parede`
    /// desliga a parede, que é a política de antes do B3a.
    fn simular(periodo: f64, real: f64, com_parede: bool, quadros: usize) -> Simulado {
        let (mut t, mut gpu_livre, mut anterior) = (0.0f64, 0.0f64, 1u32);
        let (mut callback, mut amostras) = (None::<f64>, 0u32);
        let mut pendentes: Vec<(f64, f64, u32)> = Vec::new(); // (fim na GPU, início, n)
        let mut lotes = Vec::new();
        let mut inicio_anterior: Option<f64> = None;
        let disparar = |s: f64, pendentes: &mut Vec<(f64, f64, u32)>| {
            let mut medida = None;
            pendentes.retain(|&(fim, ini, n)| {
                if fim <= s {
                    medida = Some((s - ini) / f64::from(n));
                    false
                } else {
                    true
                }
            });
            medida
        };
        for k in 0..quadros {
            if let Some(m) = disparar(t, &mut pendentes) {
                callback = Some(m);
            }
            // O quadro 0 reinicia (lote 1, sem parede); o 1 tem uma parede que inclui o reinício.
            let parede = if com_parede && k >= 2 {
                parede_do_quadro(inicio_anterior.map(|i| t - i))
            } else {
                None
            };
            let n = if k == 0 {
                1
            } else {
                escolher_lote(
                    &MedidasDoQuadro {
                        gpu_ms_por_passada: None,
                        callback_ms_por_passada: callback,
                        parede_ms: parede,
                    },
                    1_000_000 - amostras,
                    anterior,
                )
                .passadas
            };
            let inicio_gpu = t.max(gpu_livre);
            let fim = inicio_gpu + f64::from(n) * real;
            gpu_livre = fim + 0.3;
            pendentes.push((fim, t, n));
            anterior = n;
            amostras += n;
            for s in [t + 0.2, t + 2.0] {
                if let Some(m) = disparar(s, &mut pendentes) {
                    callback = Some(m);
                }
            }
            lotes.push(n);
            inicio_anterior = Some(t);
            t = (t + periodo).max(gpu_livre - periodo);
        }
        Simulado { lotes, amostras }
    }

    #[test]
    fn a_60_hz_sem_a_parede_o_lote_fica_preso_em_1_como_na_revisao() {
        // A política de antes (só o callback) com passadas reais de 5, 10 e 14 ms.
        for real in [5.0, 10.0, 14.0] {
            let s = simular(1000.0 / 60.0, real, false, 60);
            assert!(
                s.lotes.iter().all(|&n| n == 1),
                "passada de {real} ms: {:?}",
                s.lotes
            );
            assert_eq!(s.amostras, 60);
        }
    }

    #[test]
    fn a_60_hz_com_a_parede_o_lote_chega_a_6_3_e_2() {
        // O que o orçamento permite: ⌊30/5⌋ = 6, ⌊30/10⌋ = 3, ⌊30/14⌋ = 2.
        for (real, esperado) in [(5.0, 6u32), (10.0, 3), (14.0, 2)] {
            let s = simular(1000.0 / 60.0, real, true, 60);
            let fim = &s.lotes[s.lotes.len() - 10..];
            assert!(
                fim.iter().all(|&n| n == esperado),
                "passada de {real} ms: esperava {esperado}, lotes {:?}",
                s.lotes
            );
            // E o lote não ultrapassa o que um quadro de 30 Hz comporta, nem de passagem.
            for &n in &s.lotes {
                assert!(f64::from(n) * real <= 2.0 * ORCAMENTO_DA_PAREDE_MS + 1e-9);
            }
        }
    }

    #[test]
    fn a_144_hz_e_com_passadas_baratas_o_lote_tambem_converge_e_respeita_o_maximo() {
        let s = simular(1000.0 / 144.0, 5.0, true, 60);
        assert!(
            s.lotes[s.lotes.len() - 10..].iter().all(|&n| n == 6),
            "{:?}",
            s.lotes
        );
        // Passada de 0,5 ms: o lote sobe até o máximo por quadro (64).
        let s = simular(1000.0 / 60.0, 0.5, true, 60);
        assert_eq!(*s.lotes.last().unwrap(), PASSADAS_MAXIMAS_POR_QUADRO);
        // 25 ms por passada: não cabe mais de uma.
        let s = simular(1000.0 / 60.0, 25.0, true, 60);
        assert!(
            s.lotes[s.lotes.len() - 10..].iter().all(|&n| n == 1),
            "{:?}",
            s.lotes
        );
    }

    #[test]
    fn o_lote_cresce_no_maximo_o_dobro_por_quadro_na_simulacao() {
        for real in [0.5, 2.0, 5.0, 10.0, 14.0] {
            let s = simular(1000.0 / 60.0, real, true, 60);
            for par in s.lotes.windows(2) {
                assert!(par[1] <= par[0] * 2, "passada de {real} ms: {:?}", s.lotes);
            }
        }
    }

    // -------------------------------------------------------------------------------------------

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
}
