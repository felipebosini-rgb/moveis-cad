//! Instalador do Axiordos Arq para Windows: o núcleo, sem telas.
//!
//! O programa de instalação embute um pacote (ZIP com `manifesto.json` — anexado ao final do
//! executável como overlay ou embutido pelo `build.rs`) e faz quatro operações, cada uma como
//! transação com diário (ver [`transacao`]): instalar, atualizar, reparar e desinstalar. A regra
//! número 1 é nunca apagar arquivo do usuário: só sai o que está no registro de instalação
//! (`instalacao.json`), e pasta só sai vazia.
//!
//! Tudo o que toca o Windows fica atrás do trait [`sistema::Sistema`], para o motor ser testado
//! no Linux com a implementação em memória.

pub mod diario;
pub mod empacotar;
pub mod erro;
pub mod fluxo;
pub mod instalacao;
pub mod local;
pub mod pacote;
pub mod processo;
pub mod registro_de_eventos;
pub mod sistema;
#[cfg(windows)]
pub mod sistema_windows;
pub mod transacao;

pub use erro::{Codigo, Erro, Resultado};
pub use pacote::Pacote;
pub use transacao::recuperar_se_preciso;

/// O pacote embutido pelo `build.rs` (variável `AXARQ_PACOTE_INSTALADOR` na compilação), se
/// houver. Um ZIP vazio (o "instalador de desenvolvimento") devolve `None`.
///
/// Para pacotes grandes (como o acervo completo de materiais, >500 MiB), prefira anexar o ZIP ao
/// final do executável base (`empacotar --anexar-em`) e abrir via [`Pacote::abrir_embutido`], que
/// evita o limite do linker PE/COFF no Windows.
pub fn pacote_embutido() -> Option<&'static [u8]> {
    const EMBUTIDO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pacote.zip"));
    /// Tamanho de um ZIP sem entradas (só o registro do fim do diretório central).
    const ZIP_VAZIO: usize = 22;
    (EMBUTIDO.len() > ZIP_VAZIO).then_some(EMBUTIDO)
}
