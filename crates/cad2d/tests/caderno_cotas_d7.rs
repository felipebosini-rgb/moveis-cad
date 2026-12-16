//! Cotagem de arquitetura na planta (D7, PR 9a item 4): as três linhas externas de parede ficam a
//! 8, 16 e 24 mm de papel das faces, e cada cômodo retangular tem a largura e o comprimento (vão
//! livre entre as faces) uma vez cada, ligados às pontas das paredes que estão no canto do cômodo.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{ConteudoDaPlanta, EscopoDaVista, Forma2D, TipoDaVista};

/// As cotas da planta de um nível da casa, geradas pelo caderno (escala 1:50). A planta baixa do
/// caderno é a planta do caderno sem móveis (P4 da revisão do PR 143).
fn cotas_da_planta(superior: bool) -> Vec<modelo::Cota> {
    let casa = casa_d7::montar_casa_d7();
    let mut projeto = casa.projeto.clone();
    let nivel = if superior {
        casa.nivel_superior
    } else {
        casa.nivel_terreo
    };
    let plano = cad2d::caderno::gerar(&projeto, &cad2d::caderno::OpcoesDoCaderno::default());
    let res = cad2d::caderno::aplicar(&mut projeto, &plano).expect("aplicar");
    let id = res
        .vistas_criadas
        .iter()
        .copied()
        .find(|id| {
            projeto.obter(*id).is_some_and(|d| {
                matches!(
                    d.tipo,
                    TipoDaVista::PlantaDoCaderno {
                        escopo: EscopoDaVista::Nivel { nivel: Some(n) },
                        conteudo: ConteudoDaPlanta::SemMoveis,
                    } if n == nivel
                )
            })
        })
        .expect("planta do nível");
    gerar_documentos_da_vista(&projeto, id, LimitesDaVista::default())
        .gerada
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c.clone()),
            _ => None,
        })
        .collect()
}

/// Há uma cota com esses dois pontos (em qualquer ordem) e essa rotação (0 horizontal, 90 vertical)?
fn tem_cota(cotas: &[modelo::Cota], rotacao: f64, a: (f64, f64), b: (f64, f64)) -> bool {
    let perto =
        |p: &modelo::Vetor3D, q: (f64, f64)| (p.x - q.0).abs() < 1e-6 && (p.y - q.1).abs() < 1e-6;
    cotas.iter().any(|c| {
        (c.rotacao - rotacao).abs() < 1e-9
            && ((perto(&c.ponto13, a) && perto(&c.ponto14, b))
                || (perto(&c.ponto13, b) && perto(&c.ponto14, a)))
    })
}

#[test]
fn vao_livre_de_cada_comodo_de_face_a_face() {
    let terreo = cotas_da_planta(false);
    // Sala 4500 x 6000 de eixo a eixo, com 150 mm de parede: vão livre 4350 x 5850 (faces de dentro).
    assert!(
        tem_cota(&terreo, 0.0, (75.0, 75.0), (4425.0, 75.0)),
        "largura da Sala: 4350"
    );
    assert!(
        tem_cota(&terreo, 90.0, (75.0, 75.0), (75.0, 5925.0)),
        "comprimento da Sala: 5850"
    );
    // Cozinha: largura 3350 (de 4575 a 7925). O comprimento não sai: o canto de cima dela cai no
    // meio da parede da divisa (que é mais longa), não numa ponta de parede. Sem canto, sem cota.
    assert!(
        tem_cota(&terreo, 0.0, (4575.0, 75.0), (7925.0, 75.0)),
        "largura da Cozinha: 3350"
    );
    assert!(
        !tem_cota(&terreo, 90.0, (4575.0, 75.0), (4575.0, 3425.0)),
        "sem cota de comprimento na Cozinha"
    );

    let superior = cotas_da_planta(true);
    // Dormitório 1: 4000 x 6000 de eixo a eixo, vão livre 3850 x 5850.
    assert!(
        tem_cota(&superior, 0.0, (75.0, 75.0), (3925.0, 75.0)),
        "largura do Dormitório 1: 3850"
    );
    assert!(
        tem_cota(&superior, 90.0, (75.0, 75.0), (75.0, 5925.0)),
        "comprimento do Dormitório 1: 5850"
    );
    // Dormitório 2: largura 3850 (de 4075 a 7925).
    assert!(
        tem_cota(&superior, 0.0, (4075.0, 75.0), (7925.0, 75.0)),
        "largura do Dormitório 2: 3850"
    );
}

#[test]
fn linha_total_da_fachada_sul_fica_a_24_mm_de_papel_da_face() {
    // Térreo: a parede sul vai de x = 0 a 8000 no eixo (y = 0), e a face de fora fica em y = -75.
    // A terceira linha (total) de cota fica a 24 mm de papel, na escala que a planta levou (1:20 na
    // regra "escala primeiro"): 24 x denominador, abaixo da face.
    let den = f64::from(escala_da_planta_terreo());
    let cotas = cotas_da_planta(false);
    let total = cotas
        .iter()
        .find(|c| {
            c.rotacao.abs() < 1e-9
                && tem_cota(
                    std::slice::from_ref(c),
                    0.0,
                    (-75.0, -75.0),
                    (8075.0, -75.0),
                )
        })
        .expect("cota total da fachada sul (de x = -75 a 8075)");
    assert!(
        (total.ponto_definicao.y - (-75.0 - 24.0 * den)).abs() < 1e-6,
        "linha total 24 mm de papel abaixo da face (1:{den}): {}",
        total.ponto_definicao.y
    );
}

/// O denominador da planta do térreo que o caderno planeja para a casa-teste.
fn escala_da_planta_terreo() -> u32 {
    let casa = casa_d7::montar_casa_d7();
    let plano = cad2d::caderno::gerar(&casa.projeto, &cad2d::caderno::OpcoesDoCaderno::default());
    plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome == "Planta - Térreo")
        .expect("planta do térreo")
        .definicao
        .escala
        .denominador()
}
