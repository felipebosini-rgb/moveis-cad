//! Medição de chapa por nó e por corpo solto, comum a todos os formatos.
//!
//! Três regras deste módulo:
//!
//! - **Medir uma vez por malha e matriz.** Cópias de uma mesma malha com a mesma parte linear 3x3
//!   (mesma rotação, escala e espelho, com `mm_por_unidade` já aplicado) dão os mesmos triângulos a
//!   menos de uma translação. A medição é reaproveitada: a [`Candidata`] e os corpos são os da
//!   referência, só com o `centro` deslocado pela diferença de translação. Matriz diferente é outra
//!   medição.
//! - **Orçamento, não erro.** `max_triangulos_medidos` conta o trabalho de medição (os triângulos
//!   medidos de fato) e a saída (os índices de corpos que cada nó recebe, cópias inclusive, mais
//!   [`CUSTO_POR_CORPO`] por corpo). Cópia de corpo único custa zero. O custo mínimo de uma malha
//!   confere antes da transformação e da separação. Ao estourar, a medição para: o nó que não
//!   coube e os seguintes com malha ficam sem candidata, e a cena sai com [`MedicaoIncompleta`].
//! - **Cancelamento e progresso.** Cada nó com malha confere o cancelamento e avança o progresso
//!   (etapa "Analisando peças").

use super::{Corpo, ErroCena, Malha, MedicaoIncompleta, No, Opcoes};
use crate::Acompanhamento;
use crate::candidatas::{Candidata, Tolerancias, Triangulo, medir, separar_corpos, transformar};
use std::collections::HashMap;

/// Nome da etapa de medição no progresso.
const ETAPA: &str = "Analisando peças";

/// Chave do cache: a malha, os milímetros por unidade e a parte linear 3x3 da matriz global (em
/// bits exatos, para que só matrizes idênticas casem).
type Chave = (usize, u64, [u64; 9]);

/// Custo fixo, em unidades do orçamento, de cada [`Corpo`] guardado, além dos seus índices. Um
/// corpo ocupa cerca de 224 bytes fixos (o `Vec` de índices, a candidata e a alocação); uma
/// unidade é um índice de 8 bytes. Com 32, um corpo de um triângulo só custa 33 unidades (~264
/// bytes), e o orçamento deixa de crescer só pela contagem de índices, que deixava corpos
/// minúsculos repetidos em muitos nós sem teto de memória.
const CUSTO_POR_CORPO: usize = 32;

/// O que se mediu de um nó: a referência que as cópias reaproveitam.
struct Medido {
    /// Translação da matriz global do nó de referência (unidades do arquivo).
    translacao: [f64; 3],
    /// A medição da malha inteira, quando é um corpo só.
    candidata: Option<Candidata>,
    /// Os corpos (índices dos triângulos e medição), quando são dois ou mais.
    corpos: Vec<(Vec<usize>, Option<Candidata>)>,
    /// Quanto os corpos custam no orçamento: cada índice de triângulo mais [`CUSTO_POR_CORPO`] por
    /// corpo (zero com um corpo só). Cada nó que recebe esta medição paga isto, cópia do cache
    /// inclusive.
    atribuidos: usize,
}

