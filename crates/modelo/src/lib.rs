//! Modelo do projeto do Axiordos Arq: tipos, tabelas, transação, desfazer e validação.
//!
//! Sem leitura de disco e sem interface. Especificação: "Modelo do projeto e formato de
//! arquivo" e `docs/especificacoes/2026-12-04-nucleo-de-chapas.md`.
//!
//! # Visão geral
//!
//! - O [`Projeto`] é um conjunto de [`Tabela`]s de objetos com identificador fixo
//!   ([`Id`]). Um objeto aponta para outro pelo identificador, nunca por posição.
//! - **O único caminho para alterar é [`Projeto::transacao`].** A transação anota o estado
//!   de cada objeto antes e depois, valida o projeto inteiro ao final e devolve um
//!   [`Registro`]. Se algo falhar, o projeto volta exatamente ao estado anterior.
//! - O [`Historico`] guarda registros para desfazer e refazer; [`Projeto::aplicar`]
//!   reaplica um registro (refazer, recuperação, sincronização).
//!
//! # Medidas e eixos
//!
//! - Medida de chapa e de usinagem: [`Medida`], inteiro em micrômetros, gravado em mm
//!   decimais no JSON.
//! - Posição e rotação no espaço, paredes, planta e malhas: `f64` em milímetros, com o eixo
//!   Z para cima ([`Transformacao`]).
//! - Convenção local da chapa, das faces e das bordas: módulo [`usinagem`].
//!
//! # JSON
//!
//! Tudo o que é gravado deriva `Serialize`/`Deserialize`. Nomes de campo em `snake_case`,
//! em português. Enums só de casos simples viram texto (`"principal"`); enums com dados
//! levam a variante no campo `tipo` (ou `modelo` na regra de furação, `tabela` na
//! alteração), e quando a variante carrega um valor sem nome ele vai em `valor`. Tabelas são
//! objetos com o UUID em texto como chave.
#![forbid(unsafe_code)]

mod ajuste;
mod ambiente;
mod apresentacao;
mod aviso;
mod catalogo;
mod chapa;
mod chave;
mod erro;
mod geometria;
mod historico;
mod id;
mod malha;
mod medida;
mod movel;
mod objeto;
mod padrao;
mod projeto;
mod receita;
mod registro;
mod tabela;
mod transacao;
pub mod usinagem;
mod validacao;

pub use ajuste::{Ajuste, Alvo, Campo, Mudanca, Valor};
pub use ambiente::{Abertura, Ambiente, LadoReferencia, Parede, SentidoAbertura, TipoAbertura};
pub use apresentacao::{Camera, Cena, Desenho2D, DonoDesenho, Etiqueta, Projecao};
pub use aviso::{AvisoAceito, RefObjeto};
pub use catalogo::{
    FaixaQuantidade, ItemFerragem, Material, ProfundidadeTambor, RegraCavilha,
    RegraCorredicaTelescopica, RegraDobradicaCaneco, RegraFuracao, RegraMinifix,
    RegraParafusoMontagem, RegraPuxador, RegraSuportePrateleira, TabelaQuantidade, TipoMaterial,
};
pub use chapa::{Chapa, Fitas, Veio};
pub use chave::{ChapasDaFerragem, Chave, ChaveFerragem, Origem, Papel, TipoFerragem};
pub use erro::{Erro, TipoEsperado};
pub use geometria::{PontoPlanta, Transformacao};
pub use historico::{Historico, LIMITE_PADRAO};
pub use id::Id;
pub use malha::{DicasChapa, Eixo, ObjetoMalha, Recurso};
pub use medida::{Medida, Ponto2, Ponto3, UM_POR_MM};
pub use movel::{FerragemAplicada, Movel};
pub use objeto::{Alteracao, IdQualquer, NomeTabela, Objeto};
pub use padrao::{
    BordasComFita, Folgas, Fundo, ItensPadrao, JuncaoCaixa, Limites, Montagem, PadraoConstrutivo,
    PosicaoPuxador, PuxadorGaveta, PuxadorPorta, RegraFita, VaoMaximoPrateleira,
};
pub use projeto::{Meta, Projeto, VERSAO_FORMATO};
pub use receita::{
    Base, Caixa, Conteudo, Frente, Item, LadoPorta, Receita, Sentido, Sobreposicao, Tamanho, Tampo,
    TipoFrente, Vao,
};
pub use registro::{Entrada, Registro};
pub use tabela::Tabela;
pub use transacao::Tx;
pub use usinagem::{Borda, Dimensoes, Face, OrigemUsinagem, Usinagem};
pub use uuid::Uuid;
