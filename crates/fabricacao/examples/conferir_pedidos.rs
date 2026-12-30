//! Confere os planos de corte de pedidos reais, fora do Git. Não mostra nome de arquivo, de
//! cliente nem de material: só contagens e o defeito, se houver.
//!
//! `AXIORDOS_PEDIDOS_REAIS=<pasta> cargo run --release -p fabricacao --example conferir_pedidos`
//!
//! Sem a variável, ou sem `.axarq` na pasta, só escreve `NÃO RODOU`. Lê cada `.axarq` da pasta
//! (sem subpastas, em ordem alfabética), calcula o plano com serra e com fresa e confere cada um.
//! Sai com 1 se algum plano não passou na conferência.

use std::path::{Path, PathBuf};
use std::time::Instant;

use arquivo::{Configuracao, Documento};
use fabricacao::conferencia_do_plano::conferir_plano;
use fabricacao::perfil::{ConfigNesting, Perfil, perfis_de_fabrica};
use fabricacao::{pecas_do_projeto, planejar};
use modelo::{Medida, Projeto};

const NAO_RODOU: &str = "NÃO RODOU: defina AXIORDOS_PEDIDOS_REAIS com a pasta dos .axarq";

/// O resultado de um cálculo (serra ou fresa) de um pedido.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Calculo {
    Certo,
    SemPlano,
    Errado,
}

/// O resultado de um pedido: não abriu, ou os dois cálculos.
enum Pedido {
    NaoAbriu,
    Calculos([Calculo; 2]),
}

/// Somas do que saiu. Um pedido conta como conferido só se serra e fresa estão certas.
#[derive(Default)]
struct Totais {
    pedidos: usize,
    conferidos: usize,
    nao_abriram: usize,
    sem_plano: usize,
    com_plano_errado: usize,
}

fn main() {
    let pasta = std::env::var_os("AXIORDOS_PEDIDOS_REAIS").map(PathBuf::from);
    let mut pedidos = pasta.as_deref().map(arquivos_axarq).unwrap_or_default();
    if pedidos.is_empty() {
        println!("{NAO_RODOU}");
        return;
    }
    pedidos.sort();
    let mut totais = Totais::default();
    for (i, caminho) in pedidos.iter().enumerate() {
        totais.pedidos += 1;
        match conferir_pedido(i + 1, caminho) {
            Pedido::NaoAbriu => totais.nao_abriram += 1,
            Pedido::Calculos(calculos) => {
                if calculos.iter().all(|c| *c == Calculo::Certo) {
                    totais.conferidos += 1;
                }
                for c in calculos {
                    match c {
                        Calculo::SemPlano => totais.sem_plano += 1,
                        Calculo::Errado => totais.com_plano_errado += 1,
                        Calculo::Certo => {}
                    }
                }
            }
        }
    }
    println!(
        "total: {} pedidos, {} conferidos, {} não abriram, {} sem plano, {} com plano errado",
        totais.pedidos,
        totais.conferidos,
        totais.nao_abriram,
        totais.sem_plano,
        totais.com_plano_errado
    );
    if totais.com_plano_errado > 0 || totais.conferidos == 0 {
        std::process::exit(1);
    }
}

/// Os `.axarq` da pasta, sem subpastas. Pasta que não se lê: nenhum.
fn arquivos_axarq(pasta: &Path) -> Vec<PathBuf> {
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return Vec::new();
    };
    entradas
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "axarq"))
        .collect()
}

/// Confere o cálculo com serra e com fresa de um pedido.
fn conferir_pedido(n: usize, caminho: &Path) -> Pedido {
    let aberto = match Documento::abrir_somente_leitura(caminho, Configuracao::padrao()) {
        Ok(aberto) => aberto,
        Err(_) => {
            println!("pedido {n}: não abriu");
            return Pedido::NaoAbriu;
        }
    };
    let mut serra = perfil_de_fabrica();
    serra.plano.nesting = None;
    let mut fresa = perfil_de_fabrica();
    fresa.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: Some(medida(6.0)),
        folga: medida(2.0),
    });
    let da_serra = conferir_calculo(n, "serra", &aberto.projeto, &serra);
    let da_fresa = conferir_calculo(n, "fresa", &aberto.projeto, &fresa);
    Pedido::Calculos([da_serra, da_fresa])
}

/// O primeiro perfil de fábrica: o padrão que o programa usa sem escolha.
fn perfil_de_fabrica() -> Perfil {
    perfis_de_fabrica().remove(0)
}

fn medida(mm: f64) -> Medida {
    Medida::de_mm(mm).expect("medida de cadastro válida")
}

/// Um cálculo (serra ou fresa): planeja, confere e escreve a linha do pedido. O tempo cobre
/// peças, plano e conferência.
fn conferir_calculo(n: usize, rotulo: &str, projeto: &Projeto, perfil: &Perfil) -> Calculo {
    let inicio = Instant::now();
    let pecas = pecas_do_projeto(projeto, perfil);
    let Ok(plano) = planejar(projeto, perfil, &pecas) else {
        println!("pedido {n}, {rotulo}: sem plano");
        return Calculo::SemPlano;
    };
    let resultado = conferir_plano(&plano, &pecas);
    let segundos = format!("{:.3}", inicio.elapsed().as_secs_f64()).replace('.', ",");
    match resultado {
        Ok(conferencia) => {
            println!(
                "pedido {n}, {rotulo}: {} peças, {} materiais, {} chapas, {} com tira fina, {segundos} s",
                pecas.len(),
                plano.por_material.len(),
                plano.chapas.len(),
                conferencia.chapas_com_tira_fina
            );
            Calculo::Certo
        }
        Err(defeito) => {
            println!("pedido {n}, {rotulo}: PLANO ERRADO");
            println!("  {defeito}");
            Calculo::Errado
        }
    }
}
