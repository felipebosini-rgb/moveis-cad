//! Arranjo livre (nesting) das peças numa chapa: a fresa contorna cada peça, então vale qualquer
//! arranjo sem sobreposição, desde que entre duas peças caiba a fresa mais a folga (ver
//! [`crate::plano_corte::planejar`] e `plano.nesting`).
//!
//! # Algoritmo (honesto, não ótimo)
//!
//! 1. **Espaçamento só entre peças.** A área útil e cada peça crescem `espacamento` para a direita
//!    e para cima. Duas peças com as caixas crescidas sem sobreposição ficam separadas por pelo
//!    menos `espacamento`, e uma peça pode encostar na borda da área útil (cabe exatamente, sem a
//!    folga da borda).
//! 2. **Retângulos livres máximos (MaxRects).** A chapa guarda os retângulos livres, que podem se
//!    sobrepor entre si. Ao colocar uma peça, cada retângulo livre que a cruza se divide em até
//!    quatro, e os contidos em outros saem. A peça sempre vai no canto inferior esquerdo do
//!    retângulo escolhido.
//! 3. **Combinações.** As peças entram por área, lado maior, lado menor ou perímetro (decrescentes,
//!    empate pelo índice), e cada peça escolhe o lugar por melhor lado curto, melhor lado longo,
//!    melhor área ou mais baixo à esquerda. Cada peça vai para a primeira chapa em que cabe; se
//!    nenhuma, abre outra. São 4 x 4 combinações; fica com a de menos chapas, depois com a de
//!    menor retângulo ocupado na última chapa (a caixa do canto até a peça mais distante), depois
//!    com a primeira combinação na ordem fixa. Acima de `PECAS_PARA_TODAS_AS_COMBINACOES` peças
//!    de um material, só a ordem por área (4 combinações), para o custo ficar em segundos.
//! 4. **Guilhotina como alternativa.** A [`empacotar`] (faixas e melhor lado curto) roda com o
//!    mesmo espaçamento no lugar da serra. Ela só substitui o arranjo livre se gastar menos
//!    chapas, ou o mesmo número e ocupar menos na última. Assim nunca gasta mais chapas que ela.
//!
//! Tudo em inteiros de micrômetro e determinístico: sem relógio e sem `HashMap` iterado. Não é
//! ótimo: a ordem e o lugar são regras gulosas, e o resultado depende delas.

use crate::plano_corte::{Colocada, Item, empacotar, girados_que_cabem};

/// Ordem em que as peças entram (sempre decrescente; empate pelo índice da peça).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ordem {
    Area,
    LadoMaior,
    LadoMenor,
    Perimetro,
}

/// Lugar escolhido para cada peça entre os retângulos livres (menor pontuação ganha).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lugar {
    /// Menor sobra no lado curto, depois no lado longo.
    MelhorLadoCurto,
    /// Menor sobra no lado longo, depois no lado curto.
    MelhorLadoLongo,
    /// Menor área que sobra no retângulo.
    MelhorArea,
    /// Mais baixo (menor topo), depois mais à esquerda.
    MaisBaixoEsquerda,
}

const ORDENS: [Ordem; 4] = [
    Ordem::Area,
    Ordem::LadoMaior,
    Ordem::LadoMenor,
    Ordem::Perimetro,
];

/// Até este número de peças de um material, o arranjo tenta as 16 combinações (4 ordens x 4 lugares)
/// e fica com a melhor. Acima dele, só a ordem por área, com os 4 lugares: a poda dos retângulos
/// livres é quadrática e as 16 combinações de 400 peças pequenas passavam de 5 s em debug. A
/// guilhotina continua sendo a alternativa, então o resultado nunca gasta mais chapas que ela.
const PECAS_PARA_TODAS_AS_COMBINACOES: usize = 100;

const LUGARES: [Lugar; 4] = [
    Lugar::MelhorLadoCurto,
    Lugar::MelhorLadoLongo,
    Lugar::MelhorArea,
    Lugar::MaisBaixoEsquerda,
];

/// Uma orientação de uma peça: (largura ocupada em x, altura ocupada em y, girada).
type Candidata = (i64, i64, bool);

/// Retângulo em micrômetros (origem no canto inferior esquerdo da área crescida).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Retangulo {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

