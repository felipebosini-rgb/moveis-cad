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

fn main() {
    let pasta = std::env::var_os("AXIORDOS_PEDIDOS_REAIS").map(PathBuf::from);
    let mut pedidos = pasta.as_deref().map(arquivos_axarq).unwrap_or_default();
    if pedidos.is_empty() {
        println!("{NAO_RODOU}");
        return;
    }
    pedidos.sort();
    let defeitos: usize = pedidos
        .iter()
        .enumerate()
        .map(|(i, caminho)| conferir_pedido(i + 1, caminho))
        .sum();
    if defeitos > 0 {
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

/// Confere o cálculo com serra e com fresa de um pedido. Devolve quantos planos não passaram.
fn conferir_pedido(n: usize, caminho: &Path) -> usize {
    let aberto = match Documento::abrir_somente_leitura(caminho, Configuracao::padrao()) {
        Ok(aberto) => aberto,
        Err(_) => {
            println!("pedido {n}: não abriu");
            return 0;
        }
    };
    let mut serra = perfil_de_fabrica();
    serra.plano.nesting = None;
    let mut fresa = perfil_de_fabrica();
    fresa.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: Some(medida(6.0)),
        folga: medida(2.0),
    });
    [("serra", serra), ("fresa", fresa)]
        .iter()
        .map(|(rotulo, perfil)| conferir_calculo(n, rotulo, &aberto.projeto, perfil))
        .sum()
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
fn conferir_calculo(n: usize, rotulo: &str, projeto: &Projeto, perfil: &Perfil) -> usize {
    let inicio = Instant::now();
    let pecas = pecas_do_projeto(projeto, perfil);
    let Ok(plano) = planejar(projeto, perfil, &pecas) else {
        println!("pedido {n}, {rotulo}: sem plano");
        return 0;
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
            0
        }
        Err(defeito) => {
            println!("pedido {n}, {rotulo}: PLANO ERRADO");
            println!("  {defeito}");
            1
        }
    }
}
