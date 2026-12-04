//! Estado da sessão de edição do Axiordos Arq, **sem tela e sem GPU**: totalmente testável.
//!
//! # Partes
//!
//! - [`camera`]: órbita, deslocar, aproximar, vistas prontas, perspectiva/paralela, enquadrar.
//! - [`mouse`]: esquemas SketchUp / Promob / AutoCAD (botões, modificadores e roda → ações de
//!   câmera), com as fontes documentadas.
//! - [`configuracao`]: configuração do usuário (serde), com a "primeira abertura".
//! - [`selecao`]: regra de hierarquia (móvel → chapa), contexto, Esc e caixa de seleção.
//! - [`fita`]: atração (snap) e comando da fita métrica, com medida digitada.
//! - [`medida`]: leitura de "1200", "1200mm", "1,2m" em milímetros.
//! - [`abas`]: abas Planta e 3D, e o estado dividido.
//! - [`bandejas`]: o que as bandejas da direita mostram (móvel selecionado, chapas, estrutura).
//! - [`sessao`]: junta tudo em torno de um [`modelo::Projeto`].
//! - [`exemplo`]: projeto de demonstração.
//!
//! Nada aqui sabe de janela, de GPU ou do sistema operacional: o arquivo chega como bytes e a
//! configuração como texto.
#![forbid(unsafe_code)]

pub mod abas;
pub mod bandejas;
pub mod camera;
pub mod configuracao;
pub mod exemplo;
pub mod fita;
pub mod medida;
pub mod mouse;
pub mod selecao;
pub mod sessao;

pub use abas::{Aba, AreaDeVistas};
pub use camera::{Camera, TipoProjecao, VistaPronta};
pub use configuracao::Configuracao;
pub use fita::{ErroFita, Fita, Medicao, Snap, TipoSnap};
pub use medida::{ErroMedida, ler_medida};
pub use mouse::{AcaoCamera, Botoes, EsquemaMouse, Modificadores};
pub use selecao::{Contexto, Item, ModoSelecao, Retangulo, Selecao};
pub use sessao::{ArquivosDoRecurso, ErroImportar, Ferramenta, PIXELS_POR_PASSO_DE_ZOOM, Sessao};