impl Retangulo {
    /// Sobreposição de área positiva (encostar na borda não conta).
    fn cruza(&self, outro: &Retangulo) -> bool {
        self.x < outro.x + outro.w
            && outro.x < self.x + self.w
            && self.y < outro.y + outro.h
            && outro.y < self.y + self.h
    }

    fn contem(&self, outro: &Retangulo) -> bool {
        self.x <= outro.x
            && self.y <= outro.y
            && outro.x + outro.w <= self.x + self.w
            && outro.y + outro.h <= self.y + self.h
    }
}

/// Uma chapa em montagem: os retângulos livres e as peças já colocadas.
struct Folha {
    livres: Vec<Retangulo>,
    pecas: Vec<Colocada>,
}

impl Folha {
    fn nova(largura: i64, altura: i64) -> Self {
        Folha {
            livres: vec![Retangulo {
                x: 0,
                y: 0,
                w: largura,
                h: altura,
            }],
            pecas: Vec::new(),
        }
    }

    /// Coloca a peça (já com as orientações que cabem) no melhor lugar desta chapa. `false` se
    /// não cabe em nenhum retângulo livre.
    fn colocar(
        &mut self,
        item: usize,
        cands: &[Candidata],
        espacamento: i64,
        lugar: Lugar,
    ) -> bool {
        // (pontuação, retângulo, orientação)
        let mut melhor: Option<((i128, i128), usize, usize)> = None;
        for (ri, r) in self.livres.iter().enumerate() {
            for (ci, &(w, h, _)) in cands.iter().enumerate() {
                let (iw, ih) = (w + espacamento, h + espacamento);
                if iw > r.w || ih > r.h {
                    continue;
                }
                let pontuacao = pontuar(lugar, r, iw, ih);
                if melhor.is_none_or(|(p, _, _)| pontuacao < p) {
                    melhor = Some((pontuacao, ri, ci));
                }
            }
        }
        let Some((_, ri, ci)) = melhor else {
            return false;
        };
        let r = self.livres[ri];
        let (w, h, girada) = cands[ci];
        self.pecas.push(Colocada {
            item,
            x: r.x,
            y: r.y,
            w,
            h,
            girada,
        });
        dividir(
            &mut self.livres,
            Retangulo {
                x: r.x,
                y: r.y,
                w: w + espacamento,
                h: h + espacamento,
            },
        );
        true
    }
}

fn pontuar(lugar: Lugar, r: &Retangulo, iw: i64, ih: i64) -> (i128, i128) {
    let (lw, lh) = (i128::from(r.w - iw), i128::from(r.h - ih));
    let (curto, longo) = (lw.min(lh), lw.max(lh));
    match lugar {
        Lugar::MelhorLadoCurto => (curto, longo),
        Lugar::MelhorLadoLongo => (longo, curto),
        Lugar::MelhorArea => (
            i128::from(r.w) * i128::from(r.h) - i128::from(iw) * i128::from(ih),
            curto,
        ),
        Lugar::MaisBaixoEsquerda => (i128::from(r.y + ih), i128::from(r.x)),
    }
}

/// Tira da lista a peça `p` dos retângulos livres: cada um que ela cruza vira até quatro
/// retângulos (à esquerda, à direita, abaixo e acima dela), e os contidos em outros saem.
fn dividir(livres: &mut Vec<Retangulo>, p: Retangulo) {
    let mut restantes = Vec::with_capacity(livres.len() + 4);
    let mut novos = Vec::new();
    for f in livres.drain(..) {
        if !f.cruza(&p) {
            restantes.push(f);
            continue;
        }
        if p.x > f.x {
            novos.push(Retangulo {
                x: f.x,
                y: f.y,
                w: p.x - f.x,
                h: f.h,
            });
        }
        if p.x + p.w < f.x + f.w {
            novos.push(Retangulo {
                x: p.x + p.w,
                y: f.y,
                w: f.x + f.w - (p.x + p.w),
                h: f.h,
            });
        }
        if p.y > f.y {
            novos.push(Retangulo {
                x: f.x,
                y: f.y,
                w: f.w,
                h: p.y - f.y,
            });
        }
        if p.y + p.h < f.y + f.h {
            novos.push(Retangulo {
                x: f.x,
                y: p.y + p.h,
                w: f.w,
                h: f.y + f.h - (p.y + p.h),
            });
        }
    }
    restantes.extend(novos);
    // Poda: sai o retângulo contido em outro (de dois iguais, fica o de menor índice).
    let n = restantes.len();
    let contido: Vec<bool> = (0..n)
        .map(|i| {
            (0..n).any(|j| {
                j != i
                    && restantes[j].contem(&restantes[i])
                    && (restantes[j] != restantes[i] || j < i)
            })
        })
        .collect();
    *livres = restantes
        .into_iter()
        .zip(contido)
        .filter_map(|(r, fora)| (!fora).then_some(r))
        .collect();
}

