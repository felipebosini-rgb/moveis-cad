//! Rasgo do fundo (usinagem da receita, sem ferragem).
//!
//! O rasgo sai da geometria final do fundo: corre de ponta a ponta (contínuo) em cada peça
//! da caixa em que o fundo entra (laterais, base, tampo ou travessa traseira), na face voltada
//! para o fundo, com o eixo no meio da espessura do fundo, largura = espessura do fundo +
//! folga e a profundidade do padrão. Fundo suprimido: sem rasgo.

use std::collections::BTreeMap;

use modelo::{Chave, Fundo, OrigemUsinagem, Papel, Ponto2, Receita, Usinagem};

use crate::geometria::{ChapaNoEspaco, Direcao, Eixo, centro, sinal_centros};
use crate::regras::juncao::ponto;

/// Rasgos por chapa.
pub(crate) fn rasgos(
    receita: &Receita,
    geos: &BTreeMap<Chave, ChapaNoEspaco>,
) -> BTreeMap<Chave, Vec<Usinagem>> {
    let mut saida = BTreeMap::new();
    let Fundo::Rasgo {
        profundidade,
        folga_largura,
        ..
    } = receita.padrao.fundo
    else {
        return saida;
    };
    let raiz = receita.interior.no;
    let Some(gf) = geos.get(&Chave::nova(raiz, Papel::Fundo, 0)) else {
        return saida;
    };
    let cf = gf.caixa();
    let n = gf.orientacao.z.eixo;
    let eixo_rasgo = centro(&cf, n);
    let largura = gf.dimensoes.espessura + folga_largura;
    for papel in [
        Papel::LateralEsquerda,
        Papel::LateralDireita,
        Papel::Base,
        Papel::Tampo,
        Papel::TravessaTraseira,
    ] {
        let chave = Chave::nova(raiz, papel, 0);
        let Some(g) = geos.get(&chave) else {
            continue;
        };
        let c = g.caixa();
        let k = g.orientacao.z.eixo;
        if !c.se_atravessam(&cf) || k == n {
            continue;
        }
        let Some(ao_longo) = Eixo::terceiro(k, n) else {
            continue;
        };
        let dir = match sinal_centros(&cf, &c, k) {
            1 => Direcao::nova(k, true),
            -1 => Direcao::nova(k, false),
            _ => continue,
        };
        let face = g.face_com_normal(dir);
        let plano = if dir.positivo {
            c.max_em(k)
        } else {
            c.min_em(k)
        };
        let p = |v| ponto([(k, plano), (n, eixo_rasgo), (ao_longo, v)]);
        let (x0, y0) = g.coordenadas_na_face(face, p(c.min_em(ao_longo)));
        let (x1, y1) = g.coordenadas_na_face(face, p(c.max_em(ao_longo)));
        let (de, ate) = if (x0, y0) <= (x1, y1) {
            (Ponto2::novo(x0, y0), Ponto2::novo(x1, y1))
        } else {
            (Ponto2::novo(x1, y1), Ponto2::novo(x0, y0))
        };
        saida.insert(
            chave,
            vec![Usinagem::Rasgo {
                face,
                de,
                ate,
                largura,
                profundidade,
                origem: OrigemUsinagem::Receita,
            }],
        );
    }
    saida
}
