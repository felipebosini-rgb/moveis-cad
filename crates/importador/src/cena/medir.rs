//! Medição de chapa por nó e por corpo solto, comum a todos os formatos.

use super::{Corpo, ErroCena, Malha, No, Opcoes};
use crate::candidatas::{Tolerancias, Triangulo, medir, separar_corpos, transformar};

/// Mede cada nó com malha (a malha levada ao espaço global, em mm), conferindo antes o
/// limite de triângulos somados.
///
/// Para cada nó: [`transformar`] com a matriz global e `mm_por_unidade` e
/// [`separar_corpos`]. Com um corpo só, [`medir`] na malha inteira vai para
/// [`No::candidata`]. Com dois ou mais corpos, [`No::candidata`] fica `None` (a
/// medição da malha inteira não vale para uma montagem) e [`medir`] em cada corpo vai
/// para [`No::corpos`]. Os triângulos de um nó com mais de um corpo contam duas vezes
/// no limite `max_triangulos_medidos`.
pub(crate) fn medir_nos(
    nos: &mut [No],
    malhas: &[Malha],
    mm_por_unidade: f64,
    opcoes: &Opcoes,
) -> Result<(), ErroCena> {
    medir_nos_com(nos, malhas, mm_por_unidade, opcoes, separar_corpos)
}

/// Como [`medir_nos`], com a separação de corpos escolhida por quem chama (os testes
/// usam uma separação própria).
fn medir_nos_com(
    nos: &mut [No],
    malhas: &[Malha],
    mm_por_unidade: f64,
    opcoes: &Opcoes,
    separar: impl Fn(&[Triangulo], &Tolerancias) -> Vec<Vec<usize>>,
) -> Result<(), ErroCena> {
    let limites = &opcoes.limites;
    let mut total = 0usize;
    for no in nos.iter() {
        let quantos = no
            .malha
            .and_then(|m| malhas.get(m))
            .map_or(0, |m| m.triangulos.len());
        total = total.saturating_add(quantos);
        conferir_total(total, limites.max_triangulos_medidos)?;
    }
    for no in nos.iter_mut() {
        let Some(malha) = no.malha.and_then(|m| malhas.get(m)) else {
            continue;
        };
        let em_mm = transformar(&malha.triangulos, &no.matriz_global, mm_por_unidade);
        no.corpos.clear();
        let grupos = separar(&em_mm, &opcoes.tolerancias);
        if grupos.len() < 2 {
            no.candidata = medir(&em_mm, &opcoes.tolerancias);
            continue;
        }
        // Com vários corpos a malha inteira não é uma peça: só valem os corpos.
        no.candidata = None;
        // Os triângulos dos corpos são medidos de novo: contam mais uma vez.
        let em_corpos: usize = grupos.iter().map(Vec::len).sum();
        total = total.saturating_add(em_corpos);
        conferir_total(total, limites.max_triangulos_medidos)?;
        no.corpos = grupos
            .into_iter()
            .map(|indices| {
                let do_corpo: Vec<Triangulo> = indices
                    .iter()
                    .filter_map(|&i| em_mm.get(i).copied())
                    .collect();
                Corpo {
                    candidata: medir(&do_corpo, &opcoes.tolerancias),
                    triangulos: indices,
                }
            })
            .collect();
    }
    Ok(())
}

