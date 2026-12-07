//! A **abertura do dispositivo wgpu** do programa (a "abertura manual" do Slint) e a decisão dos
//! limites que ela pede à placa.
//!
//! # Por que existe
//!
//! O Slint, no modo `WGPUConfiguration::Automatic`, abre o dispositivo com os limites
//! `downlevel_webgl2_defaults` (sem compute, sem armazenamento: o piso que roda até no navegador).
//! A luz indireta do Realista (fase B) precisa de **compute** e de **buffers de armazenamento** com
//! o tamanho que o adaptador oferece (a BVH do apartamento de teste tem 127 MiB só nos triângulos,
//! 99 % do `max_storage_buffer_binding_size` padrão de 128 MiB). Por isso o programa abre o
//! dispositivo **ele mesmo** e o entrega ao Slint (`WGPUConfiguration::Manual`).
//!
//! # O que se pede
//!
//! [`decidir_limites`] é uma função **pura** (entram os limites e as capacidades `downlevel` do
//! adaptador, sai o que pedir e se a luz indireta é possível):
//!
//! - **com compute** (`DownlevelFlags::COMPUTE_SHADERS`, buffers de armazenamento suficientes no
//!   estágio de compute e de fragmento, um grupo de trabalho de 8 x 8): os limites que o Slint pediria
//!   (`downlevel_webgl2_defaults().using_resolution(adaptador)`) **mais** o compute e o
//!   armazenamento, com `max_storage_buffer_binding_size` e `max_buffer_size` = o que o adaptador
//!   oferece (não os 128 MiB / 256 MiB fixos);
//! - **sem** isso (GL antigo, máquina virtual, navegador): os limites de hoje e a luz indireta
//!   fica **indisponível**, com um aviso discreto ([`DecisaoDeLimites::aviso`]); o resto do programa
//!   funciona igual.
//!
//! As **features** são as mesmas que o Slint pediria no modo automático (tudo o que o adaptador
//! oferece, menos as experimentais): o Slint não conhece os requisitos de cada renderizador dele, e
//! pedir menos poderia quebrá-lo em alguma placa.
//!
//! # Falha de criação
//!
//! [`abrir_dispositivo`] tenta primeiro com os limites maiores; se o driver recusa, tenta de novo
//! com os de hoje (o programa **nunca** deixa de abrir por causa da luz indireta).
//!
//! # Mesmos backends e mesma preferência que o modo automático do Slint
//!
//! O modo automático do Slint 1.19.1 (`i-slint-core`, `graphics/wgpu_30.rs`) cria a instância com
//! os backends do ambiente **menos** os que ele evita ([`backends_a_evitar`]: o GL em toda parte, o
//! Metal fora da Apple, o DX12 fora do Windows), e só mantém o pedido inteiro se a máscara o
//! esvaziaria (um `WGPU_BACKEND=gl` explícito). A instância manual faz o mesmo
//! ([`backends_do_slint`]); sem isso o GL entraria na disputa e, com a preferência de potência
//! `None` (o padrão), o primeiro adaptador enumerado venceria, mesmo um lavapipe (CPU).
//!
//! O Slint ainda recusa abrir sem **um adaptador que não seja de CPU** (`SLINT_WGPU_CPU=1` libera).
//! [`escolher_adaptador`] respeita isso: entre os adaptadores da instância prefere os que não são
//! `DeviceType::Cpu`, na ordem de [`ordem_de_preferencia`] (a do wgpu para a preferência de
//! potência), e só cai num adaptador de CPU se não houver outro.
//!
//! # Limite conhecido: o adaptador é escolhido sem a janela (risco aceito)
//!
//! O modo automático escolhe o adaptador **compatível com a superfície da janela**; aqui a janela
//! ainda não existe, então a escolha é a mesma sem esse filtro (`WGPU_ADAPTER_NAME` do ambiente
//! primeiro). **O Slint não avisa** se a placa escolhida não apresenta na janela: o renderizador
//! femtovg-wgpu faz `surface.get_default_config(&adapter, ..).unwrap()` e o programa cai ao abrir
//! a janela. O risco existe em máquinas com mais de um adaptador em que o primeiro não é o da tela
//! (híbridas, Xvfb/VNC); a variável `WGPU_ADAPTER_NAME` escolhe outra. A alternativa
//! (`WGPUConfiguration::Automatic` com os limites calculados por [`decidir_limites`]) tem o risco
//! menor de a criação ser recusada dentro do Slint, sem segunda tentativa. Decisão do Felipe: ver a
//! seção B2 da especificação da luz indireta.

