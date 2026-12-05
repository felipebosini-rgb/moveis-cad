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
//! # Limite conhecido: o adaptador é escolhido sem a janela
//!
//! O modo automático do Slint escolhe o adaptador **compatível com a superfície da janela**; aqui a
//! janela ainda não existe, então a escolha é a mesma sem esse filtro (`WGPU_ADAPTER_NAME` do
//! ambiente primeiro; senão a preferência de potência do `WGPUSettings`). Numa máquina com mais de
//! uma placa em que a escolhida não consiga apresentar na janela, o Slint avisa na criação da
//! superfície; a variável `WGPU_ADAPTER_NAME` escolhe outra.

use wgpu::{DownlevelCapabilities, DownlevelFlags, Limits};

/// Buffers de armazenamento que o compute da luz indireta usa (BVH: nós, triângulos A e B,
/// materiais; fontes de luz; acumuladores; contador de amostras inválidas).
pub const BUFFERS_DE_ARMAZENAMENTO_NECESSARIOS: u32 = 7;
/// O menor `max_storage_buffer_binding_size` que vale a pena (abaixo disso a luz indireta fica
/// indisponível: nem a cozinha de teste, com a tabela do céu, caberia folgada).
pub const BINDING_MINIMO_UTIL: u64 = 32 << 20;
/// Lado do grupo de trabalho do compute (8 x 8 = 64 invocações).
pub const LADO_DO_GRUPO: u32 = 8;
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
    // O compute não usa memória compartilhada de grupo.
    limites.max_compute_workgroup_storage_size = 0;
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

/// Escolhe o adaptador como o Slint (`WGPU_ADAPTER_NAME` do ambiente, senão a preferência de
/// potência), só que sem o filtro de compatibilidade com a janela (ver o [módulo](self)).
pub fn escolher_adaptador(
    instancia: &wgpu::Instance,
    preferencia: wgpu::PowerPreference,
) -> Result<wgpu::Adapter, ErroDeAbertura> {
    let futuro = async {
        match wgpu::util::initialize_adapter_from_env(instancia, None).await {
            Ok(a) => Ok(a),
            Err(_) => {
                instancia
                    .request_adapter(&wgpu::RequestAdapterOptions {
                        power_preference: preferencia,
                        force_fallback_adapter: false,
                        compatible_surface: None,
                        apply_limit_buckets: false,
                    })
                    .await
            }
        }
    };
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
            max_compute_workgroup_storage_size: 0,
            ..Limits::default()
        };
        let d = decidir_limites(&a, &com_compute());
        assert!(d.indireta_disponivel());
        assert!(d.limites.check_limits(&a));
        assert_eq!(d.limites.max_storage_buffers_per_shader_stage, 7);
        assert_eq!(d.limites.max_compute_workgroups_per_dimension, 512);
    }
}
