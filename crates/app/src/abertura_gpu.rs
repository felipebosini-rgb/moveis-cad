//! A **abertura manual** do dispositivo wgpu do Slint (`WGPUConfiguration::Manual`).
//!
//! O modo automático do Slint pede `downlevel_webgl2_defaults` (sem compute, sem armazenamento).
//! A luz indireta do Realista precisa de compute e de buffers de armazenamento do tamanho que a
//! placa oferece; por isso o programa abre o dispositivo (`vista3d::abertura`, com a decisão dos
//! limites e os testes) e o entrega ao Slint. Se a abertura falha por qualquer motivo, volta ao
//! modo automático de sempre: o programa nunca deixa de abrir por causa disso.
//!
//! A instância usa os **mesmos backends** que o modo automático (`vista3d::abertura::backends_do_slint`)
//! e o adaptador é o melhor que não seja de CPU (`vista3d::abertura::escolher_adaptador`). O Slint
//! **não avisa** se a placa escolhida não apresenta na janela (o renderizador dele dá `unwrap` ao
//! configurar a superfície): ver o risco aceito em `vista3d::abertura`.

use slint::wgpu_30::{WGPUConfiguration, WGPUSettings};
use vista3d::abertura::{DispositivoAberto, ErroDeAbertura, abrir_dispositivo};

/// O que o `main` entrega ao Slint e o que mostrar ao usuário.
pub struct Abertura {
    pub configuracao: WGPUConfiguration,
    /// A luz indireta está disponível (compute e armazenamento negociados).
    pub indireta_disponivel: bool,
    /// Aviso discreto (uma linha) quando a luz indireta não está disponível.
    pub aviso: Option<String>,
}

/// Junta o resultado da abertura com os ajustes automáticos de reserva.
pub fn configuracao_de(
    aberto: Result<DispositivoAberto, ErroDeAbertura>,
    reserva: WGPUSettings,
) -> Abertura {
    match aberto {
        Ok(a) => Abertura {
            indireta_disponivel: a.decisao.indireta_disponivel(),
            aviso: a.decisao.aviso(),
            configuracao: WGPUConfiguration::Manual {
                instance: a.instancia,
                adapter: a.adaptador,
                device: a.dispositivo,
                queue: a.fila,
            },
        },
        Err(erro) => Abertura {
            indireta_disponivel: false,
            aviso: Some(format!(
                "Luz indireta indisponível (abertura manual da placa falhou: {erro})."
            )),
            configuracao: WGPUConfiguration::Automatic(reserva),
        },
    }
}

/// Abre o dispositivo com os mesmos ajustes (backends, opções, preferência de potência) que o modo
/// automático do Slint usaria.
pub fn abrir() -> Abertura {
    let ajustes = WGPUSettings::default();
    let instancia = slint::wgpu_30::wgpu::Instance::new(slint::wgpu_30::wgpu::InstanceDescriptor {
        // A mesma máscara de backends do modo automático do Slint (sem o GL, etc.).
        backends: vista3d::abertura::backends_do_slint(ajustes.backends),
        flags: ajustes.instance_flags,
        backend_options: ajustes.backend_options.clone(),
        memory_budget_thresholds: ajustes.instance_memory_budget_thresholds,
        display: None,
    });
    let aberto = abrir_dispositivo(instancia, ajustes.power_preference);
    configuracao_de(aberto, ajustes)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sem_adaptador_volta_ao_modo_automatico_sem_luz_indireta() {
        let a = configuracao_de(
            Err(ErroDeAbertura("nenhum adaptador".into())),
            WGPUSettings::default(),
        );
        assert!(matches!(a.configuracao, WGPUConfiguration::Automatic(_)));
        assert!(!a.indireta_disponivel);
        assert!(a.aviso.unwrap().contains("nenhum adaptador"));
    }

    #[test]
    fn com_a_placa_do_container_abre_manual_e_diz_se_ha_compute() {
        // Sem adaptador (CI sem Vulkan) o teste não tem o que conferir.
        let a = abrir();
        match a.configuracao {
            WGPUConfiguration::Manual { device, .. } => {
                let l = device.limits();
                assert_eq!(
                    a.indireta_disponivel,
                    l.max_storage_buffers_per_shader_stage >= 7
                        && l.max_compute_workgroup_size_x >= 8,
                    "a disponibilidade da indireta acompanha os limites negociados"
                );
                assert_eq!(a.aviso.is_none(), a.indireta_disponivel);
            }
            WGPUConfiguration::Automatic(_) => {
                assert!(!a.indireta_disponivel && a.aviso.is_some());
            }
            _ => unreachable!("o Slint só tem dois modos"),
        }
    }
}
