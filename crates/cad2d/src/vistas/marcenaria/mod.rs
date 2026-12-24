//! Detalhamento de marcenaria do móvel (D8, formato 26): a vista de cada [`ConteudoDaMarcenaria`]
//! (externa, interna, corte, quadros e ficha de peça) e a ligação de cota a uma chapa.
//!
//! Cada conteúdo tem o seu arquivo ao lado (`externa.rs`, `interna.rs`, `corte.rs`,
//! `quadro_de_pecas.rs`, `quadro_de_ferragens.rs`, `ficha.rs`). Esta parte confere o que vale para
//! todos (o móvel existe, o trecho existe, a chapa da ficha é do móvel) e despacha. Cada etapa
//! mexe só no seu arquivo. Os quadros são desenhados desde o M4a; os outros conteúdos dão a vista
//! vazia com o aviso [`CodigoDeAviso::AindaNaoDisponivel`] até a etapa deles.

mod corte;
mod externa;
mod ficha;
mod interna;
mod quadro_de_ferragens;
mod quadro_de_pecas;
mod tabela;

use modelo::{
    Chapa, ConteudoDaMarcenaria, Id, IdQualquer, LigacaoObjeto, Movel, NomeTabela, Projeto,
    numero_do_movel,
};

use super::avaliador::{Avaliador, Ponto3};
use super::construtor::Construtor;
use super::ids::TipoDeVista;
use super::planta::vista_vazia;
use super::{CodigoDeAviso, ParametrosVista, Vista};
use crate::vistas::geo::P;

pub use quadro_de_ferragens::paginas_do_quadro_de_ferragens;
pub use quadro_de_pecas::paginas_do_quadro_de_pecas;
pub use tabela::LINHAS_POR_PAGINA_DO_QUADRO;

/// O texto de uma célula que não tem dado (o número, o material ou o item ainda não existem).
pub(super) const A_DEFINIR: &str = "A DEFINIR";

/// O número do móvel nos títulos e nas mensagens da marcenaria ("A-03"), e se ele é de verdade. Sem o
/// código do ambiente ou sem o número do móvel, o número INTEIRO vira "A DEFINIR": "A-00" pareceria
/// um número bom.
pub(super) fn numero_do_movel_ou_a_definir(
    codigo_ambiente: u32,
    numero_movel: u32,
) -> (String, bool) {
    if codigo_ambiente == 0 || numero_movel == 0 {
        (A_DEFINIR.to_owned(), false)
    } else {
        (numero_do_movel(codigo_ambiente, numero_movel), true)
    }
}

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
                    modelo::nome_do_trecho(usize::from(trecho))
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
        ConteudoDaMarcenaria::Externa => externa::gerar(c, projeto, movel),
        ConteudoDaMarcenaria::Interna { trecho } => interna::gerar(c, projeto, movel, trecho),
        ConteudoDaMarcenaria::Corte { trecho, posicao } => {
            corte::gerar(c, projeto, movel, trecho, posicao)
        }
        ConteudoDaMarcenaria::QuadroDePecas { pagina } => {
            quadro_de_pecas::gerar(c, projeto, movel, pagina)
        }
        ConteudoDaMarcenaria::QuadroDeFerragens { pagina } => {
            quadro_de_ferragens::gerar(c, projeto, movel, pagina)
        }
        ConteudoDaMarcenaria::FichaDePeca { chapa } => ficha::gerar(c, projeto, movel, chapa),
    }
}

/// A projeção de uma ligação de cota no detalhamento de marcenaria do móvel. Só vale o próprio móvel
/// e as chapas dele; qualquer outra coisa devolve `None` (a ligação é mantida). Depois despacha para o
/// `projetar` do conteúdo. Os que ainda não são desenhados devolvem `None`; os quadros nem têm `projetar`.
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
        ConteudoDaMarcenaria::Interna { trecho } => interna::projetar(av, movel, trecho, l, p),
        ConteudoDaMarcenaria::Corte { trecho, .. } => corte::projetar(av, movel, trecho, l, p),
        ConteudoDaMarcenaria::QuadroDePecas { .. }
        | ConteudoDaMarcenaria::QuadroDeFerragens { .. } => None,
        ConteudoDaMarcenaria::FichaDePeca { chapa } => ficha::projetar(av, chapa, l, p),
    }
}
