//! O **custo de GPU** do passe de compute da luz indireta, medido pela própria GPU (B3a, N1).
//!
//! Com `Features::TIMESTAMP_QUERY` o passe de compute escreve o tempo de começo e de fim num
//! `QuerySet` (`timestamp_writes`: só as bordas do passe, sem `TIMESTAMP_QUERY_INSIDE_PASSES`). O
//! comando resolve o par para um buffer e o copia para um buffer de leitura; depois do `submit`
//! pede-se o `map_async` dele. **Nada espera a GPU**: o resultado só é lido (`coletar`) quando o
//! mapeamento já terminou, em geral um ou dois quadros depois, e o laço da vista nunca chama
//! `poll(Wait)`.
//!
//! São [`SLOTS`] pares independentes (um por comando em voo). Cada um passa por
//! `livre -> gravado (mapeamento pedido) -> pronto (mapeado) -> livre`. Se todos estão ocupados o
//! comando segue **sem** medida (a medida velha continua valendo), nunca bloqueia.
//!
//! **Proibido neste módulo, em `indireta/gpu.rs` e em `render/indireta_vista.rs`: `Device::poll`.**
//! Esperar a GPU no caminho da vista travaria o quadro (M5 do PR 45); um teste (`sem_poll_...`)
//! varre os três arquivos atrás dele.
//!
//! A medida vira `(fim - início) × período` nanossegundos, dividida pelo número de passadas do
//! comando. Valores sem sentido (fim antes do início, zero, período 0, que algumas placas devolvem
//! quando o contador reinicia) são **descartados e contados**, não viram custo.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};

/// Quantos comandos com medida podem estar em voo ao mesmo tempo.
pub const SLOTS: usize = 4;

/// O destino de cada `resolve_query_set` precisa de deslocamento múltiplo disto (256 bytes).
const PASSO_DA_RESOLUCAO: u64 = wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT;

const LIVRE: u8 = 0;
/// Resolvido e copiado; o `map_async` foi pedido e ainda não terminou.
const GRAVADO: u8 = 1;
/// O mapeamento terminou: `coletar` pode ler.
const PRONTO: u8 = 2;

/// Converte os dois carimbos de tempo (ticks) em nanossegundos **por passada**. `None` se a medida
/// não faz sentido: período não positivo ou não finito, fim não depois do início, zero passadas.
/// Função pura (a GPU real devolve de vez em quando um contador que reiniciou).
pub fn ns_por_passada(inicio: u64, fim: u64, periodo_ns: f32, passadas: u32) -> Option<u64> {
    if passadas == 0 || !periodo_ns.is_finite() || periodo_ns <= 0.0 {
        return None;
    }
    let ticks = fim.checked_sub(inicio).filter(|t| *t > 0)?;
    let ns = ticks as f64 * f64::from(periodo_ns) / f64::from(passadas);
    // Mais de uma hora por passada é um contador quebrado, não um custo.
    (1.0..3.6e12).contains(&ns).then_some(ns as u64)
}

/// Como [`ns_por_passada`] para um comando que fez só `linhas` das `altura` linhas de uma passada
/// (faixas, B3): o custo de **uma passada inteira** é `ticks × período × altura / linhas`. Com
/// `linhas = n × altura` dá o mesmo que `ns_por_passada(.., n)`.
pub fn ns_por_passada_de_linhas(
    inicio: u64,
    fim: u64,
    periodo_ns: f32,
    linhas: u32,
    altura: u32,
) -> Option<u64> {
    if linhas == 0 || altura == 0 || !periodo_ns.is_finite() || periodo_ns <= 0.0 {
        return None;
    }
    let ticks = fim.checked_sub(inicio).filter(|t| *t > 0)?;
    let ns = ticks as f64 * f64::from(periodo_ns) * f64::from(altura) / f64::from(linhas);
    (1.0..3.6e12).contains(&ns).then_some(ns as u64)
}

/// Resume as leituras de um `coletar` (função pura): cada uma é `(ordem de envio, ns por passada
/// ou `None` se a medida não vale)`. Devolve a medida do comando **mais novo** que tem medida
/// válida, quantas válidas e quantas descartadas houve.
fn resumir_leituras(lidos: &mut [(u64, Option<u64>)]) -> (Option<u64>, u64, u64) {
    lidos.sort_by_key(|(ordem, _)| *ordem);
    let validas = lidos.iter().filter(|(_, ns)| ns.is_some()).count() as u64;
    let ultima = lidos.iter().rev().find_map(|(_, ns)| *ns);
    (ultima, validas, lidos.len() as u64 - validas)
}