use wgpu::{DownlevelCapabilities, DownlevelFlags, Limits};

/// Buffers de armazenamento que o compute da luz indireta usa (BVH: nós, triângulos A e B,
/// materiais; fontes de luz; acumuladores; contador de amostras inválidas).
pub const BUFFERS_DE_ARMAZENAMENTO_NECESSARIOS: u32 = 7;
/// O menor `max_storage_buffer_binding_size` que vale a pena (abaixo disso a luz indireta fica
/// indisponível: nem a cozinha de teste, com a tabela do céu, caberia folgada).
pub const BINDING_MINIMO_UTIL: u64 = 32 << 20;
/// Lado do grupo de trabalho do compute (8 x 8 = 64 invocações).
pub const LADO_DO_GRUPO: u32 = 8;
/// Memória de grupo que o compute pede (B3): a pilha da travessia da BVH, 64 níveis de `u32` por
/// invocação, 64 invocações por grupo = 16 KiB, o mínimo que WebGPU, Vulkan e DX12 garantem.
pub const MEMORIA_DE_GRUPO_NECESSARIA: u32 = 16 << 10;
/// Maior número de grupos por dimensão que o programa precisa (4096 px / 8).
pub const GRUPOS_POR_DIMENSAO: u32 = 512;

/// Por que a luz indireta não está disponível.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MotivoSemIndireta {
    /// O adaptador não tem compute (`DownlevelFlags::COMPUTE_SHADERS`): GL antigo, VM, navegador.
    SemCompute,
    /// Poucos buffers de armazenamento por estágio (precisa de [`BUFFERS_DE_ARMAZENAMENTO_NECESSARIOS`]).
    PoucosBuffersDeArmazenamento(u32),
    /// O maior binding de armazenamento é menor que [`BINDING_MINIMO_UTIL`].
    BindingPequeno(u64),
    /// O grupo de trabalho de 8 x 8 ou os grupos por dimensão não cabem.
    ComputeLimitado,
    /// O dispositivo com os limites maiores não pôde ser criado (o driver recusou).
    CriacaoFalhou(String),
}

impl std::fmt::Display for MotivoSemIndireta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MotivoSemIndireta::SemCompute => write!(f, "a placa não tem compute"),
            MotivoSemIndireta::PoucosBuffersDeArmazenamento(n) => write!(
                f,
                "a placa só aceita {n} buffers de armazenamento por estágio (precisa de {BUFFERS_DE_ARMAZENAMENTO_NECESSARIOS})"
            ),
            MotivoSemIndireta::BindingPequeno(b) => write!(
                f,
                "o maior buffer de armazenamento da placa é de {} MiB (mínimo útil: {} MiB)",
                b >> 20,
                BINDING_MINIMO_UTIL >> 20
            ),
            MotivoSemIndireta::ComputeLimitado => {
                write!(f, "os limites de compute da placa são pequenos demais")
            }
            MotivoSemIndireta::CriacaoFalhou(e) => {
                write!(f, "o driver recusou os limites de compute: {e}")
            }
        }
    }
}

/// O que pedir à placa e o que sai disso.
#[derive(Clone, Debug)]
pub struct DecisaoDeLimites {
    /// Os limites do dispositivo a criar.
    pub limites: Limits,
    /// `None` = a luz indireta é possível; `Some(motivo)` = indisponível.
    pub sem_indireta: Option<MotivoSemIndireta>,
}

impl DecisaoDeLimites {
    /// A luz indireta é possível com estes limites.
    pub fn indireta_disponivel(&self) -> bool {
        self.sem_indireta.is_none()
    }

    /// Frase para o usuário (discreta) quando a luz indireta não está disponível.
    pub fn aviso(&self) -> Option<String> {
        self.sem_indireta
            .as_ref()
            .map(|m| format!("Luz indireta indisponível nesta placa: {m}."))
    }
}

/// Os limites de hoje: os que o Slint pede no modo automático, com a resolução do adaptador.
pub fn limites_de_hoje(adaptador: &Limits) -> Limits {
    Limits::downlevel_webgl2_defaults().using_resolution(adaptador.clone())
}

