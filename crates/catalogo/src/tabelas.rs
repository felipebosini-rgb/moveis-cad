//! As tabelas da regra de furação que a tela de catálogo edita: a profundidade do tambor do
//! minifix (por espessura de chapa) e as tabelas de quantidade (minifix, dobradiça de caneco e
//! dobradiça de ligação).
//!
//! A tela trabalha com texto, como a pessoa digita: um [`RascunhoDeTabela`] traz uma linha em
//! texto por faixa. [`regra_com_tabelas`] confere as linhas e devolve a regra nova, ou só o
//! primeiro erro, na frase que a tela mostra. A planilha não leva essas tabelas:
//! [`herdar_tabelas`] (usada na leitura da planilha) copia a que o catálogo atual tem.

use modelo::{FaixaQuantidade, Medida, ProfundidadeTambor, RegraFuracao, TabelaQuantidade};

use crate::planilha::ler_mm;
use crate::xlsx::Celula;

/// Qual é a tabela: a do tambor (uma linha por espessura) ou a de quantidade (uma linha por faixa).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeTabela {
    ProfundidadeDoTambor,
    Quantidade,
}

/// Uma linha em texto, como a pessoa digita.
/// Quantidade: limite = "até" em mm (vazio só na última = "acima disso"); valor = quantidade.
/// Tambor: limite = espessura da chapa "a partir de" em mm; valor = profundidade em mm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDeTabela {
    pub limite: String,
    pub valor: String,
}

/// Uma tabela inteira em texto, do jeito que a tela a edita.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RascunhoDeTabela {
    pub tipo: TipoDeTabela,
    pub linhas: Vec<LinhaDeTabela>,
}

const TAMBOR: &str = "Profundidade do tambor";
const QUANTIDADE: &str = "Quantidade";
const NAO_SAO_AS_DA_REGRA: &str = "as tabelas não são as desta regra";
const QUANTIDADE_INVALIDA: &str = "a quantidade tem de ser um número inteiro de 1 a 20";

/// As tabelas da regra, em texto, na ordem da tela (o tambor antes da quantidade). Vazia: a
/// regra não tem tabela.
pub fn tabelas_da_regra(regra: &RegraFuracao) -> Vec<RascunhoDeTabela> {
    match regra {
        RegraFuracao::Minifix(m) => vec![
            RascunhoDeTabela {
                tipo: TipoDeTabela::ProfundidadeDoTambor,
                linhas: m
                    .profundidade_tambor
                    .iter()
                    .map(|p| LinhaDeTabela {
                        limite: texto_da_medida(p.espessura_minima),
                        valor: texto_da_medida(p.profundidade),
                    })
                    .collect(),
            },
            rascunho_de_quantidade(&m.quantidade),
        ],
        RegraFuracao::DobradicaCaneco(d) => vec![rascunho_de_quantidade(&d.quantidade)],
        RegraFuracao::DobradicaDeLigacao(d) => vec![rascunho_de_quantidade(&d.quantidade)],
        RegraFuracao::Cavilha(_)
        | RegraFuracao::ParafusoMontagem(_)
        | RegraFuracao::CorredicaTelescopica(_)
        | RegraFuracao::SuportePrateleira(_)
        | RegraFuracao::Puxador(_)
        | RegraFuracao::Pistao(_)
        | RegraFuracao::Trilho(_)
        | RegraFuracao::FerragemDeCanto(_)
        | RegraFuracao::TuboCabideiro(_)
        | RegraFuracao::SuporteCabideiro(_)
        | RegraFuracao::SemUsinagem => Vec::new(),
    }
}

