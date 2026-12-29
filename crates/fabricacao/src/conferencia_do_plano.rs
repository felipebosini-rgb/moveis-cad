//! Conferência do plano de corte: confere um plano pronto sem usar o código que o calculou.
//!
//! Não calcula plano e não muda o que o plano diz. Só confere que cada peça está numa chapa uma
//! vez, com a medida e o giro do cadastro, dentro da área útil, separada das outras pelo espaço
//! da serra ou da fresa e, na serra, cortada de ponta a ponta. Também confere que as chapas de
//! um mesmo material são iguais e que cada peça leva o número que tem na lista. Conta as chapas
//! com tira fina (que nunca recusa). Tudo em micrômetros.

use std::fmt;

use modelo::{Id, Material, Medida};

use crate::peca::PecaFabricacao;
use crate::plano_corte::{Colocada, Item, Orientacao, Plano, orientacao_do_veio};

/// O que a conferência conta num plano que passou.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conferencia {
    pub chapas: usize,
    pub pecas: usize,
    pub chapas_com_tira_fina: usize,
}

/// O primeiro defeito achado no plano. Os campos `chapa` e `item` são índices a partir de 0 (a
/// chapa na lista `plano.chapas`, a peça na lista de peças); o texto conta a chapa a partir de 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefeitoDoPlano {
    ChapaVazia { chapa: usize },
    ChapaDiferente { chapa: usize },
    PecaInexistente { chapa: usize, item: usize },
    NumeroTrocado { item: usize },
    PecaRepetida { item: usize },
    PecaFaltando { item: usize },
    MedidaErrada { item: usize },
    GiroContraOVeio { item: usize },
    ForaDaAreaUtil { item: usize },
    PecasPertoDemais { a: usize, b: usize },
    SemCorteDePontaAPonta { chapa: usize },
}

impl fmt::Display for DefeitoDoPlano {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DefeitoDoPlano::ChapaVazia { chapa } => {
                write!(f, "a chapa {} do plano não tem peça nenhuma", chapa + 1)
            }
            DefeitoDoPlano::ChapaDiferente { chapa } => write!(
                f,
                "a chapa {} tem área útil ou veio diferente das outras do mesmo material",
                chapa + 1
            ),
            DefeitoDoPlano::PecaInexistente { chapa, .. } => write!(
                f,
                "a chapa {} traz uma peça que não é deste material ou não está na lista",
                chapa + 1
            ),
            DefeitoDoPlano::NumeroTrocado { item } => {
                write!(f, "a peça {item} está no plano com o número de outra")
            }
            DefeitoDoPlano::PecaRepetida { item } => {
                write!(f, "a peça {item} aparece mais de uma vez no plano")
            }
            DefeitoDoPlano::PecaFaltando { item } => {
                write!(f, "a peça {item} não aparece em nenhuma chapa do plano")
            }
            DefeitoDoPlano::MedidaErrada { item } => write!(
                f,
                "a peça {item} está no plano com medida diferente da medida de corte"
            ),
            DefeitoDoPlano::GiroContraOVeio { item } => {
                write!(f, "a peça {item} está girada contra o veio do cadastro")
            }
            DefeitoDoPlano::ForaDaAreaUtil { item } => {
                write!(f, "a peça {item} passa da área útil da chapa")
            }
            DefeitoDoPlano::PecasPertoDemais { a, b } => write!(
                f,
                "as peças {a} e {b} estão mais perto que o espaço da serra ou da fresa"
            ),
            DefeitoDoPlano::SemCorteDePontaAPonta { chapa } => write!(
                f,
                "a chapa {} tem peças que não se separam por corte de ponta a ponta",
                chapa + 1
            ),
        }
    }
}

impl std::error::Error for DefeitoDoPlano {}

/// Como as peças são separadas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Separacao {
    Serra,
    Fresa,
}

/// As regras de uma chapa: área útil, espaço entre peças e o tipo de separação.
pub(crate) struct Regras {
    pub util_c: i64,
    pub util_l: i64,
    pub espaco: i64,
    pub separacao: Separacao,
}

/// Uma caixa (ou uma região) em micrômetros: (x0, y0, x1, y1).
type Caixa = (i64, i64, i64, i64);

fn caixa(c: &Colocada) -> Caixa {
    (c.x, c.y, c.x + c.w, c.y + c.h)
}

/// Início e fim da caixa no eixo x (`true`) ou no eixo y (`false`).
fn faixa(c: &Caixa, x: bool) -> (i64, i64) {
    if x { (c.0, c.2) } else { (c.1, c.3) }
}

fn separadas(a: &Colocada, b: &Colocada, espaco: i64) -> bool {
    a.x + a.w + espaco <= b.x
        || b.x + b.w + espaco <= a.x
        || a.y + a.h + espaco <= b.y
        || b.y + b.h + espaco <= a.y
}

/// Separa as caixas em grupos por um eixo: ordena pelo início e abre grupo novo quando o início
/// é maior ou igual ao maior fim até ali mais o espaço. Um grupo só quer dizer que o eixo não
/// separa.
fn grupos_por_eixo(caixas: &[Caixa], x: bool, espaco: i64) -> Vec<Vec<Caixa>> {
    let mut ordem = caixas.to_vec();
    ordem.sort_by_key(|c| faixa(c, x).0);
    let mut grupos: Vec<Vec<Caixa>> = Vec::new();
    let mut maior_fim = i64::MIN;
    for c in ordem {
        let (ini, fim) = faixa(&c, x);
        let abre_grupo = grupos.is_empty() || ini >= maior_fim + espaco;
        if abre_grupo {
            grupos.push(Vec::new());
        }
        if let Some(g) = grupos.last_mut() {
            g.push(c);
        }
        maior_fim = maior_fim.max(fim);
    }
    grupos
}

