//! A bancada da luz indireta para a **placa real** (B3, N1): `bancada_indireta --placa-real`.
//!
//! **Qual placa.** `--adaptador programa` (o padrão) escolhe a placa como o **app** escolhe: os
//! mesmos backends do modo automático do Slint (`backends_do_slint`, sem o GL), a preferência de
//! energia `None` (ou `WGPU_POWER_PREF`) e `WGPU_ADAPTER_NAME` primeiro. `baixo` (a integrada) e
//! `alto` (a dedicada) medem a outra placa de um notebook híbrido. O relatório diz, em qualquer
//! modo, qual placa o app escolheria e se a rodada mediu essa mesma.
//!
//! Mede, em 1080p (ou no tamanho pedido), na cozinha e no apartamento, **com o G-buffer da vista**
//! (o caminho que o app usa: `Renderizador` com a câmera parada, não o raio da câmera):
//!
//! 1. o adaptador, o backend, o driver, os limites e as features que importam (`TIMESTAMP_QUERY`);
//! 2. o **tempo de compilação** do pipeline do caminho de luz (no DX12 é o FXC, que se repete a
//!    cada execução do programa: o wgpu-hal só guarda o resultado em memória, **por dispositivo**) e
//!    o do primeiro quadro parado (G-buffer, composição, envio da BVH). Cada cena abre um
//!    **dispositivo novo**, então a compilação na thread e a janela na primeira parada saem **frias**
//!    (com o FXC inteiro no DX12): a compilação explícita do começo, em outro dispositivo, não aquece
//!    o cache delas (I2 da revisão do PR 51);
//! 3. o **custo de GPU por passada** pela consulta de tempo, se a placa tem;
//! 4. uma **simulação do laço de 60 Hz** pelo `Renderizador`: quadros com a câmera parada, um por
//!    intervalo da tela, no máximo dois comandos em voo (parecido com a fila do Slint, que pede
//!    latência 2, mas **sem** Fifo de verdade: os intervalos só espaçam o começo dos quadros, não a
//!    exibição). Os números **com** timestamp não dependem disso; os **sem** timestamp mostram a
//!    política de parede numa fila parecida, não idêntica, à do app. Para cada
//!    quadro: o tempo de parede, o lote escolhido, as amostras acumuladas e a origem da medida; no
//!    fim, as amostras por segundo e quantos ms leva para chegar a 64 e a 1024 amostras. Roda duas
//!    vezes: com a consulta de tempo e **sem ela** (a política de parede, que é a que vale numa
//!    placa sem `TIMESTAMP_QUERY`), cada uma com um **`Renderizador` novo**: o custo e as faixas
//!    aprendidos com o timestamp não passam para o laço sem a consulta (I2). A coluna "parede" do
//!    laço é quantizada em 16,7 ms (o laço espera o próximo tique de 60 Hz): não dá para tirar dela
//!    o custo fixo do quadro fora do compute.
//! 5. com `--ab-pilha`, uma rodada A/B das **variantes do shader** (a pilha da travessia em memória
//!    de grupo de 64 níveis, a `var<private>`, a de 32 níveis com a BVH limitada, e o grupo 8 x 8
//!    contra 8 x 4): passadas inteiras, o mesmo dispositivo de cada cena aberto de novo para cada
//!    variante (compilação fria), o custo por passada pelo timestamp e as amostras por segundo.
//!
//! A saída é um texto legível para colar (o relatório `.txt`), no estilo de
//! `relatorio-bancada-intel-uhd-2026-12-05.txt`. A bancada usa `poll(Wait)` à vontade (é só medição
//! e simula o limite de quadros em voo); o caminho da vista no app nunca bloqueia.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use vista3d::abertura::{
    DispositivoAberto, Identidade, RelacaoComOPrograma, abrir_dispositivo, backends_do_slint,
    escolher_adaptador, preferencia_de_energia, preferencia_do_programa, relacao_com_o_programa,
};
use vista3d::realista::OrigemDaMedida;
use vista3d::realista::indireta::gpu::{
    CaminhoGpu, PilhaDaIndireta, VERSAO_DO_SHADER, VarianteDoCaminho,
};
use vista3d::realista::indireta::orcamento::{ORCAMENTO_MS, mediana, percentil};
use vista3d::wgpu;
use vista3d::{CameraVista, CenaVista, ModoVista, OpcoesDesenho, OpcoesRealista, Renderizador};

use super::{Args, Cenario, cenarios};

/// O texto do relatório, também impresso à medida que sai.
#[derive(Default)]
pub struct Saida {
    pub texto: String,
}

impl Saida {
    fn linha(&mut self, s: impl AsRef<str>) {
        use std::io::Write;
        println!("{}", s.as_ref());
        let _ = std::io::stdout().flush();
        self.texto.push_str(s.as_ref());
        self.texto.push('\n');
    }
}

macro_rules! linha {
    ($saida:expr, $($arg:tt)*) => {
        $saida.linha(format!($($arg)*))
    };
}

/// Número com vírgula decimal (o relatório é em português).
fn v(x: f64, casas: usize) -> String {
    format!("{x:.casas$}").replace('.', ",")
}

fn instancia(backend: Option<&str>) -> Result<wgpu::Instance, String> {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    // Sem `--backend`, os mesmos backends do modo automático do Slint (sem o GL).
    d.backends = backends_do_slint(d.backends);
    if let Some(b) = backend {
        d.backends = match b.to_lowercase().as_str() {
            "dx12" | "d3d12" => wgpu::Backends::DX12,
            "vulkan" | "vk" => wgpu::Backends::VULKAN,
            "gl" | "opengl" => wgpu::Backends::GL,
            "metal" => wgpu::Backends::METAL,
            outro => {
                return Err(format!(
                    "backend desconhecido: {outro} (use dx12, vulkan, gl ou metal)"
                ));
            }
        };
    }
    Ok(wgpu::Instance::new(d))
}