/// A decisão dos limites (função pura; ver o [módulo](self)).
pub fn decidir_limites(adaptador: &Limits, downlevel: &DownlevelCapabilities) -> DecisaoDeLimites {
    let hoje = limites_de_hoje(adaptador);
    let sem = |motivo| DecisaoDeLimites {
        limites: hoje.clone(),
        sem_indireta: Some(motivo),
    };
    if !downlevel.flags.contains(DownlevelFlags::COMPUTE_SHADERS) {
        return sem(MotivoSemIndireta::SemCompute);
    }
    if adaptador.max_storage_buffers_per_shader_stage < BUFFERS_DE_ARMAZENAMENTO_NECESSARIOS {
        return sem(MotivoSemIndireta::PoucosBuffersDeArmazenamento(
            adaptador.max_storage_buffers_per_shader_stage,
        ));
    }
    if adaptador.max_storage_buffer_binding_size < BINDING_MINIMO_UTIL {
        return sem(MotivoSemIndireta::BindingPequeno(
            adaptador.max_storage_buffer_binding_size,
        ));
    }
    if adaptador.max_compute_invocations_per_workgroup < LADO_DO_GRUPO * LADO_DO_GRUPO
        || adaptador.max_compute_workgroup_size_x < LADO_DO_GRUPO
        || adaptador.max_compute_workgroup_size_y < LADO_DO_GRUPO
        || adaptador.max_compute_workgroup_size_z < 1
        || adaptador.max_compute_workgroups_per_dimension < GRUPOS_POR_DIMENSAO
        || adaptador.max_compute_workgroup_storage_size < MEMORIA_DE_GRUPO_NECESSARIA
    {
        return sem(MotivoSemIndireta::ComputeLimitado);
    }
    let mut limites = hoje;
    limites.max_storage_buffers_per_shader_stage = BUFFERS_DE_ARMAZENAMENTO_NECESSARIOS
        .max(adaptador.max_storage_buffers_per_shader_stage.min(8));
    limites.max_storage_buffer_binding_size = adaptador.max_storage_buffer_binding_size;
    limites.max_buffer_size = adaptador.max_buffer_size;
    limites.max_compute_invocations_per_workgroup = LADO_DO_GRUPO * LADO_DO_GRUPO;
    limites.max_compute_workgroup_size_x = LADO_DO_GRUPO;
    limites.max_compute_workgroup_size_y = LADO_DO_GRUPO;
    limites.max_compute_workgroup_size_z = 1;
    limites.max_compute_workgroups_per_dimension =
        adaptador.max_compute_workgroups_per_dimension.min(65_535);
    // A pilha da travessia mora na memória de grupo (B3).
    limites.max_compute_workgroup_storage_size = MEMORIA_DE_GRUPO_NECESSARIA;
    DecisaoDeLimites {
        limites,
        sem_indireta: None,
    }
}

/// O que a abertura entrega.
pub struct DispositivoAberto {
    pub instancia: wgpu::Instance,
    pub adaptador: wgpu::Adapter,
    pub dispositivo: wgpu::Device,
    pub fila: wgpu::Queue,
    /// O que foi decidido (e, se a criação com os limites maiores falhou, o motivo já trocado por
    /// [`MotivoSemIndireta::CriacaoFalhou`]).
    pub decisao: DecisaoDeLimites,
}

/// Erro de abertura (nenhum adaptador, ou nem os limites de hoje deram um dispositivo).
#[derive(Debug)]
pub struct ErroDeAbertura(pub String);

impl std::fmt::Display for ErroDeAbertura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ErroDeAbertura {}

/// Os backends que o modo automático do Slint 1.19.1 não usa nesta plataforma (cópia de
/// `default_backends_to_avoid` do `i-slint-core`): o GL em toda parte, o Metal fora da Apple e o
/// DX12 fora do Windows.
pub fn backends_a_evitar() -> wgpu::Backends {
    backends_a_evitar_em(
        cfg!(target_vendor = "apple"),
        cfg!(target_family = "windows"),
    )
}

/// [`backends_a_evitar`] para uma plataforma dada (os testes cobrem as três).
pub fn backends_a_evitar_em(apple: bool, windows: bool) -> wgpu::Backends {
    let mut evitar = wgpu::Backends::GL;
    if !apple {
        evitar.insert(wgpu::Backends::METAL);
    }
    if !windows {
        evitar.insert(wgpu::Backends::DX12);
    }
    evitar
}

/// `pedido` menos `a_evitar`; se isso o esvaziaria, vale o `pedido` (uma escolha explícita como
/// `WGPU_BACKEND=gl`). Cópia de `mask_backends` do `i-slint-core`.
pub fn mascarar_backends(pedido: wgpu::Backends, a_evitar: wgpu::Backends) -> wgpu::Backends {
    let restante = pedido & !a_evitar;
    if restante.is_empty() {
        pedido
    } else {
        restante
    }
}