/// Guilhotina: as caixas se separam por um corte reto (no x ou no y) em grupos que são
/// guilhotina de novo, até uma peça por grupo.
fn guilhotina(caixas: &[Caixa], espaco: i64) -> bool {
    if caixas.len() <= 1 {
        return true;
    }
    for x in [true, false] {
        let grupos = grupos_por_eixo(caixas, x, espaco);
        if grupos.len() > 1 {
            return grupos.iter().all(|g| guilhotina(g, espaco));
        }
    }
    false
}

/// Há tira fina colada numa peça: a sobra entre a peça e um lado da região é maior que 0 e menor
/// que o espaço, e esse lado não é a borda da área útil (`util` = área útil). A região começa na
/// área útil; ao separar em grupos, cada grupo fica com a sua parte da região.
fn tem_tira(caixas: &[Caixa], regiao: Caixa, espaco: i64, util: (i64, i64)) -> bool {
    if caixas.is_empty() {
        return false;
    }
    if caixas.len() > 1 {
        for x in [true, false] {
            let grupos = grupos_por_eixo(caixas, x, espaco);
            if grupos.len() > 1 {
                let fim_da_regiao = if x { regiao.2 } else { regiao.3 };
                let mut inicio = if x { regiao.0 } else { regiao.1 };
                let ultimo = grupos.len() - 1;
                for (i, g) in grupos.iter().enumerate() {
                    let fim = if i == ultimo {
                        fim_da_regiao
                    } else {
                        g.iter().map(|c| faixa(c, x).1).max().unwrap_or(inicio)
                    };
                    let sub = if x {
                        (inicio, regiao.1, fim, regiao.3)
                    } else {
                        (regiao.0, inicio, regiao.2, fim)
                    };
                    if tem_tira(g, sub, espaco, util) {
                        return true;
                    }
                    inicio = fim + espaco;
                }
                return false;
            }
        }
    }
    // Uma peça (ou um grupo que não se separa mais): a sobra até cada lado da região.
    let x0 = caixas.iter().map(|c| c.0).min().unwrap_or(regiao.0);
    let y0 = caixas.iter().map(|c| c.1).min().unwrap_or(regiao.1);
    let x1 = caixas.iter().map(|c| c.2).max().unwrap_or(regiao.2);
    let y1 = caixas.iter().map(|c| c.3).max().unwrap_or(regiao.3);
    let ruim =
        |sobra: i64, borda_da_area_util: bool| sobra > 0 && sobra < espaco && !borda_da_area_util;
    ruim(x0 - regiao.0, regiao.0 == 0)
        || ruim(y0 - regiao.1, regiao.1 == 0)
        || ruim(regiao.2 - x1, regiao.2 == util.0)
        || ruim(regiao.3 - y1, regiao.3 == util.1)
}

/// Confere um arranjo de uma só lista de peças (um material e uma espessura). `itens` são as
/// peças como o plano as recebeu, e `chapas` são as chapas com as peças colocadas.
pub(crate) fn conferir_arranjo(
    r: &Regras,
    itens: &[Item],
    chapas: &[Vec<Colocada>],
) -> Result<Conferencia, DefeitoDoPlano> {
    let mut vistos = vec![false; itens.len()];
    for (ci, chapa) in chapas.iter().enumerate() {
        if chapa.is_empty() {
            return Err(DefeitoDoPlano::ChapaVazia { chapa: ci });
        }
        for c in chapa {
            let item = c.item;
            let Some(it) = itens.get(item) else {
                return Err(DefeitoDoPlano::PecaInexistente { chapa: ci, item });
            };
            if vistos[item] {
                return Err(DefeitoDoPlano::PecaRepetida { item });
            }
            vistos[item] = true;
            let (w, h) = if c.girada {
                (it.largura, it.comprimento)
            } else {
                (it.comprimento, it.largura)
            };
            if (c.w, c.h) != (w, h) {
                return Err(DefeitoDoPlano::MedidaErrada { item });
            }
            if let Orientacao::Fixa { girada } = it.orientacao
                && girada != c.girada
            {
                return Err(DefeitoDoPlano::GiroContraOVeio { item });
            }
            // Comparado com a folga da área útil, não com a soma: x ou y perto de i64::MAX não
            // pode estourar a conta.
            if c.x < 0 || c.y < 0 || c.x > r.util_c - c.w || c.y > r.util_l - c.h {
                return Err(DefeitoDoPlano::ForaDaAreaUtil { item });
            }
        }
    }
    if let Some(item) = vistos.iter().position(|v| !v) {
        return Err(DefeitoDoPlano::PecaFaltando { item });
    }
    for chapa in chapas {
        for (i, a) in chapa.iter().enumerate() {
            for b in &chapa[i + 1..] {
                if !separadas(a, b, r.espaco) {
                    return Err(DefeitoDoPlano::PecasPertoDemais {
                        a: a.item,
                        b: b.item,
                    });
                }
            }
        }
    }
    let mut com_tira_fina = 0;
    if r.separacao == Separacao::Serra {
        for (ci, chapa) in chapas.iter().enumerate() {
            let caixas: Vec<Caixa> = chapa.iter().map(caixa).collect();
            if !guilhotina(&caixas, r.espaco) {
                return Err(DefeitoDoPlano::SemCorteDePontaAPonta { chapa: ci });
            }
        }
        for chapa in chapas {
            let caixas: Vec<Caixa> = chapa.iter().map(caixa).collect();
            let regiao = (0, 0, r.util_c, r.util_l);
            if tem_tira(&caixas, regiao, r.espaco, (r.util_c, r.util_l)) {
                com_tira_fina += 1;
            }
        }
    }
    Ok(Conferencia {
        chapas: chapas.len(),
        pecas: chapas.iter().map(Vec::len).sum(),
        chapas_com_tira_fina: com_tira_fina,
    })
}