/// A placa que o programa escolheria nesta máquina (os backends do Slint, a preferência
/// `WGPU_POWER_PREF` ou nenhuma, `WGPU_ADAPTER_NAME`), independente do `--backend` da rodada.
struct DoPrograma {
    info: wgpu::AdapterInfo,
    backends: wgpu::Backends,
    preferencia: wgpu::PowerPreference,
}

fn adaptador_do_programa() -> Option<DoPrograma> {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    d.backends = backends_do_slint(d.backends);
    let backends = d.backends;
    let inst = wgpu::Instance::new(d);
    let preferencia = preferencia_do_programa();
    let adaptador = escolher_adaptador(&inst, preferencia).ok()?;
    Some(DoPrograma {
        info: adaptador.get_info(),
        backends,
        preferencia,
    })
}

/// Os backends de verdade de uma máscara, por extenso (sem o `NOOP` e o `BROWSER_WEBGPU`).
fn nomes_dos_backends(b: wgpu::Backends) -> String {
    [
        (wgpu::Backends::VULKAN, "Vulkan"),
        (wgpu::Backends::DX12, "DX12"),
        (wgpu::Backends::METAL, "Metal"),
        (wgpu::Backends::GL, "GL"),
    ]
    .iter()
    .filter(|(m, _)| b.contains(*m))
    .map(|(_, n)| *n)
    .collect::<Vec<_>>()
    .join(" + ")
}

/// O que cada quadro da simulação registrou.
struct QuadroSimulado {
    /// Intervalo desde o começo do quadro anterior (ms); 0 no primeiro.
    parede_ms: f64,
    /// Quanto a thread levou em `desenhar` (ms): o trabalho da CPU do quadro.
    desenho_ms: f64,
    /// Amostras somadas neste quadro.
    lote: u32,
    amostras: u32,
    origem: OrigemDaMedida,
    ms_por_passada: Option<f64>,
}

struct Laco {
    quadros: Vec<QuadroSimulado>,
    ms_ate_64: Option<f64>,
    ms_ate_1024: Option<f64>,
    /// O tempo total do laço e as amostras ao fim.
    total_ms: f64,
    amostras: u32,
    terminou: bool,
}

/// Espera até `alvo` (dorme quase tudo e gira nos últimos 1,5 ms, para o intervalo ser firme).
fn esperar_ate(alvo: Instant) {
    loop {
        let agora = Instant::now();
        if agora >= alvo {
            return;
        }
        let falta = alvo - agora;
        if falta > Duration::from_micros(2500) {
            std::thread::sleep(falta - Duration::from_millis(2));
        } else {
            std::hint::spin_loop();
        }
    }
}

/// As faixas pedidas por `AXIORDOS_FAIXAS_INDIRETA` (1 a 64; o resto vale o automático).
fn faixas_forcadas(pedido: Option<&str>) -> Option<u32> {
    pedido
        .and_then(|t| t.trim().parse::<u32>().ok())
        .filter(|n| (1..=64).contains(n))
}

/// O que a thread da janela sentiu até a luz indireta estar pronta para acumular (BVH e pipelines
/// saindo em threads à parte): quantos quadros, o maior tempo de um `desenhar` e quantos passaram
/// de 100 ms (a janela parece travada) e de 33 ms (perde-se um quadro de 30 Hz).
#[derive(Default)]
struct PrimeiraParada {
    quadros: u32,
    maior_ms: f64,
    acima_de_100: u32,
    acima_de_33: u32,
}

impl PrimeiraParada {
    fn quadro(&mut self, desenho_ms: f64) {
        self.quadros += 1;
        self.maior_ms = self.maior_ms.max(desenho_ms);
        self.acima_de_100 += u32::from(desenho_ms > 100.0);
        self.acima_de_33 += u32::from(desenho_ms > 33.0);
    }

    fn texto(&self) -> String {
        format!(
            "janela na primeira parada: {} quadros até acumular, o `desenhar` mais longo levou {} ms; {} quadros acima de 100 ms (janela travada) e {} acima de 33 ms",
            self.quadros,
            v(self.maior_ms, 0),
            self.acima_de_100,
            self.acima_de_33
        )
    }
}

/// O laço do app com a câmera parada: um quadro por intervalo da tela, no máximo 2 comandos em voo
/// (o quadro `k` só começa com o `k - 2` terminado, como na latência 2 do Slint, mas sem Fifo).
#[allow(clippy::too_many_arguments)]
fn laco(
    r: &mut Renderizador,
    aberto: &DispositivoAberto,
    camera: &CameraVista,
    opcoes: &OpcoesRealista,
    largura: u32,
    altura: u32,
    hz: f64,
    limite: Duration,
) -> Laco {
    let periodo = Duration::from_secs_f64(1.0 / hz);
    let opts = OpcoesDesenho {
        modo: ModoVista::Realista,
        realista: Some(opcoes),
        ..OpcoesDesenho::default()
    };
    r.definir_camera_parada(true);
    let inicio = Instant::now();
    let mut proximo = inicio;
    let mut anterior: Option<Instant> = None;
    let mut em_voo: VecDeque<wgpu::SubmissionIndex> = VecDeque::new();
    let mut quadros: Vec<QuadroSimulado> = Vec::new();
    let (mut ms_ate_64, mut ms_ate_1024) = (None, None);
    let mut amostras_antes = 0;
    let mut terminou = false;
    loop {
        esperar_ate(proximo);
        let t = Instant::now();
        r.desenhar(camera, &opts, largura, altura);
        let desenho_ms = t.elapsed().as_secs_f64() * 1000.0;
        // O fim do trabalho deste quadro na GPU (o `submit` vazio marca o que veio antes).
        let marca = aberto.fila.submit([]);
        let amostras = r.amostras_indiretas();
        // Os dois marcos: espera de verdade a GPU terminar (só nessas duas vezes).
        for (marco, destino) in [(64, &mut ms_ate_64), (1024, &mut ms_ate_1024)] {
            if destino.is_none() && amostras >= marco && amostras_antes < marco {
                let _ = aberto.dispositivo.poll(wgpu::PollType::Wait {
                    submission_index: Some(marca.clone()),
                    timeout: None,
                });
                *destino = Some(inicio.elapsed().as_secs_f64() * 1000.0);
            }
        }
        em_voo.push_back(marca);
        // Com o quadro `k` enviado, o `k - 1` ainda pode estar na GPU e o `k - 2` já terminou: a CPU
        // fica no máximo 2 quadros à frente (era 3, o que exagerava a oscilação da política).
        if em_voo.len() > 1
            && let Some(velho) = em_voo.pop_front()
        {
            let _ = aberto.dispositivo.poll(wgpu::PollType::Wait {
                submission_index: Some(velho),
                timeout: None,
            });
        }
        let d = r.diagnostico_da_indireta();
        quadros.push(QuadroSimulado {
            parede_ms: anterior.map_or(0.0, |a| (t - a).as_secs_f64() * 1000.0),
            desenho_ms,
            lote: amostras.saturating_sub(amostras_antes),
            amostras,
            origem: d.origem,
            ms_por_passada: d.ms_por_passada,
        });
        amostras_antes = amostras;
        anterior = Some(t);
        if !r.pede_novo_quadro() {
            terminou = true;
            break;
        }
        if inicio.elapsed() > limite {
            break;
        }
        // O próximo intervalo da tela; um quadro perdido pula para o seguinte.
        proximo += periodo;
        let agora = Instant::now();
        while proximo < agora {
            proximo += periodo;
        }
    }
    let _ = aberto.dispositivo.poll(wgpu::PollType::wait_indefinitely());
    Laco {
        total_ms: inicio.elapsed().as_secs_f64() * 1000.0,
        amostras: r.amostras_indiretas(),
        quadros,
        ms_ate_64,
        ms_ate_1024,
        terminou,
    }
}

