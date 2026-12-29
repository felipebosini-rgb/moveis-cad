//! Modelo livre seguro (etapa 1A): a camada que fica entre o núcleo de modelagem livre (`sketchcraft-core`,
//! cópia podada em `third_party/sketchcraft-core`) e o resto do programa.
//!
//! - `unidades`: a única conversão de unidades (metros do núcleo, milímetros e `Medida` do nosso modelo).
//! - `malha`: a malha do modelo livre para a cena (triângulos, arestas e materiais em mm).
//! - `seguro`: `ModeloLivre`, a única porta de alteração (`operar`), com checagens, desfazer e prazo.
//! - `peca_fechada`: conferência de peça fechada (volume e faces viradas para dentro). Só a conta, sem tela.
//! - `juntar`: une de 2 a 80 peças fechadas numa só, ou recusa com o motivo (etapa 2E, PR 4). Só a conta, sem tela.
//! - `fresta`: a conferência de fresta do Juntar (a conta; sem tela).
//! - `caminho`: qual conta une o Juntar (a de hoje ou a nova) e como os testes a trocam. Sem tela.
//! - `uniao_exata`: a união do Juntar para curvas e furos (biblioteca manifold-rust). Por enquanto só os testes a usam.
//! - `pintar`: pinta faces com um material do projeto, guardado na tabela de materiais (etapa 2E, P7a). Só o modelo; sem tela.
//! - `veio`: o veio da face pintada, em mm: onde a foto do material cai em cada face (etapa 2E, P8a). Só a conta; sem tela.
//! - `placa`: cada peça do desenho como chapa (V1a): medidas, pintura e veio, ou o motivo de não ser placa. Só a conta.
//! - `grupos`: os grupos do usuário (de que grupo é cada alvo, o que há dentro, o apagar de um grupo e a limpeza dos
//!   vazios). Só o modelo; a tela ainda não os usa.
//! - `casos`: casos de prova (o modelo acima do teto de cantos). Só com a feature `casos`, que os testes ligam.
//!
//! Os testes de aprovação da etapa 0 estão em `tests/aprovacao.rs`; os das lacunas do núcleo, em `tests/lacunas.rs`.

pub mod agrupar;
pub mod alvos;
pub mod arcos;
pub mod arvore;
mod caminho;
#[cfg(feature = "casos")]
pub mod casos;
mod celulas;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(feature = "casos"), allow(dead_code))]
mod conta_separada;
pub mod contorno_da_placa;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(feature = "casos"), allow(dead_code))]
mod cor_da_uniao;
pub mod desenho;
mod fresta;
pub mod geometria;
pub mod grupos;
pub mod guias;
pub mod juntar;
pub mod malha;
mod paralelo;
pub mod peca_fechada;
pub mod pintar;
pub mod placa;
mod placa_curva;
pub mod puxar;
pub mod seguro;
pub mod transformar;
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(feature = "casos"), allow(dead_code))]
mod uniao_exata;
pub mod unidades;
mod veio;

pub use alvos::{AlvoRef, AlvosLivres, Ligados};
pub use arvore::ArvoreDeTriangulos;
pub use geometria::{caixa_em_mm, de_geometria, para_geometria, para_geometria_a_partir};
/// As matrizes e os vetores de `f64` que o núcleo usa (reexportados: quem usa o modelo livre não declara `glam` à parte).
pub use glam::{DMat4, DVec3};
pub use guias::{GuiaLivre, MAXIMO_DE_GUIAS};
pub use malha::{MalhaLivre, MaterialLivre, TrianguloLivre, malha_do_modelo, medidas_do_modelo_mm};

pub use seguro::{
    ErroAbertura, ErroLivre, LARGURA_MINIMA_M, LIMITE_COORDENADA_M, LIMITE_ENTIDADES,
    LIMITE_EXPANDIDO, ModeloLivre, Reparo, contar_entidades, verificar,
};
