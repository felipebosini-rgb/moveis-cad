//! Receita que não pôde ser gerada (CH026) e móvel alterado e não recalculado (CH027).
//!
//! A especificação diz que "o que não tiver solução vira erro de verificação", e a exportação
//! para o corte só pode ser liberada se tudo o que a receita pede foi gerado. O motor relata
//! como [`Pendencia`] o que não consegue gerar, mas a pendência não é gravada no projeto: a
//! previsão do motor ([`ChavesPrevistas::pendencias`](super::ChavesPrevistas)) traz as
//! pendências da mesma geração que a verificação já faz, e aqui elas viram erro.
//!
//! # CH027: móvel alterado e não recalculado
//!
//! Móvel com receita gerado pela versão atual do motor cujo recálculo mudaria o projeto
//! ([`ChavesPrevistas::recalculo_muda`](super::ChavesPrevistas), o mesmo que
//! [`comparar_movel`](crate::comparar_movel) não vazio): a receita, os ajustes ou as peças
//! geradas mudaram e ninguém recalculou ("nada recalcula sozinho"). Um erro só, com o móvel
//! como objeto; nesse móvel não se avaliam `CH020`, `CH023` nem `CH026`, que comparariam o
//! projeto com uma receita que ele ainda não reflete. Móvel de outra versão do motor não
//! entra aqui (tem a informação `CH019`, e as peças gravadas continuam conferidas).
//!
//! # CH026: o que a receita pede e não foi gerado
//!
//! Móvel com receita da versão atual que o motor não consegue gerar de todo (material
//! ausente ou que não é chapa, espessura inválida: o [`ErroGeracao`](crate::ErroGeracao) vem
//! em [`ChavesPrevistas::erro_geracao`](super::ChavesPrevistas)), ou cuja previsão devolve
//! `None`, recebe um `CH026` no móvel com a mensagem e o que fazer: nada do que a receita pede
//! pôde ser conferido, e isso não passa em silêncio. Nesse caso não se avaliam `CH017`,
//! `CH020`, `CH023` nem `CH027`. A comparação com o recálculo (`CH027`) não tem outro jeito de
//! falhar: o recálculo só dá erro se o motor não gera (este caso) ou se a transação grava
//! alguma mudança, e então o `CH027` já dispara.
//!
//! Nos demais móveis com receita da versão atual, cada pendência tem um destino fixo (a
//! função [`destino_da_pendencia`], um `match` sem caso padrão: uma pendência nova não
//! compila sem destino):
//!
//! | Pendência | Destino |
//! | --- | --- |
//! | `MedidaImpossivel` | Erro `CH026` |
//! | `ItemAusente` | Erro `CH026` |
//! | `RegraErrada` | Erro `CH026` |
//! | `RegraNaoServe` | Erro `CH026` |
//! | `SemContato` | Erro `CH026` |
//! | `ColisaoSemSolucao` | Erro `CH026` |
//! | `JuncaoCurta` | Erro `CH026` |
//! | `CorredicaNaoCabe` | Erro `CH026` |
//! | `FrenteInvalida` | Erro `CH026` |
//! | `NaoImplementado` | Erro `CH026` |
//! | `TabelaNaoCobre` | Erro `CH026` |
//! | `DivisaoInvalida` | Erro `CH026` |
//! | `MaiorQueAChapa` | Já coberta pelo `CH001` (a mesma conta, na peça gravada) |
//! | `DobradicaSobreposicao` | Já coberta pelo `CH007` (a dobradiça é colocada e não serve) |
//! | `FerragemNaoAplicada` | Já coberta pelo `CH023` (a ferragem prevista não está no projeto) |
//! | `ReceitaEmConflito` | Já coberta pelo `CH024` (a mesma conta, na receita) |
//! | `AjusteIgnorado` | Só informa (o ajuste não valeu; a peça da receita foi gerada) |
//! | `ReceitaAdaptada` | Só informa (a receita foi atendida de outro jeito que se fabrica) |
//! | `SuprimidaLevouFerragem` | Só informa (explica o `CH021`/`CH022` que a supressão causa) |
//!
//! **Sem duplicar o específico.** Uma pendência de destino `CH026` cuja falta um erro mais
//! específico já mostra na mesma peça não vira outro achado: ferragem de junção (minifix,
//! cavilha, parafuso) e as pendências de junção (`SemContato`, `JuncaoCurta`,
//! `TabelaNaoCobre` numa peça que não é porta) quando o `CH020` já cita uma das chapas; a
//! dobradiça e as pendências da porta quando o `CH021` já cita a porta; a corrediça quando o
//! `CH022` já cita a lateral da gaveta. A exportação continua bloqueada pelo específico.
//!
//! Pendências iguais do mesmo alvo saem num achado só; a mensagem traz a frase do motor e o
//! que fazer. O objeto é a peça envolvida que está no projeto; se nenhuma está (a peça não foi
//! gerada), o móvel.

