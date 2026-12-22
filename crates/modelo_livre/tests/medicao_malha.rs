//! Medição da tesselação do modelo livre (`malha_do_modelo`) com 20 mil e 200 mil entidades. O modelo é montado
//! direto no `Model` (`casos::caixas_diretas`), não por `operar`. Pesado: fica
//! `#[ignore]` e roda em release:
//! `cargo test --release -p modelo_livre --test medicao_malha -- --ignored --nocapture --test-threads=1`

use std::time::Instant;

use modelo_livre::casos::caixas_diretas;
use modelo_livre::malha::malha_do_modelo;
use modelo_livre::seguro::contar_entidades;

fn mediana(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).expect("tempo finito"));
    v[v.len() / 2]
}

#[test]
#[ignore]
fn medir_tesselacao_com_20_mil_e_200_mil_entidades() {
    for (alvo, caixas) in [("20 mil", 769usize), ("200 mil", 7_692usize)] {
        let inicio_modelo = Instant::now();
        let m = caixas_diretas(caixas);
        println!(
            "{alvo}: modelo montado em {:.2} s",
            inicio_modelo.elapsed().as_secs_f64()
        );
        let entidades = contar_entidades(m.modelo());
        let mut tempos = Vec::new();
        let mut triangulos = 0;
        let mut vertices = 0;
        for _ in 0..5 {
            let inicio = Instant::now();
            let malha = malha_do_modelo(&m);
            tempos.push(inicio.elapsed().as_secs_f64());
            triangulos = malha.triangulos.len();
            vertices = malha.vertices.len();
        }
        println!(
            "{alvo}: {entidades} entidades, {caixas} caixas, {triangulos} triângulos, {vertices} vértices, tesselação mediana de 5 = {:.4} s",
            mediana(tempos)
        );
    }
}