/// Os backends da instância manual: os mesmos que o modo automático do Slint usaria para o
/// `pedido` (`WGPUSettings::backends`, do ambiente).
pub fn backends_do_slint(pedido: wgpu::Backends) -> wgpu::Backends {
    mascarar_backends(pedido, backends_a_evitar())
}

/// A ordem de preferência de um tipo de adaptador (menor = melhor): a do wgpu para a preferência
/// de potência, mas com o adaptador de **CPU sempre por último** (também com `PowerPreference::None`,
/// em que o wgpu deixaria valer a ordem de enumeração e um lavapipe poderia ganhar da placa).
pub fn ordem_de_preferencia(tipo: wgpu::DeviceType, preferencia: wgpu::PowerPreference) -> u8 {
    let integrada_primeiro = preferencia == wgpu::PowerPreference::LowPower;
    let sem_preferencia = preferencia == wgpu::PowerPreference::None;
    match tipo {
        wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu if sem_preferencia => 0,
        wgpu::DeviceType::DiscreteGpu if integrada_primeiro => 2,
        wgpu::DeviceType::IntegratedGpu if integrada_primeiro => 1,
        wgpu::DeviceType::DiscreteGpu => 1,
        wgpu::DeviceType::IntegratedGpu => 2,
        // "Other" pode ser um adaptador sem tipo conhecido (GL): depois das placas de verdade.
        wgpu::DeviceType::Other => 3,
        wgpu::DeviceType::VirtualGpu => 4,
        wgpu::DeviceType::Cpu => 5,
    }
}

/// O índice do melhor adaptador entre `tipos` (empate: o primeiro enumerado), ou `None` se a lista
/// é vazia. Função pura: os testes cobrem placa + CPU, só CPU e as preferências.
pub fn indice_do_melhor_adaptador(
    tipos: &[wgpu::DeviceType],
    preferencia: wgpu::PowerPreference,
) -> Option<usize> {
    tipos
        .iter()
        .enumerate()
        .min_by_key(|(i, t)| (ordem_de_preferencia(**t, preferencia), *i))
        .map(|(i, _)| i)
}

/// A preferência de energia de um nome de opção (`--adaptador` da bancada): `programa` (ou
/// `nenhuma`) é [`PowerPreference::None`](wgpu::PowerPreference::None), a que o programa usa sem
/// `WGPU_POWER_PREF`; `baixo` é a integrada primeiro; `alto` é a dedicada primeiro. Outro nome é erro
/// (a bancada antes tratava qualquer coisa que não fosse `baixo` como `alto`, e uma opção
/// digitada errada media a placa errada sem avisar).
pub fn preferencia_de_energia(nome: &str) -> Result<wgpu::PowerPreference, String> {
    match nome.trim().to_lowercase().as_str() {
        "programa" | "nenhuma" | "none" => Ok(wgpu::PowerPreference::None),
        "baixo" | "baixo-consumo" | "low" => Ok(wgpu::PowerPreference::LowPower),
        "alto" | "alto-desempenho" | "high" => Ok(wgpu::PowerPreference::HighPerformance),
        outro => Err(format!(
            "adaptador desconhecido: {outro} (use programa, baixo ou alto)"
        )),
    }
}

/// A preferência de energia com que o **programa** abre a placa: `WGPU_POWER_PREF` do ambiente ou
/// nenhuma (o padrão de `WGPUSettings` do Slint).
pub fn preferencia_do_programa() -> wgpu::PowerPreference {
    wgpu::PowerPreference::from_env().unwrap_or_default()
}

/// O que identifica um adaptador no relatório da bancada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identidade {
    pub nome: String,
    pub vendor: u32,
    pub device: u32,
    pub backend: wgpu::Backend,
}

impl From<&wgpu::AdapterInfo> for Identidade {
    fn from(i: &wgpu::AdapterInfo) -> Self {
        Identidade {
            nome: i.name.clone(),
            vendor: i.vendor,
            device: i.device,
            backend: i.backend,
        }
    }
}

/// Como a placa medida se compara com a que o programa escolheria.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelacaoComOPrograma {
    /// A mesma placa e o mesmo backend: o relatório vale como o programa roda.
    Igual,
    /// A mesma placa em outro backend (a bancada roda DX12 e Vulkan; o programa usa um deles).
    OutroBackend,
    /// Outra placa: o relatório **não** diz como o programa roda nesta máquina.
    OutraPlaca,
}

