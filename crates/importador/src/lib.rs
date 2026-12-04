//! Importador de modelos 3D do Axiordos Arq.
//!
//! Modelos importados (glTF do plugin do SketchUp, OBJ, Collada...) chegam como
//! malhas de triângulos. Este pacote sugere ao usuário quais peças são chapas
//! (painéis de MDF), já com as medidas.
//!
//! Por enquanto só existe a função pura de medição, em [`candidatas`]. Leitura
//! de arquivos e interface ficam para etapas posteriores.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod candidatas;