/// Mede cada nó com malha (a malha levada ao espaço global, em mm), dentro do orçamento de
/// `opcoes.limites.max_triangulos_medidos` e com as conferências de `acomp`.
///
/// Para cada nó: [`transformar`] com a matriz global e `mm_por_unidade` e
/// [`separar_corpos`]. Com um corpo só, [`medir`] na malha inteira vai para
/// [`No::candidata`]. Com dois ou mais corpos, [`No::candidata`] fica `None` (a medição da malha
/// inteira não vale para uma montagem) e [`medir`] em cada corpo vai para [`No::corpos`]. Os
/// triângulos de um nó com mais de um corpo contam duas vezes no orçamento.
///
/// Devolve `Some` quando o orçamento acabou antes do fim (veja [`MedicaoIncompleta`]); os nós que
/// faltaram ficam sem medição. Cancelado, devolve [`ErroCena::Cancelado`].
pub(crate) fn medir_nos(
    nos: &mut [No],
    malhas: &[Malha],
    mm_por_unidade: f64,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Option<MedicaoIncompleta>, ErroCena> {
    medir_nos_com(nos, malhas, mm_por_unidade, opcoes, acomp, separar_corpos)
}

/// Como [`medir_nos`], com a separação de corpos escolhida por quem chama (os testes usam uma
/// separação própria).
fn medir_nos_com(
    nos: &mut [No],
    malhas: &[Malha],
    mm_por_unidade: f64,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
    separar: impl Fn(&[Triangulo], &Tolerancias) -> Vec<Vec<usize>>,
) -> Result<Option<MedicaoIncompleta>, ErroCena> {
    let limite = opcoes.limites.max_triangulos_medidos;
    let com_malha = |no: &No| no.malha.is_some_and(|m| m < malhas.len());
    let total = nos.iter().filter(|n| com_malha(n)).count();
    acomp.etapa(ETAPA, total as u64);

    let mut cache: HashMap<Chave, Medido> = HashMap::new();
    // O que já se gastou do orçamento: triângulos medidos de fato, mais os índices de corpos que
    // cada nó recebe (cópias do cache também recebem, então contam).
    let mut gasto = 0usize;
    let mut feitos = 0u64;
    for k in 0..nos.len() {
        let Some(indice) = nos[k].malha.filter(|&m| m < malhas.len()) else {
            continue;
        };
        conferir_cancelado(acomp)?;
        let chave = chave_de(indice, &nos[k].matriz_global, mm_por_unidade);
        if let Some(medido) = cache.get(&chave) {
            // Cópia: não se mede de novo, mas os índices dos corpos que o nó recebe custam.
            let custo = medido.atribuidos;
            if gasto.saturating_add(custo) > limite {
                return Ok(Some(parada_no(nos, k, com_malha, limite)));
            }
            gasto += custo;
            let deslocamento = deslocamento_da_copia(&nos[k], medido, mm_por_unidade);
            aplicar(&mut nos[k], medido, &deslocamento);
        } else {
            // O custo mínimo (a malha inteira, que se mede de qualquer jeito) confere antes da
            // transformação e da separação, que são o trabalho caro.
            if gasto.saturating_add(malhas[indice].triangulos.len()) > limite {
                return Ok(Some(parada_no(nos, k, com_malha, limite)));
            }
            let em_mm = transformar(
                &malhas[indice].triangulos,
                &nos[k].matriz_global,
                mm_por_unidade,
            );
            let grupos = separar(&em_mm, &opcoes.tolerancias);
            let atribuidos = atribuidos_dos_grupos(&grupos);
            let custo = em_mm.len().saturating_add(atribuidos);
            if gasto.saturating_add(custo) > limite {
                return Ok(Some(parada_no(nos, k, com_malha, limite)));
            }
            gasto += custo;
            let medido = medir_grupos(&em_mm, grupos, &opcoes.tolerancias, &nos[k]);
            aplicar(&mut nos[k], &medido, &[0.0; 3]);
            cache.insert(chave, medido);
        }
        feitos += 1;
        acomp.avancar(feitos);
    }
    Ok(None)
}

/// A parada do orçamento no nó `k`: ele e os seguintes com malha ficam sem medição.
fn parada_no(
    nos: &[No],
    k: usize,
    com_malha: impl Fn(&No) -> bool,
    limite: usize,
) -> MedicaoIncompleta {
    MedicaoIncompleta {
        nos_sem_medir: nos[k..].iter().filter(|n| com_malha(n)).count(),
        limite,
    }
}

/// Quanto os corpos de uma separação custam no orçamento: cada índice de triângulo mais
/// [`CUSTO_POR_CORPO`] por corpo (zero com um corpo só, que não guarda corpos).
fn atribuidos_dos_grupos(grupos: &[Vec<usize>]) -> usize {
    if grupos.len() < 2 {
        0
    } else {
        grupos
            .iter()
            .map(|indices| indices.len() + CUSTO_POR_CORPO)
            .sum()
    }
}

/// Mede os triângulos já no espaço global (mm) e separados em corpos.
fn medir_grupos(
    em_mm: &[Triangulo],
    grupos: Vec<Vec<usize>>,
    tolerancias: &Tolerancias,
    no: &No,
) -> Medido {
    let translacao = [
        no.matriz_global[12],
        no.matriz_global[13],
        no.matriz_global[14],
    ];
    if grupos.len() < 2 {
        return Medido {
            translacao,
            candidata: medir(em_mm, tolerancias),
            corpos: Vec::new(),
            atribuidos: 0,
        };
    }
    // Com vários corpos a malha inteira não é uma peça: só valem os corpos.
    let atribuidos = atribuidos_dos_grupos(&grupos);
    let corpos: Vec<(Vec<usize>, Option<Candidata>)> = grupos
        .into_iter()
        .map(|indices| {
            let do_corpo: Vec<Triangulo> = indices
                .iter()
                .filter_map(|&i| em_mm.get(i).copied())
                .collect();
            let candidata = medir(&do_corpo, tolerancias);
            (indices, candidata)
        })
        .collect();
    Medido {
        translacao,
        candidata: None,
        corpos,
        atribuidos,
    }
}

/// O deslocamento, em mm, de um nó cópia em relação à referência do cache.
fn deslocamento_da_copia(no: &No, medido: &Medido, mm_por_unidade: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| (no.matriz_global[12 + i] - medido.translacao[i]) * mm_por_unidade)
}

