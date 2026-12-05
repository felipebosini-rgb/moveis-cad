//! Memória da exibição contra entrada hostil (revisão do PR 32, achado B1). Poucos vértices com
//! bojo grande, hachura sólida, polilinha larga e 40 mil vértices levavam a centenas de MB e,
//! com 40 mil vértices de hachura, ao aborto do processo (`memory allocation of 2621440000 bytes
//! failed`). Agora o pico fica nos tetos documentados em `exibicao/mod.rs`.
//!
//! O pico é o `VmHWM` do processo (Linux), por isso este arquivo tem **um só teste**: os casos
//! rodam em sequência e o pico é conferido depois de cada um; um segundo teste na mesma execução
//! somaria o pico dele. Nos outros sistemas o teste só confere as contagens (primitivas, pontos,
//! segmentos), que não dependem do sistema.

use cad2d::documento::{Circulo, Documento2D, Entidade2D, Forma2D, Hachura, Polilinha, Vetor3D};
use cad2d::exibicao::{
    Desenho, Exibicao, FormaPrimitiva, OpcoesExibicao, TETO_DE_PONTOS, TETO_DE_PRIMITIVAS,
    TETO_DE_SAIDA,
};

/// Pico de memória residente do processo até agora, em MB (`VmHWM`); `None` fora do Linux.
fn pico_em_mb() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let linha = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = linha.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

/// Limite do pico do processo de teste todo. Medido: 90 MB nos três primeiros casos e 158 MB com
/// o `Desenho` no teto de 1 milhão de segmentos (144 MB só dele), em debug e em release. O limite
/// tem quase o dobro, para não falhar por diferença de alocador ou de máquina; antes das
/// correções o primeiro caso sozinho pedia 2,6 GB e abortava o processo.
const LIMITE_DO_PICO_MB: f64 = 300.0;

fn roda_de_bojos(n: usize, bojo: f64, largura: f64) -> Polilinha {
    let mut p = Polilinha {
        fechada: true,
        largura_constante: largura,
        ..Polilinha::default()
    };
    for k in 0..n {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        p.acrescentar(1000.0 * a.cos(), 1000.0 * a.sin(), bojo);
    }
    p
}

fn confere_pico(caso: &str) {
    if let Some(mb) = pico_em_mb() {
        eprintln!("  [memória] {caso}: pico {mb:.0} MB");
        assert!(
            mb < LIMITE_DO_PICO_MB,
            "{caso}: pico de {mb:.0} MB (limite {LIMITE_DO_PICO_MB} MB)"
        );
    }
}

fn pontos_dos_poligonos(x: &Exibicao) -> usize {
    x.primitivas
        .iter()
        .map(|p| match &p.forma {
            FormaPrimitiva::Poligono { pontos, .. } => pontos.len(),
            _ => 0,
        })
        .sum()
}

#[test]
fn entradas_hostis_ficam_nos_tetos_de_memoria() {
    let opcoes = OpcoesExibicao::default();

    // 1. Hachura sólida de 40 mil vértices com bojo 1e6 (DXF de ~1,2 MB): o aborto da sonda s23.
    let mut h = Hachura::default();
    h.definir_solida();
    h.acrescentar_polilinha(&roda_de_bojos(40_000, 1e6, 0.0), true);
    let d = Documento2D {
        modelo: vec![Entidade2D::nova(Forma2D::Hachura(h))],
        ..Documento2D::novo()
    };
    let x = Exibicao::montar(&d, &opcoes);
    assert!(pontos_dos_poligonos(&x) <= TETO_DE_PONTOS);
    let desenho = Desenho::montar(&x, 0.01);
    assert!(desenho.segmentos.len() + desenho.triangulos.len() <= TETO_DE_SAIDA);
    drop((d, x, desenho));
    confere_pico("hachura sólida, 40 000 vértices com bojo");

    // 2. Polilinha larga de 40 mil vértices com bojo (sonda s11).
    let d = Documento2D {
        modelo: vec![Entidade2D::nova(Forma2D::Polilinha(roda_de_bojos(
            40_000, 1e6, 1.0,
        )))],
        ..Documento2D::novo()
    };
    let x = Exibicao::montar(&d, &opcoes);
    assert!(pontos_dos_poligonos(&x) <= TETO_DE_PONTOS);
    drop((d, x));
    confere_pico("polilinha larga, 40 000 vértices com bojo");

    // 3. Cem hachuras de 4 mil vértices com bojo: o teto de pontos é da montagem toda.
    let mut d = Documento2D::novo();
    for _ in 0..100 {
        let mut h = Hachura::default();
        h.definir_solida();
        h.acrescentar_polilinha(&roda_de_bojos(4_000, 1e6, 0.0), true);
        d.modelo.push(Entidade2D::nova(Forma2D::Hachura(h)));
    }
    let x = Exibicao::montar(&d, &opcoes);
    assert!(pontos_dos_poligonos(&x) <= TETO_DE_PONTOS);
    assert!(x.quantidade() <= TETO_DE_PRIMITIVAS);
    drop((d, x));
    confere_pico("100 hachuras sólidas de 4 000 vértices com bojo");

    // 4. O `Desenho` no teto de segmentos: 500 círculos enormes (3 600 lados cada) são 1,8 milhão
    // de segmentos; sai 1 milhão, com aviso.
    let mut d = Documento2D::novo();
    for k in 0..500 {
        d.modelo.push(Entidade2D::nova(Forma2D::Circulo(Circulo {
            centro: Vetor3D::novo(k as f64, 0.0, 0.0),
            raio: 1.0e6,
        })));
    }
    let x = Exibicao::montar(&d, &opcoes);
    assert_eq!(x.quantidade(), 500);
    let desenho = Desenho::montar(&x, 0.01);
    assert_eq!(desenho.segmentos.len(), TETO_DE_SAIDA);
    assert!(
        desenho.avisos.iter().any(|a| a.contains("Desenho cortado")),
        "{:?}",
        desenho.avisos
    );
    drop((d, x, desenho));
    confere_pico("Desenho no teto de 1 milhão de segmentos");
}
