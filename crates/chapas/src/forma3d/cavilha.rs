//! Cavilha: um cilindro de diâmetro da regra, ao longo do eixo do furo da borda, do fundo do furo
//! de face ao fundo do furo de borda, com 0,5 mm de folga em cada fundo, e no máximo o
//! comprimento da regra.
//!
//! `pecas` = [lateral (a que recebe o furo de face), peça que chega (o furo de borda)]. Os dois
//! furos são coaxiais na junção, e cada fundo fica dentro da própria peça: a cavilha vai de um ao
//! outro, com o centro no meio. Assim ela não passa de nenhum dos dois fundos, e não chega à face
//! externa da lateral (a profundidade do furo de face é menor que a espessura da lateral).

use modelo::{FerragemAplicada, Id, RegraCavilha};

use super::juncao::furo_unico;
use super::peca::Peca;
use super::primitivas::{cilindro, escala, produto, soma, subtrai, unitario};
use super::{Desenho, Detalhe, medida_util};

/// Folga (mm) entre a ponta da cavilha e o fundo de cada furo.
const FOLGA_NO_FUNDO_MM: f64 = 0.5;

/// Desenha a cavilha. `pecas` = [lateral, peça que chega].
pub(crate) fn desenhar(
    regra: &RegraCavilha,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let (Some(a), Some(b)) = (pecas.first(), pecas.get(1)) else {
        return Err("a cavilha precisa das duas peças da junção".to_owned());
    };
    let furos_a = a.furos(id);
    let furos_b = b.furos(id);
    if furos_a.len() != 1 || furos_b.len() != 1 {
        return Err(format!(
            "a furação não é a da cavilha (a lateral tem {} furo(s), a outra peça {}; são 1 e 1)",
            furos_a.len(),
            furos_b.len()
        ));
    }
    let diametro = regra.diametro.mm();
    let furo_a = furo_unico(&furos_a, diametro, true, "lado da face")?;
    let furo_b = furo_unico(&furos_b, diametro, false, "lado da borda")?;

    let raio = medida_util("o diâmetro da cavilha", furo_b.diametro)? / 2.0;
    // O eixo é o do furo da borda, para dentro da peça que chega.
    let eixo = unitario(escala(b.saida_movel(furo_b.face), -1.0))
        .ok_or_else(|| "o furo da borda da cavilha não tem direção".to_owned())?;
    // Os fundos dos dois furos, cada um dentro da sua peça. A folga deixa a ponta a 0,5 mm de cada.
    let fundo_a = a.fundo_movel(&furo_a);
    let fundo_b = b.fundo_movel(&furo_b);
    let entre_os_fundos = produto(subtrai(fundo_b, fundo_a), eixo) - 2.0 * FOLGA_NO_FUNDO_MM;
    let comprimento = medida_util(
        "o comprimento da cavilha",
        regra.comprimento.mm().min(entre_os_fundos),
    )?;
    let centro = escala(soma(fundo_a, fundo_b), 0.5);
    let inicio = subtrai(centro, escala(eixo, comprimento / 2.0));
    Ok(Desenho::de(cilindro(
        inicio,
        eixo,
        raio,
        comprimento,
        detalhe.segmentos(),
    )))
}