/// A regra com as tabelas do rascunho no lugar das que tinha. O rascunho tem de trazer as
/// tabelas que a regra tem, na mesma ordem; cada linha é conferida, e o primeiro erro volta com
/// a frase da tela. Regra sem tabela e rascunho vazio devolvem a regra igual.
pub fn regra_com_tabelas(
    regra: &RegraFuracao,
    rascunho: &[RascunhoDeTabela],
) -> Result<RegraFuracao, String> {
    let mut nova = regra.clone();
    match &mut nova {
        RegraFuracao::Minifix(m) => {
            let [tambor, quantidade] = rascunho else {
                return Err(NAO_SAO_AS_DA_REGRA.to_owned());
            };
            if tambor.tipo != TipoDeTabela::ProfundidadeDoTambor
                || quantidade.tipo != TipoDeTabela::Quantidade
            {
                return Err(NAO_SAO_AS_DA_REGRA.to_owned());
            }
            m.profundidade_tambor = profundidades(tambor)?;
            m.quantidade = faixas_de(quantidade)?;
        }
        RegraFuracao::DobradicaCaneco(d) => {
            let [quantidade] = rascunho else {
                return Err(NAO_SAO_AS_DA_REGRA.to_owned());
            };
            if quantidade.tipo != TipoDeTabela::Quantidade {
                return Err(NAO_SAO_AS_DA_REGRA.to_owned());
            }
            d.quantidade = faixas_de(quantidade)?;
        }
        RegraFuracao::DobradicaDeLigacao(d) => {
            let [quantidade] = rascunho else {
                return Err(NAO_SAO_AS_DA_REGRA.to_owned());
            };
            if quantidade.tipo != TipoDeTabela::Quantidade {
                return Err(NAO_SAO_AS_DA_REGRA.to_owned());
            }
            d.quantidade = faixas_de(quantidade)?;
        }
        RegraFuracao::Cavilha(_)
        | RegraFuracao::ParafusoMontagem(_)
        | RegraFuracao::CorredicaTelescopica(_)
        | RegraFuracao::SuportePrateleira(_)
        | RegraFuracao::Puxador(_)
        | RegraFuracao::Pistao(_)
        | RegraFuracao::Trilho(_)
        | RegraFuracao::FerragemDeCanto(_)
        | RegraFuracao::TuboCabideiro(_)
        | RegraFuracao::SuporteCabideiro(_)
        | RegraFuracao::SemUsinagem => {
            if !rascunho.is_empty() {
                return Err(NAO_SAO_AS_DA_REGRA.to_owned());
            }
        }
    }
    Ok(nova)
}

/// Na reimportação da planilha (que não traz tabela), a regra nova fica com a tabela que o
/// catálogo atual tem, se for do mesmo modelo. Modelo diferente fica com a tabela inicial do
/// modelo novo.
pub(crate) fn herdar_tabelas(nova: &mut RegraFuracao, atual: &RegraFuracao) {
    match nova {
        RegraFuracao::Minifix(n) => {
            if let RegraFuracao::Minifix(a) = atual {
                n.profundidade_tambor = a.profundidade_tambor.clone();
                n.quantidade = a.quantidade.clone();
            }
        }
        RegraFuracao::DobradicaCaneco(n) => {
            if let RegraFuracao::DobradicaCaneco(a) = atual {
                n.quantidade = a.quantidade.clone();
            }
        }
        RegraFuracao::DobradicaDeLigacao(n) => {
            if let RegraFuracao::DobradicaDeLigacao(a) = atual {
                n.quantidade = a.quantidade.clone();
            }
        }
        RegraFuracao::Cavilha(_)
        | RegraFuracao::ParafusoMontagem(_)
        | RegraFuracao::CorredicaTelescopica(_)
        | RegraFuracao::SuportePrateleira(_)
        | RegraFuracao::Puxador(_)
        | RegraFuracao::Pistao(_)
        | RegraFuracao::Trilho(_)
        | RegraFuracao::FerragemDeCanto(_)
        | RegraFuracao::TuboCabideiro(_)
        | RegraFuracao::SuporteCabideiro(_)
        | RegraFuracao::SemUsinagem => {}
    }
}

/// Uma medida como a pessoa a lê: sem unidade, com vírgula decimal e toda a precisão.
fn texto_da_medida(m: Medida) -> String {
    format!("{}", m.mm()).replace('.', ",")
}

fn rascunho_de_quantidade(tabela: &TabelaQuantidade) -> RascunhoDeTabela {
    RascunhoDeTabela {
        tipo: TipoDeTabela::Quantidade,
        linhas: tabela
            .0
            .iter()
            .map(|f| LinhaDeTabela {
                limite: f.ate.map(texto_da_medida).unwrap_or_default(),
                valor: f.quantidade.to_string(),
            })
            .collect(),
    }
}

/// A forma do texto de uma medida, antes de `ler_mm` (que apaga todos os pontos quando há
/// vírgula, então "1.2,5" viraria 12,5). Aceita só dígitos com no máximo um separador decimal
/// (vírgula ou ponto) entre dígitos, ou milhar em grupos exatos de três com ponto e decimal
/// opcional com vírgula ("1.200,5"). Sinal, espaço no meio, exponencial e "inf" ficam de fora.
fn forma_de_medida(texto: &str) -> bool {
    let sem_pontas = texto.trim();
    let sem_unidade = sem_pontas
        .strip_suffix("mm")
        .or_else(|| sem_pontas.strip_suffix("MM"))
        .unwrap_or(sem_pontas)
        .trim();
    let digitos = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let milhar = |s: &str| {
        let grupos: Vec<&str> = s.split('.').collect();
        grupos.len() >= 2
            && (1..=3).contains(&grupos[0].len())
            && digitos(grupos[0])
            && grupos[1..].iter().all(|g| g.len() == 3 && digitos(g))
    };
    if let Some((inteiro, decimal)) = sem_unidade.split_once(',') {
        return digitos(decimal) && (digitos(inteiro) || milhar(inteiro));
    }
    if let Some((antes, depois)) = sem_unidade.split_once('.') {
        return (digitos(antes) && digitos(depois)) || milhar(sem_unidade);
    }
    digitos(sem_unidade)
}

