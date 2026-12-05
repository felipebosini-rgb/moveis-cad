//! A caixa de Cornell de teste da luz indireta (fase B): um cômodo fechado de 2 × 2 × 2 m com a
//! parede da esquerda **vermelha**, a da direita **verde** e as outras brancas, um cubo branco no
//! meio e uma luz pontual perto do teto. É a cena em que o rebatimento é fácil de ver (a tinta
//! das paredes coloridas nas brancas) e de conferir por conta.
//!
//! O ambiente ocupa `[0, 2000]³` mm; as paredes são caixas de 20 mm por fora dele. O eixo para
//! cima é o Z e a câmera olha para +Y, de dentro da caixa, perto da parede da frente.

use modelo::{Id, Transformacao};

use crate::camera::CameraVista;
use crate::cena::{
    Aparencia, CenaVista, IdAparencia, MalhaMundo, PapelIa, ReferenciaObjeto, TipoIa,
};
use crate::matematica::V3;
use crate::realista::sol::OpcoesSol;
use crate::realista::{Luz, OpcoesRealista, QualidadeRealista};

/// O lado do cômodo, em mm.
pub const LADO_DO_CORNELL_MM: f64 = 2000.0;
/// Espessura das paredes (por fora do cômodo), em mm.
const ESPESSURA_MM: f64 = 20.0;

/// As cores da caixa (sRGB) e as aparências delas, na ordem em que entram na cena.
pub const COR_BRANCA: [u8; 3] = [235, 235, 235];
pub const COR_VERMELHA: [u8; 3] = [200, 30, 30];
pub const COR_VERDE: [u8; 3] = [30, 170, 30];

/// As aparências da cena: `[branco, vermelho, verde]` (ids 1, 2 e 3).
pub const APARENCIA_BRANCA: IdAparencia = 1;
pub const APARENCIA_VERMELHA: IdAparencia = 2;
pub const APARENCIA_VERDE: IdAparencia = 3;

/// A caixa de Cornell com a parede da esquerda e a da direita nas cores dadas (a de controle, com
/// as duas brancas, serve para medir a tinta).
pub fn cornell_com(esquerda: IdAparencia, direita: IdAparencia) -> CenaVista {
    let mut cena = CenaVista::vazia();
    for (nome, cor) in [
        ("Branco", COR_BRANCA),
        ("Vermelho", COR_VERMELHA),
        ("Verde", COR_VERDE),
    ] {
        cena.adicionar_aparencia(Aparencia::opaca(nome, cor, 0.9, 0.0));
    }
    let l = LADO_DO_CORNELL_MM;
    let e = ESPESSURA_MM;
    let mut caixa = |nome: &str, mn: V3, mx: V3, material: IdAparencia| {
        let cor = cena.aparencia(material).map_or([200; 4], |a| a.cor_base);
        let malha = MalhaMundo::caixa_orientada(
            &Transformacao::translacao(mn[0], mn[1], mn[2]),
            mx[0] - mn[0],
            mx[1] - mn[1],
            mx[2] - mn[2],
            cor,
        )
        .com_aparencia(material);
        let id = cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.to_string(),
            malha,
        );
        cena.definir_papel(
            id,
            PapelIa {
                grupo: nome.to_string(),
                tipo: TipoIa::Ambiente,
            },
        );
    };
    let b = APARENCIA_BRANCA;
    caixa("Piso", [-e, -e, -e], [l + e, l + e, 0.0], b);
    caixa("Teto", [-e, -e, l], [l + e, l + e, l + e], b);
    caixa("Fundo", [-e, l, -e], [l + e, l + e, l + e], b);
    caixa("Frente", [-e, -e, -e], [l + e, 0.0, l + e], b);
    caixa("Parede da esquerda", [-e, 0.0, 0.0], [0.0, l, l], esquerda);
    caixa("Parede da direita", [l, 0.0, 0.0], [l + e, l, l], direita);
    // Um cubo branco de 500 mm, um pouco para o fundo.
    caixa("Cubo", [700.0, 1100.0, 0.0], [1200.0, 1600.0, 500.0], b);
    cena
}

/// A caixa de Cornell de teste: esquerda vermelha, direita verde.
pub fn cornell_de_teste() -> CenaVista {
    cornell_com(APARENCIA_VERMELHA, APARENCIA_VERDE)
}

/// A luz da caixa: uma lâmpada pontual de 3000 lm (4000 K) perto do teto, ao centro.
pub fn luzes_do_cornell() -> Vec<Luz> {
    vec![Luz::pontual([1000.0, 1000.0, 1850.0], 3000.0, 4000.0)]
}

/// A câmera de dentro da caixa, perto da parede da frente, olhando o fundo (campo de visão de 70°).
pub fn camera_do_cornell() -> CameraVista {
    CameraVista {
        olho: [1000.0, 80.0, 1000.0],
        alvo: [1000.0, 2000.0, 950.0],
        cima: [0.0, 0.0, 1.0],
        projecao: crate::Projecao::Perspectiva {
            campo_de_visao: 70.0,
        },
        perto: 50.0,
        longe: 10_000.0,
    }
}

/// As opções da caixa: sem sol, a luz pontual acesa e o céu apagado (o cômodo é fechado).
/// Exposição de EV 8: um branco a ~1 m da lâmpada (~240 lux) fica em tom médio.
pub fn opcoes_do_cornell(qualidade: QualidadeRealista) -> OpcoesRealista {
    OpcoesRealista {
        qualidade,
        sol: OpcoesSol {
            ligado: false,
            ..OpcoesSol::default()
        },
        intensidade_ceu: 0.0,
        exposicao_ev: 8.0,
        luzes: luzes_do_cornell(),
        ..OpcoesRealista::default()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_caixa_tem_sete_objetos_e_tres_aparencias_e_a_de_controle_so_branco() {
        let c = cornell_de_teste();
        assert_eq!(c.objetos.len(), 7);
        assert_eq!(c.aparencias.len(), 3);
        let controle = cornell_com(APARENCIA_BRANCA, APARENCIA_BRANCA);
        assert_eq!(controle.objetos.len(), 7);
        assert_eq!(luzes_do_cornell().len(), 1);
    }
}