/// Troca os índices locais de um grupo (material e espessura) pelos da lista de peças e da lista
/// de chapas do plano.
fn traduzir(d: DefeitoDoPlano, globais: &[usize], chapas: &[usize]) -> DefeitoDoPlano {
    // Os índices locais sempre existem: `conferir_plano` recusa antes o que não tem peça no grupo.
    let peca = |i: usize| globais.get(i).copied().unwrap_or(i);
    let chapa = |i: usize| chapas.get(i).copied().unwrap_or(i);
    match d {
        DefeitoDoPlano::ChapaVazia { chapa: c } => DefeitoDoPlano::ChapaVazia { chapa: chapa(c) },
        DefeitoDoPlano::SemCorteDePontaAPonta { chapa: c } => {
            DefeitoDoPlano::SemCorteDePontaAPonta { chapa: chapa(c) }
        }
        DefeitoDoPlano::PecaInexistente { chapa: c, item } => DefeitoDoPlano::PecaInexistente {
            chapa: chapa(c),
            item: peca(item),
        },
        DefeitoDoPlano::PecaRepetida { item } => DefeitoDoPlano::PecaRepetida { item: peca(item) },
        DefeitoDoPlano::PecaFaltando { item } => DefeitoDoPlano::PecaFaltando { item: peca(item) },
        DefeitoDoPlano::MedidaErrada { item } => DefeitoDoPlano::MedidaErrada { item: peca(item) },
        DefeitoDoPlano::GiroContraOVeio { item } => {
            DefeitoDoPlano::GiroContraOVeio { item: peca(item) }
        }
        DefeitoDoPlano::ForaDaAreaUtil { item } => {
            DefeitoDoPlano::ForaDaAreaUtil { item: peca(item) }
        }
        DefeitoDoPlano::PecasPertoDemais { a, b } => DefeitoDoPlano::PecasPertoDemais {
            a: peca(a),
            b: peca(b),
        },
        // Estes dois já saem com o índice global, de `conferir_plano`.
        outro @ (DefeitoDoPlano::ChapaDiferente { .. } | DefeitoDoPlano::NumeroTrocado { .. }) => {
            outro
        }
    }
}

/// Confere um plano pronto, por material e espessura. `pecas` é a mesma lista dada a `planejar`.
/// Não muda o plano: só diz se ele está certo e conta o que tem.
pub fn conferir_plano(
    plano: &Plano,
    pecas: &[PecaFabricacao],
) -> Result<Conferencia, DefeitoDoPlano> {
    let (separacao, espaco) = match plano.nesting {
        Some(n) => (
            Separacao::Fresa,
            i64::from(n.diametro_da_fresa.um()) + i64::from(n.folga.um()),
        ),
        None => (Separacao::Serra, i64::from(plano.serra.um())),
    };
    let mut chaves: Vec<(Id<Material>, Medida)> = Vec::new();
    let das_chapas = plano.chapas.iter().map(|c| (c.material, c.espessura));
    let das_pecas = pecas.iter().map(|p| (p.material, p.espessura));
    for k in das_chapas.chain(das_pecas) {
        if !chaves.contains(&k) {
            chaves.push(k);
        }
    }

    let mut total = Conferencia::default();
    for chave in chaves {
        let chapas_do_grupo: Vec<usize> = (0..plano.chapas.len())
            .filter(|&i| (plano.chapas[i].material, plano.chapas[i].espessura) == chave)
            .collect();
        let globais: Vec<usize> = (0..pecas.len())
            .filter(|&i| (pecas[i].material, pecas[i].espessura) == chave)
            .collect();
        let (util_c, util_l, tem_veio) = match chapas_do_grupo.first() {
            Some(&i) => {
                let c = &plano.chapas[i];
                (c.util_comprimento.um(), c.util_largura.um(), c.tem_veio)
            }
            None => (0, 0, false),
        };
        // As chapas do mesmo material têm de ser a mesma chapa: área útil e veio.
        if let Some(&primeira) = chapas_do_grupo.first() {
            for &gc in chapas_do_grupo.iter().skip(1) {
                let (p, c) = (&plano.chapas[primeira], &plano.chapas[gc]);
                if c.util_comprimento != p.util_comprimento
                    || c.util_largura != p.util_largura
                    || c.tem_veio != p.tem_veio
                {
                    return Err(DefeitoDoPlano::ChapaDiferente { chapa: gc });
                }
            }
        }
        let itens: Vec<Item> = globais
            .iter()
            .map(|&i| {
                let p = &pecas[i];
                Item {
                    comprimento: i64::from(p.comprimento_corte.um()),
                    largura: i64::from(p.largura_corte.um()),
                    orientacao: orientacao_do_veio(tem_veio, p.veio),
                }
            })
            .collect();
        let mut colocadas: Vec<Vec<Colocada>> = Vec::with_capacity(chapas_do_grupo.len());
        for &gc in &chapas_do_grupo {
            let mut v = Vec::new();
            for pp in &plano.chapas[gc].pecas {
                let Some(local) = globais.iter().position(|&g| g == pp.indice) else {
                    return Err(DefeitoDoPlano::PecaInexistente {
                        chapa: gc,
                        item: pp.indice,
                    });
                };
                if pecas[pp.indice].numero != pp.numero {
                    return Err(DefeitoDoPlano::NumeroTrocado { item: pp.indice });
                }
                v.push(Colocada {
                    item: local,
                    x: i64::from(pp.x.um()),
                    y: i64::from(pp.y.um()),
                    w: i64::from(pp.comprimento.um()),
                    h: i64::from(pp.largura.um()),
                    girada: pp.girada,
                });
            }
            colocadas.push(v);
        }
        let regras = Regras {
            util_c: i64::from(util_c),
            util_l: i64::from(util_l),
            espaco,
            separacao,
        };
        let r = conferir_arranjo(&regras, &itens, &colocadas)
            .map_err(|d| traduzir(d, &globais, &chapas_do_grupo))?;
        total.chapas += r.chapas;
        total.pecas += r.pecas;
        total.chapas_com_tira_fina += r.chapas_com_tira_fina;
    }
    Ok(total)
}

