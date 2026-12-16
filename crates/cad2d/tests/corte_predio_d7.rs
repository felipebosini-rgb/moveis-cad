//! Corte do prédio inteiro (D7, formato 22): todos os níveis, cada um na sua cota absoluta.
//!
//! A casa-teste tem o Térreo (0 mm, PD 3000 mm) e o Superior (3000 mm, PD 2800 mm). O corte do
//! prédio tem de trazer os pisos e as lajes dos dois níveis (y = 0, 3000 e 5800 mm), e as
//! paredes do Superior começando em 3000 mm. O corte por nível continua como estava: o do
//! Térreo não tem nada acima de 3000 mm.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_corte, gerar_planta};
use modelo::{Forma2D, PontoPlanta, Projeto};

/// As linhas horizontais (y iguais nas duas pontas) de uma camada, com a cota delas.
fn cotas_horizontais(vista: &cad2d::vistas::Vista, camada: &str) -> Vec<f64> {
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) if (l.inicio.y - l.fim.y).abs() < 1e-6 => Some(l.inicio.y),
            _ => None,
        })
        .collect()
}

fn tem_cota(cotas: &[f64], alvo: f64) -> bool {
    cotas.iter().any(|c| (c - alvo).abs() < 1e-6)
}

/// Uma linha de corte que atravessa a casa inteira, no meio da caixa das paredes.
fn plano_aa(projeto: &Projeto) -> (PontoPlanta, PontoPlanta) {
    let xs: Vec<f64> = projeto
        .paredes()
        .iter()
        .flat_map(|(_, p)| [p.inicio.x, p.fim.x])
        .collect();
    let ys: Vec<f64> = projeto
        .paredes()
        .iter()
        .flat_map(|(_, p)| [p.inicio.y, p.fim.y])
        .collect();
    let (x0, x1) = (
        xs.iter().copied().fold(f64::INFINITY, f64::min),
        xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let (y0, y1) = (
        ys.iter().copied().fold(f64::INFINITY, f64::min),
        ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let y = (y0 + y1) / 2.0;
    (
        PontoPlanta::novo(x0 - 1000.0, y),
        PontoPlanta::novo(x1 + 1000.0, y),
    )
}

fn corte(projeto: &Projeto, escopo: Escopo) -> cad2d::vistas::Vista {
    let (de, ate) = plano_aa(projeto);
    gerar_corte(
        projeto,
        escopo,
        de,
        ate,
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
}

#[test]
fn corte_do_predio_traz_pisos_e_lajes_de_todos_os_niveis_em_cota_absoluta() {
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Predio);
    assert!(vista.avisos.is_empty(), "{:?}", vista.avisos);

    let pisos = cotas_horizontais(&vista, "AX-PISO");
    assert!(tem_cota(&pisos, 0.0), "piso do Térreo em 0: {pisos:?}");
    assert!(
        tem_cota(&pisos, 3000.0),
        "piso do Superior em 3000: {pisos:?}"
    );

    let lajes = cotas_horizontais(&vista, "AX-LAJE");
    assert!(
        tem_cota(&lajes, 3000.0),
        "laje do Térreo em 3000: {lajes:?}"
    );
    assert!(
        tem_cota(&lajes, 5800.0),
        "laje do Superior em 5800: {lajes:?}"
    );

    let paredes = cotas_horizontais(&vista, "AX-PAREDE");
    assert!(tem_cota(&paredes, 0.0), "base das paredes do Térreo");
    assert!(tem_cota(&paredes, 3000.0), "base das paredes do Superior");
}

#[test]
fn corte_por_nivel_continua_sem_a_cota_do_outro_nivel() {
    let casa = casa_d7::montar_casa_d7();
    let terreo = corte(&casa.projeto, Escopo::Nivel(Some(casa.nivel_terreo)));
    let lajes = cotas_horizontais(&terreo, "AX-LAJE");
    assert!(tem_cota(&lajes, 3000.0), "laje do Térreo: {lajes:?}");
    assert!(
        !tem_cota(&lajes, 5800.0),
        "o corte do Térreo não leva a laje do Superior"
    );
    let pisos = cotas_horizontais(&terreo, "AX-PISO");
    assert!(
        !tem_cota(&pisos, 3000.0),
        "o corte do Térreo não leva o piso do Superior"
    );
}

#[test]
fn planta_nao_aceita_o_predio_e_avisa() {
    let casa = casa_d7::montar_casa_d7();
    let planta = gerar_planta(&casa.projeto, Escopo::Predio, &ParametrosVista::default());
    assert!(
        planta
            .avisos
            .iter()
            .any(|a| a.codigo == cad2d::vistas::CodigoDeAviso::VistaInvalida),
        "{:?}",
        planta.avisos
    );
    assert_eq!(planta.paredes, 0);
}
