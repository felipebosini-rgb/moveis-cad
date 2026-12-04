//! Recursos (texturas e malhas) do pacote: nome pelo conteúdo e conferência.
//!
//! Cada recurso fica em `recursos/<hash>.<ext>`, em que `hash` é o SHA-256 do conteúdo em
//! hexadecimal minúsculo (64 caracteres) e `ext` a extensão sem ponto, em minúsculas. O
//! mesmo conteúdo, qualquer que seja o nome do arquivo de onde veio, é um recurso só. A
//! tabela `recursos` do projeto guarda o hash, a extensão e o nome original.
//!
//! Ao abrir: só vale recurso que a tabela cita; o conteúdo precisa ter o hash do nome. Quem
//! não tem (ou não se lê até o fim) **não impede a abertura**: fica em
//! [`Pacote::recursos_corrompidos`], não é carregado nem regravado e vira
//! [`Aviso::RecursosCorrompidos`]. Recurso que a tabela cita e falta no arquivo também não
//! impede a abertura ([`Pacote::recursos_ausentes`], [`Aviso::RecursosAusentes`]); recurso
//! que nenhuma linha cita é ignorado e não é regravado. Só o JSON corrompido é erro.

use modelo::{Id, Projeto, Recurso};
use sha2::{Digest, Sha256};

use crate::erro::ErroPacote;

/// Tamanho do hash em caracteres (SHA-256 em hexadecimal).
pub const TAMANHO_HASH: usize = 64;
/// Tamanho máximo da extensão de um recurso.
pub const MAX_EXTENSAO: usize = 16;

/// SHA-256 do conteúdo, em hexadecimal minúsculo.
pub fn hash_sha256(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let resumo = Sha256::digest(bytes);
    let mut texto = String::with_capacity(TAMANHO_HASH);
    for b in resumo.iter() {
        texto.push(char::from(DIGITOS[usize::from(b >> 4)]));
        texto.push(char::from(DIGITOS[usize::from(b & 0x0f)]));
    }
    texto
}

/// O nome do recurso dentro de `recursos/`: `<hash>.<extensao>`.
pub fn nome_do_recurso(recurso: &Recurso) -> String {
    format!("{}.{}", recurso.hash, recurso.extensao)
}

/// Cria o [`Recurso`] de um conteúdo: calcula o hash e confere a extensão (1 a 16 letras e
/// algarismos ASCII, sem ponto; maiúsculas viram minúsculas). O chamador insere o resultado
/// na tabela por transação.
pub fn recurso_de_bytes(
    bytes: &[u8],
    extensao: &str,
    nome_original: &str,
) -> Result<Recurso, ErroPacote> {
    let extensao = extensao.to_ascii_lowercase();
    if !extensao_valida(&extensao) {
        return Err(ErroPacote::RecursoInvalido {
            recurso: nome_original.to_owned(),
            motivo: format!("extensão inválida: {extensao:?}"),
        });
    }
    Ok(Recurso {
        hash: hash_sha256(bytes),
        extensao,
        nome_original: nome_original.to_owned(),
    })
}

/// A linha da tabela `recursos` com este hash, se houver. Procure antes de inserir: o modelo
/// recusa duas linhas com o mesmo hash (mesmo conteúdo = um recurso só).
pub fn procurar_recurso(projeto: &Projeto, hash: &str) -> Option<Id<Recurso>> {
    projeto
        .recursos()
        .iter()
        .find(|(_, r)| r.hash == hash)
        .map(|(id, _)| id)
}

fn extensao_valida(extensao: &str) -> bool {
    !extensao.is_empty()
        && extensao.len() <= MAX_EXTENSAO
        && extensao
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// Confere que a linha da tabela dá um nome de recurso bem formado (hash de 64 caracteres
/// hexadecimais minúsculos e extensão válida).
pub(crate) fn conferir_linha(recurso: &Recurso) -> Result<(), ErroPacote> {
    let hash_bom = recurso.hash.len() == TAMANHO_HASH
        && recurso
            .hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let motivo = if !hash_bom {
        "o hash precisa ter 64 caracteres hexadecimais minúsculos"
    } else if !extensao_valida(&recurso.extensao) {
        "extensão inválida"
    } else {
        return Ok(());
    };
    Err(ErroPacote::RecursoInvalido {
        recurso: recurso.nome_original.clone(),
        motivo: motivo.to_owned(),
    })
}