/// As estatísticas de um laço, impressas.
fn relatar_laco(s: &mut Saida, rotulo: &str, l: &Laco, hz: f64) -> String {
    let q = &l.quadros;
    // Os dois primeiros quadros reiniciam e se reorganizam (o primeiro desenha a fase A três vezes);
    // as estatísticas de regime começam no quarto.
    let regime: Vec<&QuadroSimulado> = q.iter().skip(3).collect();
    let paredes: Vec<f64> = regime.iter().map(|x| x.parede_ms).collect();
    let lotes: Vec<f64> = regime.iter().map(|x| f64::from(x.lote)).collect();
    let desenhos: Vec<f64> = regime.iter().map(|x| x.desenho_ms).collect();
    linha!(s, "  -- {rotulo} --");
    linha!(
        s,
        "  quadro | parede (ms) | desenho na CPU (ms) | lote | amostras | medida   | custo por passada (ms)"
    );
    for (i, x) in q.iter().enumerate().take(14) {
        linha!(
            s,
            "  {:>6} | {:>11} | {:>19} | {:>4} | {:>8} | {:<8} | {}",
            i,
            v(x.parede_ms, 1),
            v(x.desenho_ms, 1),
            x.lote,
            x.amostras,
            x.origem.nome(),
            x.ms_por_passada.map_or("-".to_string(), |m| v(m, 2)),
        );
    }
    if q.len() > 14 {
        linha!(s, "  ... ({} quadros no total)", q.len());
    }
    let por_segundo = if l.total_ms > 0.0 {
        f64::from(l.amostras) / (l.total_ms / 1000.0)
    } else {
        0.0
    };
    let acima = paredes.iter().filter(|p| **p > 1000.0 / 30.0 + 0.5).count();
    let ms = |x: Option<f64>| x.map_or("não chegou".to_string(), |m| format!("{} ms", v(m, 0)));
    if let (Some(media), Some(p95), Some(maximo)) = (
        (!paredes.is_empty()).then(|| paredes.iter().sum::<f64>() / paredes.len() as f64),
        percentil(&paredes, 0.95),
        percentil(&paredes, 1.0),
    ) {
        linha!(
            s,
            "  tempo de parede por quadro (regime): média {} ms | p95 {} ms | máximo {} ms | {} de {} quadros passaram de 33,3 ms (a tela simulada é de {} Hz)",
            v(media, 1),
            v(p95, 1),
            v(maximo, 1),
            acima,
            paredes.len(),
            v(hz, 0)
        );
    }
    linha!(
        s,
        "  lote por quadro (regime): mediana {} | último {} | CPU em desenhar: mediana {} ms",
        mediana(&lotes).map_or("-".into(), |x| v(x, 0)),
        q.last().map_or(0, |x| x.lote),
        mediana(&desenhos).map_or("-".into(), |x| v(x, 1)),
    );
    let custos: Vec<f64> = q
        .iter()
        .filter(|x| x.origem == OrigemDaMedida::Timestamp)
        .filter_map(|x| x.ms_por_passada)
        .collect();
    if !custos.is_empty() {
        linha!(
            s,
            "  custo de GPU por passada (timestamp): mediana {} ms | mínimo {} ms | máximo {} ms ({} quadros medidos)",
            v(mediana(&custos).unwrap_or(0.0), 3),
            v(custos.iter().copied().fold(f64::MAX, f64::min), 3),
            v(custos.iter().copied().fold(0.0, f64::max), 3),
            custos.len()
        );
    }
    linha!(
        s,
        "  amostras por segundo (média do laço todo, com o reinício): {} | até 64 amostras: {} | até 1024 amostras: {}{}",
        v(por_segundo, 1),
        ms(l.ms_ate_64),
        ms(l.ms_ate_1024),
        if l.terminou {
            ""
        } else {
            " (o laço parou no limite de tempo)"
        }
    );
    format!(
        "{rotulo}: {} amostras/s, 64 em {}, 1024 em {}, lote {}",
        v(por_segundo, 0),
        ms(l.ms_ate_64),
        ms(l.ms_ate_1024),
        q.last().map_or(0, |x| x.lote)
    )
}