/// A ordem das peças para uma [`Ordem`]: decrescente pela grandeza, empate pelo índice.
fn sequencia(ordem: Ordem, itens: &[Item]) -> Vec<usize> {
    let mut v: Vec<usize> = (0..itens.len()).collect();
    v.sort_by_key(|&i| {
        let (c, l) = (
            i128::from(itens[i].comprimento),
            i128::from(itens[i].largura),
        );
        let grandeza = match ordem {
            Ordem::Area => c * l,
            Ordem::LadoMaior => c.max(l),
            Ordem::LadoMenor => c.min(l),
            Ordem::Perimetro => 2 * (c + l),
        };
        (std::cmp::Reverse(grandeza), i)
    });
    v
}

/// Dispõe as peças na ordem dada, com um lugar. `Err(i)` = a peça `i` não cabe nem numa chapa
/// vazia (não acontece com as candidatas de [`girados_que_cabem`]).
fn dispor(
    util_c: i64,
    util_l: i64,
    espacamento: i64,
    cands: &[Vec<Candidata>],
    ordem: &[usize],
    lugar: Lugar,
) -> Result<Vec<Vec<Colocada>>, usize> {
    let mut folhas: Vec<Folha> = Vec::new();
    for &i in ordem {
        let colocada = folhas
            .iter_mut()
            .any(|f| f.colocar(i, &cands[i], espacamento, lugar));
        if !colocada {
            let mut nova = Folha::nova(util_c + espacamento, util_l + espacamento);
            if !nova.colocar(i, &cands[i], espacamento, lugar) {
                return Err(i);
            }
            folhas.push(nova);
        }
    }
    Ok(folhas
        .into_iter()
        .map(|mut f| {
            f.pecas.sort_by_key(|c| c.item);
            f.pecas
        })
        .collect())
}

/// Um arranjo: as chapas, cada uma com as peças colocadas.
type Arranjo = Vec<Vec<Colocada>>;

/// Chave de comparação de um arranjo (ver [`chave_do_arranjo`]).
type ChaveDoArranjo = (usize, i128);

/// Chave de comparação de um arranjo: número de chapas, depois o retângulo ocupado na última (a
/// caixa do canto até a peça mais distante). Menor é melhor.
fn chave_do_arranjo(folhas: &[Vec<Colocada>]) -> ChaveDoArranjo {
    let ocupado = folhas.last().map_or(0, |f| {
        let x = f.iter().map(|c| c.x + c.w).max().unwrap_or(0);
        let y = f.iter().map(|c| c.y + c.h).max().unwrap_or(0);
        i128::from(x) * i128::from(y)
    });
    (folhas.len(), ocupado)
}

