//! Como um recurso importado (modelo 3D e seus arquivos externos) vira **um** conteúdo só para
//! o pacote `arquivo`, que guarda um arquivo por recurso (`recursos/<sha256>.<ext>`).
//!
//! - Modelo sem arquivos externos (um `.glb`, um `.obj` sem `.mtl`): o recurso é o próprio
//!   arquivo, com a extensão dele.
//! - Modelo com externos (`.gltf` + `.bin`, `.obj` + `.mtl`): o recurso é um **pacote**
//!   (extensão [`EXTENSAO_PACOTE`]) que leva o principal e os externos, cada um com o seu
//!   nome. A reabertura desfaz o pacote e refaz a cena. (Texturas ainda não entram: o
//!   importador não lê imagens.)
//!
//! O hash do recurso é o SHA-256 do conteúdo gravado (o mesmo que `arquivo::hash_sha256`
//! calcula: o programa confere os dois num teste), então dois modelos iguais com externos
//! diferentes são recursos diferentes.
//!
//! # Formato do pacote (versão 1)
//!
//! `AXMOD1\0\0`, a quantidade de partes (`u32`; este programa só grava pacotes com pelo menos
//! 2, o principal e um externo, e recusa o de uma parte só) e, para cada parte: tamanho do
//! nome (`u32`), o nome em UTF-8, tamanho do conteúdo (`u64`) e o conteúdo. Tudo em
//! little-endian. A primeira parte é o arquivo principal; as outras seguem em ordem de nome,
//! de modo que o mesmo conteúdo dá sempre os mesmos bytes (e o mesmo hash).

use std::collections::BTreeMap;
use std::fmt;

use sha2::{Digest, Sha256};

/// Extensão (no pacote `arquivo`) do recurso que reúne o modelo e os seus externos.
pub const EXTENSAO_PACOTE: &str = "axmod";

const ASSINATURA: &[u8; 8] = b"AXMOD1\0\0";
/// Mais partes que isto não é um modelo de verdade (e limita a memória pedida por um arquivo
/// estragado).
const MAX_PARTES: usize = 4096;

/// SHA-256 do conteúdo em hexadecimal minúsculo (64 caracteres), igual ao do pacote `arquivo`.
pub fn hash_sha256(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let mut texto = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        texto.push(char::from(DIGITOS[usize::from(b >> 4)]));
        texto.push(char::from(DIGITOS[usize::from(b & 0x0f)]));
    }
    texto
}

/// Por que um pacote de modelo não pôde ser desfeito.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroPacoteModelo {
    /// Não começa com a assinatura do formato (ou é de uma versão que este programa não lê).
    AssinaturaInvalida,
    /// Acaba antes do fim de uma parte, ou tem bytes sobrando.
    Truncado,
    /// Nenhuma parte, partes demais ou nome que não é UTF-8.
    Invalido,
    /// Duas partes com o mesmo nome.
    NomeRepetido(String),
    /// Só o arquivo principal, sem nenhum externo: este programa grava esse modelo como o
    /// próprio arquivo, nunca como pacote. Recusar mantém o nome do recurso (hash e extensão)
    /// igual ao do conteúdo que a sessão regrava.
    SemExternos,
}

impl fmt::Display for ErroPacoteModelo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AssinaturaInvalida => f.write_str("o conteúdo não é um pacote de modelo 3D"),
            Self::Truncado => f.write_str("o pacote de modelo 3D está incompleto"),
            Self::Invalido => f.write_str("o pacote de modelo 3D está estragado"),
            Self::NomeRepetido(n) => write!(f, "o pacote de modelo 3D repete o arquivo {n}"),
            Self::SemExternos => f.write_str("o pacote de modelo 3D não traz arquivos externos"),
        }
    }
}

impl std::error::Error for ErroPacoteModelo {}

/// Junta o arquivo principal (`nome_principal`) e os externos num pacote.
pub fn empacotar(
    nome_principal: &str,
    principal: &[u8],
    externos: &BTreeMap<String, Vec<u8>>,
) -> Vec<u8> {
    let total: usize = principal.len() + externos.values().map(Vec::len).sum::<usize>();
    let mut saida = Vec::with_capacity(total + 64);
    saida.extend_from_slice(ASSINATURA);
    // Os dois cabem em u32 e u64 em qualquer arquivo que o programa chegue a abrir (os limites
    // do importador são bem menores).
    saida.extend_from_slice(&((1 + externos.len()) as u32).to_le_bytes());
    let mut parte = |nome: &str, bytes: &[u8]| {
        saida.extend_from_slice(&(nome.len() as u32).to_le_bytes());
        saida.extend_from_slice(nome.as_bytes());
        saida.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        saida.extend_from_slice(bytes);
    };
    parte(nome_principal, principal);
    for (nome, bytes) in externos {
        parte(nome, bytes);
    }
    saida
}

/// O tamanho de [`empacotar`] sem montar o pacote (para medir sem copiar os bytes).
pub fn tamanho_empacotado(
    nome_principal: &str,
    principal: &[u8],
    externos: &BTreeMap<String, Vec<u8>>,
) -> u64 {
    // Assinatura, quantidade de partes e, por parte: tamanho do nome, nome, tamanho do
    // conteúdo e conteúdo.
    let parte = |nome: &str, bytes: &[u8]| (4 + nome.len() + 8 + bytes.len()) as u64;
    let externos: u64 = externos.iter().map(|(n, b)| parte(n, b)).sum();
    (ASSINATURA.len() + 4) as u64 + parte(nome_principal, principal) + externos
}

/// O que um pacote contém: o nome e o conteúdo do principal e os externos por nome.
pub type Desempacotado = (String, Vec<u8>, BTreeMap<String, Vec<u8>>);