#[cfg(test)]
mod testes {
    use super::*;
    use proptest::prelude::*;

    use crate::peca::pecas_do_projeto;
    use crate::perfil::{ConfigNesting, perfis_de_fabrica};
    use crate::plano_corte::{NestingUsado, PecaPosicionada, empacotar, planejar};
    use crate::testes_comuns::{cena, chapa_mat, mm};
    use modelo::{Fitas, TipoMaterial, Veio};

    const MM: i64 = 1000;
    const UC: i64 = 1000 * MM;
    const UL: i64 = 600 * MM;
    const SERRA: i64 = 4 * MM;

    fn serra() -> Regras {
        Regras {
            util_c: UC,
            util_l: UL,
            espaco: SERRA,
            separacao: Separacao::Serra,
        }
    }

    fn fresa() -> Regras {
        Regras {
            util_c: UC,
            util_l: UL,
            espaco: SERRA,
            separacao: Separacao::Fresa,
        }
    }

    /// Item de `c` x `l` milímetros, com a orientação dada.
    fn item(c: i64, l: i64, o: Orientacao) -> Item {
        Item {
            comprimento: c * MM,
            largura: l * MM,
            orientacao: o,
        }
    }

    /// Peça colocada em milímetros, sem giro.
    fn no(item: usize, x: i64, y: i64, w: i64, h: i64) -> Colocada {
        Colocada {
            item,
            x: x * MM,
            y: y * MM,
            w: w * MM,
            h: h * MM,
            girada: false,
        }
    }

    /// Catavento de 5 peças com 4 mm entre as que se tocariam: não é guilhotina na serra, mas
    /// cada par está longe o bastante do espaço.
    fn catavento() -> (Vec<Item>, Vec<Vec<Colocada>>) {
        let itens = vec![
            item(204, 100, Orientacao::Livre),
            item(100, 204, Orientacao::Livre),
            item(204, 100, Orientacao::Livre),
            item(100, 204, Orientacao::Livre),
            item(100, 100, Orientacao::Livre),
        ];
        let chapa = vec![
            no(0, 0, 0, 204, 100),
            no(1, 208, 0, 100, 204),
            no(2, 104, 208, 204, 100),
            no(3, 0, 104, 100, 204),
            no(4, 104, 104, 100, 100),
        ];
        (itens, vec![chapa])
    }

    #[test]
    fn plano_certo_passa_e_conta() {
        let itens = [item(300, 200, Orientacao::Livre)];
        let chapas = [vec![no(0, 0, 0, 300, 200)]];
        assert_eq!(
            conferir_arranjo(&serra(), &itens, &chapas),
            Ok(Conferencia {
                chapas: 1,
                pecas: 1,
                chapas_com_tira_fina: 0
            })
        );
    }

    #[test]
    fn tudo_vazio_e_certo() {
        assert_eq!(
            conferir_arranjo(&serra(), &[], &[]),
            Ok(Conferencia::default())
        );
    }

    #[test]
    fn cada_defeito_tem_a_sua_variante() {
        let um = [item(300, 200, Orientacao::Livre)];
        assert_eq!(
            conferir_arranjo(&serra(), &um, &[vec![]]),
            Err(DefeitoDoPlano::ChapaVazia { chapa: 0 })
        );
        assert_eq!(
            conferir_arranjo(&serra(), &um, &[vec![no(1, 0, 0, 300, 200)]]),
            Err(DefeitoDoPlano::PecaInexistente { chapa: 0, item: 1 })
        );
        let dois = [
            item(300, 200, Orientacao::Livre),
            item(300, 200, Orientacao::Livre),
        ];
        assert_eq!(
            conferir_arranjo(
                &serra(),
                &dois,
                &[vec![no(0, 0, 0, 300, 200), no(0, 400, 0, 300, 200)]]
            ),
            Err(DefeitoDoPlano::PecaRepetida { item: 0 })
        );
        assert_eq!(
            conferir_arranjo(&serra(), &um, &[vec![no(0, 0, 0, 200, 300)]]),
            Err(DefeitoDoPlano::MedidaErrada { item: 0 })
        );
        let fixa = [item(300, 200, Orientacao::Fixa { girada: false })];
        let girada_errada = Colocada {
            item: 0,
            x: 0,
            y: 0,
            w: 200 * MM,
            h: 300 * MM,
            girada: true,
        };
        assert_eq!(
            conferir_arranjo(&serra(), &fixa, &[vec![girada_errada]]),
            Err(DefeitoDoPlano::GiroContraOVeio { item: 0 })
        );
        assert_eq!(
            conferir_arranjo(&serra(), &um, &[vec![no(0, 900, 0, 300, 200)]]),
            Err(DefeitoDoPlano::ForaDaAreaUtil { item: 0 })
        );
        let tres = [item(300, 200, Orientacao::Livre); 3];
        assert_eq!(
            conferir_arranjo(&serra(), &tres, &[vec![no(0, 0, 0, 300, 200)]]),
            Err(DefeitoDoPlano::PecaFaltando { item: 1 })
        );
        let perto = [vec![
            no(0, 0, 0, 300, 200),
            Colocada {
                item: 1,
                x: 303_999,
                y: 0,
                w: 300 * MM,
                h: 200 * MM,
                girada: false,
            },
        ]];
        assert_eq!(
            conferir_arranjo(&serra(), &dois, &perto),
            Err(DefeitoDoPlano::PecasPertoDemais { a: 0, b: 1 })
        );
        let (itens, cata) = catavento();
        assert_eq!(
            conferir_arranjo(&serra(), &itens, &cata),
            Err(DefeitoDoPlano::SemCorteDePontaAPonta { chapa: 0 })
        );
    }

