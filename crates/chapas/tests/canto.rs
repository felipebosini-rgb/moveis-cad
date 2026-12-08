//! Cantos em L e em U (F2a): cada trecho sai reto e o canto o gira e o posiciona no fim. Os
//! números são os da especificação do F2a (`/mnt/project-files/editor-movel-f2a/`): as caixas
//! de cada trecho, em X e Y, com a frente de cada trecho em Y = 0.

mod comum;

use chapas::Geracao;
use chapas::geometria::{Eixo, caixa_envolvente};
use comum::*;
use modelo::*;

/// Trecho do balcão com nós próprios (`base`, `base + 1`, `base + 2`) e as medidas dadas.
fn trecho(base: u32, largura: f64, profundidade: f64) -> Trecho {
    let mut t = balcao().trechos.remove(0);
    t.caixa.largura = mm(largura);
    t.caixa.profundidade = mm(profundidade);
    t.interior.no = base;
    match &mut t.interior.conteudo {
        Conteudo::Livre(itens) => match &mut itens[0] {
            Item::PrateleirasRegulaveis { no, .. } => *no = base + 1,
            outro => panic!("item inesperado {outro:?}"),
        },
        outro => panic!("conteúdo inesperado {outro:?}"),
    }
    t.frentes[0].no = base + 2;
    t.frentes[0].cobre = vec![base];
    t
}

fn balcao() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida())
}

fn canto(virada: Lado, passa: Passa, regua: f64) -> Canto {
    Canto {
        virada,
        passa,
        tipo: TipoDeCanto::Cego,
        regua: mm(regua),
    }
}

/// Receita de trechos (largura, profundidade) com os cantos dados.
fn receita(medidas: &[(f64, f64)], cantos: Vec<Canto>) -> Receita {
    let mut r = balcao();
    r.trechos = medidas
        .iter()
        .enumerate()
        .map(|(i, (l, p))| trecho(3 * i as u32, *l, *p))
        .collect();
    r.cantos = cantos;
    r.proximo_no = 3 * medidas.len() as u32;
    r
}

/// Envelope (X, Y) das peças do corpo do trecho `i` (laterais, base, tampo, fundo, rodapé):
/// as frentes ficam de fora, porque avançam para Y negativo e não são o corpo da caixa.
fn corpo(g: &Geracao, i: u8) -> ((f64, f64), (f64, f64)) {
    let mut x = (f64::MAX, f64::MIN);
    let mut y = (f64::MAX, f64::MIN);
    for c in &g.chapas {
        let Some(k) = c.chapa.chave() else { continue };
        if k.trecho != i {
            continue;
        }
        let corpo = matches!(
            k.papel,
            Papel::LateralEsquerda
                | Papel::LateralDireita
                | Papel::Base
                | Papel::Tampo
                | Papel::Fundo
                | Papel::Rodape
        );
        if !corpo {
            continue;
        }
        let caixa = caixa_envolvente(&c.chapa).expect("geometria");
        let (x0, x1) = caixa.faixa(Eixo::X);
        let (y0, y1) = caixa.faixa(Eixo::Y);
        x = (x.0.min(x0.mm()), x.1.max(x1.mm()));
        y = (y.0.min(y0.mm()), y.1.max(y1.mm()));
    }
    (x, y)
}

fn assert_faixa(obtido: (f64, f64), esperado: (f64, f64), qual: &str) {
    let tol = 0.05;
    assert!(
        (obtido.0 - esperado.0).abs() < tol && (obtido.1 - esperado.1).abs() < tol,
        "{qual}: obtido {obtido:?}, esperado {esperado:?}"
    );
}

#[test]
fn l_com_a_passando_e_b_parando_a_esquerda() {
    // Especificação 4.1: A 1000 × 560 passa; B 800 × 560 para na frente de A, à esquerda.
    let g = gerar_simples(
        &receita(
            &[(1000.0, 560.0), (800.0, 560.0)],
            vec![canto(Lado::Esquerda, Passa::Primeiro, 0.0)],
        ),
        &[],
    );
    assert_faixa(corpo(&g, 0).0, (0.0, 1000.0), "A em X");
    assert_faixa(corpo(&g, 0).1, (0.0, 560.0), "A em Y");
    assert_faixa(corpo(&g, 1).0, (0.0, 560.0), "B em X");
    assert_faixa(corpo(&g, 1).1, (-800.0, 0.0), "B em Y");
}

#[test]
fn l_com_regua_de_50_e_virada_direita() {
    // Especificação 4.2: B vai para o lado direito de A e fica 50 mm à frente dele.
    let g = gerar_simples(
        &receita(
            &[(1000.0, 560.0), (800.0, 560.0)],
            vec![canto(Lado::Direita, Passa::Primeiro, 50.0)],
        ),
        &[],
    );
    assert_faixa(corpo(&g, 1).0, (440.0, 1000.0), "B em X");
    assert_faixa(corpo(&g, 1).1, (-850.0, -50.0), "B em Y");
}

#[test]
fn l_com_b_passando_e_a_parando() {
    // O trecho que passa é o B (índice 1): a origem fica nele e o A para na sua frente.
    let g = gerar_simples(
        &receita(
            &[(800.0, 560.0), (1000.0, 560.0)],
            vec![canto(Lado::Direita, Passa::Segundo, 0.0)],
        ),
        &[],
    );
    assert_faixa(corpo(&g, 1).0, (0.0, 1000.0), "B em X");
    assert_faixa(corpo(&g, 1).1, (0.0, 560.0), "B em Y");
    assert_faixa(corpo(&g, 0).0, (440.0, 1000.0), "A em X");
    assert_faixa(corpo(&g, 0).1, (-800.0, 0.0), "A em Y");
}

#[test]
fn u_com_fundo_passando_e_asas_nos_dois_lados() {
    // Especificação 4.3: B 1400 × 560 no fundo; A 600 × 560 à esquerda; C 600 × 560 à direita.
    let g = gerar_simples(
        &receita(
            &[(600.0, 560.0), (1400.0, 560.0), (600.0, 560.0)],
            vec![
                canto(Lado::Esquerda, Passa::Segundo, 0.0),
                canto(Lado::Direita, Passa::Primeiro, 0.0),
            ],
        ),
        &[],
    );
    assert_faixa(corpo(&g, 1).0, (0.0, 1400.0), "fundo em X");
    assert_faixa(corpo(&g, 1).1, (0.0, 560.0), "fundo em Y");
    assert_faixa(corpo(&g, 0).0, (0.0, 560.0), "asa A em X");
    assert_faixa(corpo(&g, 0).1, (-600.0, 0.0), "asa A em Y");
    assert_faixa(corpo(&g, 2).0, (840.0, 1400.0), "asa C em X");
    assert_faixa(corpo(&g, 2).1, (-600.0, 0.0), "asa C em Y");
}
