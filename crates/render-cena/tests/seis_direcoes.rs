//! Provas da cena das seis direções (360°): seis cubos, um em cada direção, e a projeção
//! equirretangular. Não precisa do Cycles nem de GPU.

use render_cena::{ProjecaoDaCamera, VERSAO_DA_CENA, cena_das_seis_direcoes};

/// A caixa que envolve os triângulos de uma peça: (mínimo, máximo), em metros (glTF).
fn caixa_da_peca(triangulos: &[[[f32; 3]; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    for v in triangulos.iter().flatten() {
        for k in 0..3 {
            min[k] = min[k].min(v[k]);
            max[k] = max[k].max(v[k]);
        }
    }
    (min, max)
}

#[test]
fn seis_direcoes_tem_seis_pecas_e_projecao_equirretangular() {
    for (para_x, modelo) in [
        (false, "seis_direcoes_y.glb"),
        (true, "seis_direcoes_x.glb"),
    ] {
        let c = cena_das_seis_direcoes(para_x, 2048, 1024, 16);
        assert_eq!(c.pecas.len(), 6, "{modelo}: seis cubos");
        assert_eq!(
            c.cena.camera.projecao,
            ProjecaoDaCamera::Equirretangular,
            "{modelo}"
        );
        assert_eq!(c.cena.modelo, modelo);
        assert_eq!(c.cena.versao, VERSAO_DA_CENA);
        assert_eq!(c.cena.saida.largura, 2048);
        assert_eq!(c.cena.saida.altura, 1024);
        assert_eq!(c.cena.saida.amostras, 16);
        assert!(c.cena.saida.limpar_ruido, "{modelo}: limpa o ruído");
    }
}

#[test]
fn cada_cubo_tem_400_mm_e_fica_a_mil_do_olho_na_sua_direcao() {
    // Em metros, glTF (Y para cima): +X, -X, +Y do programa (-Z), -Y (+Z), +Z (+Y) e -Z (-Y).
    let centros = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
    ];
    let nomes = [
        "Vermelho (+X)",
        "Azul (-X)",
        "Verde (+Y)",
        "Amarelo (-Y)",
        "Magenta (+Z)",
        "Ciano (-Z)",
    ];
    for para_x in [false, true] {
        let c = cena_das_seis_direcoes(para_x, 2048, 1024, 16);
        for (k, peca) in c.pecas.iter().enumerate() {
            assert_eq!(peca.nome, nomes[k]);
            let (min, max) = caixa_da_peca(&peca.triangulos);
            for eixo in 0..3 {
                let centro = (min[eixo] + max[eixo]) / 2.0;
                let tamanho = max[eixo] - min[eixo];
                assert!(
                    (centro - centros[k][eixo]).abs() < 1e-4,
                    "{} eixo {eixo}: centro {centro}",
                    nomes[k]
                );
                assert!(
                    (tamanho - 0.4).abs() < 1e-4,
                    "{} eixo {eixo}: tamanho {tamanho}",
                    nomes[k]
                );
            }
            assert_eq!(peca.material.rugosidade, 1.0, "{}", nomes[k]);
            assert_eq!(peca.material.metalico, 0.0, "{}", nomes[k]);
        }
    }
}