fn conferir_total(total: usize, maximo: usize) -> Result<(), ErroCena> {
    if total > maximo {
        return Err(ErroCena::LimiteExcedido {
            limite: "o número de triângulos somados nas medições",
            valor: total as u64,
            maximo: maximo as u64,
        });
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::matriz::IDENTIDADE;

    /// Caixa de 12 triângulos (a malha do teste), em mm, com um canto em `(x0, 0, 0)`.
    fn caixa(x0: f64, c: f64, l: f64, e: f64) -> Vec<Triangulo> {
        let v = |x: f64, y: f64, z: f64| [x0 + x, y, z];
        let p = [
            v(0.0, 0.0, 0.0),
            v(c, 0.0, 0.0),
            v(c, l, 0.0),
            v(0.0, l, 0.0),
            v(0.0, 0.0, e),
            v(c, 0.0, e),
            v(c, l, e),
            v(0.0, l, e),
        ];
        const FACES: [[usize; 3]; 12] = [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        FACES
            .iter()
            .map(|f| Triangulo {
                posicoes: [p[f[0]], p[f[1]], p[f[2]]],
                uvs: None,
                material: None,
            })
            .collect()
    }

    fn no_com_malha(malha: usize) -> No {
        No {
            indice_origem: 0,
            nome: None,
            pai: None,
            filhos: Vec::new(),
            matriz_local: IDENTIDADE,
            matriz_global: IDENTIDADE,
            malha: Some(malha),
            extras: None,
            candidata: None,
            corpos: Vec::new(),
        }
    }

    fn malha(triangulos: Vec<Triangulo>) -> Malha {
        Malha {
            nome: None,
            triangulos,
            extras: None,
        }
    }

    /// Separação de mentira: metade dos triângulos em cada corpo (caixas lado a lado).
    fn dois_corpos(triangulos: &[Triangulo], _: &Tolerancias) -> Vec<Vec<usize>> {
        let meio = triangulos.len() / 2;
        vec![(0..meio).collect(), (meio..triangulos.len()).collect()]
    }

    #[test]
    fn um_corpo_deixa_corpos_vazio() {
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0)];
        medir_nos(&mut nos, &malhas, 1.0, &Opcoes::default()).unwrap();
        assert!(nos[0].candidata.is_some());
        assert!(nos[0].corpos.is_empty());
    }

    #[test]
    fn dois_corpos_sao_medidos_um_a_um() {
        let mut triangulos = caixa(0.0, 600.0, 400.0, 18.0);
        triangulos.extend(caixa(1000.0, 500.0, 300.0, 15.0));
        let malhas = [malha(triangulos)];
        let mut nos = [no_com_malha(0)];
        medir_nos_com(&mut nos, &malhas, 1.0, &Opcoes::default(), dois_corpos).unwrap();
        // A malha inteira (duas caixas afastadas) não é candidata; cada corpo é.
        assert!(nos[0].candidata.is_none());
        assert_eq!(nos[0].corpos.len(), 2);
        assert_eq!(nos[0].corpos[0].triangulos, (0..12).collect::<Vec<_>>());
        assert_eq!(nos[0].corpos[1].triangulos, (12..24).collect::<Vec<_>>());
        let a = nos[0].corpos[0].candidata.unwrap();
        let b = nos[0].corpos[1].candidata.unwrap();
        assert_eq!(
            [a.comprimento_mm, a.largura_mm, a.espessura_mm],
            [600.0, 400.0, 18.0]
        );
        assert_eq!(
            [b.comprimento_mm, b.largura_mm, b.espessura_mm],
            [500.0, 300.0, 15.0]
        );
    }

    #[test]
    fn com_dois_corpos_a_candidata_do_no_e_vazia_mesmo_que_a_malha_inteira_passe() {
        // Uma caixa só que a separação (de mentira) parte ao meio: `medir` na malha
        // inteira daria uma chapa, mas com dois corpos a medição inteira não vale.
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0)];
        medir_nos_com(&mut nos, &malhas, 1.0, &Opcoes::default(), dois_corpos).unwrap();
        assert_eq!(nos[0].corpos.len(), 2);
        assert!(nos[0].candidata.is_none());
    }

    #[test]
    fn unidade_converte_para_mm_antes_de_medir() {
        // Caixa em metros: 0,6 x 0,4 x 0,018.
        let malhas = [malha(caixa(0.0, 0.6, 0.4, 0.018))];
        let mut nos = [no_com_malha(0)];
        medir_nos(&mut nos, &malhas, 1000.0, &Opcoes::default()).unwrap();
        let c = nos[0].candidata.unwrap();
        assert!((c.comprimento_mm - 600.0).abs() < 1e-6);
        assert!((c.espessura_mm - 18.0).abs() < 1e-6);
    }

    #[test]
    fn nos_com_mais_de_um_corpo_contam_duas_vezes_no_limite() {
        let mut triangulos = caixa(0.0, 600.0, 400.0, 18.0);
        triangulos.extend(caixa(1000.0, 500.0, 300.0, 15.0));
        let malhas = [malha(triangulos)];
        let mut opcoes = Opcoes::default();
        // 24 triângulos na primeira conta; 48 contando os corpos.
        opcoes.limites.max_triangulos_medidos = 47;
        let mut nos = [no_com_malha(0)];
        let erro = medir_nos_com(&mut nos, &malhas, 1.0, &opcoes, dois_corpos).unwrap_err();
        assert_eq!(
            erro,
            ErroCena::LimiteExcedido {
                limite: "o número de triângulos somados nas medições",
                valor: 48,
                maximo: 47,
            }
        );
        opcoes.limites.max_triangulos_medidos = 48;
        medir_nos_com(&mut nos, &malhas, 1.0, &opcoes, dois_corpos).unwrap();
        assert_eq!(nos[0].corpos.len(), 2);
    }

    #[test]
    fn limite_conta_um_no_por_malha_usada() {
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0), no_com_malha(0)];
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_triangulos_medidos = 23;
        assert!(medir_nos(&mut nos, &malhas, 1.0, &opcoes).is_err());
        opcoes.limites.max_triangulos_medidos = 24;
        assert!(medir_nos(&mut nos, &malhas, 1.0, &opcoes).is_ok());
    }
}