/// Compara a placa medida com a do programa: a mesma placa tem o mesmo fornecedor e o mesmo
/// dispositivo (os dois conhecidos) ou, na falta deles, o mesmo nome.
pub fn relacao_com_o_programa(medido: &Identidade, programa: &Identidade) -> RelacaoComOPrograma {
    let ids_conhecidos = medido.vendor != 0 || medido.device != 0;
    let mesma = if ids_conhecidos {
        (medido.vendor, medido.device) == (programa.vendor, programa.device)
    } else {
        medido.nome == programa.nome
    };
    match (mesma, medido.backend == programa.backend) {
        (true, true) => RelacaoComOPrograma::Igual,
        (true, false) => RelacaoComOPrograma::OutroBackend,
        (false, _) => RelacaoComOPrograma::OutraPlaca,
    }
}

/// Escolhe o adaptador: `WGPU_ADAPTER_NAME` do ambiente primeiro; senão o melhor entre os da
/// instância por [`indice_do_melhor_adaptador`] (CPU só se não houver outro). Sem o filtro de
/// compatibilidade com a janela, que ainda não existe (ver o [módulo](self)).
pub fn escolher_adaptador(
    instancia: &wgpu::Instance,
    preferencia: wgpu::PowerPreference,
) -> Result<wgpu::Adapter, ErroDeAbertura> {
    let do_ambiente =
        crate::gpu::resolvido_na_hora(wgpu::util::initialize_adapter_from_env(instancia, None))
            .and_then(Result::ok);
    if let Some(a) = do_ambiente {
        return Ok(a);
    }
    if let Some(mut todos) =
        crate::gpu::resolvido_na_hora(instancia.enumerate_adapters(wgpu::Backends::all()))
    {
        let tipos: Vec<_> = todos.iter().map(|a| a.get_info().device_type).collect();
        if let Some(i) = indice_do_melhor_adaptador(&tipos, preferencia) {
            return Ok(todos.swap_remove(i));
        }
    }
    // A enumeração não respondeu na hora: o caminho do wgpu (preferência de potência).
    let futuro = instancia.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: preferencia,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    });
    crate::gpu::resolvido_na_hora(futuro)
        .ok_or_else(|| ErroDeAbertura("o adaptador não respondeu na hora".into()))?
        .map_err(|e| ErroDeAbertura(format!("nenhum adaptador de vídeo apropriado: {e}")))
}

/// As features que o Slint pediria no modo automático: tudo o que o adaptador oferece, menos as
/// experimentais.
pub fn features_do_slint(adaptador: &wgpu::Adapter) -> wgpu::Features {
    adaptador.features() - wgpu::Features::all_experimental_mask()
}

fn criar(
    adaptador: &wgpu::Adapter,
    limites: &Limits,
) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let futuro = adaptador.request_device(&wgpu::DeviceDescriptor {
        label: None,
        required_features: features_do_slint(adaptador),
        required_limits: limites.clone(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        trace: wgpu::Trace::default(),
    });
    crate::gpu::resolvido_na_hora(futuro)
        .ok_or_else(|| "o dispositivo não respondeu na hora".to_string())?
        .map_err(|e| e.to_string())
}

/// Abre o dispositivo no adaptador dado com os limites decididos por [`decidir_limites`]; se o
/// driver recusa, tenta de novo com os de hoje.
pub fn abrir_no_adaptador(
    instancia: wgpu::Instance,
    adaptador: wgpu::Adapter,
) -> Result<DispositivoAberto, ErroDeAbertura> {
    let decisao = decidir_limites(&adaptador.limits(), &adaptador.get_downlevel_capabilities());
    abrir_com_decisao(instancia, adaptador, decisao)
}

/// O núcleo de [`abrir_no_adaptador`] com a decisão dada (os testes passam uma decisão que o driver
/// vai recusar, para ver a segunda tentativa).
pub fn abrir_com_decisao(
    instancia: wgpu::Instance,
    adaptador: wgpu::Adapter,
    mut decisao: DecisaoDeLimites,
) -> Result<DispositivoAberto, ErroDeAbertura> {
    let mut resultado = criar(&adaptador, &decisao.limites);
    if let (Err(erro), true) = (&resultado, decisao.indireta_disponivel()) {
        decisao = DecisaoDeLimites {
            limites: limites_de_hoje(&adaptador.limits()),
            sem_indireta: Some(MotivoSemIndireta::CriacaoFalhou(erro.clone())),
        };
        resultado = criar(&adaptador, &decisao.limites);
    }
    let (dispositivo, fila) = resultado
        .map_err(|e| ErroDeAbertura(format!("não foi possível criar o dispositivo: {e}")))?;
    Ok(DispositivoAberto {
        instancia,
        adaptador,
        dispositivo,
        fila,
        decisao,
    })
}