/// Uma medida digitada em mm, exata até o micrômetro: a `Medida` guarda micrômetros, então
/// a conta não arredonda em silêncio.
fn medida_digitada(texto: &str) -> Result<Medida, String> {
    if !forma_de_medida(texto) {
        return Err(format!("{texto:?} não é um número"));
    }
    let mm = ler_mm(&Celula::texto(texto))?;
    let medida = Medida::de_mm(mm).ok_or_else(|| "medida fora da faixa".to_owned())?;
    if (medida.mm() - mm).abs() > 1e-9 {
        return Err("use no máximo 3 casas decimais".to_owned());
    }
    Ok(medida)
}

fn quantidade_digitada(texto: &str) -> Result<u8, String> {
    texto
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|q| (1..=20).contains(q))
        .ok_or_else(|| QUANTIDADE_INVALIDA.to_owned())
}

fn profundidades(tabela: &RascunhoDeTabela) -> Result<Vec<ProfundidadeTambor>, String> {
    if tabela.linhas.is_empty() {
        return Err(format!(
            "{TAMBOR}: a tabela precisa de pelo menos uma linha"
        ));
    }
    let mut anterior: Option<Medida> = None;
    let mut saida = Vec::with_capacity(tabela.linhas.len());
    for (i, linha) in tabela.linhas.iter().enumerate() {
        let aviso = |msg: &str| format!("{TAMBOR}, linha {}: {msg}", i + 1);
        if linha.limite.trim().is_empty() {
            return Err(aviso("falta a espessura"));
        }
        let espessura = medida_digitada(&linha.limite).map_err(|e| aviso(&e))?;
        if espessura <= Medida::ZERO {
            return Err(aviso("a espessura tem de ser maior que zero"));
        }
        if anterior.is_some_and(|a| espessura <= a) {
            return Err(aviso(
                "a espessura tem de ser maior que a da linha anterior",
            ));
        }
        if linha.valor.trim().is_empty() {
            return Err(aviso("falta o valor"));
        }
        let profundidade = medida_digitada(&linha.valor).map_err(|e| aviso(&e))?;
        if profundidade <= Medida::ZERO {
            return Err(aviso("a profundidade tem de ser maior que zero"));
        }
        if profundidade >= espessura {
            return Err(aviso(&format!(
                "a profundidade ({}) tem de ser menor que a espessura ({}), senão o furo vaza a chapa",
                texto_da_medida(profundidade),
                texto_da_medida(espessura)
            )));
        }
        anterior = Some(espessura);
        saida.push(ProfundidadeTambor {
            espessura_minima: espessura,
            profundidade,
        });
    }
    Ok(saida)
}

fn faixas_de(tabela: &RascunhoDeTabela) -> Result<TabelaQuantidade, String> {
    if tabela.linhas.is_empty() {
        return Err(format!(
            "{QUANTIDADE}: a tabela precisa de pelo menos uma linha"
        ));
    }
    let ultima = tabela.linhas.len() - 1;
    let mut anterior: Option<Medida> = None;
    let mut faixas = Vec::with_capacity(tabela.linhas.len());
    for (i, linha) in tabela.linhas.iter().enumerate() {
        let aviso = |msg: &str| format!("{QUANTIDADE}, linha {}: {msg}", i + 1);
        let e_ultima = i == ultima;
        let ate = if linha.limite.trim().is_empty() {
            if !e_ultima {
                return Err(aviso("falta o limite (só a última linha fica sem ele)"));
            }
            None
        } else {
            let limite = medida_digitada(&linha.limite).map_err(|e| aviso(&e))?;
            if limite <= Medida::ZERO {
                return Err(aviso("o limite tem de ser maior que zero"));
            }
            if e_ultima {
                return Err(aviso(
                    "a última linha vale para tudo acima: deixe o limite vazio",
                ));
            }
            if anterior.is_some_and(|a| limite <= a) {
                return Err(aviso("o limite tem de ser maior que o da linha anterior"));
            }
            Some(limite)
        };
        let quantidade = quantidade_digitada(&linha.valor).map_err(|e| aviso(&e))?;
        anterior = ate;
        faixas.push(FaixaQuantidade { ate, quantidade });
    }
    Ok(TabelaQuantidade(faixas))
}
