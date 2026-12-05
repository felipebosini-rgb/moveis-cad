//! A edição dentro do projeto: transação e desfazer do `modelo`.
//!
//! O padrão é o do resto do programa (`editor`: `Projeto::transacao` e depois
//! `Historico::registrar`): a mudança é uma transação, que valida o projeto inteiro e devolve o
//! [`modelo::Registro`] com o "antes" e o "depois" do objeto tocado (aqui, o `Desenho2D` inteiro);
//! o registro vai ao [`Historico`], que desfaz e refaz.
//!
//! # Custo
//!
//! O registro guarda o documento **inteiro** antes e depois, e a transação valida o projeto todo. Os
//! números medidos estão no rastreio ("Capacidade" e "Etapa 3B").

use modelo::{Desenho2D, Documento2D, Erro, Historico, Id, Projeto};

/// Edita o documento do desenho `desenho` numa transação do projeto e registra o passo no histórico.
///
/// `editar` recebe o documento e devolve o que quiser (em geral um [`super::ResultadoEdicao`]). O
/// registro vai ao histórico com o `nome` do passo **só se o documento mudou** (se a edição foi
/// recusada e deixou tudo igual, o registro é vazio e o histórico o ignora: nada entra, e os passos
/// a refazer ficam).
///
/// - Se a transação falhar (desenho inexistente; o documento editado não passa na validação do
///   projeto: número que não é finito, `Id` repetido, ligação ou contorno para entidade de outra
///   lista), o projeto volta ao estado anterior e o erro é devolvido; o histórico não muda.
/// - Desfazer e refazer são do [`Historico`] (`desfazer(&mut projeto)`): o documento volta idêntico
///   (`==`), com os mesmos `Id` e as entidades apagadas na mesma posição da lista.
///
/// Uma edição de vários passos do usuário (um arrasto: uma edição por movimento do mouse) usa os
/// grupos do histórico (`iniciar_grupo`, `registrar_no_grupo`, `encerrar_grupo`); esta função
/// registra como passo próprio.
pub fn editar_desenho<R>(
    projeto: &mut Projeto,
    historico: &mut Historico,
    desenho: Id<Desenho2D>,
    nome: &str,
    editar: impl FnOnce(&mut Documento2D) -> R,
) -> Result<R, Erro> {
    let (resultado, registro) = projeto.transacao(nome, |tx| {
        tx.alterar(desenho, |d: &mut Desenho2D| editar(&mut d.documento))
    })?;
    historico.registrar(registro);
    Ok(resultado)
}
