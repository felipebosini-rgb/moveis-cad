//! Orientação de cada papel no móvel: onde ficam a face principal e as bordas C1, C2, L1 e
//! L2.
//!
//! Lembrete da convenção da chapa ([`modelo::usinagem`]): x local = comprimento, y local =
//! largura, z local = espessura; a face principal fica em `z = espessura`; C1 em `y = 0`, C2
//! em `y = largura`, L1 em `x = 0`, L2 em `x = comprimento`. Eixos do móvel: X largura
//! (esquerda → direita), Y profundidade (frente → fundo), Z para cima.
//!
//! | Papel | x local (comprimento) | y local (largura) | Face principal | C1 | C2 | L1 | L2 |
//! | --- | --- | --- | --- | --- | --- | --- | --- |
//! | Lateral esquerda | −Z (de cima para baixo) | +Y | para dentro (+X) | frente | fundo | cima | baixo |
//! | Lateral direita, divisória vertical | +Z | +Y | para dentro (−X) | frente | fundo | baixo | cima |
//! | Base, tampo, travessas, prateleiras, divisória horizontal, fundo de gaveta | +X | +Y | para cima (+Z) | frente | fundo | esquerda | direita |
//! | Fundo, contrafrente e traseira de gaveta, rodapé | +X | +Z | para a frente (−Y) | baixo | cima | esquerda | direita |
//! | Porta, frente de gaveta, frente fixa | +Z | +X | para dentro (+Y), recebe o caneco | esquerda | direita | baixo | cima |
//! | Lateral de gaveta esquerda | +Y | +Z | para dentro da gaveta (+X) | baixo | cima | frente | fundo |
//! | Lateral de gaveta direita | −Y | +Z | para dentro da gaveta (−X) | baixo | cima | fundo | frente |
//!
//! Em todas as peças da caixa a **borda da frente** é C1 (é ela que recebe a fita pela regra
//! "só a frente"). No tampo e nas travessas a face interna (onde fica o tambor do minifix) é
//! o verso. O veio padrão é vertical nas peças em pé e nas frentes, ao longo da largura do
//! móvel nas peças deitadas, no rodapé e na contrafrente/traseira, e ao longo da profundidade
//! nas laterais de gaveta; material sem veio sai `Indiferente`.

use crate::geometria::{Direcao, Orientacao};

const fn o(x: Direcao, y: Direcao, z: Direcao) -> Orientacao {
    Orientacao::nova(x, y, z)
}

pub const LATERAL_ESQUERDA: Orientacao = o(Direcao::MENOS_Z, Direcao::MAIS_Y, Direcao::MAIS_X);
pub const LATERAL_DIREITA: Orientacao = o(Direcao::MAIS_Z, Direcao::MAIS_Y, Direcao::MENOS_X);
pub const DIVISORIA_VERTICAL: Orientacao = LATERAL_DIREITA;
pub const DEITADA: Orientacao = o(Direcao::MAIS_X, Direcao::MAIS_Y, Direcao::MAIS_Z);
pub const PAINEL_FRONTAL: Orientacao = o(Direcao::MAIS_X, Direcao::MAIS_Z, Direcao::MENOS_Y);
pub const FRENTE: Orientacao = o(Direcao::MAIS_Z, Direcao::MAIS_X, Direcao::MAIS_Y);
pub const LATERAL_GAVETA_ESQUERDA: Orientacao =
    o(Direcao::MAIS_Y, Direcao::MAIS_Z, Direcao::MAIS_X);
pub const LATERAL_GAVETA_DIREITA: Orientacao =
    o(Direcao::MENOS_Y, Direcao::MAIS_Z, Direcao::MENOS_X);

/// Todas, para os testes de validade.
pub const TODAS: [Orientacao; 8] = [
    LATERAL_ESQUERDA,
    LATERAL_DIREITA,
    DIVISORIA_VERTICAL,
    DEITADA,
    PAINEL_FRONTAL,
    FRENTE,
    LATERAL_GAVETA_ESQUERDA,
    LATERAL_GAVETA_DIREITA,
];

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn todas_sao_rotacoes_proprias() {
        for o in TODAS {
            assert!(o.e_valida(), "{o:?}");
        }
    }
}
