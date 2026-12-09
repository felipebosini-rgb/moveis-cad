//! As funções de entrada: [`verificar`] e [`verificar_moveis`] (contexto padrão, com a
//! previsão de chaves do motor) e [`verificar_com`] e [`verificar_moveis_com`] (contexto dado
//! por quem chama, por exemplo com as revisões do catálogo da empresa).

use modelo::{Id, Movel, Projeto};

use super::achado::{Achado, Contexto};
use super::saida::Saida;
use super::vista::Conferencia;
use super::{
    arremates, atravessam, cabideiros, corredicas, dobradicas, ferragens, fitas, fundo, furos,
    geracao, informacoes, juncoes, limites_da_peca, orfaos, pecas, portas, prateleiras, receita,
    sobreposicao, tamponamentos,
};

/// Verifica o projeto inteiro com o contexto padrão: a previsão de chaves do motor
/// ([`PrevisaoDoMotor`](crate::motor::PrevisaoDoMotor)), sem catálogo da empresa (a informação de revisão antiga não é
/// avaliada) e a versão atual do motor. Mesmas garantias de [`verificar_com`].
pub fn verificar(projeto: &Projeto) -> Vec<Achado> {
    verificar_com(projeto, &contexto_padrao())
}

/// Verifica só os móveis dados, com o contexto padrão de [`verificar`]. Mesmas garantias de
/// [`verificar_moveis_com`].
pub fn verificar_moveis(projeto: &Projeto, moveis: &[Id<Movel>]) -> Vec<Achado> {
    verificar_moveis_com(projeto, moveis, &contexto_padrao())
}

fn contexto_padrao() -> Contexto<'static> {
    Contexto::novo()
}

/// Verifica o projeto inteiro. Função pura: o mesmo projeto e o mesmo contexto dão sempre a
/// mesma lista, ordenada por (móvel, código, objetos).
///
/// Além dos achados de cada móvel, traz o achado de informação dos materiais e ferragens do
/// projeto com revisão antiga que nenhum móvel usa. Nunca entra em pânico, qualquer que seja
/// o conteúdo do projeto (medidas zero, contornos vazios, números enormes).
pub fn verificar_com(projeto: &Projeto, contexto: &Contexto<'_>) -> Vec<Achado> {
    let moveis: Vec<Id<Movel>> = projeto.moveis().ids().collect();
    executar(projeto, contexto, &moveis, true)
}

/// Verifica só os móveis dados (os que não existem no projeto são ignorados). Serve à
/// conferência incremental: a interface obtém os móveis afetados por uma transação com
/// [`moveis_afetados`](super::moveis_afetados) e confere só eles.
///
/// Os achados de um móvel são os mesmos que [`verificar_com`] daria para ele. Não traz o achado
/// do projeto sobre itens de catálogo que nenhum móvel usa.
pub fn verificar_moveis_com(
    projeto: &Projeto,
    moveis: &[Id<Movel>],
    contexto: &Contexto<'_>,
) -> Vec<Achado> {
    executar(projeto, contexto, moveis, false)
}

fn executar(
    projeto: &Projeto,
    contexto: &Contexto<'_>,
    moveis: &[Id<Movel>],
    do_projeto: bool,
) -> Vec<Achado> {
    let conf = Conferencia::novo(projeto, contexto);
    let mut saida = Saida::novo(projeto);
    let mut ordenados: Vec<Id<Movel>> = moveis.to_vec();
    ordenados.sort();
    ordenados.dedup();
    for id in ordenados {
        let Some(vista) = conf.vista(id) else {
            continue;
        };
        pecas::conferir(&conf, &vista, &mut saida);
        limites_da_peca::conferir(&conf, &vista, &mut saida);
        sobreposicao::conferir(&conf, &vista, &mut saida);
        furos::conferir(&conf, &vista, &mut saida);
        ferragens::conferir(&conf, &vista, &mut saida);
        fundo::conferir(&conf, &vista, &mut saida);
        dobradicas::conferir(&conf, &vista, &mut saida);
        corredicas::conferir(&conf, &vista, &mut saida);
        prateleiras::conferir(&conf, &vista, &mut saida);
        portas::conferir(&conf, &vista, &mut saida);
        cabideiros::conferir(&conf, &vista, &mut saida);
        tamponamentos::conferir(&conf, &vista, &mut saida);
        arremates::conferir(&conf, &vista, &mut saida);
        fitas::conferir(&conf, &vista, &mut saida);
        atravessam::conferir(&conf, &vista, &mut saida);
        orfaos::conferir(&conf, &vista, &mut saida);
        informacoes::conferir(&conf, &vista, &mut saida);
        juncoes::conferir(&conf, &vista, &mut saida);
        receita::conferir(&conf, &vista, &mut saida);
        // Depois dos específicos (CH020 a CH025), que o CH026 não repete.
        geracao::conferir(&conf, &vista, &mut saida);
    }
    if do_projeto {
        informacoes::conferir_projeto(&conf, &mut saida);
    }
    saida.finalizar()
}
