//! As peças de um móvel para o desenho de marcenaria (M1b; a interna e o corte de M2 e M3 usam o
//! mesmo): cada chapa gravada com as suas partes reais (`Chapa::partes_poligonais`, que respeita
//! recorte retangular e chanfro) e a caixa dela no sistema da vista. A medida sai das chapas
//! gravadas, nunca da receita nem do motor: a receita diz só o trecho e a transformação dele.

use modelo::{Chapa, Id, Movel, Ponto2, Projeto, Transformacao};

use super::super::avaliador::limpar;
use super::super::movel::cantos_da_chapa_na;

/// Quanto um cosseno pode ficar de 0 ou de 1 e ainda contar como eixo paralelo.
const TOLERANCIA_DE_EIXO: f64 = 1e-6;

/// Uma chapa do móvel no sistema da vista. `posicao` leva o sistema local da chapa ao da vista;
/// `min` e `max` são a caixa dela nesse sistema (os oito cantos da chapa inteira, como na caixa do
/// móvel); `partes` são as partes reais, em micrômetros, no sistema local da chapa.
pub(super) struct Peca<'a> {
    pub(super) id: Id<Chapa>,
    pub(super) chapa: &'a Chapa,
    pub(super) posicao: Transformacao,
    pub(super) min: [f64; 3],
    pub(super) max: [f64; 3],
    pub(super) partes: Vec<Vec<Ponto2>>,
    /// Tem recorte que `partes_poligonais` ignora: a peça não tapa o que está atrás.
    pub(super) recorte_ignorado: bool,
}

/// As peças de um móvel e quantas chapas ficaram de fora (número que não é finito, ou sem corpo).
pub(super) struct PecasDoMovel<'a> {
    pub(super) pecas: Vec<Peca<'a>>,
    /// Quantas foram deixadas de fora. A externa não avisa por elas; o M2 e o M3 avisam.
    #[allow(dead_code)]
    pub(super) puladas: usize,
}

impl Peca<'_> {
    /// O eixo da vista a que a espessura da chapa é paralela (0, 1 ou 2), se é; `None` se a normal
    /// da chapa não é paralela a nenhum deles. A regra de tapar usa para ver peça de face.
    pub(super) fn eixo_da_espessura(&self) -> Option<usize> {
        eixo_de(self.posicao.aplicar_vetor([0.0, 0.0, 1.0]))
    }

    /// Se os três eixos locais da chapa são paralelos aos da vista (a chapa não está inclinada).
    pub(super) fn alinhada(&self) -> bool {
        let r = &self.posicao.rotacao;
        (0..3).all(|c| eixo_de([r[0][c], r[1][c], r[2][c]]).is_some())
    }
}

/// O eixo a que um vetor é paralelo, se é (tolerância de `TOLERANCIA_DE_EIXO`).
fn eixo_de(v: [f64; 3]) -> Option<usize> {
    (0..3).find(|&i| {
        (v[i].abs() - 1.0).abs() <= TOLERANCIA_DE_EIXO
            && (0..3).all(|j| j == i || v[j].abs() <= TOLERANCIA_DE_EIXO)
    })
}

/// O trecho de uma chapa: a chave dela; chapa sem chave (manual) é do trecho 0.
fn trecho_da_chapa(chapa: &Chapa) -> u8 {
    chapa.chave().map_or(0, |k| k.trecho)
}

