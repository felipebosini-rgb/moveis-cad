//! A leitura de um modelo 3D num lugar só: o importador para os formatos dele e o leitor de .skp
//! (pacote `leitor_skp`) para o SketchUp, com a feature `skp`. Quem lê um modelo (a importação, a
//! reabertura de um projeto, a releitura com outra unidade) passa por aqui.

use importador::recursos::Recursos;
use importador::{Acompanhamento, Cena, ErroImportacao, Formato, Opcoes, ler_bytes_acompanhado};

/// Lê o modelo de `bytes` no `formato`, com cancelamento e progresso de `acomp`.
///
/// Os formatos do importador usam `recursos` e `opcoes` como [`ler_bytes_acompanhado`]. Um .skp
/// ([`Formato::Skp`]) vai para o `leitor_skp` com as opções dele (os limites do produto), e não usa
/// `recursos` nem `opcoes`. Sem a feature `skp`, o .skp dá [`ErroImportacao::SkpPeloLeitorSkp`].
pub fn ler(
    formato: Formato,
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroImportacao> {
    #[cfg(feature = "skp")]
    if formato == Formato::Skp {
        return ler_skp(bytes, acomp);
    }
    ler_bytes_acompanhado(formato, bytes, recursos, opcoes, acomp)
}

/// O .skp pelo `leitor_skp`. Cancelado vira [`ErroImportacao::Cancelado`]; o resto, a mensagem do leitor.
#[cfg(feature = "skp")]
fn ler_skp(bytes: &[u8], acomp: &Acompanhamento) -> Result<Cena, ErroImportacao> {
    leitor_skp::ler_como_cena_acompanhado(bytes.to_vec(), &leitor_skp::Opcoes::default(), acomp)
        .map(|lido| lido.cena)
        .map_err(|erro| match erro {
            leitor_skp::Erro::Cancelado => ErroImportacao::Cancelado,
            outro => ErroImportacao::LeitorSkp(outro.to_string()),
        })
}
