//! Trilho da porta de correr: o perfil na face da peça de cima ou da de baixo que tem os furos
//! (parafusos) ou os rasgos (canal), saindo para dentro do vão.
//!
//! `pecas` = [a peça que recebe o trilho (tampo ou base), a folha 0]. Só a primeira tem furos ou
//! rasgos, e o desenho é dela.
//!
//! - **Parafusos**: o comprimento do perfil é o trecho dos furos mais `distancia_pontas` de cada
//!   lado. O perfil fica na face, sem entrar na peça.
//! - **Canal**: o comprimento é o dos rasgos. O perfil fica metade dentro do rasgo (até a
//!   profundidade dele) e o resto para fora.
//!
//! A largura do perfil é `forma.largura` (padrão: a `largura` da regra, que é a profundidade que
//! os planos ocupam) e a altura é `forma.altura` (padrão 12 mm). O perfil fica centrado nos furos
//! ou rasgos, na direção Y da peça. O eixo do comprimento é o X local da peça, que é a direção
//! em que a regra põe os furos.

use modelo::{FerragemAplicada, FixacaoTrilho, FormaFerragem, Id, RegraTrilho};

use super::peca::Peca;
use super::primitivas::{
    Triangulo, Vetor, caixa_orientada, cruz, escala, produto, soma, subtrai, unitario,
};
use super::{Desenho, medida_util, ou_padrao};

/// Altura padrão do perfil (mm).
const ALTURA_PADRAO_MM: f64 = 12.0;

/// Desenha o trilho. `pecas` = [peça que recebe, folha 0].
pub(crate) fn desenhar(
    regra: &RegraTrilho,
    forma: &FormaFerragem,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
) -> Result<Desenho, String> {
    let Some(a) = pecas.first() else {
        return Err("o trilho precisa da peça que recebe o perfil".to_owned());
    };
    let (furos, rasgos) = a.furos_e_rasgos(id);
    // Os pontos (no móvel) do trecho: as bocas dos furos, ou as pontas dos rasgos.
    let (pontos, face, profundidade_do_rasgo, folga_das_pontas, canal) = match regra.fixacao {
        FixacaoTrilho::Parafusos {
            distancia_pontas, ..
        } => {
            let Some(primeiro) = furos.first() else {
                return Err("a peça não tem os furos do trilho".to_owned());
            };
            let pontos: Vec<Vetor> = furos.iter().map(|f| a.boca_movel(f)).collect();
            (pontos, primeiro.face, 0.0, distancia_pontas.mm(), false)
        }
        FixacaoTrilho::Canal { .. } => {
            let Some(primeiro) = rasgos.first() else {
                return Err("a peça não tem os rasgos do trilho".to_owned());
            };
            let mut pontos = Vec::with_capacity(rasgos.len() * 2);
            for r in &rasgos {
                for (x, y) in [r.de, r.ate] {
                    pontos.push(a.ponto_movel(r.face, x, y, 0.0));
                }
            }
            (pontos, primeiro.face, primeiro.profundidade, 0.0, true)
        }
    };

    let eixo_x = unitario(a.vetor_movel([1.0, 0.0, 0.0]))
        .ok_or_else(|| "a peça do trilho não tem direção".to_owned())?;
    let saida = a.saida_movel(face);
    let eixo_y =
        unitario(cruz(saida, eixo_x)).ok_or_else(|| "a face do trilho não é plana".to_owned())?;
    let centro = media(&pontos);
    let (minimo, maximo) = pontos
        .iter()
        .map(|p| produto(subtrai(*p, centro), eixo_x))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), s| {
            (lo.min(s), hi.max(s))
        });
    let inicio = minimo - folga_das_pontas;
    let comprimento = medida_util(
        "o comprimento do trilho",
        maximo + folga_das_pontas - inicio,
    )?;

    let largura = medida_util(
        "a largura do trilho",
        ou_padrao(forma.largura, regra.largura.mm()),
    )?;
    let altura = medida_util(
        "a altura do trilho",
        ou_padrao(forma.altura, ALTURA_PADRAO_MM),
    )?;
    // Metade do perfil dentro do rasgo (até a profundidade dele); no parafuso, nada.
    let dentro = if canal {
        (altura / 2.0).min(profundidade_do_rasgo)
    } else {
        0.0
    };
    let origem: Vetor = soma(
        soma(centro, escala(eixo_x, inicio)),
        soma(escala(eixo_y, -largura / 2.0), escala(saida, -dentro)),
    );
    let triangulos: Vec<Triangulo> = caixa_orientada(
        origem,
        eixo_x,
        eixo_y,
        saida,
        [comprimento, largura, altura],
    );
    if triangulos.is_empty() {
        return Err("o perfil do trilho não tem dimensão".to_owned());
    }
    Ok(Desenho::de(triangulos))
}

/// O ponto médio de uma lista de pontos (a lista não está vazia: quem chama confere).
fn media(pontos: &[Vetor]) -> Vetor {
    let n = pontos.len() as f64;
    let soma_dos_pontos = pontos.iter().fold([0.0; 3], |acc, p| soma(acc, *p));
    escala(soma_dos_pontos, 1.0 / n)
}