/// As peças do móvel, na ordem de `chapas_do_movel`. `trecho` `None` leva tudo para o sistema do
/// móvel; `Some(t)` leva só as chapas do trecho `t` para o sistema reto dele (sem receita, ou com a
/// transformação identidade, a posição é a da chapa).
pub(super) fn pecas_do_movel(
    projeto: &Projeto,
    movel: Id<Movel>,
    trecho: Option<u8>,
) -> PecasDoMovel<'_> {
    let receita = projeto.obter(movel).and_then(|m| m.receita.as_ref());
    let transformacao = match (trecho, receita) {
        (Some(t), Some(r)) => Some(r.transformacao_do_trecho(usize::from(t))),
        _ => None,
    }
    .filter(|t| *t != Transformacao::identidade());
    let mut pecas = Vec::new();
    let mut puladas = 0;
    for (id, chapa) in projeto.chapas_do_movel(movel) {
        if trecho.is_some_and(|t| trecho_da_chapa(chapa) != t) {
            continue;
        }
        let posicao = match transformacao {
            Some(t) => t.inversa().compor(&chapa.posicao),
            None => chapa.posicao,
        };
        let partes = chapa.partes_poligonais();
        let cantos = cantos_da_chapa_na(chapa, &posicao);
        let finita = posicao
            .translacao
            .iter()
            .chain(posicao.rotacao.iter().flatten())
            .chain(cantos.iter().flatten())
            .all(|v| v.is_finite());
        if !finita || partes.is_empty() {
            puladas += 1;
            continue;
        }
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for canto in &cantos {
            for i in 0..3 {
                min[i] = min[i].min(canto[i]);
                max[i] = max[i].max(canto[i]);
            }
        }
        pecas.push(Peca {
            id,
            chapa,
            posicao,
            min: min.map(limpar),
            max: max.map(limpar),
            partes,
            recorte_ignorado: chapa.tem_recorte_ignorado(),
        });
    }
    PecasDoMovel { pecas, puladas }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn eixo_da_espessura_e_alinhamento_de_rotacoes_de_90_graus() {
        let identidade = Transformacao::identidade();
        assert_eq!(eixo_de(identidade.aplicar_vetor([0.0, 0.0, 1.0])), Some(2));
        let girada = Transformacao::rotacao_z(90.0);
        // Girada em torno de Z: a espessura continua em Z, e os eixos seguem alinhados.
        assert_eq!(eixo_de(girada.aplicar_vetor([0.0, 0.0, 1.0])), Some(2));
        let r = &girada.rotacao;
        assert!((0..3).all(|c| eixo_de([r[0][c], r[1][c], r[2][c]]).is_some()));
    }

    #[test]
    fn vetor_inclinado_ou_nao_finito_nao_tem_eixo() {
        // Inclinado a 45° no plano XZ: não é paralelo a nenhum eixo.
        let s = std::f64::consts::FRAC_1_SQRT_2;
        assert_eq!(eixo_de([s, 0.0, s]), None);
        assert_eq!(eixo_de([f64::NAN, 0.0, 1.0]), None);
    }

    use super::super::apoio_de_teste::*;
    use modelo::{Chapa, Id, OrigemUsinagem, Papel, Usinagem};

    /// Rotação em torno de Z de 90 graus, como a de um trecho de L.
    const GIRO: [[f64; 3]; 3] = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];

    /// Confere as caixas (`min`, `max`) das peças achadas com as esperadas, por `Id` (sem olhar a
    /// ordem).
    fn confere_caixas(achadas: &[Peca<'_>], esperadas: &[(Id<Chapa>, [f64; 3], [f64; 3])]) {
        assert_eq!(
            achadas.len(),
            esperadas.len(),
            "{:?}",
            achadas.iter().map(|p| p.id).collect::<Vec<_>>()
        );
        for (id, min, max) in esperadas {
            let peca = achadas
                .iter()
                .find(|p| p.id == *id)
                .unwrap_or_else(|| panic!("peça {id:?} faltando"));
            for i in 0..3 {
                assert!(
                    (peca.min[i] - min[i]).abs() < 1e-6,
                    "min {:?} != {min:?}",
                    peca.min
                );
                assert!(
                    (peca.max[i] - max[i]).abs() < 1e-6,
                    "max {:?} != {max:?}",
                    peca.max
                );
            }
        }
    }

    #[test]
    fn trecho_de_um_l_leva_so_as_chapas_do_trecho() {
        // O trecho 1 do L gira 90 graus e sai da origem do móvel; as chapas do trecho 0 ficam como
        // estão, e a chapa sem chave (manual) é do trecho 0.
        let (mut p, m, mat) = movel_vazio();
        receita_em_l(&mut p, m, mat);
        let a = inserir(
            &mut p,
            do_trecho(
                chapa(
                    m,
                    mat,
                    Papel::Base,
                    (414.0, 560.0, 18.0),
                    DEITADA,
                    [18.0, 0.0, 100.0],
                ),
                0,
                1,
            ),
        );
        let b = inserir(
            &mut p,
            do_trecho(
                chapa(
                    m,
                    mat,
                    Papel::LateralEsquerda,
                    (414.0, 560.0, 18.0),
                    GIRO,
                    [560.0, -432.0, 100.0],
                ),
                1,
                2,
            ),
        );
        let s = inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PrateleiraFixa,
                (300.0, 200.0, 18.0),
                DEITADA,
                [50.0, 20.0, 400.0],
            ),
        );
        let caixa_a = ([18.0, 0.0, 100.0], [432.0, 560.0, 118.0]);
        let caixa_s = ([50.0, 20.0, 400.0], [350.0, 220.0, 418.0]);

        let so_b = pecas_do_movel(&p, m, Some(1));
        confere_caixas(
            &so_b.pecas,
            &[(b, [18.0, 0.0, 100.0], [432.0, 560.0, 118.0])],
        );
        assert_eq!(so_b.puladas, 0);

        let trecho0 = pecas_do_movel(&p, m, Some(0));
        confere_caixas(
            &trecho0.pecas,
            &[(a, caixa_a.0, caixa_a.1), (s, caixa_s.0, caixa_s.1)],
        );

        let todas = pecas_do_movel(&p, m, None);
        confere_caixas(
            &todas.pecas,
            &[
                (a, caixa_a.0, caixa_a.1),
                (b, [0.0, -432.0, 100.0], [560.0, -18.0, 118.0]),
                (s, caixa_s.0, caixa_s.1),
            ],
        );

        let trecho2 = pecas_do_movel(&p, m, Some(2));
        assert!(trecho2.pecas.is_empty());
        assert_eq!(trecho2.puladas, 0);
    }

    #[test]
    fn alinhada_e_eixo_da_espessura_de_cada_orientacao() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let girada = [[s, 0.0, s], [s, 0.0, -s], [0.0, 1.0, 0.0]];
        let casos = [
            (DEITADA, true, Some(2)),
            (LATERAL, true, Some(0)),
            (DE_FRENTE, true, Some(1)),
            (girada, false, None),
        ];
        for (rotacao, alinhada, eixo) in casos {
            let (mut p, m, mat) = movel_vazio();
            inserir(
                &mut p,
                chapa(m, mat, Papel::Base, (300.0, 200.0, 18.0), rotacao, [0.0; 3]),
            );
            let pecas = pecas_do_movel(&p, m, None);
            assert_eq!(pecas.pecas.len(), 1);
            let peca = &pecas.pecas[0];
            assert_eq!(peca.alinhada(), alinhada, "{rotacao:?}");
            assert_eq!(peca.eixo_da_espessura(), eixo, "{rotacao:?}");
        }
    }

    #[test]
    fn chapa_sem_corpo_e_pulada_e_as_outras_saem() {
        // Chapa de 300 x 200 com um recorte do tamanho dela: o projeto aceita, mas não sobra corpo.
        let (mut p, m, mat) = movel_vazio();
        let mut vazia = chapa(
            m,
            mat,
            Papel::PrateleiraFixa,
            (300.0, 200.0, 18.0),
            DEITADA,
            [0.0; 3],
        );
        vazia.usinagens.push(Usinagem::Recorte {
            contorno: [(0.0, 0.0), (300.0, 0.0), (300.0, 200.0), (0.0, 200.0)]
                .iter()
                .map(|&(x, y)| modelo::Ponto2::novo(mm(x), mm(y)))
                .collect(),
            origem: OrigemUsinagem::Manual,
            fita: None,
        });
        inserir(&mut p, vazia);
        inserir(
            &mut p,
            chapa(m, mat, Papel::Base, (900.0, 600.0, 18.0), DEITADA, [0.0; 3]),
        );
        let pecas = pecas_do_movel(&p, m, None);
        assert_eq!(pecas.puladas, 1);
        assert_eq!(pecas.pecas.len(), 1);
        assert_eq!(pecas.pecas[0].chapa.papel, Papel::Base);
    }
}
