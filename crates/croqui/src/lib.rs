//! Croqui: o traço da caneta vira parede reta e cômodo.
//!
//! Pacote de Rust puro, sem tela e sem disco. Depende só do `modelo`; `cad2d` e `arquivo` entram
//! só nos testes. Tudo em mm, `f64`, Y para cima.
//!
//! - [`linear`]: mínimos quadrados com restrições lineares (projeção ortogonal).
//! - [`rede`]: nós e trechos das paredes de um nível, deduzidos (não gravados).
//! - [`traco`]: simplificação do traço e cantos.
//! - [`retificar`]: ângulos retos e pontas presas em nós e eixos.
//! - [`criar`]: a transação que cria as paredes e atualiza os cômodos.
//! - [`elevacao`]: a parede vista de frente, medida do canto esquerdo do cômodo (sem tela).
//! - [`gestos`]: o traço reconhecido vira porta, janela, apagar ou parede (e grava porta e janela).
//! - [`itens`]: porta, janela e vão no toque, virar a porta, e apagar parede ou abertura por toque.
//! - [`medidas`]: corrige uma cota e a planta acompanha (mínimos quadrados com travas).
#![forbid(unsafe_code)]

pub mod criar;
pub mod elevacao;
pub mod gestos;
pub mod itens;
pub mod linear;
pub mod medidas;
pub mod rede;
pub mod retificar;
pub mod traco;