/// Põe a medição (deslocada pelo `deslocamento`) no nó. Com `[0.0; 3]`, é a medição sem mudança.
fn aplicar(no: &mut No, medido: &Medido, deslocamento: &[f64; 3]) {
    no.candidata = medido.candidata.map(|c| deslocar(c, deslocamento));
    no.corpos = medido
        .corpos
        .iter()
        .map(|(triangulos, candidata)| Corpo {
            triangulos: triangulos.clone(),
            candidata: candidata.map(|c| deslocar(c, deslocamento)),
        })
        .collect();
}

/// A candidata com o centro deslocado. Eixos, medidas, material e veio não mudam com a translação.
fn deslocar(mut candidata: Candidata, deslocamento: &[f64; 3]) -> Candidata {
    for (centro, d) in candidata.centro.iter_mut().zip(deslocamento) {
        *centro += d;
    }
    candidata
}

/// A chave do cache de um nó: malha, mm por unidade e parte linear 3x3 da matriz global.
fn chave_de(malha: usize, matriz: &[f64; 16], mm_por_unidade: f64) -> Chave {
    const LINEAR: [usize; 9] = [0, 1, 2, 4, 5, 6, 8, 9, 10];
    (
        malha,
        mm_por_unidade.to_bits(),
        LINEAR.map(|i| matriz[i].to_bits()),
    )
}

