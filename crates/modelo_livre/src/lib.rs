//! Modelo livre seguro (etapa 1A): a camada que fica entre o núcleo de modelagem livre (`sketchcraft-core`,
//! cópia podada em `third_party/sketchcraft-core`) e o resto do programa.
//!
//! - `unidades`: a única conversão de unidades (metros do núcleo, milímetros e `Medida` do nosso modelo).
//! - `seguro`: `ModeloLivre`, a única porta de alteração (`operar`), com checagens, desfazer e prazo.
//!
//! Os testes de aprovação da etapa 0 estão em `tests/aprovacao.rs`; os das lacunas do núcleo, em `tests/lacunas.rs`.

pub mod geometria;
pub mod seguro;
pub mod unidades;

pub use geometria::{de_geometria, para_geometria};

pub use seguro::{
    ErroAbertura, ErroLivre, LARGURA_MINIMA_M, LIMITE_COORDENADA_M, LIMITE_ENTIDADES,
    LIMITE_EXPANDIDO, ModeloLivre, Reparo, contar_entidades, verificar,
};