use std::collections::BTreeMap;

use modelo::{Alvo, Chapa, Chave, Id, Papel, RefObjeto, TipoFerragem};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::vista::{Conferencia, Vista};
use crate::pendencia::{CodigoPendencia, Pendencia};

/// O que a verificação faz com uma pendência do motor (ver a tabela do módulo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinoDaPendencia {
    /// A receita pede algo que não foi gerado: erro `CH026`.
    Erro,
    /// Não foi gerado, e outra verificação de erro já acusa o mesmo sempre.
    Coberta(Codigo),
    /// Só informa: nada que a receita pede deixou de existir.
    Informativa,
}

/// O destino de cada código de pendência na verificação: erro `CH026`, já coberta por outro
/// erro, ou só informativa. A tabela está na documentação do módulo `verificacao::geracao`
/// (código-fonte) e é este `match`.
pub const fn destino_da_pendencia(codigo: CodigoPendencia) -> DestinoDaPendencia {
    match codigo {
        CodigoPendencia::MedidaImpossivel
        | CodigoPendencia::ItemAusente
        | CodigoPendencia::RegraErrada
        | CodigoPendencia::RegraNaoServe
        | CodigoPendencia::SemContato
        | CodigoPendencia::ColisaoSemSolucao
        | CodigoPendencia::JuncaoCurta
        | CodigoPendencia::CorredicaNaoCabe
        | CodigoPendencia::FrenteInvalida
        | CodigoPendencia::NaoImplementado
        | CodigoPendencia::TabelaNaoCobre
        | CodigoPendencia::DivisaoInvalida => DestinoDaPendencia::Erro,
        CodigoPendencia::MaiorQueAChapa => DestinoDaPendencia::Coberta(Codigo::PecaMaiorQueChapa),
        CodigoPendencia::DobradicaSobreposicao => {
            DestinoDaPendencia::Coberta(Codigo::DobradicaNaoServeASobreposicao)
        }
        CodigoPendencia::FerragemNaoAplicada => {
            DestinoDaPendencia::Coberta(Codigo::FerragemPrevistaAusente)
        }
        CodigoPendencia::ReceitaEmConflito => {
            DestinoDaPendencia::Coberta(Codigo::ReceitaComConflito)
        }
        CodigoPendencia::AjusteIgnorado
        | CodigoPendencia::ReceitaAdaptada
        | CodigoPendencia::SuprimidaLevouFerragem => DestinoDaPendencia::Informativa,
    }
}

/// O erro mais específico que mostra a mesma falta da pendência, se houver um.
fn especifico(p: &Pendencia) -> Option<Codigo> {
    match &p.alvo {
        Some(Alvo::Ferragem(k)) => match k.tipo {
            TipoFerragem::Minifix | TipoFerragem::Cavilha | TipoFerragem::Parafuso => {
                Some(Codigo::JuncaoSemFerragem)
            }
            TipoFerragem::Dobradica => Some(Codigo::PortaSemDobradica),
            TipoFerragem::Corredica => Some(Codigo::GavetaSemCorredica),
            TipoFerragem::Suporte
            | TipoFerragem::Puxador
            | TipoFerragem::Pistao
            | TipoFerragem::Trilho
            | TipoFerragem::Roldana
            | TipoFerragem::DobradicaDeLigacao
            | TipoFerragem::FerragemDeCanto
            | TipoFerragem::TuboCabideiro
            | TipoFerragem::SuporteCabideiro => None,
        },
        Some(Alvo::Chapa(k)) if k.papel == Papel::Porta => Some(Codigo::PortaSemDobradica),
        Some(Alvo::Chapa(_)) => matches!(
            p.codigo,
            CodigoPendencia::SemContato
                | CodigoPendencia::JuncaoCurta
                | CodigoPendencia::TabelaNaoCobre
        )
        .then_some(Codigo::JuncaoSemFerragem),
        None => None,
    }
}

