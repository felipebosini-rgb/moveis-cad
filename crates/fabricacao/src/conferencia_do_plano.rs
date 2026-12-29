//! Conferência do plano de corte: confere um plano pronto sem usar o código que o calculou.
//!
//! Não calcula plano e não muda o que o plano diz. Só confere que cada peça está numa chapa uma
//! vez, com a medida e o giro do cadastro, dentro da área útil, separada das outras pelo espaço
//! da serra ou da fresa e, na serra, cortada de ponta a ponta. Também conta as chapas com tira
//! fina (que nunca recusa). Tudo em micrômetros.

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

/// O primeiro defeito achado no plano. `item` é o índice da peça na lista de peças e `chapa` é a
/// posição da chapa em `plano.chapas`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefeitoDoPlano {
    ChapaVazia { chapa: usize },
    PecaInexistente { chapa: usize, item: usize },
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
                write!(f, "a chapa {chapa} do plano não tem peça nenhuma")
            }
            DefeitoDoPlano::PecaInexistente { chapa, item } => write!(
                f,
                "a chapa {chapa} traz a peça {item}, que não está na lista de peças"
            ),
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
                "a chapa {chapa} tem peças que não se separam por corte de ponta a ponta"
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
            if c.x < 0 || c.y < 0 || c.x + c.w > r.util_c || c.y + c.h > r.util_l {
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
    use crate::perfil::perfis_de_fabrica;
    use crate::plano_corte::{empacotar, planejar};
    use crate::testes_comuns::cena;
    use modelo::Fitas;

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
    fn distancia_de_exatamente_a_serra_passa_e_menos_1_micrometro_nao() {
        let dois = [
            item(300, 200, Orientacao::Livre),
            item(300, 200, Orientacao::Livre),
        ];
        let no_limite = [vec![
            no(0, 0, 0, 300, 200),
            Colocada {
                item: 1,
                x: 304_000,
                y: 0,
                w: 300 * MM,
                h: 200 * MM,
                girada: false,
            },
        ]];
        assert!(conferir_arranjo(&serra(), &dois, &no_limite).is_ok());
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
    }

    /// Cena de teste com seis peças iguais, sem veio, num único material.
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
}
