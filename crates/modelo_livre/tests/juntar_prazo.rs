//! Juntar com a conta nova numa thread própria (contrato 4a da entrega 4): prazo que estoura na hora, cancelamento da
//! união, pânico da conta nova devolvendo a recusa de hoje, e a conta de hoje sem thread. Medidas inventadas, em metros
//! e segundos. Os testes da lista SOZINHOS medem tempo; em release, os de demora grande têm `ignore` (rodada diária).

#[path = "comum/solidos.rs"]
mod solidos;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use glam::{DQuat, DVec3};
use modelo_livre::juntar::{
    Caminho, ErroJuntar, com_caminho, com_demora_na_nova, com_panico_na_nova, juntar,
    threads_criadas_da_nova, threads_vivas_da_nova,
};
use modelo_livre::seguro::ErroLivre;
use modelo_livre::{AlvoRef, ModeloLivre};
use solidos::{alvos_dos_grupos, caixa, duas_chapas_com_furos, monta, prisma};

/// O contador de threads é do processo inteiro: um teste deste arquivo não pode ver a thread do outro.
static SERIE: Mutex<()> = Mutex::new(());

fn fotografia(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("json do modelo")
}

/// Duas caixas encostadas por uma face (0,2 m de aresta, em metros): a conta de hoje une.
fn duas_caixas() -> (ModeloLivre, Vec<AlvoRef>) {
    let a = caixa(DVec3::ZERO, DVec3::new(0.2, 0.2, 0.2), DQuat::IDENTITY);
    let b = caixa(
        DVec3::new(0.2, 0.0, 0.0),
        DVec3::new(0.2, 0.2, 0.2),
        DQuat::IDENTITY,
    );
    monta(&[a, b])
}

/// Os dois cilindros que se atravessam do caso de `juntar_quando_chama.rs` (180 lados, raio 0,05 m, comprimento 0,5 m;
/// eixos x e y). A conta de hoje recusa este par em debug.
fn cilindros_cruzados() -> (ModeloLivre, Vec<AlvoRef>) {
    let eixo_x = prisma(
        DVec3::new(0.0, 0.25, 0.25),
        DVec3::Y,
        DVec3::Z,
        0.05,
        0.05,
        180,
        DVec3::new(0.5, 0.0, 0.0),
    );
    let eixo_y = prisma(
        DVec3::new(0.25, 0.0, 0.25),
        DVec3::X,
        DVec3::Z,
        0.05,
        0.05,
        180,
        DVec3::new(0.0, 0.5, 0.0),
    );
    monta(&[eixo_x, eixo_y])
}

/// Espera até `limite` que as threads da conta nova terminem; devolve quanto esperou.
fn espera_threads_terminarem(limite: Duration) -> Duration {
    let inicio = Instant::now();
    while threads_vivas_da_nova() > 0 && inicio.elapsed() < limite {
        std::thread::sleep(Duration::from_millis(10));
    }
    inicio.elapsed()
}

#[test]
fn panico_na_nova_devolve_a_recusa_de_hoje() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    // A conta de hoje tem de recusar este caso.
    let (mut m, alvos) = cilindros_cruzados();
    let antes = fotografia(&m);
    let so_hoje = com_caminho(Caminho::SoHoje, || {
        juntar(&mut m, &alvos, Some(Duration::from_secs(20)))
    });
    let erro_de_hoje = so_hoje.expect_err("a conta de hoje devia recusar os cilindros cruzados");
    assert_eq!(
        fotografia(&m),
        antes,
        "a recusa de hoje não pode mudar o modelo"
    );

    let com_panico = com_caminho(Caminho::HojeDepoisNova, || {
        com_panico_na_nova(|| juntar(&mut m, &alvos, Some(Duration::from_secs(20))))
    });
    assert_eq!(
        com_panico.expect_err("pânico na nova: tem de voltar a recusa"),
        erro_de_hoje
    );
    assert_eq!(
        fotografia(&m),
        antes,
        "o pânico na nova não pode mudar o modelo"
    );

    // sem o gancho, a conta nova dá Ok
    let sem_gancho = com_caminho(Caminho::HojeDepoisNova, || {
        juntar(&mut m, &alvos, Some(Duration::from_secs(20)))
    });
    assert!(
        sem_gancho.is_ok(),
        "sem o pânico, a conta nova une: {sem_gancho:?}"
    );
}

#[test]
fn prazo_da_nova_devolve_na_hora() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut m, alvos) = duas_caixas();
    let antes = fotografia(&m);
    let inicio = Instant::now();
    let r = com_caminho(Caminho::SoNova, || {
        com_demora_na_nova(Duration::from_secs(3), || {
            juntar(&mut m, &alvos, Some(Duration::from_millis(500)))
        })
    });
    let gasto = inicio.elapsed();
    assert_eq!(
        r.expect_err("prazo"),
        ErroJuntar::Livre(ErroLivre::PrazoEstourado)
    );
    assert!(
        gasto < Duration::from_millis(1500),
        "tinha de voltar em menos de 1,5 s, voltou em {gasto:?}"
    );
    assert_eq!(fotografia(&m), antes);
    let esperou = espera_threads_terminarem(Duration::from_secs(5));
    assert_eq!(
        threads_vivas_da_nova(),
        0,
        "a thread da nova tem de terminar em até 5 s (esperou {esperou:?})"
    );
}

