//! A leitura de um modelo 3D num lugar só: o importador para os formatos dele e o leitor de .skp
//! (pacote `leitor_skp`) para o SketchUp, com a feature `skp`. Quem lê um modelo (a importação, a
//! reabertura de um projeto, a releitura com outra unidade) passa por aqui.

use std::sync::Arc;
use std::time::Duration;

use importador::recursos::Recursos;
use importador::{Acompanhamento, Cena, ErroImportacao, Formato, Opcoes, ler_bytes_acompanhado};

/// Prazo da leitura de um .skp por padrão (o mesmo de `leitor_skp::Opcoes::default()`): reabrir um
/// projeto e a releitura com outra unidade, que não se cancelam, não passam disso.
const PRAZO_PADRAO: Duration = Duration::from_secs(30);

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
    ler_com_prazo(formato, bytes, recursos, opcoes, acomp, PRAZO_PADRAO)
}

/// Como [`ler`], com o prazo da leitura de .skp dado por quem chama (`tempo_maximo` do `leitor_skp`).
/// `Duration::MAX` tira o prazo: a importação pela tela usa, porque a pessoa pode cancelar, e um .skp
/// que um glTF do mesmo tamanho leria não pode dar "tempo esgotado". Os outros formatos não têm prazo
/// e ignoram o valor.
pub fn ler_com_prazo(
    formato: Formato,
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
    tempo_maximo: Duration,
) -> Result<Cena, ErroImportacao> {
    #[cfg(feature = "skp")]
    if formato == Formato::Skp {
        return ler_skp(Arc::from(bytes), acomp, tempo_maximo);
    }
    let _ = tempo_maximo;
    ler_bytes_acompanhado(formato, bytes, recursos, opcoes, acomp)
}

/// Como [`ler`], compartilhando um buffer [`Arc<[u8]>`] sem copiar um `.skp` grande.
pub fn ler_compartilhado(
    formato: Formato,
    bytes: Arc<[u8]>,
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroImportacao> {
    ler_com_prazo_compartilhado(formato, bytes, recursos, opcoes, acomp, PRAZO_PADRAO)
}

/// Como [`ler_com_prazo`], compartilhando um buffer [`Arc<[u8]>`] sem copiar um `.skp` grande.
pub fn ler_com_prazo_compartilhado(
    formato: Formato,
    bytes: Arc<[u8]>,
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
    tempo_maximo: Duration,
) -> Result<Cena, ErroImportacao> {
    #[cfg(feature = "skp")]
    if formato == Formato::Skp {
        return ler_skp(bytes, acomp, tempo_maximo);
    }
    let _ = tempo_maximo;
    ler_bytes_acompanhado(formato, &bytes, recursos, opcoes, acomp)
}

/// De quanto em quanto tempo a espera pela vaga do leitor de .skp confere o cancelamento.
#[cfg(feature = "skp")]
const PASSO_DA_ESPERA: Duration = Duration::from_millis(25);

/// Espera a vaga do leitor de .skp (uma leitura por vez no processo). Um cancelamento anterior
/// pode ainda estar terminando (a descompressão de um bloco grande não tem ponto de consulta), e
/// sem esperar o próximo .skp sairia "ocupado", como decoração ilegível. A espera confere o
/// cancelamento a cada passo: cancelar também sai daqui.
#[cfg(feature = "skp")]
fn esperar_a_vaga(acomp: &Acompanhamento) -> Result<(), ErroImportacao> {
    let maximo = leitor_skp::Opcoes::default().leituras_simultaneas_maximas;
    if leitor_skp::leituras_em_andamento() < maximo {
        return Ok(());
    }
    acomp.etapa("Esperando a leitura anterior terminar", 0);
    while leitor_skp::leituras_em_andamento() >= maximo {
        if acomp.cancelado() {
            return Err(ErroImportacao::Cancelado);
        }
        std::thread::sleep(PASSO_DA_ESPERA);
    }
    Ok(())
}

/// O .skp pelo `leitor_skp`. Cancelado vira [`ErroImportacao::Cancelado`]; o resto, a mensagem do leitor.
/// Antes de ler, espera a vaga do leitor (ver [`esperar_a_vaga`]).
#[cfg(feature = "skp")]
fn ler_skp(
    bytes: Arc<[u8]>,
    acomp: &Acompanhamento,
    tempo_maximo: Duration,
) -> Result<Cena, ErroImportacao> {
    esperar_a_vaga(acomp)?;
    let opcoes = leitor_skp::Opcoes {
        tempo_maximo,
        ..leitor_skp::Opcoes::default()
    };
    leitor_skp::ler_como_cena_compartilhado(bytes, &opcoes, acomp)
        .map(|lido| lido.cena)
        .map_err(|erro| match erro {
            leitor_skp::Erro::Cancelado => ErroImportacao::Cancelado,
            outro => ErroImportacao::LeitorSkp(outro.to_string()),
        })
}

#[cfg(all(test, feature = "skp"))]
mod testes {
    use super::*;

    #[test]
    fn prazo_padrao_e_o_do_leitor_skp() {
        assert_eq!(PRAZO_PADRAO, leitor_skp::Opcoes::default().tempo_maximo);
    }
}