    #[test]
    fn peca_encostada_na_borda_da_area_util_passa() {
        let itens = [item(1000, 600, Orientacao::Livre)];
        assert!(conferir_arranjo(&serra(), &itens, &[vec![no(0, 0, 0, 1000, 600)]]).is_ok());
        let itens = [item(300, 200, Orientacao::Livre)];
        assert!(conferir_arranjo(&serra(), &itens, &[vec![no(0, 700, 0, 300, 200)]]).is_ok());
    }

    #[test]
    fn fora_da_area_util_por_cada_lado_e_sem_estouro() {
        let um = [item(300, 200, Orientacao::Livre)];
        let na = |x: i64, y: i64| {
            conferir_arranjo(
                &serra(),
                &um,
                &[vec![Colocada {
                    item: 0,
                    x,
                    y,
                    w: 300 * MM,
                    h: 200 * MM,
                    girada: false,
                }]],
            )
        };
        let fora = Err(DefeitoDoPlano::ForaDaAreaUtil { item: 0 });
        // Um caso por lado, 1 µm para fora.
        assert_eq!(na(-1, 0), fora); // esquerda
        assert_eq!(na(UC - 300 * MM + 1, 0), fora); // direita
        assert_eq!(na(0, -1), fora); // embaixo
        assert_eq!(na(0, UL - 200 * MM + 1), fora); // em cima
        // Encostada nos quatro lados passa.
        assert!(na(0, 0).is_ok());
        assert!(na(UC - 300 * MM, UL - 200 * MM).is_ok());
        // Posição enorme não estoura a conta: é fora da área útil.
        assert_eq!(na(i64::MAX, 0), fora);
        assert_eq!(na(0, i64::MAX), fora);
    }

    #[test]
    fn distancia_de_exatamente_a_serra_passa_e_3999_mm_nao() {
        let dois = [
            item(300, 200, Orientacao::Livre),
            item(300, 200, Orientacao::Livre),
        ];
        let em_x = |x: i64| {
            [vec![
                no(0, 0, 0, 300, 200),
                Colocada {
                    item: 1,
                    x,
                    y: 0,
                    w: 300 * MM,
                    h: 200 * MM,
                    girada: false,
                },
            ]]
        };
        assert!(conferir_arranjo(&serra(), &dois, &em_x(304_000)).is_ok());
        assert_eq!(
            conferir_arranjo(&serra(), &dois, &em_x(303_999)),
            Err(DefeitoDoPlano::PecasPertoDemais { a: 0, b: 1 })
        );
    }

    #[test]
    fn pecas_perto_demais_em_y_4_mm_passa_e_3999_mm_nao() {
        let dois = [
            item(300, 200, Orientacao::Livre),
            item(300, 200, Orientacao::Livre),
        ];
        let em_y = |y: i64| {
            [vec![
                no(0, 0, 0, 300, 200),
                Colocada {
                    item: 1,
                    x: 0,
                    y,
                    w: 300 * MM,
                    h: 200 * MM,
                    girada: false,
                },
            ]]
        };
        assert!(conferir_arranjo(&serra(), &dois, &em_y(204_000)).is_ok());
        assert_eq!(
            conferir_arranjo(&serra(), &dois, &em_y(203_999)),
            Err(DefeitoDoPlano::PecasPertoDemais { a: 0, b: 1 })
        );
    }

    #[test]
    fn peca_quadrada_pode_girar_nos_dois_sentidos() {
        let quadrada = [item(300, 300, Orientacao::Livre)];
        assert!(conferir_arranjo(&serra(), &quadrada, &[vec![no(0, 0, 0, 300, 300)]]).is_ok());
        let girada = Colocada {
            item: 0,
            x: 0,
            y: 0,
            w: 300 * MM,
            h: 300 * MM,
            girada: true,
        };
        assert!(conferir_arranjo(&serra(), &quadrada, &[vec![girada]]).is_ok());
    }

    #[test]
    fn peca_com_veio_na_largura_so_passa_girada() {
        let itens = [item(300, 200, Orientacao::Fixa { girada: true })];
        let certa = Colocada {
            item: 0,
            x: 0,
            y: 0,
            w: 200 * MM,
            h: 300 * MM,
            girada: true,
        };
        assert!(conferir_arranjo(&serra(), &itens, &[vec![certa]]).is_ok());
        assert_eq!(
            conferir_arranjo(&serra(), &itens, &[vec![no(0, 0, 0, 300, 200)]]),
            Err(DefeitoDoPlano::GiroContraOVeio { item: 0 })
        );
    }

    #[test]
    fn catavento_e_recusado_na_serra_e_aceito_na_fresa() {
        let (itens, cata) = catavento();
        assert_eq!(
            conferir_arranjo(&serra(), &itens, &cata),
            Err(DefeitoDoPlano::SemCorteDePontaAPonta { chapa: 0 })
        );
        assert_eq!(
            conferir_arranjo(&fresa(), &itens, &cata),
            Ok(Conferencia {
                chapas: 1,
                pecas: 5,
                chapas_com_tira_fina: 0
            })
        );
    }