/// O que a thread do callback e a thread do quadro dividem.
#[derive(Default)]
struct Partilhado {
    estado: [AtomicU8; SLOTS],
    /// Linhas feitas pelo comando de cada slot (`n × altura` para `n` passadas inteiras).
    passadas: [AtomicU32; SLOTS],
    /// A altura da passada (o divisor de `passadas`; 1 quando o comando conta passadas inteiras).
    altura: [AtomicU32; SLOTS],
    /// A ordem de envio do comando de cada slot (para a medida mais nova valer sobre a velha).
    envio: [AtomicU64; SLOTS],
    /// O próximo número de envio.
    proximo_envio: AtomicU64,
    /// A última medida válida (ns por passada); 0 = nenhuma ainda.
    ultima_ns: AtomicU64,
    /// Quantas medidas válidas já saíram.
    validas: AtomicU64,
    /// Quantas foram descartadas (valor sem sentido ou mapeamento que falhou).
    descartadas: AtomicU64,
}

impl Partilhado {
    /// Reserva um slot livre (o primeiro) e grava nele as passadas e a **ordem de envio** do comando
    /// (N5 do PR 45: `coletar` lê em ordem de envio, e sem a ordem gravada a medida velha vale
    /// sobre a nova). Sem GPU, para testar.
    fn reservar(&self, passadas: u32, altura: u32) -> Option<usize> {
        for (slot, e) in self.estado.iter().enumerate() {
            if e.compare_exchange(LIVRE, GRAVADO, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                self.passadas[slot].store(passadas.max(1), Ordering::Relaxed);
                self.altura[slot].store(altura.max(1), Ordering::Relaxed);
                let ordem = self.proximo_envio.fetch_add(1, Ordering::Relaxed);
                self.envio[slot].store(ordem, Ordering::Relaxed);
                return Some(slot);
            }
        }
        None
    }
}

/// O par de buffers e o `QuerySet` das consultas de tempo.
pub struct MedidorDeGpu {
    conjunto: wgpu::QuerySet,
    /// Destino do `resolve_query_set` (não pode ser mapeado).
    resolucao: wgpu::Buffer,
    /// Um buffer de 16 bytes (dois `u64`) por slot, para ler.
    leituras: Vec<wgpu::Buffer>,
    periodo_ns: f32,
    partilhado: Arc<Partilhado>,
    /// Só os testes: quantos comandos com medida faltam até um escrever fora do `QuerySet` (0 =
    /// nenhum; 1 = o próximo).
    #[cfg(feature = "exemplos")]
    comandos_ate_o_erro: AtomicU32,
}

/// Um slot reservado para um comando.
#[derive(Clone, Copy, Debug)]
pub struct Reserva {
    slot: usize,
}