/// Aqui a thread para pelo prazo do próprio modelo; o cancelamento da biblioteca é provado em `uniao_exata.rs`.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "rodada diária: união de 400 furos mede tempo em release"
)]
fn cancelar_interrompe_a_uniao() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut m, gids) = duas_chapas_com_furos(20);
    let alvos = alvos_dos_grupos(&m, &gids);
    let antes = fotografia(&m);
    let inicio = Instant::now();
    let r = com_caminho(Caminho::SoNova, || {
        juntar(&mut m, &alvos, Some(Duration::from_secs(1)))
    });
    let voltou = Instant::now();
    let gasto = inicio.elapsed();
    assert_eq!(
        r.expect_err("prazo de 1 s"),
        ErroJuntar::Livre(ErroLivre::PrazoEstourado)
    );
    assert!(
        gasto < Duration::from_secs(2),
        "tinha de voltar em menos de 2 s, voltou em {gasto:?}"
    );
    assert_eq!(fotografia(&m), antes);
    espera_threads_terminarem(Duration::from_secs(10));
    let vida = voltou.elapsed();
    println!(
        "cancelar_interrompe_a_uniao: voltou em {gasto:?}; a thread terminou {vida:?} depois de voltar"
    );
    assert_eq!(
        threads_vivas_da_nova(),
        0,
        "a thread tem de terminar em até 10 s"
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "rodada diária: união de 400 furos mede tempo em release"
)]
fn quatrocentos_furos_recusam_em_ate_seis_segundos() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut m, gids) = duas_chapas_com_furos(20);
    let alvos = alvos_dos_grupos(&m, &gids);
    let antes = fotografia(&m);
    let inicio = Instant::now();
    let r = com_caminho(Caminho::HojeDepoisNova, || {
        juntar(&mut m, &alvos, Some(Duration::from_secs(5)))
    });
    let gasto = inicio.elapsed();
    assert_eq!(
        r.expect_err("400 furos com prazo de 5 s: tem de recusar"),
        ErroJuntar::Livre(ErroLivre::PrazoEstourado)
    );
    assert!(
        gasto < Duration::from_secs(6),
        "tinha de recusar em até 6 s, levou {gasto:?}"
    );
    assert_eq!(fotografia(&m), antes, "a recusa não pode mudar o modelo");
    espera_threads_terminarem(Duration::from_secs(10));
    assert_eq!(
        threads_vivas_da_nova(),
        0,
        "a thread da nova tem de terminar no fim"
    );
    println!("quatrocentos_furos_recusam_em_ate_seis_segundos: recusou em {gasto:?}");
}

#[test]
fn conta_de_hoje_nao_cria_thread() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut m, alvos) = duas_caixas();
    let criadas_antes = threads_criadas_da_nova();
    let r = com_caminho(Caminho::SoHoje, || {
        juntar(&mut m, &alvos, Some(Duration::from_secs(5)))
    });
    assert!(r.is_ok(), "duas caixas unem na conta de hoje: {r:?}");
    assert_eq!(
        threads_criadas_da_nova(),
        criadas_antes,
        "a conta de hoje não pode criar thread"
    );
}

#[test]
fn prazo_vale_para_as_duas_contas() {
    let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut m, alvos) = cilindros_cruzados();
    let antes = fotografia(&m);
    let criadas_antes = threads_criadas_da_nova();
    let inicio = Instant::now();
    let r = com_caminho(Caminho::HojeDepoisNova, || {
        com_demora_na_nova(Duration::from_secs(6), || {
            juntar(&mut m, &alvos, Some(Duration::from_secs(3)))
        })
    });
    let gasto = inicio.elapsed();
    assert_eq!(
        r.expect_err("a conta de hoje recusa e a nova estoura o prazo de 3 s"),
        ErroJuntar::Livre(ErroLivre::PrazoEstourado)
    );
    assert_eq!(
        threads_criadas_da_nova(),
        criadas_antes + 1,
        "a conta nova tem de ter rodado numa thread"
    );
    assert!(
        gasto < Duration::from_secs(4),
        "tinha de voltar em menos de 4 s, voltou em {gasto:?}"
    );
    assert_eq!(fotografia(&m), antes);
    espera_threads_terminarem(Duration::from_secs(10));
    assert_eq!(
        threads_vivas_da_nova(),
        0,
        "a thread da nova tem de terminar no fim"
    );
}
