//! Segundo cálculo do plano de corte, com o `bin-packing` (`two-d`, `=0.9.1`).
//!
//! Depois do plano de hoje ([`crate::plano_corte::planejar`]), a biblioteca calcula outro arranjo das
//! mesmas peças. O plano usa esse só se gastar **menos chapas** que o de hoje e passar na conferência
//! ([`conferir_arranjo`]). No empate fica o de hoje. Se o cálculo novo falhar, der resultado inválido
//! ou entrar em pânico, fica o de hoje, e o motivo vai para as informações do plano ([`texto`]).
//!
//! Antes de calcular, três casos não rodam o cálculo novo: quando o de hoje já usa o mínimo possível
//! de chapas (nada a ganhar), quando a área útil é estreita (2 x espaço >= menor lado útil, que a
//! biblioteca não aceita: fica o de hoje, sem motivo), e quando o pedido passa de [`MAX_PECAS`] peças
//! ou de [`MAX_MEDIDAS`] medidas diferentes (`GrandeDemais`).
//!
//! Tudo em micrômetros e determinístico: a semente da biblioteca é fixa, e as peças de uma mesma
//! medida recebem os índices em ordem crescente.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use bin_packing::two_d::adaptive::{AdaptiveOptions2D, solve_2d_refined, solve_2d_restarted};
use bin_packing::two_d::{RectDemand2D, Sheet2D, TwoDOptions, TwoDProblem};
use modelo::Medida;

use crate::conferencia_do_plano::{DefeitoDoPlano, Regras, Separacao, conferir_arranjo};
use crate::plano_corte::{Colocada, Item, Orientacao};

/// Um arranjo: por chapa, as peças colocadas (os índices são os da lista de peças do material).
pub(crate) type Arranjo = Vec<Vec<Colocada>>;

/// Acima deste número de peças de um material, o segundo cálculo não roda.
pub(crate) const MAX_PECAS: usize = 4096;
/// Acima deste número de medidas diferentes de um material, o segundo cálculo não roda.
pub(crate) const MAX_MEDIDAS: usize = 128;

/// Por que o segundo cálculo não valeu.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Falha {
    /// A biblioteca deu erro, ou deixou peça de fora.
    Erro(String),
    /// A biblioteca deu um arranjo que a conferência recusa.
    Invalido(DefeitoDoPlano),
    /// A biblioteca entrou em pânico.
    Panico,
}

/// O motivo que vai para as informações do plano.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Motivo {
    /// Pedido grande demais: o segundo cálculo nem roda.
    GrandeDemais,
    /// O segundo cálculo rodou e não valeu.
    Falhou(Falha),
}

/// Fica com o de hoje, a não ser que o novo gaste MENOS chapas e passe no conferidor. Devolve o
/// arranjo escolhido e, quando algo impediu o segundo cálculo ou ele falhou, o motivo.
pub(crate) fn melhorar(
    regras: &Regras,
    itens: &[Item],
    hoje: Arranjo,
) -> (Arranjo, Option<Motivo>) {
    melhorar_com(regras, itens, hoje, calcular)
}

/// O mesmo, com o cálculo novo dado por fora (os testes simulam erro, pânico e arranjo errado).
fn melhorar_com(
    regras: &Regras,
    itens: &[Item],
    hoje: Arranjo,
    calcular: impl FnOnce(&Regras, &[Item]) -> Result<Arranjo, String>,
) -> (Arranjo, Option<Motivo>) {
    if hoje.len() <= minimo_de_chapas(regras, itens) {
        return (hoje, None);
    }
    // A biblioteca não aceita duas folgas no menor lado útil. Não é defeito do plano (a frase de falha
    // mandaria enviar ao suporte): fica o de hoje, sem motivo.
    if 2 * regras.espaco >= regras.util_c.min(regras.util_l) {
        return (hoje, None);
    }
    if itens.len() > MAX_PECAS || medidas_diferentes(itens) > MAX_MEDIDAS {
        return (hoje, Some(Motivo::GrandeDemais));
    }
    let novo = match catch_unwind(AssertUnwindSafe(|| calcular(regras, itens))) {
        Ok(Ok(novo)) => novo,
        Ok(Err(e)) => return (hoje, Some(Motivo::Falhou(Falha::Erro(e)))),
        Err(_) => return (hoje, Some(Motivo::Falhou(Falha::Panico))),
    };
    if let Err(defeito) = conferir_arranjo(regras, itens, &novo) {
        return (hoje, Some(Motivo::Falhou(Falha::Invalido(defeito))));
    }
    if novo.len() < hoje.len() {
        (novo, None)
    } else {
        (hoje, None)
    }
}