impl MedidorDeGpu {
    /// O medidor, se o dispositivo tem `TIMESTAMP_QUERY` e a fila dá um período válido. Falha de
    /// criação (validação, memória) devolve `None`: a vista cai para a política sem timestamp.
    pub fn novo(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let periodo_ns = queue.get_timestamp_period();
        if !periodo_ns.is_finite() || periodo_ns <= 0.0 {
            return None;
        }
        crate::gpu::com_escopos_de_erro(device, || {
            let conjunto = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("indireta tempo"),
                ty: wgpu::QueryType::Timestamp,
                count: (2 * SLOTS) as u32,
            });
            let resolucao = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("indireta tempo resolvido"),
                size: PASSO_DA_RESOLUCAO * SLOTS as u64,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let leituras = (0..SLOTS)
                .map(|_| {
                    device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("indireta tempo lido"),
                        size: 16,
                        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    })
                })
                .collect();
            MedidorDeGpu {
                conjunto,
                resolucao,
                leituras,
                periodo_ns,
                partilhado: Arc::new(Partilhado::default()),
                #[cfg(feature = "exemplos")]
                comandos_ate_o_erro: AtomicU32::new(0),
            }
        })
        .ok()
    }

    /// Reserva um slot livre para um comando de `passadas` passadas, ou `None` se todos estão em
    /// voo (o comando segue sem medida).
    pub fn reservar(&self, passadas: u32) -> Option<Reserva> {
        self.reservar_linhas(passadas, 1)
    }

    /// Como [`reservar`](Self::reservar) para um comando que faz `linhas` das `altura` linhas de uma
    /// passada (faixas): a medida sai em ns por passada **inteira**.
    pub fn reservar_linhas(&self, linhas: u32, altura: u32) -> Option<Reserva> {
        self.partilhado
            .reservar(linhas, altura)
            .map(|slot| Reserva { slot })
    }

    /// As bordas do passe de compute, para `ComputePassDescriptor::timestamp_writes`.
    pub fn escritas(&self, r: Reserva) -> wgpu::ComputePassTimestampWrites<'_> {
        let base = 2 * r.slot as u32;
        // Nos testes do caminho de recusa: um índice fora do conjunto, que a validação rejeita.
        #[cfg(feature = "exemplos")]
        let base = if self.erro_agora() {
            (2 * SLOTS) as u32
        } else {
            base
        };
        wgpu::ComputePassTimestampWrites {
            query_set: &self.conjunto,
            beginning_of_pass_write_index: Some(base),
            end_of_pass_write_index: Some(base + 1),
        }
    }

    /// Só para os testes: o próximo comando com medida escreve fora do `QuerySet`.
    #[cfg(feature = "exemplos")]
    pub fn provocar_erro_no_proximo_comando(&self) {
        self.provocar_erro_no_comando(1);
    }

    /// Só para os testes: o `n`-ésimo comando com medida daqui em diante (1 = o próximo) escreve
    /// fora do `QuerySet`, o que a validação recusa. Com `n = 2` o primeiro comando passa e o
    /// segundo é recusado (o caso do M2 do PR 45).
    #[cfg(feature = "exemplos")]
    pub fn provocar_erro_no_comando(&self, n: u32) {
        self.comandos_ate_o_erro.store(n, Ordering::Relaxed);
    }

    /// Conta um comando e diz se é o que deve falhar.
    #[cfg(feature = "exemplos")]
    fn erro_agora(&self) -> bool {
        self.comandos_ate_o_erro
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok_and(|antes| antes == 1)
    }

    /// Depois do passe e antes do `finish`: resolve o par e o copia para o buffer de leitura.
    pub fn resolver(&self, enc: &mut wgpu::CommandEncoder, r: Reserva) {
        let (a, b) = (2 * r.slot as u32, 2 * r.slot as u32 + 2);
        let desloc = PASSO_DA_RESOLUCAO * r.slot as u64;
        enc.resolve_query_set(&self.conjunto, a..b, &self.resolucao, desloc);
        enc.copy_buffer_to_buffer(&self.resolucao, desloc, &self.leituras[r.slot], 0, 16);
    }

    /// Depois do `submit`: pede o mapeamento. O callback só marca o slot como pronto (não mexe
    /// em buffers); quem lê é [`coletar`](Self::coletar), no quadro seguinte.
    pub fn pedir_leitura(&self, r: Reserva) {
        let p = Arc::clone(&self.partilhado);
        let slot = r.slot;
        self.leituras[slot]
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |res| match res {
                Ok(()) => p.estado[slot].store(PRONTO, Ordering::Release),
                Err(_) => {
                    p.descartadas.fetch_add(1, Ordering::Relaxed);
                    p.estado[slot].store(LIVRE, Ordering::Release);
                }
            });
    }

    /// Lê os slots cujo mapeamento terminou e atualiza a última medida. Não espera nada. Os slots
    /// são lidos **na ordem em que os comandos foram enviados**, não na do índice: a medida do
    /// comando mais novo é a que fica (M3 do PR 45).
    pub fn coletar(&self) {
        let mut lidos: Vec<(u64, Option<u64>)> = Vec::new();
        for slot in 0..SLOTS {
            if self.partilhado.estado[slot].load(Ordering::Acquire) != PRONTO {
                continue;
            }
            let buffer = &self.leituras[slot];
            let carimbos = buffer.slice(..).get_mapped_range().ok().and_then(|v| {
                let b: &[u8] = &v;
                (b.len() >= 16).then(|| {
                    (
                        u64::from_le_bytes(b[0..8].try_into().unwrap_or([0; 8])),
                        u64::from_le_bytes(b[8..16].try_into().unwrap_or([0; 8])),
                    )
                })
            });
            buffer.unmap();
            let n = self.partilhado.passadas[slot].load(Ordering::Relaxed);
            let altura = self.partilhado.altura[slot].load(Ordering::Relaxed);
            let ns = carimbos
                .and_then(|(i, f)| ns_por_passada_de_linhas(i, f, self.periodo_ns, n, altura));
            lidos.push((self.partilhado.envio[slot].load(Ordering::Relaxed), ns));
            self.partilhado.estado[slot].store(LIVRE, Ordering::Release);
        }
        let (ultima, validas, descartadas) = resumir_leituras(&mut lidos);
        if let Some(ns) = ultima {
            self.partilhado.ultima_ns.store(ns, Ordering::Relaxed);
        }
        self.partilhado
            .validas
            .fetch_add(validas, Ordering::Relaxed);
        self.partilhado
            .descartadas
            .fetch_add(descartadas, Ordering::Relaxed);
    }

    /// A última medida válida: o custo de **uma** passada na GPU (ms). Lê antes o que já está
    /// pronto. `None` enquanto não saiu nenhuma.
    pub fn ms_por_passada(&self) -> Option<f64> {
        self.coletar();
        match self.partilhado.ultima_ns.load(Ordering::Relaxed) {
            0 => None,
            ns => Some(ns as f64 / 1.0e6),
        }
    }

    /// Medidas válidas e descartadas até agora (para os testes e a bancada).
    pub fn contagens(&self) -> (u64, u64) {
        (
            self.partilhado.validas.load(Ordering::Relaxed),
            self.partilhado.descartadas.load(Ordering::Relaxed),
        )
    }

    /// Esquece a última medida (o uso do timestamp foi desligado ou a placa o recusou: nada que
    /// vem de antes serve de custo). Não é chamada no reinício da acumulação: a câmera mexer não
    /// muda o custo de uma passada, e o quadro que reinicia já traz uma medida nova.
    pub fn esquecer(&self) {
        self.partilhado.ultima_ns.store(0, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_carimbos_viram_nanossegundos_por_passada() {
        // 1000 ticks de 2,5 ns em 5 passadas: 500 ns cada.
        assert_eq!(ns_por_passada(100, 1100, 2.5, 5), Some(500));
        // Período de 1 ns (Vulkan comum em NVIDIA/Intel recentes).
        assert_eq!(ns_por_passada(0, 3_000_000, 1.0, 1), Some(3_000_000));
        // Valores grandes de `u64` (contador de 64 bits) não estouram.
        assert_eq!(
            ns_por_passada(u64::MAX - 2_000, u64::MAX - 1_000, 1.0, 1),
            Some(1_000)
        );
    }

    #[test]
    fn carimbos_sem_sentido_nao_viram_custo() {
        // O contador reiniciou: fim antes do início.
        assert_eq!(ns_por_passada(1_000, 10, 1.0, 1), None);
        // Zero ticks (a placa não escreveu os dois).
        assert_eq!(ns_por_passada(5, 5, 1.0, 1), None);
        assert_eq!(ns_por_passada(0, 0, 1.0, 1), None);
        // Período inválido e zero passadas.
        assert_eq!(ns_por_passada(0, 100, 0.0, 1), None);
        assert_eq!(ns_por_passada(0, 100, -1.0, 1), None);
        assert_eq!(ns_por_passada(0, 100, f32::NAN, 1), None);
        assert_eq!(ns_por_passada(0, 100, f32::INFINITY, 1), None);
        assert_eq!(ns_por_passada(0, 100, 1.0, 0), None);
        // Mais de uma hora por passada: contador quebrado.
        assert_eq!(ns_por_passada(0, u64::MAX / 2, 1.0, 1), None);
    }

    #[test]
    fn reservar_grava_as_passadas_e_a_ordem_de_envio_crescente_mesmo_reusando_slot() {
        let p = Partilhado::default();
        let a = p.reservar(4, 1).expect("slot");
        let b = p.reservar(7, 1).expect("slot");
        assert_eq!((a, b), (0, 1));
        assert_eq!(p.passadas[a].load(Ordering::Relaxed), 4);
        assert_eq!(p.passadas[b].load(Ordering::Relaxed), 7);
        // O slot 0 é liberado (lido) e o 3º comando o ocupa: o índice é menor, a ordem é maior.
        p.estado[a].store(LIVRE, Ordering::Release);
        let c = p.reservar(0, 1).expect("slot");
        assert_eq!(c, 0);
        assert_eq!(
            p.passadas[c].load(Ordering::Relaxed),
            1,
            "zero conta como 1"
        );
        let (ea, eb, ec) = (
            p.envio[a].load(Ordering::Relaxed),
            p.envio[b].load(Ordering::Relaxed),
            p.envio[c].load(Ordering::Relaxed),
        );
        assert!(
            ec > eb,
            "o comando novo (slot 0) é mais novo que o do slot 1: {ec} {eb} {ea}"
        );
        // Todos em voo: sem slot.
        let mut ultimo = None;
        for _ in 0..SLOTS {
            ultimo = p.reservar(1, 1);
        }
        assert_eq!(ultimo, None);
    }

    #[test]
    fn a_medida_do_comando_mais_novo_vale_mesmo_com_o_slot_de_indice_menor() {
        // O comando enviado em 3º ocupou o slot 0 (liberado antes) e o 2º ficou no slot 1: lendo pelo
        // índice a medida velha (99) sobrescrevia a nova (10).
        let mut lidos = vec![(3, Some(10)), (2, Some(99))];
        assert_eq!(resumir_leituras(&mut lidos), (Some(10), 2, 0));
        // O mais novo sem medida válida: vale a anterior, e a descartada é contada.
        let mut lidos = vec![(5, None), (4, Some(7)), (3, Some(9))];
        assert_eq!(resumir_leituras(&mut lidos), (Some(7), 2, 1));
        assert_eq!(resumir_leituras(&mut []), (None, 0, 0));
        assert_eq!(resumir_leituras(&mut [(1, None)]), (None, 0, 1));
    }

    #[test]
    fn sem_poll_no_caminho_da_vista() {
        // M5 do PR 45: nenhum dos três arquivos do caminho da vista pode esperar a GPU. Uma leitura
        // do timestamp que fizesse `poll(Wait)` passava em todos os outros testes e travava o quadro.
        let proibido = [concat!("po", "ll("), concat!("Poll", "Type")];
        for (nome, fonte) in [
            ("medidor.rs", include_str!("medidor.rs")),
            ("indireta/gpu.rs", include_str!("gpu.rs")),
            (
                "render/indireta_vista.rs",
                include_str!("../render/indireta_vista.rs"),
            ),
        ] {
            for (i, linha) in fonte.lines().enumerate() {
                let codigo = linha.trim_start();
                if codigo.starts_with("//") {
                    continue;
                }
                for p in proibido {
                    assert!(
                        !codigo.contains(p),
                        "{nome}:{}: esperar a GPU no caminho da vista trava o quadro: {linha}",
                        i + 1
                    );
                }
            }
        }
    }

    #[test]
    fn a_divisao_pelas_passadas_e_inteira_para_baixo_e_nunca_zera_uma_medida_valida() {
        assert_eq!(ns_por_passada(0, 10, 1.0, 3), Some(3));
        // Menos de 1 ns por passada não é uma medida.
        assert_eq!(ns_por_passada(0, 1, 1.0, 4), None);
    }

    #[test]
    fn uma_faixa_vira_o_custo_da_passada_inteira() {
        // 1000 ticks de 2 ns em 1/4 da passada (12 de 48 linhas): a passada inteira são 8000 ns.
        assert_eq!(ns_por_passada_de_linhas(0, 1000, 2.0, 12, 48), Some(8000));
        // Linhas = n × altura dá o mesmo que `ns_por_passada(.., n)`.
        assert_eq!(
            ns_por_passada_de_linhas(100, 1100, 2.5, 5 * 48, 48),
            ns_por_passada(100, 1100, 2.5, 5)
        );
        // Sem sentido: zero linhas, altura zero, carimbos ruins, período ruim.
        assert_eq!(ns_por_passada_de_linhas(0, 1000, 2.0, 0, 48), None);
        assert_eq!(ns_por_passada_de_linhas(0, 1000, 2.0, 12, 0), None);
        assert_eq!(ns_por_passada_de_linhas(1000, 10, 2.0, 12, 48), None);
        assert_eq!(ns_por_passada_de_linhas(0, 1000, 0.0, 12, 48), None);
    }

    #[test]
    fn o_slot_guarda_as_linhas_e_a_altura_do_comando() {
        let p = Partilhado::default();
        let a = p.reservar(12, 48).expect("slot");
        assert_eq!(p.passadas[a].load(Ordering::Relaxed), 12);
        assert_eq!(p.altura[a].load(Ordering::Relaxed), 48);
        // Altura zero conta como 1 (passadas inteiras).
        let b = p.reservar(3, 0).expect("slot");
        assert_eq!(p.altura[b].load(Ordering::Relaxed), 1);
    }
}