/// Escolhe o adaptador e abre o dispositivo (ver o [módulo](self)).
pub fn abrir_dispositivo(
    instancia: wgpu::Instance,
    preferencia: wgpu::PowerPreference,
) -> Result<DispositivoAberto, ErroDeAbertura> {
    let adaptador = escolher_adaptador(&instancia, preferencia)?;
    abrir_no_adaptador(instancia, adaptador)
}

#[cfg(test)]
mod testes {
    use super::*;
    use wgpu::{Backends, DeviceType, PowerPreference};

    #[test]
    fn a_mascara_de_backends_e_a_do_slint() {
        // Linux: tira o GL, o Metal e o DX12; fica o Vulkan.
        let linux = backends_a_evitar_em(false, false);
        assert_eq!(linux, Backends::GL | Backends::METAL | Backends::DX12);
        assert_eq!(
            mascarar_backends(Backends::all(), linux) & Backends::GL,
            Backends::empty(),
            "o GL fica fora no modo automático"
        );
        assert!(mascarar_backends(Backends::all(), linux).contains(Backends::VULKAN));
        // Windows mantém o DX12; Apple, o Metal.
        assert!(!backends_a_evitar_em(false, true).contains(Backends::DX12));
        assert!(backends_a_evitar_em(false, true).contains(Backends::METAL));
        assert!(!backends_a_evitar_em(true, false).contains(Backends::METAL));
        assert!(backends_a_evitar_em(true, false).contains(Backends::GL));
        // Uma escolha explícita que a máscara esvaziaria vale (WGPU_BACKEND=gl).
        assert_eq!(mascarar_backends(Backends::GL, linux), Backends::GL);
        assert_eq!(mascarar_backends(Backends::VULKAN, linux), Backends::VULKAN);
        assert_eq!(
            mascarar_backends(Backends::empty(), linux),
            Backends::empty()
        );
    }

    #[test]
    fn o_nome_do_adaptador_da_bancada_vira_a_preferencia_e_o_padrao_e_a_do_programa() {
        use PowerPreference::{HighPerformance, LowPower, None as Nenhuma};
        // `programa` é o que o app usa (sem WGPU_POWER_PREF): nenhuma preferência.
        assert_eq!(preferencia_de_energia("programa"), Ok(Nenhuma));
        assert_eq!(preferencia_de_energia("Baixo"), Ok(LowPower));
        assert_eq!(preferencia_de_energia(" alto "), Ok(HighPerformance));
        // Um nome errado é erro, não "alto" em silêncio (era o defeito: media a placa errada).
        let e = preferencia_de_energia("baxio").unwrap_err();
        assert!(e.contains("baxio") && e.contains("programa"), "{e}");
        assert!(preferencia_de_energia("").is_err());
        // Sem WGPU_POWER_PREF o programa abre com `None`.
        if std::env::var_os("WGPU_POWER_PREF").is_none() {
            assert_eq!(preferencia_do_programa(), Nenhuma);
        }
    }

    #[test]
    fn a_placa_medida_se_compara_com_a_do_programa() {
        let id = |nome: &str, vendor, device, backend| Identidade {
            nome: nome.into(),
            vendor,
            device,
            backend,
        };
        let rtx_vk = id("RTX 3050", 0x10de, 0x2584, wgpu::Backend::Vulkan);
        let rtx_dx = id(
            "NVIDIA GeForce RTX 3050 Laptop GPU",
            0x10de,
            0x2584,
            wgpu::Backend::Dx12,
        );
        let uhd_vk = id("Intel UHD", 0x8086, 0x9b41, wgpu::Backend::Vulkan);
        assert_eq!(
            relacao_com_o_programa(&rtx_vk, &rtx_vk),
            RelacaoComOPrograma::Igual
        );
        // O mesmo hardware com outro nome (cada backend dá o seu) é a mesma placa.
        assert_eq!(
            relacao_com_o_programa(&rtx_dx, &rtx_vk),
            RelacaoComOPrograma::OutroBackend
        );
        // A integrada medida quando o programa usa a dedicada: o relatório não vale pelo programa.
        assert_eq!(
            relacao_com_o_programa(&uhd_vk, &rtx_vk),
            RelacaoComOPrograma::OutraPlaca
        );
        assert_eq!(
            relacao_com_o_programa(&rtx_vk, &uhd_vk),
            RelacaoComOPrograma::OutraPlaca
        );
        // Sem ids (GL, lavapipe): vale o nome.
        let a = id("llvmpipe", 0, 0, wgpu::Backend::Vulkan);
        let b = id("llvmpipe", 0, 0, wgpu::Backend::Gl);
        let c = id("outra", 0, 0, wgpu::Backend::Vulkan);
        assert_eq!(
            relacao_com_o_programa(&a, &b),
            RelacaoComOPrograma::OutroBackend
        );
        assert_eq!(
            relacao_com_o_programa(&a, &c),
            RelacaoComOPrograma::OutraPlaca
        );
    }

