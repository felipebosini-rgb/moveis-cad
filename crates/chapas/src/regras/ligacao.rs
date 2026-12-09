//! Dobradiça de ligação da porta de canto em L: caneco na folha de S e calço em dois furos na
//! folha de P, as duas folhas em ângulo reto no canto.
//!
//! `a` = folha de P (a da origem, recebe os furos de base), `b` = folha de S (recebe o caneco).
//! As duas faces "internas" são as que olham para dentro do móvel: a de `b` que se afasta de `a`
//! ao longo da espessura de `b`, e a de `a` que se afasta de `b` ao longo da espessura de `a`.
//! `posicao` = centro da dobradiça ao longo da altura da folha de S, a partir da ponta de menor
//! coordenada (como a dobradiça de caneco).
//!
//! Proposta do programador (a conferir com a ficha técnica do fabricante): o caneco sai a
//! `distancia_caneco_borda` da borda de S mais próxima do plano de P; o calço, a
//! `distancia_base_borda` da borda de P do lado do canto. Os eixos do caneco e do calço são
//! perpendiculares; a verificação acusa furo que não encontra a outra folha.

use modelo::{Medida, OrigemUsinagem, RegraDobradicaDeLigacao};

use crate::geometria::{ChapaNoEspaco, Direcao, Eixo, sinal_centros};
use crate::medidas::metade;
use crate::regras::juncao::{furo, plano, ponto};
use crate::regras::{Calculo, ErroRegra};