/// Um `Renderizador` com a cena posta, a BVH montada e os pipelines compilados (a luz indireta pronta
/// para acumular), e o que a janela sentiu até lá.
struct Preparada {
    r: Renderizador,
    primeira_parada: PrimeiraParada,
    /// Segundos até a BVH sair e os pipelines compilarem.
    segundos: f64,
    /// O quadro parado em que a luz indireta passou a poder acumular (ms).
    primeiro_parado_ms: f64,
    /// Os `desenhar` do reinício (P7: uma etapa por quadro, sem amostra) até o primeiro quadro que
    /// soma amostra, o primeiro dele incluído (ms).
    reinicio_ms: Vec<f64>,
    /// A fase A fria: o primeiro quadro, com a câmera em movimento (ms).
    fase_a_ms: f64,
}

/// Põe a cena no `Renderizador` e desenha como o app até a luz indireta poder acumular: primeiro
/// quadro da fase A com a câmera em movimento, depois quadros parados enquanto a BVH e os pipelines
/// saem nas threads à parte. Cada quadro mede quanto o `desenhar` segurou a thread da janela.
#[allow(clippy::too_many_arguments)]
fn preparar(
    aberto: &DispositivoAberto,
    cena: &Arc<CenaVista>,
    camera: &CameraVista,
    opcoes: &OpcoesRealista,
    largura: u32,
    altura: u32,
    faixas_forcadas: Option<u32>,
) -> Result<Preparada, String> {
    let mut r = Renderizador::novo(&aberto.dispositivo, &aberto.fila);
    r.definir_cena(Arc::clone(cena), camera.alvo);
    r.forcar_as_faixas_da_indireta(faixas_forcadas);
    // Primeiro quadro com a câmera em movimento: a fase A (compila os shaders dela, sobe a malha).
    let t = Instant::now();
    r.definir_camera_parada(false);
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            realista: Some(opcoes),
            ..OpcoesDesenho::default()
        },
        largura,
        altura,
    );
    let _ = aberto.dispositivo.poll(wgpu::PollType::wait_indefinitely());
    let fase_a_ms = t.elapsed().as_secs_f64() * 1000.0;
    // A BVH sai numa thread, e os pipelines (caminho, G-buffer, composição) em outra: espera as
    // duas, desenhando quadros parados como o app.
    let t = Instant::now();
    let limite_bvh = Instant::now() + Duration::from_secs(300);
    let opts = OpcoesDesenho {
        modo: ModoVista::Realista,
        realista: Some(opcoes),
        ..OpcoesDesenho::default()
    };
    r.definir_camera_parada(true);
    let mut primeira_parada = PrimeiraParada::default();
    let mut reinicio_ms = Vec::new();
    let primeiro_parado_ms = loop {
        let t_quadro = Instant::now();
        r.desenhar(camera, &opts, largura, altura);
        let desenho_ms = t_quadro.elapsed().as_secs_f64() * 1000.0;
        let _ = aberto.dispositivo.poll(wgpu::PollType::wait_indefinitely());
        primeira_parada.quadro(desenho_ms);
        match r.estado_da_indireta() {
            vista3d::realista::EstadoDaIndireta::MontandoBvh
            | vista3d::realista::EstadoDaIndireta::CompilandoPipelines => {}
            vista3d::realista::EstadoDaIndireta::Indisponivel(m) => {
                return Err(format!("A luz indireta está INDISPONÍVEL nesta cena: {m}"));
            }
            _ => {
                // O reinício leva uma etapa por quadro: segue até o primeiro quadro que soma.
                reinicio_ms.push(desenho_ms);
                if r.amostras_indiretas() >= 1 || reinicio_ms.len() >= 12 {
                    break reinicio_ms[0];
                }
            }
        }
        if Instant::now() > limite_bvh {
            return Err("A BVH não saiu em 300 s.".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    Ok(Preparada {
        r,
        primeira_parada,
        segundos: t.elapsed().as_secs_f64(),
        primeiro_parado_ms,
        reinicio_ms,
        fase_a_ms,
    })
}

fn bancada_da_cena(
    s: &mut Saida,
    args: &Args,
    abrir: &dyn Fn() -> Result<DispositivoAberto, String>,
    c: Cenario,
    largura: u32,
    altura: u32,
) -> Vec<String> {
    let triangulos: usize = c
        .cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len())
        .sum();
    linha!(s, "");
    linha!(
        s,
        "##### Cena {}: {} objetos, {} triângulos | quadro {largura}x{altura} | câmera parada, G-buffer da vista",
        c.nome,
        c.cena.objetos.len(),
        triangulos
    );
    let mut resumo = Vec::new();
    let mut opcoes = c.opcoes.clone();
    opcoes.luz_indireta = true;
    opcoes.amostras_indireta_maximas = 1024;
    // As opções do app (a meia resolução e 2 rebatimentos) valem, a menos que a linha de comando
    // peça outras: o relatório diz o que rodou.
    if let Some(res) = args.resolucao_indireta {
        opcoes.resolucao_da_indireta = res;
    }
    if let Some(n) = args.rebatimentos {
        opcoes.rebatimentos_da_previa = n;
    }
    linha!(
        s,
        "luz indireta na vista: resolução {} ({}), rebatimentos da prévia {}{}",
        opcoes.resolucao_da_indireta.nome(),
        match opcoes.resolucao_da_indireta {
            vista3d::realista::ResolucaoDaIndireta::Cheia => "1 caminho por pixel",
            vista3d::realista::ResolucaoDaIndireta::Meia =>
                "1 caminho por bloco de 2x2 pixels, reconstruído na composição com o G-buffer",
        },
        opcoes.rebatimentos_da_previa,
        if args.resolucao_indireta.is_some() || args.rebatimentos.is_some() {
            " (pedidos na linha de comando)"
        } else {
            " (o padrão do app)"
        }
    );
    let cena = Arc::new(c.cena);
    // `AXIORDOS_FAIXAS_INDIRETA=N` força N faixas por passada (1 = passadas inteiras, como antes do
    // B3): serve para separar o custo do shader do custo de dividir a passada.
    let faixas_forcadas =
        faixas_forcadas(std::env::var("AXIORDOS_FAIXAS_INDIRETA").ok().as_deref());
    if let Some(n) = faixas_forcadas {
        linha!(
            s,
            "faixas por passada FORÇADAS por AXIORDOS_FAIXAS_INDIRETA: {n}"
        );
    }
    if args.ab_pilha {
        return ab_das_variantes(
            s, args, abrir, c.nome, &cena, &c.camera, &opcoes, largura, altura,
        );
    }
    // Um dispositivo **novo** para a cena: o cache de shaders compilados em memória do wgpu-hal
    // (DX12) é por dispositivo, e a compilação explícita do começo, no outro, o deixaria quente. Aqui
    // a compilação na thread e a janela na primeira parada passam pelo FXC inteiro (I2).
    let aberto = match abrir() {
        Ok(a) => a,
        Err(e) => {
            linha!(
                s,
                "Não foi possível abrir um dispositivo novo para a cena: {e}"
            );
            return vec![format!("{}: sem dispositivo novo ({e})", c.nome)];
        }
    };
    linha!(
        s,
        "dispositivo novo para esta cena: o cache de shaders em memória do wgpu (DX12) está FRIO, então a compilação na thread e a janela na primeira parada abaixo incluem o FXC inteiro (o cache em disco do driver, no Vulkan e no passo final do DX12, pode estar quente)"
    );
    let mut prep = match preparar(
        &aberto,
        &cena,
        &c.camera,
        &opcoes,
        largura,
        altura,
        faixas_forcadas,
    ) {
        Ok(p) => p,
        Err(m) => {
            linha!(s, "{m}");
            return vec![format!("{}: {m}", c.nome)];
        }
    };
    linha!(
        s,
        "primeiro quadro da fase A, frio (shaders, malha, céu): {} ms",
        v(prep.fase_a_ms, 0)
    );
    linha!(
        s,
        "BVH montada na CPU e enviada à GPU: {} s no total (a thread de montagem corre junto com os quadros)",
        v(prep.segundos, 2)
    );
    linha!(
        s,
        "compilação dos pipelines da luz indireta NA THREAD (caminho + G-buffer + composição, fora da janela, cache em memória frio): {} ms",
        prep.r
            .tempo_da_compilacao_da_indireta_ms()
            .map_or("sem medida".to_string(), |ms| v(ms, 0))
    );
    linha!(s, "{}", prep.primeira_parada.texto());
    linha!(
        s,
        "primeiro quadro parado depois disso (1ª etapa do reinício, o cache A): {} ms",
        v(prep.primeiro_parado_ms, 0)
    );
    linha!(
        s,
        "reinício em etapas (um redesenho da cena por quadro; o último quadro já soma amostra): {} quadros, `desenhar` de cada um: {} ms",
        prep.reinicio_ms.len(),
        prep.reinicio_ms
            .iter()
            .map(|m| v(*m, 0))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    if let Some(m) = prep.r.memoria_realista() {
        linha!(
            s,
            "memória de GPU: Realista {} MiB no total, dos quais a luz indireta {} MiB (BVH, fontes, acumulador, caches e G-buffer)",
            v(m.total() as f64 / 1_048_576.0, 1),
            v(m.indireta as f64 / 1_048_576.0, 1)
        );
    }

    let tem_timestamp = prep.r.mede_a_indireta_por_timestamp();
    linha!(
        s,
        "consulta de tempo da GPU (TIMESTAMP_QUERY): {}",
        if tem_timestamp {
            "em uso"
        } else {
            "NÃO disponível neste dispositivo (a vista usa a política de tempo de parede)"
        }
    );
    let limite = Duration::from_secs_f64(args.limite_s);
    let mut camera = c.camera;
    let mut passada = 0;
    let mut rodar = |s: &mut Saida, r: &mut Renderizador, rotulo: &str, usar_timestamp: bool| {
        r.definir_timestamp_da_indireta(usar_timestamp);
        // Um passo de 1 mm na câmera reinicia a acumulação (o mesmo que parar em outro lugar).
        passada += 1;
        camera.olho[0] += if passada % 2 == 0 { -1.0 } else { 1.0 };
        let l = laco(
            r, &aberto, &camera, &opcoes, largura, altura, args.hz, limite,
        );
        relatar_laco(s, rotulo, &l, args.hz)
    };
    linha!(
        s,
        "(os quadros em que as amostras passam de 64 e de 1024 esperam a GPU de verdade, para medir o tempo até esses marcos, e saem mais longos que os outros)"
    );
    linha!(
        s,
        "laço simulado a {} Hz, no máximo 2 quadros em voo, até o teto de 1024 amostras (limite {} s):",
        v(args.hz, 0),
        v(args.limite_s, 0)
    );
    if tem_timestamp {
        let r1 = rodar(s, &mut prep.r, "com a consulta de tempo da GPU", true);
        resumo.push(format!("{} {r1}", c.nome));
    }
    // O laço sem a consulta de tempo, num `Renderizador` NOVO (I2): o que o primeiro aprendeu (o
    // custo exato e as faixas) não passa para ele, como numa placa sem `TIMESTAMP_QUERY`. O
    // dispositivo é o mesmo (os pipelines já compilados ficam em cache: aqui só importa a política).
    drop(prep);
    linha!(
        s,
        "um Renderizador novo para o laço sem a consulta de tempo (monta a BVH de novo; nada do que se aprendeu com o timestamp vale nele):"
    );
    let mut sem = match preparar(
        &aberto,
        &cena,
        &c.camera,
        &opcoes,
        largura,
        altura,
        faixas_forcadas,
    ) {
        Ok(p) => p,
        Err(m) => {
            linha!(s, "{m}");
            resumo.push(format!("{}: laço sem timestamp: {m}", c.nome));
            return resumo;
        }
    };
    let r2 = rodar(
        s,
        &mut sem.r,
        "sem a consulta de tempo (política de tempo de parede)",
        false,
    );
    resumo.push(format!("{} {r2}", c.nome));
    resumo
}

/// (compilação na thread em ms, custo por passada em ms, amostras por segundo) de uma variante.
type MedidasDaVariante = (Option<f64>, Option<f64>, Option<f64>);

/// A rodada A/B das variantes do shader (`--ab-pilha`): passadas inteiras com cada variante, um
/// dispositivo novo e uma compilação fria por variante, o custo por passada pelo timestamp e as
/// amostras por segundo. O padrão é a primeira linha; as outras vêm em % dela.
#[allow(clippy::too_many_arguments)]
fn ab_das_variantes(
    s: &mut Saida,
    args: &Args,
    abrir: &dyn Fn() -> Result<DispositivoAberto, String>,
    nome: &str,
    cena: &Arc<CenaVista>,
    camera: &CameraVista,
    opcoes: &OpcoesRealista,
    largura: u32,
    altura: u32,
) -> Vec<String> {
    linha!(
        s,
        "A/B das variantes do shader em {nome}: passadas inteiras (faixas forçadas a 1), um dispositivo novo por variante, até {} s de laço cada. O padrão do programa é a primeira linha; a pilha em memória de grupo limita quantos grupos ficam residentes (a de 64 níveis ocupa 16 KiB por grupo de 64 invocações), a privada não limita, e a de 32 níveis (com a BVH limitada a 32 níveis, folhas maiores no fundo) ocupa 8 KiB.",
        v(args.limite_s.min(30.0), 0)
    );
    let variantes = [
        (PilhaDaIndireta::Grupo, (8, 8)),
        (PilhaDaIndireta::Grupo, (8, 4)),
        (PilhaDaIndireta::Privada, (8, 8)),
        (PilhaDaIndireta::Grupo32, (8, 8)),
    ];
    let limite = Duration::from_secs_f64(args.limite_s.min(30.0));
    // (rótulo, compilação na thread, custo por passada, amostras por segundo)
    let mut tabela: Vec<(String, MedidasDaVariante)> = Vec::new();
    let mut camera = *camera;
    for (i, (pilha, grupo)) in variantes.into_iter().enumerate() {
        let variante = VarianteDoCaminho { grupo, pilha };
        let rotulo = format!(
            "{}x{} pilha {}{}",
            grupo.0,
            grupo.1,
            pilha.nome(),
            if i == 0 { " (padrão)" } else { "" }
        );
        VarianteDoCaminho::forcar(Some(variante));
        let medida = (|| -> Result<MedidasDaVariante, String> {
            let aberto = abrir()?;
            let mut p = preparar(&aberto, cena, &camera, opcoes, largura, altura, Some(1))?;
            p.r.definir_timestamp_da_indireta(true);
            camera.olho[0] += if i % 2 == 0 { 1.0 } else { -1.0 };
            let l = laco(
                &mut p.r, &aberto, &camera, opcoes, largura, altura, args.hz, limite,
            );
            let custos: Vec<f64> = l
                .quadros
                .iter()
                .filter(|q| q.origem == OrigemDaMedida::Timestamp)
                .filter_map(|q| q.ms_por_passada)
                .collect();
            let por_segundo =
                (l.total_ms > 0.0).then(|| f64::from(l.amostras) / (l.total_ms / 1000.0));
            Ok((
                p.r.tempo_da_compilacao_da_indireta_ms(),
                mediana(&custos),
                por_segundo,
            ))
        })();
        VarianteDoCaminho::forcar(None);
        match medida {
            Ok(m) => tabela.push((rotulo, m)),
            Err(e) => {
                linha!(s, "  {rotulo}: não mediu ({e})");
                tabela.push((rotulo, (None, None, None)));
            }
        }
    }
    let base = tabela.first().map(|(_, m)| *m);
    let relativo = |x: Option<f64>, b: Option<f64>| match (x, b) {
        (Some(x), Some(b)) if b > 0.0 => format!("{} % do padrão", v(100.0 * x / b, 0)),
        _ => "-".to_string(),
    };
    linha!(
        s,
        "  variante                          | compilação na thread | custo por passada (timestamp, mediana) | amostras/s (laço todo)"
    );
    let mut resumo = Vec::new();
    for (rotulo, (compilacao, custo, taxa)) in &tabela {
        let b = base.unwrap_or_default();
        linha!(
            s,
            "  {:<33} | {:>17} ms | {:>20} ms ({:>14}) | {:>9} ({})",
            rotulo,
            compilacao.map_or("-".to_string(), |ms| v(ms, 0)),
            custo.map_or("-".to_string(), |m| v(m, 2)),
            relativo(*custo, b.1),
            taxa.map_or("-".to_string(), |t| v(t, 2)),
            relativo(*taxa, b.2)
        );
        resumo.push(format!(
            "{nome} A/B {rotulo}: custo {} ms, {} amostras/s",
            custo.map_or("-".to_string(), |m| v(m, 2)),
            taxa.map_or("-".to_string(), |t| v(t, 2))
        ));
    }
    resumo
}

/// A bancada inteira. Devolve o texto do relatório.
pub fn executar(s: &mut Saida, args: &Args) -> Result<(), String> {
    linha!(s, "Bancada da luz indireta, placa real (Axiordos Arq, B3)");
    linha!(
        s,
        "Sistema: {} {} | {} núcleos de CPU | versão do vista3d {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
        env!("CARGO_PKG_VERSION")
    );
    let preferencia = preferencia_de_energia(&args.adaptador)?;
    linha!(
        s,
        "Modo do adaptador: {} ({:?}){}",
        args.adaptador,
        preferencia,
        if args.adaptador == "programa" {
            " = a preferência com que o programa abre a placa"
        } else {
            " = NÃO é a escolha do programa: mede a placa que esta opção pede"
        }
    );
    linha!(
        s,
        "Criando o dispositivo de GPU (sem janela), com a máscara de backends do Slint ..."
    );
    let inst = instancia(args.backend.as_deref())?;
    let todos: Vec<String> = pollster::block_on(inst.enumerate_adapters(wgpu::Backends::all()))
        .iter()
        .map(|a| {
            let i = a.get_info();
            format!("{} ({:?}, {:?})", i.name, i.device_type, i.backend)
        })
        .collect();
    let aberto = abrir_dispositivo(inst, preferencia).map_err(|e| e.to_string())?;
    let info = aberto.adaptador.get_info();
    let do_programa = adaptador_do_programa();
    linha!(s, "");
    linha!(
        s,
        "ADAPTADOR: {} | tipo {:?} | BACKEND {:?}",
        info.name,
        info.device_type,
        info.backend
    );
    linha!(
        s,
        "Driver: {} {} | fornecedor {:#06x} | dispositivo {:#06x}",
        info.driver,
        info.driver_info,
        info.vendor,
        info.device
    );
    linha!(s, "Adaptadores vistos: {}", todos.join("; "));
    let programa_escolheria = match &do_programa {
        Some(p) => {
            let id = Identidade::from(&info);
            let relacao = match relacao_com_o_programa(&id, &Identidade::from(&p.info)) {
                RelacaoComOPrograma::Igual => {
                    "esta rodada mede a MESMA placa e o MESMO backend: vale como o programa roda"
                }
                RelacaoComOPrograma::OutroBackend => {
                    "esta rodada mede a mesma placa em OUTRO backend (o programa usa um só; ver o outro relatório)"
                }
                RelacaoComOPrograma::OutraPlaca => {
                    "esta rodada mede OUTRA placa: NÃO diz como o programa roda nesta máquina (veja a rodada `programa`)"
                }
            };
            linha!(
                s,
                "O PROGRAMA ESCOLHERIA: {} | tipo {:?} | backend {:?} (backends do Slint: {}, preferência de energia {:?}, WGPU_ADAPTER_NAME {})",
                p.info.name,
                p.info.device_type,
                p.info.backend,
                nomes_dos_backends(p.backends),
                p.preferencia,
                std::env::var("WGPU_ADAPTER_NAME").unwrap_or_else(|_| "não definido".into())
            );
            linha!(s, "  {relacao}");
            format!(
                "o programa escolheria {} ({:?})",
                p.info.name, p.info.backend
            )
        }
        None => {
            linha!(
                s,
                "O PROGRAMA ESCOLHERIA: não foi possível abrir uma instância nos backends do Slint para simular a escolha"
            );
            "não foi possível simular a escolha do programa".to_string()
        }
    };
    let lim = aberto.dispositivo.limits();
    linha!(
        s,
        "Limites do dispositivo: binding de armazenamento até {} MiB | buffer até {} MiB | {} buffers de armazenamento por estágio | grupo de trabalho até {} x {} x {} (total {})",
        lim.max_storage_buffer_binding_size / 1_048_576,
        lim.max_buffer_size / 1_048_576,
        lim.max_storage_buffers_per_shader_stage,
        lim.max_compute_workgroup_size_x,
        lim.max_compute_workgroup_size_y,
        lim.max_compute_workgroup_size_z,
        lim.max_compute_invocations_per_workgroup
    );
    let f = aberto.dispositivo.features();
    let sim = |b: bool| if b { "sim" } else { "não" };
    linha!(
        s,
        "Features: TIMESTAMP_QUERY {} | TIMESTAMP_QUERY_INSIDE_PASSES {} | TIMESTAMP_QUERY_INSIDE_ENCODERS {} | período do timestamp {} ns",
        sim(f.contains(wgpu::Features::TIMESTAMP_QUERY)),
        sim(f.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES)),
        sim(f.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)),
        v(f64::from(aberto.fila.get_timestamp_period()), 3)
    );
    linha!(
        s,
        "Luz indireta nesta placa: {}",
        match &aberto.decisao.sem_indireta {
            None => "possível (compute e armazenamento suficientes)".to_string(),
            Some(m) => format!("INDISPONÍVEL: {m}"),
        }
    );
    if !aberto.decisao.indireta_disponivel() {
        return Err("a placa não tem compute suficiente para a luz indireta".into());
    }

    // O pipeline do caminho de luz: a primeira compilação (fria) e a segunda (cache do driver).
    linha!(s, "");
    linha!(
        s,
        "versão do shader do caminho de luz: {VERSAO_DO_SHADER} | {}",
        VarianteDoCaminho::em_uso().texto()
    );
    let t = Instant::now();
    let primeiro = CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila);
    let frio = t.elapsed().as_secs_f64() * 1000.0;
    match &primeiro {
        Ok(c) => {
            linha!(
                s,
                "compilação do pipeline do caminho de luz: {} ms (a 1ª desta execução, neste dispositivo de abertura; cada cena abre um dispositivo novo e mede a compilação na thread de novo, fria. No DX12 é o FXC (HLSL → DXBC) mais o DXBC → código da placa, e o FXC se repete a CADA execução do programa: o wgpu só guarda o resultado em memória, por dispositivo, e nada vai para o disco; o driver guarda em disco só o passo final, de modo que a 1ª vez na máquina é um pouco mais lenta que as seguintes. No Vulkan o cache de shaders do driver, em disco, sobrevive entre execuções) | consulta de tempo no caminho: {}",
                v(frio, 0),
                sim(c.tem_timestamp())
            );
            let t = Instant::now();
            let segundo = CaminhoGpu::novo(&aberto.dispositivo, &aberto.fila);
            linha!(
                s,
                "segunda compilação do mesmo pipeline: {} ms{} (no DX12 é o cache em memória do wgpu, no mesmo dispositivo: sem FXC, por isso leva poucos ms; no Vulkan mostra o cache do driver)",
                v(t.elapsed().as_secs_f64() * 1000.0, 0),
                if segundo.is_err() { " (FALHOU)" } else { "" }
            );
        }
        Err(e) => {
            linha!(
                s,
                "O PIPELINE DO CAMINHO DE LUZ FOI RECUSADO em {} ms: {e}",
                v(frio, 0)
            );
            return Err(format!("pipeline recusado: {e}"));
        }
    }
    drop(primeiro);

    let (largura, altura) = (
        args.largura_pedida.unwrap_or(1920),
        args.altura_pedida.unwrap_or(1080),
    );
    let quais: Vec<&str> = if args.cena == "todas" {
        vec!["cozinha", "apartamento"]
    } else {
        args.cena.split(',').map(str::trim).collect()
    };
    // Um dispositivo novo (mesma placa e mesmos backends) para cada cena e cada variante da rodada
    // A/B: o cache de shaders em memória do wgpu-hal é por dispositivo.
    let abrir = || -> Result<DispositivoAberto, String> {
        abrir_dispositivo(instancia(args.backend.as_deref())?, preferencia)
            .map_err(|e| e.to_string())
    };
    let mut resumo = Vec::new();
    for nome in quais {
        for c in cenarios(args, nome) {
            let (l, a) = tamanho_da_cena(c.nome, (largura, altura), args.apartamento_em);
            if (l, a) != (largura, altura) {
                linha!(
                    s,
                    "\nAVISO: {} medido a {l}x{a} (e não a {largura}x{altura}) por --apartamento-em: um quadro com {:.0} % dos pixels. O custo por passada cai nessa proporção; multiplique para comparar com {largura}x{altura}. (Numa placa integrada, uma passada do apartamento a {largura}x{altura} chega a 2 s e encosta no TDR do Windows.)",
                    c.nome,
                    100.0 * f64::from(l) * f64::from(a) / (f64::from(largura) * f64::from(altura))
                );
            }
            resumo.extend(bancada_da_cena(s, args, &abrir, c, l, a));
        }
    }
    linha!(s, "");
    linha!(s, "== RESUMO ==");
    linha!(
        s,
        "{} | {:?} | modo do adaptador {} | {programa_escolheria} | orçamento por quadro {} ms de GPU",
        info.name,
        info.backend,
        args.adaptador,
        v(ORCAMENTO_MS, 0)
    );
    for l in &resumo {
        linha!(s, "  {l}");
    }
    linha!(s, "");
    linha!(
        s,
        "Envie este arquivo ao Felipe: com ele se decide se a luz indireta passa a vir ligada por padrão."
    );
    Ok(())
}