/// Menos chapas que isso é impossível: a área das peças não cabe em menos área útil. Área útil zero
/// não deixa peça nenhuma (o plano já sai com erro antes); aqui só evita a divisão por zero.
fn minimo_de_chapas(regras: &Regras, itens: &[Item]) -> usize {
    let area_util =
        u128::from(regras.util_c.unsigned_abs()) * u128::from(regras.util_l.unsigned_abs());
    if area_util == 0 {
        return 1;
    }
    let area_pecas: u128 = itens
        .iter()
        .map(|i| u128::from(i.comprimento.unsigned_abs()) * u128::from(i.largura.unsigned_abs()))
        .sum();
    usize::try_from(area_pecas.div_ceil(area_util))
        .unwrap_or(usize::MAX)
        .max(1)
}

/// Medida da peça no sentido da chapa, e se ela pode girar: (comprimento, largura, pode girar).
fn medida_da_peca(item: &Item) -> (i64, i64, bool) {
    match item.orientacao {
        Orientacao::Fixa { girada: false } => (item.comprimento, item.largura, false),
        Orientacao::Fixa { girada: true } => (item.largura, item.comprimento, false),
        Orientacao::Livre => (
            item.comprimento.max(item.largura),
            item.comprimento.min(item.largura),
            true,
        ),
    }
}

fn medidas_diferentes(itens: &[Item]) -> usize {
    itens
        .iter()
        .map(medida_da_peca)
        .collect::<BTreeSet<_>>()
        .len()
}

fn u32_de(valor: i64, o_que: &str) -> Result<u32, String> {
    u32::try_from(valor).map_err(|_| format!("{o_que} fora da faixa da biblioteca: {valor} µm"))
}