pub(crate) fn dobradica_de_ligacao(
    r: &RegraDobradicaDeLigacao,
    a: &ChapaNoEspaco,
    b: &ChapaNoEspaco,
    posicao: Medida,
    origem: OrigemUsinagem,
) -> Result<Calculo, ErroRegra> {
    let (ca, cb) = (a.caixa(), b.caixa());
    let ea = a.orientacao.z.eixo;
    let eb = b.orientacao.z.eixo;
    let u = Eixo::terceiro(ea, eb).ok_or(ErroRegra::GeometriaInvalida(
        "as folhas estão paralelas; a dobradiça de ligação une folhas em ângulo",
    ))?;
    if ca.max_em(u).min(cb.max_em(u)) <= ca.min_em(u).max(cb.min_em(u)) {
        return Err(ErroRegra::SemContato);
    }
    // Lado de b em relação a a, ao longo da espessura de b (o caneco vai na face de b que se
    // afasta de a) e lado de a em relação a b, ao longo da espessura de a (o calço vai na face
    // de a que se afasta de b).
    let s_b = sinal_centros(&cb, &ca, eb);
    let s_a = sinal_centros(&ca, &cb, ea);
    if s_b == 0 || s_a == 0 {
        return Err(ErroRegra::GeometriaInvalida(
            "uma folha fica sobre a outra; a dobradiça de ligação não tem em que se apoiar",
        ));
    }
    let face_b = Direcao::nova(eb, s_b > 0);
    let face_a = Direcao::nova(ea, s_a > 0);
    let zu = cb.min_em(u) + posicao;

    // Caneco na face de b: centro a `distancia_caneco_borda` da borda de b mais próxima do plano
    // de a, medido para dentro de b.
    let (borda_b, para_dentro_b) = if s_a > 0 {
        (cb.max_em(ea), -1)
    } else {
        (cb.min_em(ea), 1)
    };
    let caneco = furo(
        b,
        face_b,
        ponto([
            (eb, plano(b, face_b)),
            (ea, borda_b + r.distancia_caneco_borda * para_dentro_b),
            (u, zu),
        ]),
        r.diametro_caneco,
        r.profundidade_caneco,
        false,
        origem,
    );

    // Calço na face de a: a `distancia_base_borda` da borda de a do lado do canto (a que olha
    // para b), medida para dentro de a; dois furos em torno de `zu`.
    let (borda_a, para_dentro_a) = if s_b > 0 {
        (ca.max_em(eb), -1)
    } else {
        (ca.min_em(eb), 1)
    };
    let x_calco = borda_a + r.distancia_base_borda * para_dentro_a;
    let meio = metade(r.distancia_entre_furos_base);
    let calco = |dz: Medida| {
        furo(
            a,
            face_a,
            ponto([(ea, plano(a, face_a)), (eb, x_calco), (u, zu + dz)]),
            r.diametro_furo_base,
            r.profundidade_furo_base,
            false,
            origem,
        )
    };
    Ok(Calculo {
        usinagens: vec![(0, calco(-meio)), (0, calco(meio)), (1, caneco)],
        eixo: u,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::geometria::{Aabb, Orientacao};
    use crate::medidas::mm;
    use modelo::Usinagem;

    fn regra() -> RegraDobradicaDeLigacao {
        RegraDobradicaDeLigacao::default()
    }

    /// Folha de P: X de 0 a 322, Y de −18 a 0, Z de 0 a 720 (normal de espessura em Y).
    fn folha_p() -> ChapaNoEspaco {
        ChapaNoEspaco::em_caixa(
            &Aabb {
                min: [mm(0), mm(-18), mm(0)],
                max: [mm(322), mm(0), mm(720)],
            },
            Orientacao::nova(Direcao::MAIS_X, Direcao::MAIS_Z, Direcao::MAIS_Y),
        )
    }

    /// Folha de S: X de 322 a 340, Y de −340 a 0, Z de 0 a 720 (normal de espessura em X).
    fn folha_s() -> ChapaNoEspaco {
        ChapaNoEspaco::em_caixa(
            &Aabb {
                min: [mm(322), mm(-340), mm(0)],
                max: [mm(340), mm(0), mm(720)],
            },
            Orientacao::nova(Direcao::MAIS_Z, Direcao::MENOS_Y, Direcao::MAIS_X),
        )
    }

    fn no_movel(g: &ChapaNoEspaco, u: &Usinagem) -> [f64; 3] {
        let Usinagem::Furo { face, x, y, .. } = u else {
            panic!("esperava furo");
        };
        let p = g.ponto_da_face(*face, *x, *y);
        [p[0].mm(), p[1].mm(), p[2].mm()]
    }

    #[test]
    fn caneco_na_folha_s_e_calco_na_folha_p() {
        let (a, b) = (folha_p(), folha_s());
        let calc = dobradica_de_ligacao(&regra(), &a, &b, mm(100), OrigemUsinagem::Manual)
            .expect("ligação");
        assert_eq!(calc.eixo, Eixo::Z);
        assert_eq!(calc.usinagens.len(), 3);
        // Dois calços na folha de P (índice 0), um caneco na de S (índice 1).
        assert_eq!(calc.usinagens[0].0, 0);
        assert_eq!(calc.usinagens[1].0, 0);
        assert_eq!(calc.usinagens[2].0, 1);
        // Caneco: na face de S que olha para dentro do móvel (X = 340), a 22,5 da borda de S
        // do lado de P (Y = 0), na altura 100 (centro).
        let c = no_movel(&b, &calc.usinagens[2].1);
        assert!((c[0] - 340.0).abs() < 1e-6, "{c:?}");
        assert!((c[1] - (-22.5)).abs() < 1e-6, "{c:?}");
        assert!((c[2] - 100.0).abs() < 1e-6, "{c:?}");
        // Calços: na face de P que olha para dentro do móvel (Y = 0), a 37 da borda do canto
        // (X = 322 − 37 = 285), a 16 de cada lado de Z = 100 (distância entre furos de 32).
        for (i, z) in [(0, 84.0), (1, 116.0)] {
            let c = no_movel(&a, &calc.usinagens[i].1);
            assert!((c[0] - 285.0).abs() < 1e-6, "{c:?}");
            assert!((c[1] - 0.0).abs() < 1e-6, "{c:?}");
            assert!((c[2] - z).abs() < 1e-6, "{c:?}");
        }
    }

    #[test]
    fn folhas_sem_contato_em_z_nao_saem() {
        let a = folha_p();
        let b = ChapaNoEspaco::em_caixa(
            &Aabb {
                min: [mm(322), mm(-340), mm(800)],
                max: [mm(340), mm(0), mm(900)],
            },
            Orientacao::nova(Direcao::MAIS_Z, Direcao::MENOS_Y, Direcao::MAIS_X),
        );
        let erro = dobradica_de_ligacao(&regra(), &a, &b, mm(100), OrigemUsinagem::Manual)
            .expect_err("sem contato");
        assert_eq!(erro, ErroRegra::SemContato);
    }
}
