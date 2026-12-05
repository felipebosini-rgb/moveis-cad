//! Os comandos de desenho e de edição (etapa 5B), **sem tela e sem GPU**, que compilam para
//! `wasm32-unknown-unknown`.
//!
//! Cada comando é uma função pura sobre o `Documento2D` e parâmetros **já resolvidos** (pontos,
//! distâncias, `Id` selecionados): a captura de pontos, a leitura do teclado e o desenho da prévia
//! são da etapa 5C (a máquina de estados da linha de comando).
//!
//! # Regras comuns
//!
//! - Devolvem um [`ResultadoEdicao`] (o mesmo do módulo `edicao`): `mudou`, `recusa` tipada
//!   (`Recusa::Comando(MotivoDeComando)` ou uma recusa da edição), `avisos`, `ids_afetados`. Quem
//!   recusa deixa o documento **idêntico** (`==`): cada comando calcula tudo antes de mudar.
//! - **Um comando é um passo de desfazer** (E13): quem chama o roda dentro de
//!   [`crate::edicao::editar_desenho`] (ou [`executar`], que faz isso com o nome do comando) e o
//!   `Historico` guarda uma transação só.
//! - **Camadas**: travada não se altera (E16); desligada e congelada tampouco (e não servem de
//!   aresta). A camada travada **pode ser copiada** e **serve de aresta de corte e de limite** (o
//!   AutoCAD também deixa: o aparar e o estender só mudam o objeto escolhido). Ver `base`.
//! - **Cotas ligadas** acompanham o que andou, no mesmo passo, pela regra da etapa 3C.
//! - Tolerâncias em `geo` (1e-9 relativa à coordenada, mínimo 1e-9 na unidade do desenho).
//! - Entidade degenerada, número não finito, círculo de raio gigante e bojo extremo recusam em
//!   vez de dar pânico ou laço sem fim.
//!
//! # Módulos
//!
//! - `desenho`: linha, polilinha, círculo, arco, retângulo, texto, MTEXT, ponto, cota linear e
//!   alinhada ligada, hachura;
//! - `movimento`: mover, copiar, girar, escalar, espelhar, arranjo retangular e polar;
//! - `cortar` (aparar e estender), `deslocar`, `concordar` (concordância e chanfro), `esticar`,
//!   `quebrar` (quebrar e alongar), `unir`, `explodir`, `ordem` (ordem de desenho) e
//!   `propriedades` (igualar, camada, cor e tipo de linha);
//! - `comando`: o enum [`Comando`], os [`Pedido`]s da linha de comando, a [`MemoriaDosComandos`] e
//!   [`executar`];
//! - `geo`, `transformacao`, `base`: a geometria, as transformações e o plano de mudanças.

mod apagar;
mod base;
pub mod comando;
pub mod concordar;
pub mod cortar;
pub mod desenho;
pub mod deslocar;
pub mod esticar;
pub mod explodir;
pub mod geo;
mod motivo;
pub mod movimento;
pub mod ordem;
pub mod propriedades;
pub mod quebrar;
pub mod transformacao;
pub mod unir;

pub use apagar::apagar;
pub use base::Contexto;
pub use comando::{
    Comando, MemoriaDosComandos, ModoDeAparar, NomeDoComando, Opcao, Pedido, TipoDePedido, aplicar,
    executar, numero_em_texto,
};
pub use motivo::MotivoDeComando;