    #[test]
    fn a_cpu_so_ganha_se_nao_ha_outro_adaptador() {
        use DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, Other, VirtualGpu};
        for pref in [
            PowerPreference::None,
            PowerPreference::LowPower,
            PowerPreference::HighPerformance,
        ] {
            // O lavapipe enumerado primeiro não ganha da placa, nem sem preferência.
            assert_eq!(
                indice_do_melhor_adaptador(&[Cpu, IntegratedGpu], pref),
                Some(1),
                "{pref:?}"
            );
            assert_eq!(
                indice_do_melhor_adaptador(&[Cpu, Other, VirtualGpu], pref),
                Some(1),
                "{pref:?}"
            );
            // Só CPU: usa a CPU (o Slint é que pede SLINT_WGPU_CPU).
            assert_eq!(indice_do_melhor_adaptador(&[Cpu], pref), Some(0));
            assert_eq!(indice_do_melhor_adaptador(&[], pref), None);
        }
        // Sem preferência: vale a ordem de enumeração entre as placas.
        assert_eq!(
            indice_do_melhor_adaptador(&[IntegratedGpu, DiscreteGpu], PowerPreference::None),
            Some(0)
        );
        assert_eq!(
            indice_do_melhor_adaptador(
                &[IntegratedGpu, DiscreteGpu],
                PowerPreference::HighPerformance
            ),
            Some(1)
        );
        assert_eq!(
            indice_do_melhor_adaptador(&[DiscreteGpu, IntegratedGpu], PowerPreference::LowPower),
            Some(1)
        );
    }

    /// Um adaptador "bom": compute, muito armazenamento, binding de 2 GiB.
    fn adaptador_bom() -> Limits {
        Limits {
            max_storage_buffers_per_shader_stage: 16,
            max_storage_buffer_binding_size: 2 << 30,
            max_buffer_size: 4 << 30,
            max_compute_invocations_per_workgroup: 1024,
            max_compute_workgroup_size_x: 1024,
            max_compute_workgroup_size_y: 1024,
            max_compute_workgroup_size_z: 64,
            max_compute_workgroups_per_dimension: 65_535,
            max_compute_workgroup_storage_size: 32_768,
            max_texture_dimension_2d: 16_384,
            ..Limits::default()
        }
    }

    fn com_compute() -> DownlevelCapabilities {
        DownlevelCapabilities::default()
    }

    fn sem_compute() -> DownlevelCapabilities {
        DownlevelCapabilities {
            flags: DownlevelFlags::all() - DownlevelFlags::COMPUTE_SHADERS,
            ..DownlevelCapabilities::default()
        }
    }

    #[test]
    fn com_compute_pede_o_binding_e_o_buffer_que_o_adaptador_oferece() {
        let a = adaptador_bom();
        let d = decidir_limites(&a, &com_compute());
        assert!(d.indireta_disponivel() && d.aviso().is_none());
        assert_eq!(d.limites.max_storage_buffer_binding_size, 2 << 30);
        assert_eq!(d.limites.max_buffer_size, 4 << 30);
        assert!(d.limites.max_storage_buffers_per_shader_stage >= 7);
        assert_eq!(d.limites.max_compute_workgroup_size_x, 8);
        assert_eq!(d.limites.max_compute_invocations_per_workgroup, 64);
        // O que o Slint já pedia continua igual (a resolução do adaptador, os limites de GL).
        let hoje = limites_de_hoje(&a);
        assert_eq!(d.limites.max_texture_dimension_2d, 16_384);
        assert_eq!(
            d.limites.max_uniform_buffers_per_shader_stage,
            hoje.max_uniform_buffers_per_shader_stage
        );
        assert_eq!(d.limites.max_bind_groups, hoje.max_bind_groups);
        // E os pedidos cabem no adaptador (senão a criação falharia).
        assert!(
            d.limites.check_limits(&a),
            "o pedido tem de caber no adaptador"
        );
    }

    #[test]
    fn sem_compute_pede_os_limites_de_hoje_e_a_indireta_fica_indisponivel() {
        let a = adaptador_bom();
        let d = decidir_limites(&a, &sem_compute());
        assert!(!d.indireta_disponivel());
        assert_eq!(d.sem_indireta, Some(MotivoSemIndireta::SemCompute));
        assert_eq!(d.limites, limites_de_hoje(&a));
        assert_eq!(d.limites.max_storage_buffer_binding_size, 0);
        assert!(d.aviso().unwrap().contains("compute"));
    }

    #[test]
    fn binding_pequeno_demais_deixa_a_indireta_indisponivel_sem_mexer_nos_limites() {
        let a = Limits {
            max_storage_buffer_binding_size: 16 << 20,
            ..adaptador_bom()
        };
        let d = decidir_limites(&a, &com_compute());
        assert_eq!(
            d.sem_indireta,
            Some(MotivoSemIndireta::BindingPequeno(16 << 20))
        );
        assert_eq!(d.limites, limites_de_hoje(&a));
        // Um binding de exatamente o mínimo útil serve (a BVH divide ou usa os níveis).
        let b = Limits {
            max_storage_buffer_binding_size: BINDING_MINIMO_UTIL,
            ..adaptador_bom()
        };
        let d = decidir_limites(&b, &com_compute());
        assert!(d.indireta_disponivel());
        assert_eq!(
            d.limites.max_storage_buffer_binding_size,
            BINDING_MINIMO_UTIL
        );
    }

    #[test]
    fn poucos_buffers_de_armazenamento_ou_compute_limitado_tambem_recusam() {
        let a = Limits {
            max_storage_buffers_per_shader_stage: 4,
            ..adaptador_bom()
        };
        assert_eq!(
            decidir_limites(&a, &com_compute()).sem_indireta,
            Some(MotivoSemIndireta::PoucosBuffersDeArmazenamento(4))
        );
        let b = Limits {
            max_compute_workgroup_size_x: 4,
            ..adaptador_bom()
        };
        assert_eq!(
            decidir_limites(&b, &com_compute()).sem_indireta,
            Some(MotivoSemIndireta::ComputeLimitado)
        );
        let c = Limits {
            max_compute_workgroups_per_dimension: 100,
            ..adaptador_bom()
        };
        assert_eq!(
            decidir_limites(&c, &com_compute()).sem_indireta,
            Some(MotivoSemIndireta::ComputeLimitado)
        );
    }

    #[test]
    fn sem_memoria_de_grupo_para_a_pilha_a_indireta_fica_indisponivel() {
        // B3: a pilha da travessia mora na memória de grupo (16 KiB); sem ela o pipeline seria
        // recusado na compilação, no meio do uso.
        let a = Limits {
            max_compute_workgroup_storage_size: MEMORIA_DE_GRUPO_NECESSARIA - 1,
            ..adaptador_bom()
        };
        assert_eq!(
            decidir_limites(&a, &com_compute()).sem_indireta,
            Some(MotivoSemIndireta::ComputeLimitado)
        );
        assert!(decidir_limites(&adaptador_bom(), &com_compute()).indireta_disponivel());
    }

    #[test]
    fn adaptador_exatamente_no_minimo_recebe_o_pedido_dentro_dos_limites_dele() {
        let a = Limits {
            max_storage_buffers_per_shader_stage: 7,
            max_storage_buffer_binding_size: 128 << 20,
            max_buffer_size: 256 << 20,
            max_compute_invocations_per_workgroup: 64,
            max_compute_workgroup_size_x: 8,
            max_compute_workgroup_size_y: 8,
            max_compute_workgroup_size_z: 1,
            max_compute_workgroups_per_dimension: 512,
            max_compute_workgroup_storage_size: MEMORIA_DE_GRUPO_NECESSARIA,
            ..Limits::default()
        };
        let d = decidir_limites(&a, &com_compute());
        assert!(d.indireta_disponivel());
        assert_eq!(
            d.limites.max_compute_workgroup_storage_size,
            MEMORIA_DE_GRUPO_NECESSARIA
        );
        assert!(d.limites.check_limits(&a));
        assert_eq!(d.limites.max_storage_buffers_per_shader_stage, 7);
        assert_eq!(d.limites.max_compute_workgroups_per_dimension, 512);
    }
}