    #[test]
    fn tira_fina_conta_uma_vez_e_so_quando_nao_e_borda() {
        // P1 e P2 lado a lado; P2 deixa 2 mm de sobra em cima, até a faixa de P3 (região que
        // não é a borda da área útil): conta 1 chapa.
        let itens = [
            item(400, 300, Orientacao::Livre),
            item(200, 298, Orientacao::Livre),
            item(604, 296, Orientacao::Livre),
        ];
        let com_tira = [vec![
            no(0, 0, 0, 400, 300),
            no(1, 404, 0, 200, 298),
            no(2, 0, 304, 604, 296),
        ]];
        assert_eq!(
            conferir_arranjo(&serra(), &itens, &com_tira),
            Ok(Conferencia {
                chapas: 1,
                pecas: 3,
                chapas_com_tira_fina: 1
            })
        );
        // A mesma sobra de 2 mm, mas na borda da área útil: não conta.
        let itens = [item(400, 598, Orientacao::Livre)];
        assert_eq!(
            conferir_arranjo(&serra(), &itens, &[vec![no(0, 0, 0, 400, 598)]]),
            Ok(Conferencia {
                chapas: 1,
                pecas: 1,
                chapas_com_tira_fina: 0
            })
        );
        // Sobra de exatamente 4 mm: não é tira (menor que a serra, não igual).
        let itens = [
            item(400, 300, Orientacao::Livre),
            item(200, 296, Orientacao::Livre),
            item(604, 296, Orientacao::Livre),
        ];
        let quatro_mm = [vec![
            no(0, 0, 0, 400, 300),
            no(1, 404, 0, 200, 296),
            no(2, 0, 304, 604, 296),
        ]];
        assert_eq!(
            conferir_arranjo(&serra(), &itens, &quatro_mm),
            Ok(Conferencia {
                chapas: 1,
                pecas: 3,
                chapas_com_tira_fina: 0
            })
        );
    }

    #[test]
    fn fresa_nao_conta_tira() {
        // O arranjo da tira conta 1 na serra e 0 na fresa.
        let itens = [
            item(400, 300, Orientacao::Livre),
            item(200, 298, Orientacao::Livre),
            item(604, 296, Orientacao::Livre),
        ];
        let arranjo = [vec![
            no(0, 0, 0, 400, 300),
            no(1, 404, 0, 200, 298),
            no(2, 0, 304, 604, 296),
        ]];
        assert_eq!(
            conferir_arranjo(&serra(), &itens, &arranjo).map(|c| c.chapas_com_tira_fina),
            Ok(1)
        );
        assert_eq!(
            conferir_arranjo(&fresa(), &itens, &arranjo).map(|c| c.chapas_com_tira_fina),
            Ok(0)
        );
    }

