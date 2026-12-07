//! A abertura do dispositivo (`vista3d::abertura`) numa placa de verdade (o lavapipe no container;
//! com `WGPU_BACKEND=gl`, o GL). Sem adaptador cada teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1`
//! a falta dele é falha.

use vista3d::abertura::{
    DecisaoDeLimites, MotivoSemIndireta, abrir_com_decisao, abrir_no_adaptador, decidir_limites,
    escolher_adaptador, limites_de_hoje,
};
use vista3d::realista::Capacidades;
use vista3d::wgpu as wgpu_;

fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

fn instancia() -> wgpu_::Instance {
    wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env())
}

macro_rules! precisa_do_adaptador {
    () => {{
        let instancia = instancia();
        match escolher_adaptador(&instancia, wgpu_::PowerPreference::LowPower) {
            Ok(a) => (instancia, a),
            Err(e) => {
                if exigir_gpu() {
                    panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um: {e}");
                }
                eprintln!("AVISO: sem adaptador wgpu ({e}); teste de GPU ignorado");
                return;
            }
        }
    }};
}

#[test]
fn o_dispositivo_abre_com_o_que_a_decisao_pediu_e_as_capacidades_concordam() {
    let (instancia, adaptador) = precisa_do_adaptador!();
    let esperado = decidir_limites(&adaptador.limits(), &adaptador.get_downlevel_capabilities());
    let aberto = abrir_no_adaptador(instancia, adaptador).expect("o programa sempre abre");
    let caps = Capacidades::do_adaptador(&aberto.adaptador).com_limites_do(&aberto.dispositivo);
    let l = aberto.dispositivo.limits();
    eprintln!(
        "adaptador: {} ({:?}); indireta: {:?}; binding {} MiB; buffer {} MiB",
        caps.nome,
        aberto.adaptador.get_info().backend,
        aberto.decisao.sem_indireta,
        l.max_storage_buffer_binding_size >> 20,
        l.max_buffer_size >> 20,
    );
    // Nada de falha de criação numa placa que aceitou a decisão.
    assert_eq!(aberto.decisao.sem_indireta, esperado.sem_indireta);
    assert_eq!(caps.compute, aberto.decisao.indireta_disponivel());
    if aberto.decisao.indireta_disponivel() {
        // O binding e o buffer são os do adaptador, não os 128 / 256 MiB fixos.
        let a = aberto.adaptador.limits();
        assert_eq!(
            l.max_storage_buffer_binding_size,
            a.max_storage_buffer_binding_size
        );
        assert_eq!(l.max_buffer_size, a.max_buffer_size);
        assert!(l.max_storage_buffers_per_shader_stage >= 7);
        assert_eq!(caps.limite_de_binding, a.max_storage_buffer_binding_size);
    } else {
        // Sem compute: exatamente os limites de hoje, e a luz indireta fica fora.
        assert_eq!(l.max_storage_buffer_binding_size, 0);
        assert_eq!(l.max_storage_buffers_per_shader_stage, 0);
        assert!(!caps.compute);
        assert!(aberto.decisao.aviso().is_some());
    }
    // O resto do programa funciona igual: o `Renderizador` abre e desenha uma textura.
    let _r = vista3d::Renderizador::novo_com_capacidades(&aberto.dispositivo, &aberto.fila, caps);
}

#[test]
fn se_o_driver_recusa_os_limites_maiores_o_dispositivo_abre_com_os_de_hoje() {
    let (instancia, adaptador) = precisa_do_adaptador!();
    // Um pedido que nenhum driver aceita: um binding de armazenamento de 2^62 bytes.
    let mut absurdo = limites_de_hoje(&adaptador.limits());
    absurdo.max_storage_buffer_binding_size = 1 << 62;
    absurdo.max_storage_buffers_per_shader_stage = 7;
    let decisao = DecisaoDeLimites {
        limites: absurdo,
        sem_indireta: None,
    };
    let aberto = abrir_com_decisao(instancia, adaptador, decisao)
        .expect("a segunda tentativa, com os limites de hoje, tem de abrir");
    assert!(matches!(
        aberto.decisao.sem_indireta,
        Some(MotivoSemIndireta::CriacaoFalhou(_))
    ));
    assert_eq!(
        aberto.decisao.limites,
        limites_de_hoje(&aberto.adaptador.limits())
    );
    assert_eq!(
        aberto
            .dispositivo
            .limits()
            .max_storage_buffers_per_shader_stage,
        0
    );
    assert!(
        !Capacidades::do_adaptador(&aberto.adaptador)
            .com_limites_do(&aberto.dispositivo)
            .compute
    );
}

/// O resultado de um futuro que o wgpu nativo já deixa pronto.
fn na_hora<F: std::future::Future>(futuro: F) -> F::Output {
    let mut futuro = std::pin::pin!(futuro);
    let mut contexto = std::task::Context::from_waker(std::task::Waker::noop());
    match futuro.as_mut().poll(&mut contexto) {
        std::task::Poll::Ready(v) => v,
        std::task::Poll::Pending => panic!("o futuro não resolveu na hora"),
    }
}

#[test]
fn a_instancia_com_a_mascara_do_slint_nao_enumera_o_gl_e_a_escolha_nao_prefere_a_cpu() {
    // A5: com os backends do modo automático do Slint o GL fica fora (um lavapipe-GL ao lado do
    // Vulkan não entra na disputa), e o adaptador escolhido só é de CPU se não houver outro.
    let backends = vista3d::abertura::backends_do_slint(wgpu_::Backends::all());
    assert!(!backends.contains(wgpu_::Backends::GL));
    let instancia = wgpu_::Instance::new(wgpu_::InstanceDescriptor {
        backends,
        ..wgpu_::InstanceDescriptor::new_without_display_handle_from_env()
    });
    let todos: Vec<_> = na_hora(instancia.enumerate_adapters(wgpu_::Backends::all()))
        .iter()
        .map(wgpu_::Adapter::get_info)
        .collect();
    assert!(
        todos.iter().all(|i| i.backend != wgpu_::Backend::Gl),
        "o GL entrou na instância: {todos:?}"
    );
    if todos.is_empty() {
        eprintln!("AVISO: sem adaptador; teste ignorado");
        return;
    }
    let escolhido = vista3d::abertura::escolher_adaptador(&instancia, wgpu_::PowerPreference::None)
        .expect("adaptador")
        .get_info();
    let ha_outro_que_nao_cpu = todos
        .iter()
        .any(|i| i.device_type != wgpu_::DeviceType::Cpu);
    assert!(
        !(ha_outro_que_nao_cpu && escolhido.device_type == wgpu_::DeviceType::Cpu),
        "escolheu a CPU ({}) havendo outro adaptador: {todos:?}",
        escolhido.name
    );
}