/// As chaves de chapa que a pendência cita.
fn chaves_citadas(p: &Pendencia) -> Vec<&Chave> {
    match &p.alvo {
        Some(Alvo::Chapa(k)) => vec![k],
        Some(Alvo::Ferragem(k)) => std::iter::once(&k.chapas.primeira)
            .chain(k.chapas.segunda.as_ref())
            .collect(),
        None => Vec::new(),
    }
}

/// O que fazer quando o motor não gera o móvel.
const ACAO_SEM_GERACAO: &str = "Corrija a receita ou o material do catálogo do projeto conforme a \
     mensagem e recalcule; sem isso nada do que a receita pede pode ser conferido nem exportado.";

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    if receita.motor != conf.versao_motor {
        return;
    }
    // O motor não gerou o móvel (ou a previsão não soube prever): nada do que a receita pede
    // foi conferido, e isso também é erro, nunca silêncio.
    let previstas = match vista.previstas.as_ref() {
        None => {
            saida.emitir(
                Codigo::ReceitaNaoGerada,
                Some(vista.id),
                vec![RefObjeto::Movel(vista.id)],
                format!(
                    "Não foi possível prever o que a receita do móvel «{}» gera. {ACAO_SEM_GERACAO}",
                    vista.movel.nome
                ),
            );
            return;
        }
        Some(p) => p,
    };
    if let Some(erro) = &previstas.erro_geracao {
        saida.emitir(
            Codigo::ReceitaNaoGerada,
            Some(vista.id),
            vec![RefObjeto::Movel(vista.id)],
            format!(
                "O motor não consegue gerar o móvel «{}»: {erro}. {ACAO_SEM_GERACAO}",
                vista.movel.nome
            ),
        );
        return;
    }
    if previstas.recalculo_muda == Some(true) {
        saida.emitir(
            Codigo::MovelNaoRecalculado,
            Some(vista.id),
            vec![RefObjeto::Movel(vista.id)],
            format!(
                "O móvel «{}» foi alterado e não foi recalculado: as peças e ferragens do \
                 projeto não batem com o que a receita gera. Recalcule antes de exportar \
                 (veja antes o que muda).",
                vista.movel.nome
            ),
        );
        return;
    }
    let por_chave: BTreeMap<&Chave, Id<Chapa>> = vista
        .chapas
        .iter()
        .filter_map(|(id, c)| c.chave().map(|k| (k, *id)))
        .collect();
    let mut ocorrencias = Ocorrencias::default();
    for p in &previstas.pendencias {
        if destino_da_pendencia(p.codigo) != DestinoDaPendencia::Erro {
            continue;
        }
        let chapas: Vec<RefObjeto> = chaves_citadas(p)
            .into_iter()
            .filter_map(|k| por_chave.get(k).map(|id| RefObjeto::Chapa(*id)))
            .collect();
        if especifico(p)
            .is_some_and(|codigo| chapas.iter().any(|o| saida.cita(vista.id, codigo, o)))
        {
            continue;
        }
        let objetos = if chapas.is_empty() {
            vec![RefObjeto::Movel(vista.id)]
        } else {
            chapas
        };
        let mut texto = p.to_string();
        if let Some(primeira) = texto.get(..1) {
            texto = primeira.to_uppercase() + texto.get(1..).unwrap_or("");
        }
        ocorrencias.adicionar(objetos, texto);
    }
    ocorrencias.emitir(
        saida,
        Codigo::ReceitaNaoGerada,
        vista.id,
        "A receita pede uma peça ou ferragem que não pôde ser gerada: corrija a receita (medidas, \
         divisões, frentes, itens do padrão) ou o catálogo conforme a mensagem e recalcule; sem \
         isso o móvel não sai como pedido.",
    );
}
