//! Detalhamento de marcenaria do móvel (D8, formato 26): a vista de cada [`ConteudoDaMarcenaria`]
//! (externa, interna, corte, quadros e ficha de peça) e a ligação de cota a uma chapa.
//!
//! Cada conteúdo tem o seu arquivo ao lado (`externa.rs`, `interna.rs`, `corte.rs`,
//! `quadro_de_pecas.rs`, `quadro_de_ferragens.rs`, `ficha.rs`). Esta parte confere o que vale para
//! todos (o móvel existe, o trecho existe, a chapa da ficha é do móvel) e despacha. Cada etapa
//! mexe só no seu arquivo. No M1a nenhum conteúdo é desenhado: cada um dá a vista vazia com o aviso
//! [`CodigoDeAviso::AindaNaoDisponivel`].

mod corte;
mod externa;
mod ficha;
mod interna;
mod quadro_de_ferragens;
mod quadro_de_pecas;

use modelo::{
    Chapa, ConteudoDaMarcenaria, Id, IdQualquer, LigacaoObjeto, Movel, NomeTabela, Projeto,
};

use super::avaliador::{Avaliador, Ponto3};
use super::construtor::Construtor;
use super::ids::TipoDeVista;
use super::planta::vista_vazia;
use super::{CodigoDeAviso, ParametrosVista, Vista};
use crate::vistas::geo::P;

/// O aviso de cada conteúdo que ainda não é desenhado nesta versão. O motivo aparece na janela da
/// prancha (a vista sai indisponível).
pub(crate) fn ainda_nao_disponivel(
    mut c: Construtor<'_>,
    movel: Id<Movel>,
    mensagem: &str,
) -> Vista {
    c.aviso(
        CodigoDeAviso::AindaNaoDisponivel,
        Some(IdQualquer::de(movel)),
        mensagem,
    );
    vista_vazia(c)
}

/// O tipo de vista de um conteúdo (entra no `Id` das entidades geradas).
pub(crate) fn tipo_de_vista(conteudo: ConteudoDaMarcenaria) -> TipoDeVista {
    match conteudo {
        ConteudoDaMarcenaria::Externa => TipoDeVista::MarcenariaExterna,
        ConteudoDaMarcenaria::Interna { .. } => TipoDeVista::MarcenariaInterna,
        ConteudoDaMarcenaria::Corte { .. } => TipoDeVista::MarcenariaCorte,
        ConteudoDaMarcenaria::QuadroDePecas { .. } => TipoDeVista::MarcenariaPecas,
        ConteudoDaMarcenaria::QuadroDeFerragens { .. } => TipoDeVista::MarcenariaFerragens,
        ConteudoDaMarcenaria::FichaDePeca { .. } => TipoDeVista::MarcenariaFicha,
    }
}

/// Nome do trecho para o texto do aviso: 0 é "A", 1 é "B"...
fn nome_do_trecho(trecho: u8) -> String {
    if trecho < 26 {
        char::from(b'A' + trecho).to_string()
    } else {
        format!("de número {trecho}")
    }
}

/// Gera a vista de detalhamento de marcenaria do móvel. Confere, nesta ordem: o móvel existe; o trecho
/// de `Interna` e de `Corte` existe no móvel (sem receita só há o trecho 0); a chapa da `FichaDePeca`
/// existe e é do próprio móvel. Depois despacha para o `gerar` do conteúdo.
pub fn gerar_detalhe_de_marcenaria(
    projeto: &Projeto,
    movel: Id<Movel>,
    conteudo: ConteudoDaMarcenaria,
    parametros: &ParametrosVista,
) -> Vista {
    let mut c = Construtor::novo(parametros, tipo_de_vista(conteudo));
    let Some(m) = projeto.obter(movel) else {
        c.aviso(
            CodigoDeAviso::ObjetoInexistente,
            Some(IdQualquer::de(movel)),
            "O móvel pedido não existe no projeto.",
        );
        return vista_vazia(c);
    };
    let trechos = m.receita.as_ref().map_or(1, |r| r.trechos.len());
    match conteudo {
        ConteudoDaMarcenaria::Interna { trecho } | ConteudoDaMarcenaria::Corte { trecho, .. }
            if usize::from(trecho) >= trechos =>
        {
            c.aviso(
                CodigoDeAviso::VistaInvalida,
                Some(IdQualquer::de(movel)),
                format!(
                    "O móvel não tem o trecho {}: ele tem {trechos} trecho(s).",
                    nome_do_trecho(trecho)
                ),
            );
            return vista_vazia(c);
        }
        ConteudoDaMarcenaria::FichaDePeca { chapa }
            if projeto.obter(chapa).map(|ch| ch.movel) != Some(movel) =>
        {
            c.aviso(
                CodigoDeAviso::ObjetoInexistente,
                Some(IdQualquer::de(chapa)),
                "A chapa da ficha não existe no projeto ou não é do móvel dela.",
            );
            return vista_vazia(c);
        }
        _ => {}
    }
    match conteudo {
        ConteudoDaMarcenaria::Externa => externa::gerar(c, movel),
        ConteudoDaMarcenaria::Interna { .. } => interna::gerar(c, movel),
        ConteudoDaMarcenaria::Corte { .. } => corte::gerar(c, movel),
        ConteudoDaMarcenaria::QuadroDePecas { .. } => quadro_de_pecas::gerar(c, movel),
        ConteudoDaMarcenaria::QuadroDeFerragens { .. } => quadro_de_ferragens::gerar(c, movel),
        ConteudoDaMarcenaria::FichaDePeca { .. } => ficha::gerar(c, movel),
    }
}

/// A projeção de uma ligação de cota no detalhamento de marcenaria do móvel. Só vale o próprio móvel
/// e as chapas dele; qualquer outra coisa devolve `None` (a ligação é mantida). Depois despacha para o
/// `projetar` do conteúdo (no M1a, todos devolvem `None`).
pub(crate) fn projetar(
    av: &mut Avaliador<'_>,
    movel: Id<Movel>,
    conteudo: ConteudoDaMarcenaria,
    l: &LigacaoObjeto,
    p: &Ponto3,
) -> Option<P> {
    let do_movel = match l.objeto.tabela {
        NomeTabela::Moveis => l.objeto.id == movel.uuid(),
        NomeTabela::Chapas => av
            .projeto
            .obter(Id::<Chapa>::de_uuid(l.objeto.id))
            .is_some_and(|ch| ch.movel == movel),
        _ => false,
    };
    if !do_movel {
        return None;
    }
    match conteudo {
        ConteudoDaMarcenaria::Externa => externa::projetar(av, movel, l, p),
        ConteudoDaMarcenaria::Interna { .. } => interna::projetar(av, movel, l, p),
        ConteudoDaMarcenaria::Corte { .. } => corte::projetar(av, movel, l, p),
        ConteudoDaMarcenaria::QuadroDePecas { .. } => quadro_de_pecas::projetar(av, movel, l, p),
        ConteudoDaMarcenaria::QuadroDeFerragens { .. } => {
            quadro_de_ferragens::projetar(av, movel, l, p)
        }
        ConteudoDaMarcenaria::FichaDePeca { .. } => ficha::projetar(av, movel, l, p),
    }
}