/// Ponto de consulta: devolve [`ErroCena::Cancelado`] se quem chamou já pediu o cancelamento.
pub(crate) fn conferir_cancelado(acomp: &Acompanhamento) -> Result<(), ErroCena> {
    if acomp.cancelado() {
        Err(ErroCena::Cancelado)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::matriz::IDENTIDADE;
    use std::cell::Cell;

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
                uv_para_veio: true,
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

    fn no_na_matriz(malha: usize, matriz: [f64; 16]) -> No {
        No {
            matriz_global: matriz,
            ..no_com_malha(malha)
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

    fn medir_sem_cancelar(
        nos: &mut [No],
        malhas: &[Malha],
        mm: f64,
        opcoes: &Opcoes,
    ) -> Result<Option<MedicaoIncompleta>, ErroCena> {
        medir_nos(nos, malhas, mm, opcoes, &Acompanhamento::default())
    }

    /// A medição antiga, nó a nó, sem cache nem orçamento: é o oráculo dos testes.
    fn medir_cada_no(nos: &mut [No], malhas: &[Malha], mm: f64, opcoes: &Opcoes) {
        for no in nos.iter_mut() {
            let Some(m) = no.malha.and_then(|m| malhas.get(m)) else {
                continue;
            };
            let em_mm = transformar(&m.triangulos, &no.matriz_global, mm);
            let grupos = separar_corpos(&em_mm, &opcoes.tolerancias);
            no.corpos.clear();
            if grupos.len() < 2 {
                no.candidata = medir(&em_mm, &opcoes.tolerancias);
                continue;
            }
            no.candidata = None;
            no.corpos = grupos
                .into_iter()
                .map(|indices| {
                    let do_corpo: Vec<Triangulo> = indices.iter().map(|&i| em_mm[i]).collect();
                    Corpo {
                        candidata: medir(&do_corpo, &opcoes.tolerancias),
                        triangulos: indices,
                    }
                })
                .collect();
        }
    }

    /// Compara duas candidatas: medidas e centro com 1e-6 mm, eixos e veio com 1e-9, o resto igual.
    fn assert_candidatas_iguais(a: Option<Candidata>, b: Option<Candidata>, onde: &str) {
        match (a, b) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                for (x, y, nome) in [
                    (a.comprimento_mm, b.comprimento_mm, "comprimento"),
                    (a.largura_mm, b.largura_mm, "largura"),
                    (a.espessura_mm, b.espessura_mm, "espessura"),
                ] {
                    assert!((x - y).abs() < 1e-6, "{onde}: {nome} {x} x {y}");
                }
                for k in 0..3 {
                    assert!(
                        (a.centro[k] - b.centro[k]).abs() < 1e-6,
                        "{onde}: centro[{k}] {} x {}",
                        a.centro[k],
                        b.centro[k]
                    );
                    for (x, y) in [
                        (a.eixo_comprimento[k], b.eixo_comprimento[k]),
                        (a.eixo_largura[k], b.eixo_largura[k]),
                        (a.eixo_espessura[k], b.eixo_espessura[k]),
                    ] {
                        assert!((x - y).abs() < 1e-9, "{onde}: eixo {x} x {y}");
                    }
                }
                assert_eq!(a.retangular, b.retangular, "{onde}: retangular");
                assert_eq!(
                    a.espessura_constante, b.espessura_constante,
                    "{onde}: constante"
                );
                assert_eq!(a.material, b.material, "{onde}: material");
                match (a.veio, b.veio) {
                    (None, None) => {}
                    (Some(va), Some(vb)) => {
                        assert_eq!(va.origem, vb.origem, "{onde}: origem do veio");
                        for k in 0..3 {
                            assert!((va.direcao[k] - vb.direcao[k]).abs() < 1e-9, "{onde}: veio");
                        }
                    }
                    (va, vb) => panic!("{onde}: veio {va:?} x {vb:?}"),
                }
            }
            (a, b) => panic!("{onde}: uma candidata é {a:?} e a outra {b:?}"),
        }
    }

    #[test]
    fn um_corpo_deixa_corpos_vazio() {
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0)];
        medir_sem_cancelar(&mut nos, &malhas, 1.0, &Opcoes::default()).unwrap();
        assert!(nos[0].candidata.is_some());
        assert!(nos[0].corpos.is_empty());
    }

    #[test]
    fn dois_corpos_sao_medidos_um_a_um() {
        let mut triangulos = caixa(0.0, 600.0, 400.0, 18.0);
        triangulos.extend(caixa(1000.0, 500.0, 300.0, 15.0));
        let malhas = [malha(triangulos)];
        let mut nos = [no_com_malha(0)];
        medir_nos_com(
            &mut nos,
            &malhas,
            1.0,
            &Opcoes::default(),
            &Acompanhamento::default(),
            dois_corpos,
        )
        .unwrap();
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
        medir_nos_com(
            &mut nos,
            &malhas,
            1.0,
            &Opcoes::default(),
            &Acompanhamento::default(),
            dois_corpos,
        )
        .unwrap();
        assert_eq!(nos[0].corpos.len(), 2);
        assert!(nos[0].candidata.is_none());
    }

    #[test]
    fn unidade_converte_para_mm_antes_de_medir() {
        // Caixa em metros: 0,6 x 0,4 x 0,018.
        let malhas = [malha(caixa(0.0, 0.6, 0.4, 0.018))];
        let mut nos = [no_com_malha(0)];
        medir_sem_cancelar(&mut nos, &malhas, 1000.0, &Opcoes::default()).unwrap();
        let c = nos[0].candidata.unwrap();
        assert!((c.comprimento_mm - 600.0).abs() < 1e-6);
        assert!((c.espessura_mm - 18.0).abs() < 1e-6);
    }

    #[test]
    fn orcamento_para_no_meio_e_nao_e_erro() {
        // Dois nós com a mesma malha (12 triângulos cada). Com orçamento de 11, o primeiro já não
        // cabe: nenhum nó é medido, e a cena sai com a informação do que faltou.
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0), no_com_malha(0)];
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_triangulos_medidos = 11;
        let incompleta = medir_sem_cancelar(&mut nos, &malhas, 1.0, &opcoes)
            .unwrap()
            .unwrap();
        assert_eq!(incompleta.nos_sem_medir, 2);
        assert_eq!(incompleta.limite, 11);
        assert!(
            nos.iter()
                .all(|n| n.candidata.is_none() && n.corpos.is_empty())
        );
    }

    #[test]
    fn orcamento_deixa_medidos_os_nos_que_couberam() {
        // Primeiro nó (12 triângulos) cabe no orçamento de 12; o segundo, de outra malha, não.
        let malhas = [
            malha(caixa(0.0, 600.0, 400.0, 18.0)),
            malha(caixa(0.0, 500.0, 300.0, 15.0)),
        ];
        let mut nos = [no_com_malha(0), no_com_malha(1), no_com_malha(0)];
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_triangulos_medidos = 12;
        let incompleta = medir_sem_cancelar(&mut nos, &malhas, 1.0, &opcoes)
            .unwrap()
            .unwrap();
        // O nó 0 é medido; o nó 1 (outra malha) estoura; o nó 2 (a mesma malha do nó 0) também
        // fica sem medição, porque a medição para de vez no primeiro nó que não coube.
        assert_eq!(incompleta.nos_sem_medir, 2);
        assert!(nos[0].candidata.is_some());
        assert!(nos[1].candidata.is_none());
        assert!(nos[2].candidata.is_none());
    }

    #[test]
    fn nos_com_mais_de_um_corpo_contam_duas_vezes_no_orcamento() {
        let mut triangulos = caixa(0.0, 600.0, 400.0, 18.0);
        triangulos.extend(caixa(1000.0, 500.0, 300.0, 15.0));
        let malhas = [malha(triangulos)];
        let mut opcoes = Opcoes::default();
        // 24 triângulos medidos na primeira conta; mais 2 corpos de (12 índices + 32 do custo fixo
        // do corpo) = 112 no total.
        opcoes.limites.max_triangulos_medidos = 111;
        let mut nos = [no_com_malha(0)];
        let incompleta = medir_nos_com(
            &mut nos,
            &malhas,
            1.0,
            &opcoes,
            &Acompanhamento::default(),
            dois_corpos,
        )
        .unwrap()
        .unwrap();
        assert_eq!(incompleta.nos_sem_medir, 1);
        assert!(nos[0].corpos.is_empty());
        opcoes.limites.max_triangulos_medidos = 112;
        let inteira = medir_nos_com(
            &mut nos,
            &malhas,
            1.0,
            &opcoes,
            &Acompanhamento::default(),
            dois_corpos,
        )
        .unwrap();
        assert!(inteira.is_none());
        assert_eq!(nos[0].corpos.len(), 2);
    }

    #[test]
    fn copias_identicas_nao_contam_no_orcamento() {
        // Uma malha de 12 triângulos em dois nós com a mesma matriz. O orçamento de 12 cabe o
        // primeiro nó; o segundo sai do cache e não gasta nada, então a medição termina inteira.
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0), no_com_malha(0)];
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_triangulos_medidos = 12;
        assert!(
            medir_sem_cancelar(&mut nos, &malhas, 1.0, &opcoes)
                .unwrap()
                .is_none()
        );
        assert!(nos[0].candidata.is_some());
        assert!(nos[1].candidata.is_some());
    }

    /// Separação por caixa: cada caixa de 12 triângulos é um corpo (é o que a separação real faz
    /// com malhas de peças soltas).
    fn caixas_soltas(triangulos: &[Triangulo], _: &Tolerancias) -> Vec<Vec<usize>> {
        (0..triangulos.len())
            .step_by(12)
            .map(|s| (s..(s + 12).min(triangulos.len())).collect())
            .collect()
    }

    /// Um triângulo pequeno e isolado, em `(x, 0, 0)` (1 mm de lado).
    fn triangulo_pequeno(i: usize) -> Triangulo {
        let x = i as f64 * 10.0;
        Triangulo {
            posicoes: [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]],
            uvs: None,
            uv_para_veio: true,
            material: None,
        }
    }

    /// Separação de triângulos soltos: cada triângulo é um corpo.
    fn triangulos_soltos(triangulos: &[Triangulo], _: &Tolerancias) -> Vec<Vec<usize>> {
        (0..triangulos.len()).map(|i| vec![i]).collect()
    }

    #[test]
    fn copias_de_malha_com_muitos_corpos_gastam_orcamento_e_param_com_corpos_contados() {
        // Probe do parecer: 400 peças soltas (4.800 triângulos) em 5.000 nós com a mesma rotação.
        // Cada cópia recebe os 400 corpos (com o custo fixo de cada um), então o orçamento de 20
        // milhões acaba antes do fim. A medição tem de parar com `medicao_incompleta`, sem erro, e
        // o número de corpos guardados nos nós não passa do que o orçamento paga.
        let mut triangulos = Vec::new();
        for i in 0..400 {
            triangulos.extend(caixa(i as f64 * 1000.0, 600.0, 400.0, 18.0));
        }
        let malhas = [malha(triangulos)];
        let mut nos: Vec<No> = (0..5000).map(|_| no_com_malha(0)).collect();
        let opcoes = Opcoes::default();
        let limite = opcoes.limites.max_triangulos_medidos;
        let incompleta = medir_nos_com(
            &mut nos,
            &malhas,
            1.0,
            &opcoes,
            &Acompanhamento::default(),
            caixas_soltas,
        )
        .unwrap()
        .expect("o orçamento tem de parar a medição");
        assert_eq!(incompleta.limite, limite);
        // Cada corpo custa pelo menos 33 unidades (1 índice + 32 do custo fixo).
        let corpos: usize = nos.iter().map(|n| n.corpos.len()).sum();
        assert!(corpos * 33 <= limite, "{corpos} corpos guardados");
        let medidos = nos.iter().filter(|n| !n.corpos.is_empty()).count();
        assert_eq!(incompleta.nos_sem_medir, 5000 - medidos);
        assert!(medidos > 0 && medidos < 5000);
    }

    #[test]
    fn triangulos_soltos_em_muitos_nos_param_com_corpos_limitados() {
        // Caso do parecer (N1): 200 triângulos soltos, um corpo cada, em 100 mil nós com a mesma
        // rotação (um glTF de poucos MB). Sem o custo fixo por corpo, a conta dava 20 milhões de
        // índices e cerca de 20 milhões de corpos (4,5 GB de memória). Agora a medição para cedo,
        // com `medicao_incompleta`, e o número de corpos guardados fica dentro do orçamento: cada
        // corpo de um triângulo custa 33 unidades (1 índice + 32 do custo fixo), então no máximo
        // 20 milhões / 33 corpos, cerca de 606 mil.
        let triangulos: Vec<Triangulo> = (0..200).map(triangulo_pequeno).collect();
        let malhas = [malha(triangulos)];
        let mut nos: Vec<No> = (0..100_000).map(|_| no_com_malha(0)).collect();
        let opcoes = Opcoes::default();
        let limite = opcoes.limites.max_triangulos_medidos;
        let incompleta = medir_nos_com(
            &mut nos,
            &malhas,
            1.0,
            &opcoes,
            &Acompanhamento::default(),
            triangulos_soltos,
        )
        .unwrap()
        .expect("o orçamento tem de parar a medição");
        assert_eq!(incompleta.limite, limite);
        let corpos: usize = nos.iter().map(|n| n.corpos.len()).sum();
        assert!(corpos * 33 <= limite, "{corpos} corpos guardados");
        assert!(corpos > 0 && corpos <= 606_060);
        let medidos = nos.iter().filter(|n| !n.corpos.is_empty()).count();
        assert!(medidos > 0 && medidos < 100_000);
        assert_eq!(incompleta.nos_sem_medir, 100_000 - medidos);
    }

    #[test]
    fn orcamento_confere_o_custo_minimo_antes_de_separar() {
        // A malha tem 12 triângulos e o orçamento é 11: o custo mínimo já não cabe, então a
        // separação (o trabalho caro) nem pode rodar.
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0)];
        let mut opcoes = Opcoes::default();
        opcoes.limites.max_triangulos_medidos = 11;
        let chamadas = Cell::new(0usize);
        let separar = |t: &[Triangulo], _: &Tolerancias| {
            chamadas.set(chamadas.get() + 1);
            vec![(0..t.len()).collect()]
        };
        let incompleta = medir_nos_com(
            &mut nos,
            &malhas,
            1.0,
            &opcoes,
            &Acompanhamento::default(),
            separar,
        )
        .unwrap();
        assert!(incompleta.is_some());
        assert_eq!(chamadas.get(), 0);
    }

    #[test]
    fn medir_uma_vez_por_malha_da_o_mesmo_que_medir_cada_no() {
        // Caixas e uma malha de dois corpos; nós cópias transladadas, rotacionadas, espelhadas e
        // escalonadas. Os nós com a mesma parte linear usam o cache: o resultado tem de ser o de
        // medir cada um.
        let rotacao_z = [
            0.0, 1.0, 0.0, 0.0, //
            -1.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            3000.0, 0.0, 0.0, 1.0,
        ];
        let espelho_x = [
            -1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            -500.0, 0.0, 0.0, 1.0,
        ];
        let escala_dois = [
            2.0, 0.0, 0.0, 0.0, //
            0.0, 2.0, 0.0, 0.0, //
            0.0, 0.0, 2.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ];
        let transladado = |x: f64, y: f64, z: f64| {
            let mut m = IDENTIDADE;
            m[12] = x;
            m[13] = y;
            m[14] = z;
            m
        };
        let mut dois_no_mesmo = caixa(0.0, 600.0, 400.0, 18.0);
        dois_no_mesmo.extend(caixa(1000.0, 500.0, 300.0, 15.0));
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0)), malha(dois_no_mesmo)];
        let mut nos = vec![
            no_na_matriz(0, IDENTIDADE),
            no_na_matriz(0, transladado(1000.0, 0.0, 0.0)),
            no_na_matriz(0, transladado(0.0, 2000.0, 500.0)),
            no_na_matriz(0, rotacao_z),
            no_na_matriz(0, espelho_x),
            no_na_matriz(1, IDENTIDADE),
            no_na_matriz(1, transladado(0.0, 5000.0, 0.0)),
            no_na_matriz(0, escala_dois),
            no_na_matriz(0, transladado(-700.0, -300.0, 40.0)),
        ];
        let mut oraculo = nos.clone();
        let opcoes = Opcoes::default();
        assert!(
            medir_sem_cancelar(&mut nos, &malhas, 1.0, &opcoes)
                .unwrap()
                .is_none()
        );
        medir_cada_no(&mut oraculo, &malhas, 1.0, &opcoes);
        for (k, (a, b)) in nos.iter().zip(&oraculo).enumerate() {
            assert_candidatas_iguais(a.candidata, b.candidata, &format!("nó {k}"));
            assert_eq!(a.corpos.len(), b.corpos.len(), "nó {k}: corpos");
            for (c, d) in a.corpos.iter().zip(&b.corpos) {
                assert_eq!(c.triangulos, d.triangulos, "nó {k}: índices dos corpos");
                assert_candidatas_iguais(c.candidata, d.candidata, &format!("nó {k} corpo"));
            }
        }
    }

    #[test]
    fn mm_por_unidade_diferente_nao_reaproveita_o_cache() {
        // Mesma malha e mesma matriz, com mm por unidade diferentes: a medição tem de sair de novo
        // (a caixa vira 600 x 400 x 18 mm, e depois 300 x 200 x 9 mm).
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0)];
        medir_sem_cancelar(&mut nos, &malhas, 1.0, &Opcoes::default()).unwrap();
        assert!((nos[0].candidata.unwrap().comprimento_mm - 600.0).abs() < 1e-6);
        medir_sem_cancelar(&mut nos, &malhas, 0.5, &Opcoes::default()).unwrap();
        assert!((nos[0].candidata.unwrap().comprimento_mm - 300.0).abs() < 1e-6);
    }

    #[test]
    fn cancelado_antes_de_comecar_devolve_cancelado() {
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [no_com_malha(0)];
        let acomp = Acompanhamento::default();
        acomp.cancelar();
        let erro = medir_nos(&mut nos, &malhas, 1.0, &Opcoes::default(), &acomp).unwrap_err();
        assert_eq!(erro, ErroCena::Cancelado);
    }

    #[test]
    fn cancelado_no_meio_da_medicao_para_no_no_seguinte() {
        // Quem cancela é a própria separação de corpos, na primeira medição: o primeiro nó é
        // medido até o fim e o segundo (outra malha) nem começa.
        let malhas = [
            malha(caixa(0.0, 600.0, 400.0, 18.0)),
            malha(caixa(0.0, 500.0, 300.0, 15.0)),
        ];
        let mut nos = [no_com_malha(0), no_com_malha(1)];
        let acomp = Acompanhamento::default();
        let chamadas = Cell::new(0usize);
        let cancelar_na_primeira = |t: &[Triangulo], _: &Tolerancias| {
            chamadas.set(chamadas.get() + 1);
            if chamadas.get() == 1 {
                acomp.cancelar();
            }
            vec![(0..t.len()).collect()]
        };
        let erro = medir_nos_com(
            &mut nos,
            &malhas,
            1.0,
            &Opcoes::default(),
            &acomp,
            cancelar_na_primeira,
        )
        .unwrap_err();
        assert_eq!(erro, ErroCena::Cancelado);
        assert_eq!(chamadas.get(), 1);
        assert!(nos[0].candidata.is_some());
        assert!(nos[1].candidata.is_none());
    }

    #[test]
    fn progresso_chega_ao_total_de_nos_com_malha() {
        let malhas = [malha(caixa(0.0, 600.0, 400.0, 18.0))];
        let mut nos = [
            no_com_malha(0),
            no_com_malha(0),
            No {
                malha: None,
                ..no_com_malha(0)
            },
        ];
        let acomp = Acompanhamento::default();
        medir_nos(&mut nos, &malhas, 1.0, &Opcoes::default(), &acomp).unwrap();
        let progresso = acomp.progresso();
        assert_eq!(progresso.etapa, ETAPA);
        assert_eq!(progresso.fracao, Some(1.0));
    }
}