/// O segundo cálculo: o `bin-packing` com as peças agrupadas por medida (ver o módulo). `Err` quando a
/// biblioteca falha ou deixa peça de fora. Quem decide se vale é o [`melhorar_com`].
fn calcular(regras: &Regras, itens: &[Item]) -> Result<Arranjo, String> {
    let mut grupos: BTreeMap<(i64, i64, bool), Vec<usize>> = BTreeMap::new();
    for (indice, item) in itens.iter().enumerate() {
        grupos.entry(medida_da_peca(item)).or_default().push(indice);
    }
    let grupos: Vec<((i64, i64, bool), Vec<usize>)> = grupos.into_iter().collect();
    let mut demandas = Vec::with_capacity(grupos.len());
    for (n, ((w, h, pode_girar), indices)) in grupos.iter().enumerate() {
        demandas.push(RectDemand2D {
            name: n.to_string(),
            width: u32_de(*w, "medida de peça")?,
            height: u32_de(*h, "medida de peça")?,
            quantity: indices.len(),
            can_rotate: *pode_girar,
        });
    }
    let problema = TwoDProblem {
        sheets: vec![Sheet2D {
            name: "chapa".to_owned(),
            width: u32_de(regras.util_c, "área útil")?,
            height: u32_de(regras.util_l, "área útil")?,
            cost: 1.0,
            quantity: None,
            kerf: u32_de(regras.espaco, "espaço entre peças")?,
            edge_kerf_relief: false,
        }],
        demands: demandas,
    };
    let serra = regras.separacao == Separacao::Serra;
    let opcoes = AdaptiveOptions2D {
        solver: TwoDOptions {
            guillotine_required: serra,
            seed: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    let resposta = if serra {
        solve_2d_refined(problema, opcoes)
    } else {
        solve_2d_restarted(problema, opcoes)
    }
    .map_err(|e| e.to_string())?;
    let solucao = resposta.solution;
    if !solucao.unplaced.is_empty() {
        return Err(format!(
            "{} tipo(s) de peça ficaram de fora",
            solucao.unplaced.len()
        ));
    }
    // Cada peça da biblioteca volta para uma peça real: a próxima ainda livre do seu grupo, com as
    // peças de cada chapa ordenadas por (x, y). Assim peças iguais se distribuem por índice, sem
    // depender de quem a biblioteca chamou de quê.
    let mut proximo = vec![0usize; grupos.len()];
    let mut arranjo = Vec::with_capacity(solucao.layouts.len());
    for folha in &solucao.layouts {
        let mut colocacoes: Vec<_> = folha.placements.iter().collect();
        colocacoes.sort_by_key(|p| (p.x, p.y));
        let mut chapa = Vec::with_capacity(colocacoes.len());
        for p in colocacoes {
            let n: usize = p
                .name
                .parse()
                .map_err(|_| format!("nome de peça inválido: {}", p.name))?;
            let (_, indices) = grupos
                .get(n)
                .ok_or_else(|| format!("grupo {n} não existe"))?;
            let proximo_do_grupo = &mut proximo[n];
            let item = *indices
                .get(*proximo_do_grupo)
                .ok_or_else(|| format!("grupo {n} sem peças sobrando"))?;
            *proximo_do_grupo += 1;
            let (w, h) = (i64::from(p.width), i64::from(p.height));
            // O giro sai da medida da peça original. Nunca do campo `rotated` da biblioteca: ele é
            // relativo à medida que mandamos (maior, menor), não à peça, e giraria a furação.
            let girada = match itens[item].orientacao {
                Orientacao::Fixa { girada } => girada,
                Orientacao::Livre => (w, h) != (itens[item].comprimento, itens[item].largura),
            };
            chapa.push(Colocada {
                item,
                x: i64::from(p.x),
                y: i64::from(p.y),
                w,
                h,
                girada,
            });
        }
        arranjo.push(chapa);
    }
    Ok(arranjo)
}

/// A frase para o resumo e a tela. `espessura` sai pelo `Display` de [`Medida`], como nos resumos de hoje.
pub(crate) fn texto(motivo: &Motivo, material: &str, espessura: Medida) -> String {
    match motivo {
        Motivo::GrandeDemais => format!(
            "{material} {espessura}: pedido grande demais para o segundo cálculo do plano de corte (mais de {MAX_MEDIDAS} medidas diferentes ou de {MAX_PECAS} peças). O plano saiu só pelo cálculo de sempre."
        ),
        Motivo::Falhou(falha) => {
            // O detalhe (`Falha`) fica para teste e `Debug`; a frase não leva a mensagem da biblioteca.
            let causa = match falha {
                Falha::Erro(_) => "erro da biblioteca",
                Falha::Invalido(_) => "resultado recusado na conferência",
                Falha::Panico => "parou no meio",
            };
            format!(
                "{material} {espessura}: o segundo cálculo do plano de corte falhou ({causa}) e valeu o cálculo de sempre. Envie este projeto ao suporte."
            )
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::nesting::arranjar;
    use crate::plano_corte::{Orientacao, empacotar};

    const UC: i64 = 2_730_000;
    const UL: i64 = 1_820_000;
    const METRO: i64 = 1_000_000;
    const MM: i64 = 1_000;

    fn regras_da_serra() -> Regras {
        Regras {
            util_c: UC,
            util_l: UL,
            espaco: 4_000,
            separacao: Separacao::Serra,
        }
    }

    fn regras_da_fresa() -> Regras {
        Regras {
            util_c: UC,
            util_l: UL,
            espaco: 8_000,
            separacao: Separacao::Fresa,
        }
    }

    fn peca(comprimento: i64, largura: i64) -> Item {
        Item {
            comprimento,
            largura,
            orientacao: Orientacao::Livre,
        }
    }

    fn col(item: usize, x: i64, y: i64, w: i64, h: i64) -> Colocada {
        Colocada {
            item,
            x,
            y,
            w,
            h,
            girada: false,
        }
    }

    /// Cada peça numa chapa, na posição (0, 0).
    fn uma_por_chapa(n: usize) -> Arranjo {
        (0..n).map(|i| vec![col(i, 0, 0, METRO, METRO)]).collect()
    }

    /// O de hoje, pelo mesmo caminho de `planejar`: serra ou fresa.
    fn de_hoje(regras: &Regras, itens: &[Item]) -> Arranjo {
        match regras.separacao {
            Separacao::Serra => empacotar(regras.util_c, regras.util_l, regras.espaco, itens),
            Separacao::Fresa => arranjar(regras.util_c, regras.util_l, regras.espaco, itens),
        }
        .expect("o de hoje cabe")
    }

    /// Gerador de sorteio (xorshift), o mesmo do medidor: a mesma semente dá os mesmos pedidos.
    struct Sorteio(u64);

    impl Sorteio {
        /// Um número de `a` até `b`, inclusive.
        fn entre(&mut self, a: i64, b: i64) -> i64 {
            let s = &mut self.0;
            *s ^= *s << 13;
            *s ^= *s >> 7;
            *s ^= *s << 17;
            a + (*s % ((b - a + 1) as u64)) as i64
        }
    }

    /// Um pedido de `modulos` módulos. `tipo` 0: todas as peças livres; 1: todas com veio; 2: misto.
    fn pedido(g: &mut Sorteio, modulos: i64, tipo: i64) -> Vec<Item> {
        let mut itens = Vec::new();
        for _ in 0..modulos {
            let l = g.entre(300, 1200) * 1000;
            let a = [700, 720, 900, 2100, 2300][g.entre(0, 4) as usize] * 1000;
            let p = [350, 450, 550, 580][g.entre(0, 3) as usize] * 1000;
            let mut adiciona = |c: i64, w: i64, q: i64, v: i64| {
                let orientacao = match tipo {
                    0 => Orientacao::Livre,
                    1 => Orientacao::Fixa { girada: false },
                    _ => match v {
                        0 => Orientacao::Fixa { girada: false },
                        1 if c <= UL => Orientacao::Fixa { girada: true },
                        _ => Orientacao::Livre,
                    },
                };
                for _ in 0..q {
                    itens.push(Item {
                        comprimento: c,
                        largura: w,
                        orientacao,
                    });
                }
            };
            adiciona(a, p, 2, 0);
            adiciona(l - 30_000, p, 2, 1);
            let q = g.entre(1, 4);
            adiciona(l - 30_000, p - 20_000, q, 2);
            let np = if l > 600_000 { 2 } else { 1 };
            adiciona(a - 3_000, l / np - 3_000, np, 0);
            if g.entre(0, 2) == 0 {
                adiciona(l - 56_000, 160_000, 3, 2);
                adiciona(p - 50_000, 150_000, 6, 2);
            }
        }
        itens
    }

    fn geometria(arranjo: &Arranjo) -> BTreeSet<(usize, i64, i64, i64, i64)> {
        arranjo
            .iter()
            .enumerate()
            .flat_map(|(ci, chapa)| chapa.iter().map(move |c| (ci, c.x, c.y, c.w, c.h)))
            .collect()
    }

    // a. Simulados: o cálculo novo é dado por fora.

    #[test]
    fn menos_chapas_ganha() {
        let itens = [peca(METRO, METRO), peca(METRO, METRO)];
        let hoje = uma_por_chapa(2);
        let novo = vec![vec![
            col(0, 0, 0, METRO, METRO),
            col(1, METRO + 4_000, 0, METRO, METRO),
        ]];
        let (escolhido, motivo) =
            melhorar_com(&regras_da_serra(), &itens, hoje, |_, _| Ok(novo.clone()));
        assert_eq!(escolhido, novo);
        assert_eq!(motivo, None);
    }

    #[test]
    fn igual_fica_o_de_hoje_mesmo_com_arranjo_diferente() {
        let itens = [peca(METRO, METRO), peca(METRO, METRO)];
        let hoje = uma_por_chapa(2);
        let outro = vec![
            vec![col(1, 0, 0, METRO, METRO)],
            vec![col(0, 0, 0, METRO, METRO)],
        ];
        let (escolhido, motivo) = melhorar_com(&regras_da_serra(), &itens, hoje.clone(), |_, _| {
            Ok(outro.clone())
        });
        assert_eq!(escolhido, hoje);
        assert_eq!(motivo, None);
    }

    #[test]
    fn mais_chapas_fica_o_de_hoje() {
        let itens = [peca(METRO, METRO), peca(METRO, METRO), peca(METRO, METRO)];
        let hoje = vec![
            vec![
                col(0, 0, 0, METRO, METRO),
                col(1, METRO + 4_000, 0, METRO, METRO),
            ],
            vec![col(2, 0, 0, METRO, METRO)],
        ];
        let mais = uma_por_chapa(3);
        let (escolhido, motivo) = melhorar_com(&regras_da_serra(), &itens, hoje.clone(), |_, _| {
            Ok(mais.clone())
        });
        assert_eq!(escolhido, hoje);
        assert_eq!(motivo, None);
    }

    #[test]
    fn erro_pede_o_de_hoje_com_o_motivo() {
        let itens = [peca(METRO, METRO), peca(METRO, METRO)];
        let hoje = uma_por_chapa(2);
        let (escolhido, motivo) = melhorar_com(&regras_da_serra(), &itens, hoje.clone(), |_, _| {
            Err("de teste".to_owned())
        });
        assert_eq!(escolhido, hoje);
        assert_eq!(
            motivo,
            Some(Motivo::Falhou(Falha::Erro("de teste".to_owned())))
        );
    }

    #[test]
    fn panico_pede_o_de_hoje_com_o_motivo() {
        let itens = [peca(METRO, METRO), peca(METRO, METRO)];
        let hoje = uma_por_chapa(2);
        let (escolhido, motivo) = melhorar_com(&regras_da_serra(), &itens, hoje.clone(), |_, _| {
            panic!("de teste")
        });
        assert_eq!(escolhido, hoje);
        assert_eq!(motivo, Some(Motivo::Falhou(Falha::Panico)));
    }

    #[test]
    fn arranjo_invalido_pede_o_de_hoje_mesmo_com_menos_chapas() {
        // Duas peças a 3.999 µm uma da outra, com a serra de 4.000 µm: a conferência recusa.
        // Sem a conferência, o arranjo de uma chapa só ganharia.
        let itens = [peca(METRO, METRO), peca(METRO, METRO)];
        let hoje = uma_por_chapa(2);
        let invalido = vec![vec![
            col(0, 0, 0, METRO, METRO),
            col(1, METRO + 3_999, 0, METRO, METRO),
        ]];
        let (escolhido, motivo) = melhorar_com(&regras_da_serra(), &itens, hoje.clone(), |_, _| {
            Ok(invalido.clone())
        });
        assert_eq!(escolhido, hoje);
        assert_eq!(
            motivo,
            Some(Motivo::Falhou(Falha::Invalido(
                DefeitoDoPlano::PecasPertoDemais { a: 0, b: 1 }
            )))
        );
    }

    #[test]
    fn no_minimo_possivel_nao_calcula() {
        let itens = [peca(METRO, METRO), peca(METRO, METRO)];
        let uma = vec![vec![
            col(0, 0, 0, METRO, METRO),
            col(1, METRO + 4_000, 0, METRO, METRO),
        ]];
        let (escolhido, motivo) = melhorar_com(&regras_da_serra(), &itens, uma.clone(), |_, _| {
            panic!("não devia calcular")
        });
        assert_eq!(escolhido, uma);
        assert_eq!(motivo, None);
        let (vazio, motivo) = melhorar_com(&regras_da_serra(), &[], Vec::new(), |_, _| {
            panic!("não devia calcular")
        });
        assert!(vazio.is_empty());
        assert_eq!(motivo, None);
    }

    #[test]
    fn medidas_no_limite() {
        // 129 medidas diferentes passam do limite; 128 não. O de hoje tem uma peça por chapa.
        let grande: Vec<Item> = (0..129).map(|i| peca(METRO + i * MM, METRO)).collect();
        let (escolhido, motivo) =
            melhorar_com(&regras_da_serra(), &grande, uma_por_chapa(129), |_, _| {
                panic!("não devia calcular")
            });
        assert_eq!(escolhido.len(), 129);
        assert_eq!(motivo, Some(Motivo::GrandeDemais));
        let no_limite: Vec<Item> = (0..128).map(|i| peca(METRO + i * MM, METRO)).collect();
        let (_, motivo) = melhorar_com(
            &regras_da_serra(),
            &no_limite,
            uma_por_chapa(128),
            |_, _| Err("de teste".to_owned()),
        );
        assert_eq!(
            motivo,
            Some(Motivo::Falhou(Falha::Erro("de teste".to_owned())))
        );
    }

    #[test]
    fn pecas_no_limite() {
        // 4.097 peças iguais passam do limite; 4.096 não.
        let igual = peca(100_000, 100_000);
        let (_, motivo) = melhorar_com(
            &regras_da_serra(),
            &vec![igual; 4_097],
            (0..4_097)
                .map(|i| vec![col(i, 0, 0, 100_000, 100_000)])
                .collect(),
            |_, _| panic!("não devia calcular"),
        );
        assert_eq!(motivo, Some(Motivo::GrandeDemais));
        let (_, motivo) = melhorar_com(
            &regras_da_serra(),
            &vec![igual; 4_096],
            (0..4_096)
                .map(|i| vec![col(i, 0, 0, 100_000, 100_000)])
                .collect(),
            |_, _| Err("de teste".to_owned()),
        );
        assert_eq!(
            motivo,
            Some(Motivo::Falhou(Falha::Erro("de teste".to_owned())))
        );
    }

    // h. Área útil estreita: a biblioteca não aceita duas folgas no menor lado, então não calcula.

    #[test]
    fn duas_folgas_no_menor_lado_nao_calculam() {
        // Útil de 120 mm de largura e espaço de 62 mm: 2 x 62 >= 120. Não calcula e fica o de hoje, sem motivo.
        let itens = [peca(100 * MM, 100 * MM), peca(100 * MM, 100 * MM)];
        let hoje = uma_por_chapa(2);
        let estreita = Regras {
            util_c: UC,
            util_l: 120 * MM,
            espaco: 62 * MM,
            separacao: Separacao::Serra,
        };
        let (escolhido, motivo) = melhorar_com(&estreita, &itens, hoje.clone(), |_, _| {
            panic!("não devia calcular")
        });
        assert_eq!(escolhido, hoje);
        assert_eq!(motivo, None);
    }

    #[test]
    fn um_mm_a_mais_no_menor_lado_calcula() {
        // Útil de 121 mm de largura e espaço de 60 mm: 2 x 60 < 121. Calcula (a chamada dada por fora dá erro).
        let itens = [peca(100 * MM, 100 * MM), peca(100 * MM, 100 * MM)];
        let hoje = uma_por_chapa(2);
        let larga = Regras {
            util_c: UC,
            util_l: 121 * MM,
            espaco: 60 * MM,
            separacao: Separacao::Serra,
        };
        let (escolhido, motivo) = melhorar_com(&larga, &itens, hoje.clone(), |_, _| {
            Err("de teste".to_owned())
        });
        assert_eq!(escolhido, hoje);
        assert_eq!(
            motivo,
            Some(Motivo::Falhou(Falha::Erro("de teste".to_owned())))
        );
    }

    #[test]
    fn espaco_zero_a_biblioteca_calcula_e_passa_na_conferencia() {
        let mut g = Sorteio(0x1234567);
        let itens = pedido(&mut g, 2, 0);
        for separacao in [Separacao::Serra, Separacao::Fresa] {
            let regras = Regras {
                util_c: UC,
                util_l: UL,
                espaco: 0,
                separacao,
            };
            let arranjo = calcular(&regras, &itens).expect("calcula");
            assert!(
                conferir_arranjo(&regras, &itens, &arranjo).is_ok(),
                "{separacao:?}"
            );
        }
    }

    // b. A biblioteca de verdade, nos 24 pedidos.

    #[test]
    fn a_biblioteca_nunca_usa_mais_chapas_e_passa_na_conferencia() {
        let mut g = Sorteio(0x1234567);
        let (mut soma_hoje, mut soma_escolhido) = (0usize, 0usize);
        for c in 0..24i64 {
            let itens = pedido(&mut g, [2, 4, 8, 14][(c % 4) as usize], c % 3);
            for regras in [regras_da_serra(), regras_da_fresa()] {
                let hoje = de_hoje(&regras, &itens);
                let (escolhido, motivo) = melhorar(&regras, &itens, hoje.clone());
                assert_eq!(motivo, None, "pedido {c}, {:?}", regras.separacao);
                assert!(escolhido.len() <= hoje.len(), "pedido {c}");
                assert!(
                    conferir_arranjo(&regras, &itens, &escolhido).is_ok(),
                    "pedido {c}, {:?}",
                    regras.separacao
                );
                if regras.separacao == Separacao::Serra {
                    soma_hoje += hoje.len();
                    soma_escolhido += escolhido.len();
                }
            }
        }
        assert!(
            soma_escolhido < soma_hoje,
            "serra: {soma_escolhido} chapas, hoje {soma_hoje}"
        );
    }

    // c. Repetição e ordem da lista.

    #[test]
    fn o_calculo_repete_igual_e_nao_depende_da_ordem_da_lista() {
        let mut g = Sorteio(0x1234567);
        let itens = pedido(&mut g, 8, 2);
        for regras in [regras_da_serra(), regras_da_fresa()] {
            let primeiro = calcular(&regras, &itens).expect("calcula");
            let segundo = calcular(&regras, &itens).expect("calcula");
            assert_eq!(primeiro, segundo);
            let invertida: Vec<Item> = itens.iter().rev().copied().collect();
            let com_a_lista_invertida = calcular(&regras, &invertida).expect("calcula");
            assert_eq!(geometria(&primeiro), geometria(&com_a_lista_invertida));
        }
    }

    // e. Giro: o da peça, não o campo `rotated` da biblioteca.

    #[test]
    fn o_giro_bate_com_a_medida_de_cada_peca() {
        let itens = [
            Item {
                comprimento: 600 * MM,
                largura: 300 * MM,
                orientacao: Orientacao::Livre,
            },
            Item {
                comprimento: 300 * MM,
                largura: 600 * MM,
                orientacao: Orientacao::Livre,
            },
            Item {
                comprimento: 400 * MM,
                largura: 200 * MM,
                orientacao: Orientacao::Fixa { girada: true },
            },
            Item {
                comprimento: 500 * MM,
                largura: 500 * MM,
                orientacao: Orientacao::Livre,
            },
            Item {
                comprimento: 450 * MM,
                largura: 450 * MM,
                orientacao: Orientacao::Fixa { girada: true },
            },
        ];
        for regras in [regras_da_serra(), regras_da_fresa()] {
            let arranjo = calcular(&regras, &itens).expect("calcula");
            let colocadas: Vec<&Colocada> = arranjo.iter().flatten().collect();
            assert_eq!(colocadas.len(), itens.len());
            let quadrada = colocadas
                .iter()
                .find(|c| c.item == 3)
                .expect("a quadrada livre");
            assert!(!quadrada.girada, "a quadrada livre não gira");
            for c in colocadas {
                let it = itens[c.item];
                let (w, h) = if c.girada {
                    (it.largura, it.comprimento)
                } else {
                    (it.comprimento, it.largura)
                };
                assert_eq!((c.w, c.h), (w, h), "peça {}", c.item);
                if let Orientacao::Fixa { girada } = it.orientacao {
                    assert_eq!(c.girada, girada, "peça {}", c.item);
                }
            }
        }
    }

    // f. As frases.

    #[test]
    fn as_quatro_frases() {
        let esp = Medida::de_mm(18.0).expect("medida");
        assert_eq!(
            texto(&Motivo::GrandeDemais, "MDF", esp),
            "MDF 18 mm: pedido grande demais para o segundo cálculo do plano de corte (mais de 128 medidas diferentes ou de 4096 peças). O plano saiu só pelo cálculo de sempre."
        );
        assert_eq!(
            texto(&Motivo::Falhou(Falha::Erro("de teste".into())), "MDF", esp),
            "MDF 18 mm: o segundo cálculo do plano de corte falhou (erro da biblioteca) e valeu o cálculo de sempre. Envie este projeto ao suporte."
        );
        assert_eq!(
            texto(
                &Motivo::Falhou(Falha::Invalido(DefeitoDoPlano::PecasPertoDemais {
                    a: 0,
                    b: 1
                })),
                "MDF",
                esp
            ),
            "MDF 18 mm: o segundo cálculo do plano de corte falhou (resultado recusado na conferência) e valeu o cálculo de sempre. Envie este projeto ao suporte."
        );
        assert_eq!(
            texto(&Motivo::Falhou(Falha::Panico), "MDF", esp),
            "MDF 18 mm: o segundo cálculo do plano de corte falhou (parou no meio) e valeu o cálculo de sempre. Envie este projeto ao suporte."
        );
    }

    // d. Arranjo esperado guardado: o pedido 18 (serra, 8 módulos, tipo 0), que a biblioteca
    // faz em 7 chapas. Com outra semente o arranjo muda e este teste falha.

    const CHAPAS_GUARDADAS: usize = 7;
    const ARRANJO_GUARDADO: [(i64, i64, i64, i64); 78] = [
        (0, 0, 580000, 842000),
        (0, 908000, 450000, 897000),
        (454000, 908000, 430000, 872000),
        (584000, 0, 897000, 450000),
        (584000, 454000, 872000, 450000),
        (888000, 908000, 897000, 430000),
        (888000, 1342000, 897000, 430000),
        (1460000, 454000, 897000, 430000),
        (1485000, 0, 872000, 450000),
        (1789000, 908000, 550000, 700000),
        (1789000, 1612000, 530000, 150000),
        (2343000, 908000, 350500, 697000),
        (2361000, 0, 350000, 900000),
        (0, 0, 2297000, 448000),
        (0, 452000, 1117000, 160000),
        (0, 616000, 1143000, 580000),
        (0, 1200000, 1143000, 580000),
        (1121000, 452000, 1117000, 160000),
        (1147000, 616000, 560000, 1143000),
        (1711000, 616000, 441000, 897000),
        (2156000, 616000, 560000, 1143000),
        (2301000, 0, 398000, 530000),
        (0, 0, 2300000, 450000),
        (0, 454000, 2297000, 460500),
        (0, 918500, 2300000, 450000),
        (0, 1372500, 550000, 398000),
        (554000, 1372500, 550000, 398000),
        (1108000, 1372500, 580000, 414000),
        (1692000, 1372500, 560000, 414000),
        (2304000, 0, 425000, 697000),
        (2304000, 918500, 350500, 697000),
        (0, 0, 583500, 717000),
        (0, 724000, 583500, 717000),
        (0, 1445000, 603000, 350000),
        (587500, 0, 350000, 603000),
        (587500, 724000, 550000, 700000),
        (607000, 1445000, 530000, 150000),
        (607000, 1599000, 530000, 150000),
        (941500, 0, 580000, 720000),
        (1141500, 724000, 580000, 720000),
        (1141500, 1448000, 530000, 150000),
        (1141500, 1602000, 1117000, 160000),
        (1525500, 0, 580000, 720000),
        (1725500, 724000, 560000, 842000),
        (2109500, 0, 580000, 720000),
        (2289500, 724000, 430000, 872000),
        (0, 0, 560000, 1143000),
        (0, 1148000, 900000, 580000),
        (564000, 0, 842000, 560000),
        (564000, 564000, 842000, 560000),
        (904000, 1148000, 897000, 313500),
        (904000, 1465500, 897000, 313500),
        (1410000, 0, 433000, 717000),
        (1805000, 1148000, 900000, 580000),
        (1847000, 0, 842000, 560000),
        (1847000, 564000, 842000, 580000),
        (0, 0, 2300000, 450000),
        (0, 454000, 2297000, 460500),
        (0, 918500, 872000, 430000),
        (0, 1358000, 2300000, 450000),
        (876000, 918500, 717000, 433000),
        (1597000, 918500, 677000, 430000),
        (2301000, 454000, 350000, 900000),
        (0, 0, 2297000, 448000),
        (0, 452000, 450000, 677000),
        (0, 1133000, 450000, 677000),
        (454000, 452000, 330000, 603000),
        (454000, 1133000, 330000, 603000),
        (788000, 452000, 330000, 603000),
        (788000, 1133000, 150000, 530000),
        (942000, 1133000, 150000, 530000),
        (1096000, 1133000, 430000, 677000),
        (1122000, 452000, 700000, 450000),
        (1530000, 1133000, 700000, 450000),
        (1826000, 452000, 430000, 677000),
        (2301000, 0, 398000, 530000),
        (2301000, 534000, 330000, 603000),
        (2301000, 1141000, 414000, 580000),
    ];

    #[test]
    fn arranjo_guardado_com_semente_1() {
        let mut g = Sorteio(0x1234567);
        let mut itens = Vec::new();
        for c in 0..=18i64 {
            itens = pedido(&mut g, [2, 4, 8, 14][(c % 4) as usize], c % 3);
        }
        let arranjo = calcular(&regras_da_serra(), &itens).expect("calcula");
        assert_eq!(arranjo.len(), CHAPAS_GUARDADAS);
        let obtido: Vec<(i64, i64, i64, i64)> = arranjo
            .iter()
            .flatten()
            .map(|c| (c.x, c.y, c.w, c.h))
            .collect();
        assert_eq!(obtido, ARRANJO_GUARDADO.to_vec());
    }

    // d2. Arranjo esperado guardado na fresa: o pedido 8 (15 peças, tipo 2). A serra não ganha nele; a
    // fresa faz 2 chapas e o de hoje faz 3. Com outra semente, ou com guilhotina na fresa, o arranjo muda.

    const CHAPAS_GUARDADAS_FRESA: usize = 2;
    const ARRANJO_GUARDADO_FRESA: [(i64, i64, i64, i64); 15] = [
        (0, 0, 2100000, 450000),
        (0, 458000, 2100000, 450000),
        (0, 916000, 2097000, 525500),
        (0, 1449500, 943000, 330000),
        (951000, 1449500, 720000, 350000),
        (1679000, 1449500, 720000, 350000),
        (2108000, 0, 450000, 1027000),
        (0, 0, 350000, 943000),
        (0, 1035000, 2097000, 525500),
        (358000, 0, 450000, 1027000),
        (816000, 0, 350000, 943000),
        (1174000, 0, 717000, 483500),
        (1174000, 491500, 1027000, 430000),
        (1899000, 0, 717000, 483500),
        (2209000, 491500, 430000, 1027000),
    ];

    #[test]
    fn arranjo_guardado_fresa_com_semente_1() {
        let mut g = Sorteio(0x1234567);
        let mut itens = Vec::new();
        for c in 0..=8i64 {
            itens = pedido(&mut g, [2, 4, 8, 14][(c % 4) as usize], c % 3);
        }
        let regras = regras_da_fresa();
        let hoje = de_hoje(&regras, &itens);
        let arranjo = calcular(&regras, &itens).expect("calcula");
        assert!(
            arranjo.len() < hoje.len(),
            "{} chapas, o de hoje dá {}",
            arranjo.len(),
            hoje.len()
        );
        assert!(conferir_arranjo(&regras, &itens, &arranjo).is_ok());
        assert_eq!(arranjo.len(), CHAPAS_GUARDADAS_FRESA);
        let obtido: Vec<(i64, i64, i64, i64)> = arranjo
            .iter()
            .flatten()
            .map(|c| (c.x, c.y, c.w, c.h))
            .collect();
        assert_eq!(obtido, ARRANJO_GUARDADO_FRESA.to_vec());
    }
}
