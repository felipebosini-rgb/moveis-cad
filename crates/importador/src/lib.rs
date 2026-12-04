//! Importador de modelos 3D do Axiordos Arq.
//!
//! Modelos importados (glTF do plugin do SketchUp, OBJ, Collada...) chegam como
//! malhas de triângulos. Este pacote sugere ao usuário quais peças são chapas
//! (painéis de MDF), já com as medidas.
//!
//! Hoje o pacote tem duas partes: a função pura de medição, em [`candidatas`], e a
//! leitura de arquivos glTF binários (`.glb`), em [`gltf`], que devolve a cena com a
//! medição de chapa por nó. Outros formatos (OBJ, Collada...), buffers externos e
//! interface ficam para etapas posteriores.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod candidatas;
pub mod cena;
pub mod gltf;
pub mod recursos;
#[allow(dead_code)] // usado pelos leitores de OBJ e Collada (tarefas 4 e 6)
mod triangular;