/// O tamanho do quadro de uma cena: o do apartamento pode ser reduzido por `--apartamento-em`
/// (N4 do PR 45: na placa integrada uma passada do apartamento a 1080p leva de 1,5 a 2 s).
pub fn tamanho_da_cena(
    nome: &str,
    padrao: (u32, u32),
    apartamento_em: Option<(u32, u32)>,
) -> (u32, u32) {
    match (nome, apartamento_em) {
        ("apartamento", Some(t)) => t,
        _ => padrao,
    }
}

/// Lê `LARGURAxALTURA` (o `x` pode ser maiúsculo ou `×`), com os dois lados acima de zero.
pub fn ler_tamanho(texto: &str) -> Option<(u32, u32)> {
    let t = texto.trim().to_lowercase().replace('×', "x");
    let (l, a) = t.split_once('x')?;
    let (l, a) = (l.trim().parse::<u32>().ok()?, a.trim().parse::<u32>().ok()?);
    (l > 0 && a > 0).then_some((l, a))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_primeira_parada_conta_os_quadros_que_travam_a_janela() {
        let mut p = PrimeiraParada::default();
        for ms in [4.0, 120.0, 33.0, 34.0, 900.0, 2.0] {
            p.quadro(ms);
        }
        assert_eq!((p.quadros, p.acima_de_100, p.acima_de_33), (6, 2, 3));
        assert_eq!(p.maior_ms, 900.0);
        let t = p.texto();
        assert!(t.contains("6 quadros"), "{t}");
        assert!(t.contains("900 ms"), "{t}");
        assert!(t.contains("2 quadros acima de 100 ms"), "{t}");
        assert!(t.contains("3 acima de 33 ms"), "{t}");
    }

    #[test]
    fn as_faixas_forcadas_so_valem_de_1_a_64() {
        assert_eq!(faixas_forcadas(None), None);
        assert_eq!(faixas_forcadas(Some("1")), Some(1));
        assert_eq!(faixas_forcadas(Some(" 6 ")), Some(6));
        assert_eq!(faixas_forcadas(Some("64")), Some(64));
        assert_eq!(faixas_forcadas(Some("0")), None);
        assert_eq!(faixas_forcadas(Some("65")), None);
        assert_eq!(faixas_forcadas(Some("x")), None);
    }

    #[test]
    fn le_o_tamanho_do_apartamento() {
        assert_eq!(ler_tamanho("960x540"), Some((960, 540)));
        assert_eq!(ler_tamanho(" 960 X 540 "), Some((960, 540)));
        assert_eq!(ler_tamanho("960×540"), Some((960, 540)));
        assert_eq!(ler_tamanho("960"), None);
        assert_eq!(ler_tamanho("0x540"), None);
        assert_eq!(ler_tamanho("ax540"), None);
    }

    #[test]
    fn so_o_apartamento_muda_de_tamanho() {
        let padrao = (1920, 1080);
        let reduzido = Some((960, 540));
        assert_eq!(tamanho_da_cena("apartamento", padrao, reduzido), (960, 540));
        assert_eq!(tamanho_da_cena("cozinha", padrao, reduzido), padrao);
        assert_eq!(tamanho_da_cena("apartamento", padrao, None), padrao);
    }
}

/// Grava o relatório (com BOM de UTF-8, para o Bloco de Notas antigo do Windows abrir os acentos).
pub fn gravar(args: &Args, texto: &str) {
    let nome = format!(
        "relatorio-bancada-indireta{}-{}.txt",
        args.backend
            .as_deref()
            .map_or(String::new(), |b| format!("-{}", b.to_lowercase())),
        args.adaptador.trim().to_lowercase()
    );
    let destino = args.relatorio.clone().unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.join(&nome)))
            .unwrap_or_else(|| PathBuf::from(&nome))
    });
    match std::fs::write(&destino, format!("\u{feff}{texto}")) {
        Ok(()) => println!("\nRelatório gravado em: {}", destino.display()),
        Err(e) => println!(
            "\nNão foi possível gravar o relatório em {}: {e}\n(copie o texto acima e envie)",
            destino.display()
        ),
    }
}