/// Arranja as peças numa chapa de área útil `util_c` x `util_l`, com `espacamento` entre duas
/// peças (a fresa mais a folga). Devolve as chapas (cada uma com as peças, em ordem de índice) ou
/// `Err(i)` se a peça `i` não cabe nem sozinha (com as orientações permitidas). Ver o módulo.
pub(crate) fn arranjar(
    util_c: i64,
    util_l: i64,
    espacamento: i64,
    itens: &[Item],
) -> Result<Vec<Vec<Colocada>>, usize> {
    let mut cands: Vec<Vec<Candidata>> = Vec::with_capacity(itens.len());
    for (i, it) in itens.iter().enumerate() {
        let v: Vec<Candidata> =
            girados_que_cabem(it.orientacao, it.comprimento, it.largura, util_c, util_l)
                .into_iter()
                .map(|girada| {
                    let (w, h) = if girada {
                        (it.largura, it.comprimento)
                    } else {
                        (it.comprimento, it.largura)
                    };
                    (w, h, girada)
                })
                .collect();
        if v.is_empty() {
            return Err(i);
        }
        cands.push(v);
    }
    // Fica com a primeira combinação de menor chave (a ordem das combinações é fixa). Com muitas
    // peças, só a ordem por área (a primeira de `ORDENS`), ver `PECAS_PARA_TODAS_AS_COMBINACOES`.
    let ordens: &[Ordem] = if itens.len() <= PECAS_PARA_TODAS_AS_COMBINACOES {
        &ORDENS
    } else {
        &ORDENS[..1]
    };
    let mut melhor: Option<(ChaveDoArranjo, Arranjo)> = None;
    for &ordem in ordens {
        let seq = sequencia(ordem, itens);
        for lugar in LUGARES {
            let folhas = dispor(util_c, util_l, espacamento, &cands, &seq, lugar)?;
            let chave = chave_do_arranjo(&folhas);
            if melhor.as_ref().is_none_or(|(c, _)| chave < *c) {
                melhor = Some((chave, folhas));
            }
        }
    }
    let livre = melhor.map(|(_, f)| f).unwrap_or_default();
    // A guilhotina (faixas ou melhor lado curto) com o mesmo espaçamento só ganha se for melhor.
    let guilhotina = empacotar(util_c, util_l, espacamento, itens)?;
    Ok(
        if chave_do_arranjo(&guilhotina) < chave_do_arranjo(&livre) {
            guilhotina
        } else {
            livre
        },
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::plano_corte::Orientacao;
    use proptest::prelude::*;

    const MM: i64 = 1000;

    fn item(c: i64, l: i64, o: Orientacao) -> Item {
        Item {
            comprimento: c,
            largura: l,
            orientacao: o,
        }
    }

    /// Duas peças não se sobrepõem e estão separadas por pelo menos `s` em x ou em y.
    fn separadas(a: &Colocada, b: &Colocada, s: i64) -> bool {
        a.x + a.w + s <= b.x || b.x + b.w + s <= a.x || a.y + a.h + s <= b.y || b.y + b.h + s <= a.y
    }

    /// Conta independente de "cabe" (sem usar `girados_que_cabem`).
    fn cabe(it: &Item, uc: i64, ul: i64) -> bool {
        let em_pe = it.comprimento <= uc && it.largura <= ul;
        let girada = it.largura <= uc && it.comprimento <= ul;
        match it.orientacao {
            Orientacao::Fixa { girada: false } => em_pe,
            Orientacao::Fixa { girada: true } => girada,
            Orientacao::Livre => em_pe || girada,
        }
    }

    /// O arranjo é válido: cada peça uma vez, dentro da área útil, com o tamanho e a orientação
    /// certos, separada das outras por pelo menos `s`.
    fn conferir(
        uc: i64,
        ul: i64,
        s: i64,
        itens: &[Item],
        plano: &[Vec<Colocada>],
    ) -> Result<(), TestCaseError> {
        let mut vistos = vec![0u32; itens.len()];
        for chapa in plano {
            for (i, a) in chapa.iter().enumerate() {
                vistos[a.item] += 1;
                prop_assert!(a.x >= 0 && a.y >= 0);
                prop_assert!(a.x + a.w <= uc && a.y + a.h <= ul, "{a:?} sai da área útil");
                let it = &itens[a.item];
                let (w, h) = if a.girada {
                    (it.largura, it.comprimento)
                } else {
                    (it.comprimento, it.largura)
                };
                prop_assert_eq!((a.w, a.h), (w, h));
                if let Orientacao::Fixa { girada } = it.orientacao {
                    prop_assert_eq!(a.girada, girada);
                }
                for b in &chapa[i + 1..] {
                    prop_assert!(separadas(a, b, s), "{a:?} perto de {b:?} (espaço {s})");
                }
            }
        }
        prop_assert!(vistos.iter().all(|&n| n == 1), "peça faltando ou repetida");
        Ok(())
    }

    fn orientacao() -> impl Strategy<Value = Orientacao> {
        prop_oneof![
            Just(Orientacao::Livre),
            Just(Orientacao::Fixa { girada: false }),
            Just(Orientacao::Fixa { girada: true }),
        ]
    }

    #[test]
    fn peca_que_encosta_nas_duas_bordas_cabe_e_1_um_maior_nao() {
        // Área útil de 2000 x 1000 com espaçamento de 500: a peça exata nos dois cantos cabe.
        let exata = [item(
            2000 * MM,
            1000 * MM,
            Orientacao::Fixa { girada: false },
        )];
        let p = arranjar(2000 * MM, 1000 * MM, 500 * MM, &exata).expect("cabe");
        assert_eq!(p.len(), 1);
        assert_eq!((p[0][0].x, p[0][0].y), (0, 0));
        // 1 µm a mais em qualquer lado não cabe.
        let maior = [item(2000 * MM + 1, 1000 * MM, Orientacao::Livre)];
        assert_eq!(arranjar(2000 * MM, 1000 * MM, 500 * MM, &maior), Err(0));
        let mais_alta = [item(2000 * MM, 1000 * MM + 1, Orientacao::Livre)];
        assert_eq!(arranjar(2000 * MM, 1000 * MM, 500 * MM, &mais_alta), Err(0));
        // Duas exatas não cabem juntas.
        let duas = [exata[0], exata[0]];
        assert_eq!(
            arranjar(2000 * MM, 1000 * MM, 500 * MM, &duas)
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn espacamento_so_entre_pecas_e_a_borda_nao_conta() {
        // Duas peças de 500 x 1000 numa área de 2000 x 1000 com espaçamento de 1000: uma encosta
        // na borda esquerda, a outra na direita, com exatamente 1000 entre elas. Cabem numa chapa.
        let duas = [
            item(500 * MM, 1000 * MM, Orientacao::Fixa { girada: false }),
            item(500 * MM, 1000 * MM, Orientacao::Fixa { girada: false }),
        ];
        let p = arranjar(2000 * MM, 1000 * MM, 1000 * MM, &duas).expect("cabe");
        assert_eq!(p.len(), 1);
        assert!(conferir(2000 * MM, 1000 * MM, 1000 * MM, &duas, &p).is_ok());
        // Com 1 µm a mais de espaçamento, a folga não cabe na área útil: duas chapas.
        let p = arranjar(2000 * MM, 1000 * MM, 1000 * MM + 1, &duas).expect("cabe");
        assert_eq!(p.len(), 2);
    }

    /// Cata-vento: quatro retângulos de 6 x 4 e 4 x 6 em volta de um quadrado de 1 x 1, numa área
    /// de 11 x 11 com espaçamento de 1. A guilhotina não o arranja numa chapa; o nesting sim.
    /// A ordem da lista importa (empates de área entram pelo índice): esta é uma das ordens em que
    /// o MaxRects acha o arranjo. Nem toda ordem acha (a em que estão os 6 x 4 primeiro não acha).
    fn catavento() -> Vec<Item> {
        vec![
            item(6 * MM, 4 * MM, Orientacao::Livre),
            item(4 * MM, 6 * MM, Orientacao::Livre),
            item(4 * MM, 6 * MM, Orientacao::Livre),
            item(6 * MM, 4 * MM, Orientacao::Livre),
            item(MM, MM, Orientacao::Livre),
        ]
    }

    #[test]
    fn catavento_cabe_no_nesting_e_a_guilhotina_pede_duas_chapas() {
        let itens = catavento();
        let (uc, ul, s) = (11 * MM, 11 * MM, MM);
        let guilhotina = empacotar(uc, ul, s, &itens).expect("cabe");
        assert_eq!(
            guilhotina.len(),
            2,
            "a guilhotina não devia caber numa chapa"
        );
        let livre = arranjar(uc, ul, s, &itens).expect("cabe");
        assert_eq!(livre.len(), 1);
        assert!(conferir(uc, ul, s, &itens, &livre).is_ok());
    }

    #[test]
    fn nunca_gasta_mais_chapas_que_a_guilhotina_e_e_determinista() {
        let itens: Vec<Item> = (0..40)
            .map(|k| {
                item(
                    (300 + (k * 37) % 900) * MM,
                    (200 + (k * 53) % 700) * MM,
                    Orientacao::Livre,
                )
            })
            .collect();
        let (uc, ul, s) = (2730 * MM, 1830 * MM, 4 * MM + 500);
        let a = arranjar(uc, ul, s, &itens).expect("cabe");
        let g = empacotar(uc, ul, s, &itens).expect("cabe");
        assert!(a.len() <= g.len());
        assert_eq!(a, arranjar(uc, ul, s, &itens).expect("cabe"));
    }

    #[test]
    fn quatrocentas_pecas_arranjam_sem_erro() {
        // Teto de custo: 400 peças de um material, com a mesma regra. Só confere que termina e
        // que todas entram.
        let itens: Vec<Item> = (0..400)
            .map(|k| {
                item(
                    (150 + (k * 97) % 600) * MM,
                    (120 + (k * 61) % 400) * MM,
                    Orientacao::Livre,
                )
            })
            .collect();
        let plano = arranjar(2730 * MM, 1830 * MM, 6 * MM, &itens).expect("cabe");
        let total: usize = plano.iter().map(Vec::len).sum();
        assert_eq!(total, 400);
    }

    #[test]
    fn quatrocentas_pecas_pequenas_arranjam_validas_e_todas_entram() {
        // O caso que mais custava (peças de 20 a 80 mm): 400 entram, o arranjo é válido e não gasta
        // mais chapas que a guilhotina.
        let itens: Vec<Item> = (0..400)
            .map(|k| {
                item(
                    (20 + (k * 97) % 60) * MM,
                    (20 + (k * 61) % 60) * MM,
                    Orientacao::Livre,
                )
            })
            .collect();
        let (uc, ul, s) = (2730 * MM, 1830 * MM, 6 * MM + 500);
        let plano = arranjar(uc, ul, s, &itens).expect("cabe");
        assert!(conferir(uc, ul, s, &itens, &plano).is_ok());
        let g = empacotar(uc, ul, s, &itens).expect("cabe");
        assert!(plano.len() <= g.len());
    }

    #[test]
    fn acima_do_limite_de_combinacoes_o_arranjo_segue_valido_e_nao_gasta_mais_chapas() {
        // Acima de PECAS_PARA_TODAS_AS_COMBINACOES só a ordem por área roda: o arranjo continua
        // valido e nunca gasta mais chapas que a guilhotina.
        let n = PECAS_PARA_TODAS_AS_COMBINACOES as i64 + 60;
        let itens: Vec<Item> = (0..n)
            .map(|k| {
                item(
                    (150 + (k * 97) % 600) * MM,
                    (120 + (k * 61) % 400) * MM,
                    Orientacao::Livre,
                )
            })
            .collect();
        let (uc, ul, s) = (2730 * MM, 1830 * MM, 6 * MM);
        let plano = arranjar(uc, ul, s, &itens).expect("cabe");
        assert!(conferir(uc, ul, s, &itens, &plano).is_ok());
        let g = empacotar(uc, ul, s, &itens).expect("cabe");
        assert!(plano.len() <= g.len());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        /// Área útil, espaçamento e peças aleatórias: toda peça uma vez, dentro da área útil,
        /// separada das outras, com o veio, e nunca mais chapas que a guilhotina.
        #[test]
        fn arranjo_respeita_as_regras(
            uc in 300_000i64..3_100_000,
            ul in 300_000i64..2_200_000,
            s in 1i64..=50_000,
            partes in proptest::collection::vec(
                (1i64..3_200_000, 1i64..2_300_000, orientacao()), 0..40),
        ) {
            let itens: Vec<Item> = partes
                .iter()
                .map(|&(c, l, o)| Item { comprimento: c, largura: l, orientacao: o })
                .collect();
            let todos_cabem = itens.iter().all(|it| cabe(it, uc, ul));
            match arranjar(uc, ul, s, &itens) {
                Err(i) => {
                    prop_assert!(!todos_cabem);
                    prop_assert!(!cabe(&itens[i], uc, ul));
                }
                Ok(plano) => {
                    prop_assert!(todos_cabem);
                    conferir(uc, ul, s, &itens, &plano)?;
                    if let Ok(g) = empacotar(uc, ul, s, &itens) {
                        prop_assert!(plano.len() <= g.len());
                    }
                }
            }
        }
    }
}
