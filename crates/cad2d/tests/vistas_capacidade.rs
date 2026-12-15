//! Capacidade das vistas: 500 paredes e 5 000 móveis. Mede e registra o tempo, o tamanho e o pico
//! de memória; os tetos do teste são folgados (o que importa é não passar de ordem de grandeza e
//! o resultado ser determinístico). Rode com `--nocapture` para ver os números.

mod comum_vistas;

use std::time::Instant;

use cad2d::vistas::{CodigoDeAviso, Escopo, ParametrosVista, gerar_planta};
use comum_vistas::*;

/// Numa planta tão densa, uma etiqueta pode não achar lugar a até 30 mm: o aviso `EtiquetaSemLugar` é
/// o esperado. Qualquer outro aviso reprova o teste.
fn so_etiquetas_sem_lugar(avisos: &[cad2d::vistas::AvisoDaVista]) -> bool {
    avisos
        .iter()
        .all(|a| matches!(a.codigo, CodigoDeAviso::EtiquetaSemLugar))
}

/// O pico de memória residente do processo (`VmHWM`), em MiB, onde o sistema diz.
fn pico_de_memoria_mib() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let l = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = l.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

#[test]
fn planta_de_500_paredes_e_5000_moveis_cabe_e_e_deterministica() {
    let t0 = Instant::now();
    let (p, _) = projeto_grande(125, 40);
    let montagem = t0.elapsed();
    assert_eq!(p.paredes().iter().count(), 500);
    assert_eq!(p.moveis().iter().count(), 5000);
    let mem_antes = pico_de_memoria_mib();

    let sem_cotas = ParametrosVista {
        cotas: false,
        ..ParametrosVista::default()
    };
    let t1 = Instant::now();
    let a = gerar_planta(&p, Escopo::Nivel(None), &sem_cotas);
    let t_sem = t1.elapsed();
    assert!(
        so_etiquetas_sem_lugar(&a.avisos),
        "{:?}",
        &a.avisos[..a.avisos.len().min(3)]
    );
    assert_eq!((a.paredes, a.moveis), (500, 5000));

    let t2 = Instant::now();
    let b = gerar_planta(&p, Escopo::Nivel(None), &ParametrosVista::default());
    let t_com = t2.elapsed();
    assert!(
        so_etiquetas_sem_lugar(&b.avisos),
        "{:?}",
        &b.avisos[..b.avisos.len().min(3)]
    );
    // 500 paredes: externo, interno e espessura (3 por parede); 5 000 móveis: 2 por móvel.
    assert_eq!(b.cotas, 500 * 3 + 5000 * 2);
    let mem_depois = pico_de_memoria_mib();

    let t3 = Instant::now();
    let c = gerar_planta(&p, Escopo::Nivel(None), &ParametrosVista::default());
    let t_de_novo = t3.elapsed();
    assert_eq!(b, c, "determinístico");

    eprintln!(
        "CAPACIDADE: montar o projeto {montagem:?}; planta sem cotas {t_sem:?} ({} entidades); \
         planta com cotas {t_com:?} ({} entidades, {} blocos, {} cotas); de novo {t_de_novo:?}; \
         pico de memória {:?} -> {:?} MiB",
        a.documento.modelo.len(),
        b.documento.modelo.len(),
        b.documento.blocos.len(),
        b.cotas,
        mem_antes.map(|m| m.round()),
        mem_depois.map(|m| m.round()),
    );
    // Tetos folgados (compilação sem otimização): só pegam uma explosão de custo.
    assert!(t_sem.as_secs() < 120, "{t_sem:?}");
    assert!(t_com.as_secs() < 240, "{t_com:?}");
}