/// Desfaz um pacote feito por [`empacotar`].
pub fn desempacotar(bytes: &[u8]) -> Result<Desempacotado, ErroPacoteModelo> {
    let resto = bytes
        .strip_prefix(ASSINATURA.as_slice())
        .ok_or(ErroPacoteModelo::AssinaturaInvalida)?;
    let (quantidade, mut resto) = tomar(resto, 4)?;
    let quantidade = u32::from_le_bytes(quantidade.try_into().expect("4 bytes")) as usize;
    if quantidade == 0 || quantidade > MAX_PARTES {
        return Err(ErroPacoteModelo::Invalido);
    }
    let mut principal: Option<(String, Vec<u8>)> = None;
    let mut externos = BTreeMap::new();
    for _ in 0..quantidade {
        let (tamanho_nome, r) = tomar(resto, 4)?;
        let tamanho_nome = u32::from_le_bytes(tamanho_nome.try_into().expect("4 bytes")) as usize;
        let (nome, r) = tomar(r, tamanho_nome)?;
        let nome = std::str::from_utf8(nome)
            .map_err(|_| ErroPacoteModelo::Invalido)?
            .to_owned();
        let (tamanho, r) = tomar(r, 8)?;
        let tamanho = u64::from_le_bytes(tamanho.try_into().expect("8 bytes"));
        let tamanho = usize::try_from(tamanho).map_err(|_| ErroPacoteModelo::Truncado)?;
        let (conteudo, r) = tomar(r, tamanho)?;
        resto = r;
        match &principal {
            None => principal = Some((nome, conteudo.to_vec())),
            Some((n, _)) if *n == nome => return Err(ErroPacoteModelo::NomeRepetido(nome)),
            Some(_) => {
                if externos.insert(nome.clone(), conteudo.to_vec()).is_some() {
                    return Err(ErroPacoteModelo::NomeRepetido(nome));
                }
            }
        }
    }
    if !resto.is_empty() {
        return Err(ErroPacoteModelo::Truncado);
    }
    let (nome, conteudo) = principal.ok_or(ErroPacoteModelo::Invalido)?;
    if externos.is_empty() {
        return Err(ErroPacoteModelo::SemExternos);
    }
    Ok((nome, conteudo, externos))
}

/// Separa os primeiros `n` bytes, sem alocar nada com base no tamanho que o arquivo declara.
fn tomar(bytes: &[u8], n: usize) -> Result<(&[u8], &[u8]), ErroPacoteModelo> {
    if bytes.len() < n {
        return Err(ErroPacoteModelo::Truncado);
    }
    Ok(bytes.split_at(n))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn externos() -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([
            ("b.bin".to_string(), vec![1, 2, 3]),
            ("a/tex.png".to_string(), vec![9; 5]),
        ])
    }

    #[test]
    fn empacotar_e_desempacotar_dao_o_que_entrou() {
        let bytes = empacotar("casa.gltf", b"{}", &externos());
        let (nome, principal, fora) = desempacotar(&bytes).unwrap();
        assert_eq!(nome, "casa.gltf");
        assert_eq!(principal, b"{}");
        assert_eq!(fora, externos());
    }

    #[test]
    fn o_mesmo_conteudo_da_os_mesmos_bytes_e_o_mesmo_hash() {
        let a = empacotar("casa.gltf", b"{}", &externos());
        let b = empacotar("casa.gltf", b"{}", &externos());
        assert_eq!(a, b);
        assert_eq!(hash_sha256(&a), hash_sha256(&b));
        let mut outros = externos();
        outros.insert("b.bin".into(), vec![1, 2, 4]);
        assert_ne!(
            hash_sha256(&a),
            hash_sha256(&empacotar("casa.gltf", b"{}", &outros))
        );
    }

    #[test]
    fn tamanho_empacotado_e_o_do_pacote() {
        for fora in [BTreeMap::new(), externos()] {
            assert_eq!(
                tamanho_empacotado("casa.gltf", b"{}", &fora),
                empacotar("casa.gltf", b"{}", &fora).len() as u64
            );
        }
    }

    #[test]
    fn pacote_sem_externos_e_recusado() {
        let so_o_principal = empacotar("a.obj", b"v 0 0 0", &BTreeMap::new());
        assert_eq!(
            desempacotar(&so_o_principal),
            Err(ErroPacoteModelo::SemExternos)
        );
    }

    #[test]
    fn pacote_estragado_e_recusado_sem_entrar_em_panico() {
        let bom = empacotar("a.obj", b"v 0 0 0", &externos());
        assert_eq!(
            desempacotar(b"outra coisa"),
            Err(ErroPacoteModelo::AssinaturaInvalida)
        );
        for corte in 0..bom.len() {
            assert!(desempacotar(&bom[..corte]).is_err(), "corte em {corte}");
        }
        let mut sobra = bom.clone();
        sobra.push(0);
        assert_eq!(desempacotar(&sobra), Err(ErroPacoteModelo::Truncado));
        // Tamanho absurdo declarado: recusa sem tentar alocar.
        let mut gigante = ASSINATURA.to_vec();
        gigante.extend_from_slice(&1u32.to_le_bytes());
        gigante.extend_from_slice(&1u32.to_le_bytes());
        gigante.push(b'a');
        gigante.extend_from_slice(&u64::MAX.to_le_bytes());
        assert!(desempacotar(&gigante).is_err());
        let mut zero = ASSINATURA.to_vec();
        zero.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(desempacotar(&zero), Err(ErroPacoteModelo::Invalido));
    }

    #[test]
    fn sha256_conhecido() {
        assert_eq!(
            hash_sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
