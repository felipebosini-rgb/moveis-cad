//! Biblioteca da empresa do Axiordos Arq: o objeto importado (GLB, SKP e outros) guardado para usar de
//! novo em outros projetos, sem importar de novo.
//!
//! Uma pasta por item: `<id>/item.json`, `objeto.glb` e `miniatura.jpg`. Sem índice central: a pasta pode
//! estar na rede, com várias pessoas gravando. O nome do item nunca vira caminho (o id é próprio, ASCII).
//!
//! - [`guardar`]: gravação atômica (pasta temporária com ponto, renomeada no fim).
//! - [`ler`]: leitura que trata tudo como dado de fora. Item estragado vai para [`Lido::problemas`] com o
//!   motivo; item pela metade é ignorado.
//! - [`ler_glb`]: o GLB de um item, conferido de novo pelo sha256 (é o que a inserção usa).
//! - [`editar`] e [`excluir`]: nome e subcategoria; exclusão move a pasta para `lixeira/`.
//!
//! O que pode ser guardado (quarentena, exame) é decidido por quem chama (o editor). Este crate só
//! grava e lê o formato. Usa o [`acervo`] para a subcategoria e o apoio, que são os mesmos do acervo.
#![forbid(unsafe_code)]

pub mod erro;
pub mod item;
pub mod pasta;

pub use erro::ErroBiblioteca;
pub use item::{
    CREDITO_MAXIMO_BYTES, FORMATO, FORMATO_COM_CREDITO, ItemDaBiblioteca, Medida, NovoItem,
    formato_para, validar_credito, validar_id, validar_medida, validar_nome, validar_receita,
    validar_texto_opcional,
};
pub use pasta::{
    ARQUIVO_DA_MINIATURA, ARQUIVO_DO_ITEM, ARQUIVO_DO_OBJETO, CacheDeLeitura, ItemLido,
    LIMITE_GLB_BYTES, LIMITE_ITEM_JSON_BYTES, LIMITE_MINIATURA_BYTES, LeitorDeArquivo, Lido,
    PASTA_DA_LIXEIRA, Problema, criar_pasta_padrao, editar, excluir, guardar, ler, ler_com_cache,
    ler_com_cache_com_leitor, ler_glb,
};
