//! Cofre do Windows (DPAPI): cifra um dado para o usuário atual neste computador, e decifra.
//! Só compila no Windows.
//!
//! A entropia fixa não é segredo: só evita que outro uso do cofre abra este dado por engano.
//! Erro de [`decifrar`] não repete o dado recebido.

#![allow(unsafe_code)]

use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

/// Entropia fixa do cofre deste pacote (não é segredo).
const ENTROPIA: &[u8] = b"axiordos-ligacao-v1";

/// Cifra `dados` para o usuário atual.
pub fn cifrar(dados: &[u8]) -> io::Result<Vec<u8>> {
    operar(dados, Operacao::Cifrar)
}

/// Decifra um dado cifrado por [`cifrar`] no mesmo usuário e computador.
pub fn decifrar(dados: &[u8]) -> io::Result<Vec<u8>> {
    operar(dados, Operacao::Decifrar)
}

#[derive(Clone, Copy)]
enum Operacao {
    Cifrar,
    Decifrar,
}

fn operar(dados: &[u8], operacao: Operacao) -> io::Result<Vec<u8>> {
    let tamanho = u32::try_from(dados.len()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Dado grande demais para o cofre.",
        )
    })?;
    // O Windows lê estes blocos sem alterá-los, mas a struct pede `*mut`.
    let entrada = CRYPT_INTEGER_BLOB {
        cbData: tamanho,
        pbData: dados.as_ptr().cast_mut(),
    };
    let entropia = CRYPT_INTEGER_BLOB {
        cbData: ENTROPIA.len() as u32,
        pbData: ENTROPIA.as_ptr().cast_mut(),
    };
    let mut saida = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: `entrada` e `entropia` apontam para memória viva durante a chamada (o dado e a
    // constante); `saida` é um bloco zerado que o Windows preenche com memória dele (LocalAlloc);
    // a janela de prompt fica proibida pelo sinalizador.
    let ok = unsafe {
        match operacao {
            Operacao::Cifrar => CryptProtectData(
                &entrada,
                ptr::null(),
                &entropia,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut saida,
            ),
            Operacao::Decifrar => CryptUnprotectData(
                &entrada,
                ptr::null_mut(),
                &entropia,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut saida,
            ),
        }
    };
    if ok == 0 {
        return Err(match operacao {
            Operacao::Cifrar => io::Error::last_os_error(),
            Operacao::Decifrar => io::Error::new(
                io::ErrorKind::InvalidData,
                "Não foi possível decifrar o dado com o cofre do Windows.",
            ),
        });
    }
    Ok(copiar_e_limpar(saida))
}

/// Copia a saída do Windows, zera a área dele e a libera.
fn copiar_e_limpar(saida: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if saida.pbData.is_null() {
        return Vec::new();
    }
    let tamanho = saida.cbData as usize;
    // SAFETY: a chamada deu certo, então o Windows deixou `cbData` bytes válidos em `pbData`
    // (não nulo, testado acima); a cópia é feita antes de qualquer liberação.
    let copia = unsafe { std::slice::from_raw_parts(saida.pbData, tamanho) }.to_vec();
    for i in 0..tamanho {
        // SAFETY: `i < cbData`, então o byte está dentro da área que o Windows alocou; a escrita
        // é volátil para o compilador não remover o zeramento.
        unsafe { ptr::write_volatile(saida.pbData.add(i), 0) };
    }
    // SAFETY: a área veio do LocalAlloc do próprio Windows e é liberada uma única vez, aqui.
    unsafe { LocalFree(saida.pbData.cast()) };
    copia
}
