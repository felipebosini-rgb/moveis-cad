//! A impressão de cada linha: o SHA-256 (hexadecimal minúsculo) de um texto com a versão do
//! algoritmo, o tipo e o que identifica os valores comparados. A tolerância e a ordem dos móveis
//! na lista não entram.

use modelo::{AlvoDaJustificativa, TipoDeDiferenca};
use sha2::{Digest, Sha256};

use crate::{Diferenca, Valores};

/// Versão do texto da impressão. Mudou a conta ou o texto, sobe: as justificativas antigas reabrem.
pub const VERSAO_DA_IMPRESSAO_DA_DIFERENCA: u32 = 1;

/// Nome do tipo no texto da impressão (com o eixo, quando o tipo tem).
fn nome_do_tipo(tipo: TipoDeDiferenca) -> &'static str {
    match tipo {
        TipoDeDiferenca::Medida { eixo } => match eixo {
            modelo::Eixo::X => "medida-X",
            modelo::Eixo::Y => "medida-Y",
            modelo::Eixo::Z => "medida-Z",
        },
        TipoDeDiferenca::Posicao { eixo } => match eixo {
            modelo::Eixo::X => "posicao-X",
            modelo::Eixo::Y => "posicao-Y",
            modelo::Eixo::Z => "posicao-Z",
        },
        TipoDeDiferenca::VaoNoConjunto => "vao-no-conjunto",
        TipoDeDiferenca::FaltaFazer => "falta-fazer",
        TipoDeDiferenca::AMais => "a-mais",
        TipoDeDiferenca::SemBloco => "sem-bloco",
    }
}

/// A impressão de uma linha. `valores` é o texto do que se compara (vazio quando o tipo basta).
pub(crate) fn impressao(tipo: TipoDeDiferenca, valores: &str) -> String {
    let mut texto = format!(
        "ponte-diferenca;versao={VERSAO_DA_IMPRESSAO_DA_DIFERENCA};tipo={}",
        nome_do_tipo(tipo)
    );
    if !valores.is_empty() {
        texto.push(';');
        texto.push_str(valores);
    }
    sha256_hex(texto.as_bytes())
}

/// SHA-256 em hexadecimal minúsculo.
fn sha256_hex(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut saida = String::with_capacity(digest.len() * 2);
    for b in digest.iter() {
        saida.push(char::from(DIGITOS[usize::from(b >> 4)]));
        saida.push(char::from(DIGITOS[usize::from(b & 0x0f)]));
    }
    saida
}

/// Uma linha ainda sem justificativa.
pub(crate) fn linha(
    alvo: AlvoDaJustificativa,
    tipo: TipoDeDiferenca,
    valores: Valores,
    texto: &str,
) -> Diferenca {
    Diferenca {
        alvo,
        tipo,
        valores,
        impressao: impressao(tipo, texto),
        justificativa: None,
        mudou_depois_da_justificativa: false,
    }
}