    fn orientacao() -> impl Strategy<Value = Orientacao> {
        prop_oneof![
            Just(Orientacao::Livre),
            Just(Orientacao::Fixa { girada: false }),
            Just(Orientacao::Fixa { girada: true }),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        /// Todo arranjo de `empacotar` passa como serra; todo de `nesting::arranjar` passa como
        /// fresa; tirar 1 µm de uma peça para fora da área útil é sempre recusado.
        #[test]
        fn arranjos_do_motor_passam_na_conferencia(
            util_c in 300_000i64..3_100_000,
            util_l in 300_000i64..2_200_000,
            espaco in 0i64..=20_000,
            partes in proptest::collection::vec(
                (1i64..1_500_000, 1i64..1_000_000, orientacao()), 0..40),
        ) {
            let itens: Vec<Item> = partes
                .iter()
                .map(|&(c, l, o)| Item { comprimento: c, largura: l, orientacao: o })
                .collect();
            let r_serra = Regras { util_c, util_l, espaco, separacao: Separacao::Serra };
            let r_fresa = Regras { util_c, util_l, espaco, separacao: Separacao::Fresa };
            if let Ok(arranjo) = empacotar(util_c, util_l, espaco, &itens) {
                let res = conferir_arranjo(&r_serra, &itens, &arranjo);
                prop_assert!(res.is_ok(), "serra: {res:?}");
                let mut movido = arranjo.clone();
                if let Some(c) = movido.iter_mut().flatten().next() {
                    c.x = util_c - c.w + 1;
                    prop_assert!(conferir_arranjo(&r_serra, &itens, &movido).is_err());
                }
            }
            if let Ok(arranjo) = crate::nesting::arranjar(util_c, util_l, espaco, &itens) {
                let res = conferir_arranjo(&r_fresa, &itens, &arranjo);
                prop_assert!(res.is_ok(), "fresa: {res:?}");
            }
        }

        /// Escolhe uma peça, a separação (serra ou fresa) e uma borda por sorteio, e empurra a
        /// peça 1 µm para fora daquela borda: a conferência acusa exatamente essa peça.
        #[test]
        fn empurrar_uma_peca_1_micrometro_para_fora_e_acusada_naquela_peca(
            util_c in 300_000i64..3_100_000,
            util_l in 300_000i64..2_200_000,
            espaco in 0i64..=20_000,
            partes in proptest::collection::vec(
                (1i64..1_500_000, 1i64..1_000_000, orientacao()), 1..40),
            com_serra in any::<bool>(),
            eixo_x in any::<bool>(),
            no_fim in any::<bool>(),
            escolha in any::<usize>(),
        ) {
            let itens: Vec<Item> = partes
                .iter()
                .map(|&(c, l, o)| Item { comprimento: c, largura: l, orientacao: o })
                .collect();
            let arranjo = if com_serra {
                empacotar(util_c, util_l, espaco, &itens)
            } else {
                crate::nesting::arranjar(util_c, util_l, espaco, &itens)
            };
            if let Ok(arranjo) = arranjo {
                let posicoes: Vec<(usize, usize)> = arranjo
                    .iter()
                    .enumerate()
                    .flat_map(|(ci, ch)| (0..ch.len()).map(move |pi| (ci, pi)))
                    .collect();
                if !posicoes.is_empty() {
                    let (ci, pi) = posicoes[escolha % posicoes.len()];
                    let mut movido = arranjo.clone();
                    let peca = &mut movido[ci][pi];
                    let item = peca.item;
                    match (eixo_x, no_fim) {
                        (true, false) => peca.x = -1,
                        (true, true) => peca.x = util_c - peca.w + 1,
                        (false, false) => peca.y = -1,
                        (false, true) => peca.y = util_l - peca.h + 1,
                    }
                    let regras = Regras {
                        util_c,
                        util_l,
                        espaco,
                        separacao: if com_serra { Separacao::Serra } else { Separacao::Fresa },
                    };
                    prop_assert_eq!(
                        conferir_arranjo(&regras, &itens, &movido),
                        Err(DefeitoDoPlano::ForaDaAreaUtil { item })
                    );
                }
            }
        }
    }

    /// Cena com seis peças 900 x 600 num único material.
    fn plano_da_cena() -> (Plano, Vec<PecaFabricacao>) {
        let mut c = cena();
        for i in 0..6u16 {
            let ch = c.chapa(i + 1, 900.0, 600.0, 18.0, Fitas::default());
            c.inserir(ch);
        }
        let perfil = perfis_de_fabrica().remove(2);
        let pecas = pecas_do_projeto(&c.projeto, &perfil);
        let plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
        (plano, pecas)
    }

    /// Seis peças 900 x 600 intercaladas: as de índice par são de MDF 18 e as ímpares de MDF 15.
    /// Confere a ordem que os testes escrevem à mão: peças na ordem de inserção, e chapas do
    /// plano com MDF 15 antes de MDF 18 (ordem por nome do material).
    fn dois_materiais() -> (Plano, Vec<PecaFabricacao>) {
        let mut c = cena();
        for i in 0..6u16 {
            let esp = if i % 2 == 0 { 18.0 } else { 15.0 };
            let ch = c.chapa(i + 1, 900.0, 600.0, esp, Fitas::default());
            c.inserir(ch);
        }
        let perfil = perfis_de_fabrica().remove(2);
        let pecas = pecas_do_projeto(&c.projeto, &perfil);
        let plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
        let espessuras: Vec<Medida> = pecas.iter().map(|p| p.espessura).collect();
        assert_eq!(
            espessuras,
            vec![mm(18.0), mm(15.0), mm(18.0), mm(15.0), mm(18.0), mm(15.0)]
        );
        assert_eq!(plano.chapas.len(), 2);
        assert_eq!(plano.chapas[0].espessura, mm(15.0));
        assert_eq!(plano.chapas[1].espessura, mm(18.0));
        (plano, pecas)
    }

    #[test]
    fn conferir_plano_da_cena_passa_e_pega_giro_e_peca_faltando() {
        let (plano, pecas) = plano_da_cena();
        assert_eq!(
            conferir_plano(&plano, &pecas).map(|c| (c.chapas, c.pecas)),
            Ok((plano.chapas.len(), 6))
        );
        let mut trocada = plano.clone();
        let p = &mut trocada.chapas[0].pecas[0];
        p.girada = !p.girada;
        let indice = p.indice;
        assert_eq!(
            conferir_plano(&trocada, &pecas),
            Err(DefeitoDoPlano::MedidaErrada { item: indice })
        );
        let mut sem = plano.clone();
        let removida = sem.chapas[0].pecas.remove(0).indice;
        assert_eq!(
            conferir_plano(&sem, &pecas),
            Err(DefeitoDoPlano::PecaFaltando { item: removida })
        );
    }

    #[test]
    fn dois_materiais_intercalados_peca_do_segundo_material_leva_o_indice_global() {
        let (mut plano, pecas) = dois_materiais();
        assert_eq!(conferir_plano(&plano, &pecas).map(|c| c.pecas), Ok(6));
        // A peça de índice global 2 é de MDF 18, o segundo material: no grupo ela é a item 1.
        let p = plano.chapas[1]
            .pecas
            .iter_mut()
            .find(|p| p.indice == 2)
            .expect("peça 2 no MDF 18");
        p.girada = !p.girada;
        assert_eq!(
            conferir_plano(&plano, &pecas),
            Err(DefeitoDoPlano::MedidaErrada { item: 2 })
        );
    }

    #[test]
    fn dois_materiais_intercalados_chapa_do_segundo_material_leva_o_indice_global() {
        let (mut plano, pecas) = dois_materiais();
        // A chapa de índice global 1 é a de MDF 18: no grupo ela é a chapa 0.
        plano.chapas[1].pecas.clear();
        assert_eq!(
            conferir_plano(&plano, &pecas),
            Err(DefeitoDoPlano::ChapaVazia { chapa: 1 })
        );
    }

    #[test]
    fn conferir_plano_com_nesting_passa_e_peca_a_7999_mm_e_recusada() {
        let mut c = cena();
        for i in 0..2u16 {
            let ch = c.chapa(i + 1, 300.0, 200.0, 18.0, Fitas::default());
            c.inserir(ch);
        }
        let mut perfil = perfis_de_fabrica().remove(2);
        perfil.plano.nesting = Some(ConfigNesting {
            diametro_da_fresa: Some(mm(6.0)),
            folga: mm(2.0),
        });
        let pecas = pecas_do_projeto(&c.projeto, &perfil);
        let mut plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
        assert_eq!(
            plano.nesting,
            Some(NestingUsado {
                diametro_da_fresa: mm(6.0),
                folga: mm(2.0),
            })
        );
        assert_eq!(plano.chapas.len(), 1);
        // Posições escritas à mão: a segunda peça a 300 mm da primeira mais 8 mm (fresa + folga).
        let posicionada = |indice: usize, x: i32| PecaPosicionada {
            indice,
            numero: pecas[indice].numero.clone(),
            x: Medida::de_um(x),
            y: Medida::de_um(0),
            comprimento: Medida::de_um(300_000),
            largura: Medida::de_um(200_000),
            girada: false,
        };
        plano.chapas[0].pecas = vec![posicionada(0, 0), posicionada(1, 308_000)];
        assert_eq!(conferir_plano(&plano, &pecas).map(|c| c.pecas), Ok(2));
        // A 7,999 mm do fim da primeira a fresa não passa.
        plano.chapas[0].pecas = vec![posicionada(0, 0), posicionada(1, 307_999)];
        assert_eq!(
            conferir_plano(&plano, &pecas),
            Err(DefeitoDoPlano::PecasPertoDemais { a: 0, b: 1 })
        );
    }

    #[test]
    fn chapa_de_veio_com_peca_na_largura_pede_o_giro_do_veio() {
        let mut c = cena();
        let mut m = chapa_mat("Carvalho", 18.0);
        if let TipoMaterial::Chapa { tem_veio, .. } = &mut m.tipo {
            *tem_veio = true;
        }
        let com_veio = c.inserir(m);
        let mut ch = c.chapa(1, 600.0, 300.0, 18.0, Fitas::default());
        ch.material = com_veio;
        ch.veio = Veio::Largura;
        c.inserir(ch);
        let perfil = perfis_de_fabrica().remove(2);
        let pecas = pecas_do_projeto(&c.projeto, &perfil);
        let mut plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
        // Veio na largura: a peça de 600 x 300 tem de ir girada (giro escrito à mão).
        assert!(plano.chapas[0].pecas[0].girada);
        assert!(conferir_plano(&plano, &pecas).is_ok());
        // Caso errado: sem o giro e com comprimento e largura trocados (a peça fica com as
        // medidas de uma peça em pé). As medidas batem com o giro falso, então quem acusa é o veio.
        let p = &mut plano.chapas[0].pecas[0];
        p.girada = false;
        std::mem::swap(&mut p.comprimento, &mut p.largura);
        assert_eq!(
            conferir_plano(&plano, &pecas),
            Err(DefeitoDoPlano::GiroContraOVeio { item: 0 })
        );
    }

    #[test]
    fn chapas_do_mesmo_material_com_area_util_diferente_sao_recusadas() {
        let (mut plano, pecas) = plano_da_cena();
        let mut outra = plano.chapas[0].clone();
        outra.pecas.clear();
        outra.util_comprimento = mm(2000.0);
        plano.chapas.push(outra);
        assert_eq!(
            conferir_plano(&plano, &pecas),
            Err(DefeitoDoPlano::ChapaDiferente { chapa: 1 })
        );
    }

    #[test]
    fn chapas_do_mesmo_material_so_com_util_largura_ou_so_com_veio_diferentes_sao_recusadas() {
        let (plano0, pecas) = plano_da_cena();
        let mut so_largura = plano0.clone();
        let mut outra = so_largura.chapas[0].clone();
        outra.pecas.clear();
        outra.util_largura = mm(1500.0);
        so_largura.chapas.push(outra);
        assert_eq!(
            conferir_plano(&so_largura, &pecas),
            Err(DefeitoDoPlano::ChapaDiferente { chapa: 1 })
        );
        let mut so_veio = plano0.clone();
        let mut outra = so_veio.chapas[0].clone();
        outra.pecas.clear();
        outra.tem_veio = !outra.tem_veio;
        so_veio.chapas.push(outra);
        assert_eq!(
            conferir_plano(&so_veio, &pecas),
            Err(DefeitoDoPlano::ChapaDiferente { chapa: 1 })
        );
    }

    #[test]
    fn catavento_passa_com_nesting_e_e_recusado_na_serra() {
        // O catavento de `catavento()`, em micrômetros, com 4 mm entre as peças que se tocariam.
        let medidas: [(i32, i32); 5] = [
            (204_000, 100_000),
            (100_000, 204_000),
            (204_000, 100_000),
            (100_000, 204_000),
            (100_000, 100_000),
        ];
        let posicoes: [(i32, i32); 5] = [
            (0, 0),
            (208_000, 0),
            (104_000, 208_000),
            (0, 104_000),
            (104_000, 104_000),
        ];
        let mut c = cena();
        for (i, (comp, larg)) in medidas.iter().enumerate() {
            let ch = c.chapa(
                i as u16 + 1,
                f64::from(*comp) / 1000.0,
                f64::from(*larg) / 1000.0,
                18.0,
                Fitas::default(),
            );
            c.inserir(ch);
        }
        // Fresa de 3 mm + folga de 1 mm: o espaço entre peças é 4 mm, como na serra.
        let mut perfil = perfis_de_fabrica().remove(2);
        perfil.plano.nesting = Some(ConfigNesting {
            diametro_da_fresa: Some(mm(3.0)),
            folga: mm(1.0),
        });
        let pecas = pecas_do_projeto(&c.projeto, &perfil);
        let mut plano = planejar(&c.projeto, &perfil, &pecas).expect("plano");
        assert_eq!(plano.chapas.len(), 1);
        // Posições escritas à mão, na ordem das peças da cena.
        plano.chapas[0].pecas = (0..5)
            .map(|i| PecaPosicionada {
                indice: i,
                numero: pecas[i].numero.clone(),
                x: Medida::de_um(posicoes[i].0),
                y: Medida::de_um(posicoes[i].1),
                comprimento: Medida::de_um(medidas[i].0),
                largura: Medida::de_um(medidas[i].1),
                girada: false,
            })
            .collect();
        assert_eq!(conferir_plano(&plano, &pecas).map(|c| c.pecas), Ok(5));
        // O mesmo plano pela serra: não se separa por corte de ponta a ponta.
        plano.nesting = None;
        assert_eq!(
            conferir_plano(&plano, &pecas),
            Err(DefeitoDoPlano::SemCorteDePontaAPonta { chapa: 0 })
        );
    }

    #[test]
    fn texto_conta_a_chapa_a_partir_de_1() {
        assert!(
            DefeitoDoPlano::ChapaVazia { chapa: 0 }
                .to_string()
                .contains("chapa 1 ")
        );
        assert!(
            DefeitoDoPlano::ChapaDiferente { chapa: 1 }
                .to_string()
                .starts_with("a chapa 2 ")
        );
    }

    #[test]
    fn numero_de_outra_peca_e_recusado() {
        let (mut plano, pecas) = plano_da_cena();
        let p = &mut plano.chapas[0].pecas[0];
        p.numero = "Z-99-99".to_owned();
        let indice = p.indice;
        assert_eq!(
            conferir_plano(&plano, &pecas),
            Err(DefeitoDoPlano::NumeroTrocado { item: indice })
        );
    }
}
