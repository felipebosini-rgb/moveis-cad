//! Detalhamento de marcenaria do móvel (D8, formato 26): a vista de cada [`ConteudoDaMarcenaria`]
//! (externa, interna, corte, quadros e ficha de peça) e a ligação de cota a uma chapa.
//!
//! Cada conteúdo tem o seu arquivo ao lado (`externa.rs`, `interna.rs`, `corte.rs`,
//! `quadro_de_pecas.rs`, `quadro_de_ferragens.rs`, `ficha.rs`). Esta parte confere o que vale para
//! todos (o móvel existe, o trecho existe, a chapa da ficha é do móvel) e despacha. Cada etapa
//! mexe só no seu arquivo. Conteúdo que ainda não tem desenho dá a vista vazia com o aviso
//! [`CodigoDeAviso::AindaNaoDisponivel`].
//!
//! Ferramentas comuns (M1b, usadas também por M2 e M3): `pecas` (as chapas do móvel com as partes
//! reais), `projecao` (os quadros, a regra de tapar e o contorno), `cadeia` (casas das cadeias de
//! cotas e as cotas de uma faixa), `bancada` (as placas da bancada, como na cena 3D) e `trecho`
//! (D8, M2 e M3: o sistema reto de um trecho, os limites das cadeias, as pontas, o tubo do cabideiro
//! e os avisos comuns).

#[cfg(test)]
mod apoio_de_teste;
mod baloes;
mod bancada;
mod cadeia;
mod corte;
mod externa;
mod ficha;
mod interna;
mod pecas;
mod projecao;
mod quadro_de_ferragens;
mod quadro_de_pecas;
pub(crate) mod tabela;
mod trecho;

use modelo::{
    Chapa, ConteudoDaMarcenaria, Cota, Id, IdQualquer, LigacaoObjeto, Medida, Movel, NomeTabela,
    Projeto, numero_do_movel,
};

use super::super::edicao::cota::direcao_da_cota;
use super::avaliador::{Avaliador, Ponto3};
use super::construtor::Construtor;
use super::ids::TipoDeVista;
use super::planta::vista_vazia;
use super::{CodigoDeAviso, ParametrosVista, Vista};
use crate::vistas::geo::P;

pub use quadro_de_ferragens::paginas_do_quadro_de_ferragens;
pub use quadro_de_pecas::{chapas_com_ficha, paginas_do_quadro_de_pecas};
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
// Sem uso desde o M7a (a ficha foi desenhada): fica para um conteúdo futuro que ainda não tenha desenho.
#[allow(dead_code)]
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

/// O título de um móvel no desenho: o número do móvel com a letra do ambiente e o nome em maiúsculas
/// ("A-03 ARMÁRIO"). Sem o código do ambiente ou sem o número, sai "A DEFINIR ARMÁRIO". É o mesmo
/// número dos quadros de peças e de ferragens (`numero_do_movel_ou_a_definir`), para que o desenho
/// e os quadros digam a mesma coisa.
pub(super) fn titulo_do_movel(projeto: &Projeto, movel: Id<Movel>) -> String {
    let Some(m) = projeto.obter(movel) else {
        return String::new();
    };
    let codigo = projeto
        .ambientes()
        .obter(m.ambiente)
        .map_or(0, |a| a.codigo);
    let (numero, _) = numero_do_movel_ou_a_definir(codigo, m.numero);
    format!("{numero} {}", m.nome.to_uppercase())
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
/// `projetar` do conteúdo. Cada conteúdo decide a sua projeção; o conteúdo sem desenho dá a vista
/// vazia com o aviso, e a ligação é mantida.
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

/// Ao religar uma cota da marcenaria, o ajuste 271 (casas) nunca diminui: vira o maior entre o
/// gravado e o que a medida nova pede. A medida é a projeção do vão da cota na direção dela. Cota
/// sem o ajuste 271 não ganha um (o ajuste nasce só em `cota_da_candidata`).
pub(crate) fn ajustar_casas_ao_religar(cota: &mut Cota) {
    let (dx, dy) = (
        cota.ponto14.x - cota.ponto13.x,
        cota.ponto14.y - cota.ponto13.y,
    );
    let (ux, uy) = direcao_da_cota(cota.tipo, cota.rotacao, cota.ponto13, cota.ponto14);
    let Some(medida) = Medida::de_mm((dx * ux + dy * uy).abs()) else {
        return;
    };
    let Some(ajuste) = cota.ajustes.iter_mut().find(|v| v.codigo == 271) else {
        return;
    };
    let Ok(atual) = ajuste.valor.parse::<u8>() else {
        return;
    };
    let nova = cadeia::casas_da_cadeia(&[medida]);
    if atual < nova {
        ajuste.valor = nova.to_string();
    }
}
