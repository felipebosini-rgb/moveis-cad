//! Número e nome de cada peça e de cada ferragem (D8, M4a), em funções puras.
//!
//! Antes isso morava no `fabricacao`. Desceu para cá para que a prancha da marcenaria (quadros),
//! a lista de corte e a etiqueta digam o mesmo número e o mesmo nome. O `fabricacao` reexporta
//! estas funções pelos mesmos caminhos de antes, e a saída dele não muda.
//!
//! - ambiente: letra de `Ambiente::codigo` (1 = A, 26 = Z, 27 = AA); código 0 (sem código) sai `?`;
//! - móvel: `Movel::numero` em dois dígitos (`A-03`); número 0 sai `00`;
//! - peça: `Chapa::numero` em dois dígitos (`A-03-12`).

use crate::{Chapa, ItemFerragem, Medida, nome_do_trecho};

/// Letra do ambiente a partir do código fixo: bijetiva em base 26 (1 = A, 26 = Z, 27 = AA,
/// 28 = AB...). Código 0 (ambiente sem código) vira `?`.
pub fn letra_do_ambiente(codigo: u32) -> String {
    if codigo == 0 {
        return "?".to_owned();
    }
    let mut n = u64::from(codigo);
    let mut letras = Vec::new();
    while n > 0 {
        n -= 1;
        letras.push(char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    letras.iter().rev().collect()
}

/// Número do móvel: `<letra>-<móvel 2 dígitos>`, por exemplo `A-03`.
pub fn numero_do_movel(codigo_ambiente: u32, numero_movel: u32) -> String {
    format!("{}-{:02}", letra_do_ambiente(codigo_ambiente), numero_movel)
}

/// Número de uma peça: `<letra>-<móvel 2 dígitos>-<peça 2 dígitos>`.
pub fn numero_da_peca(codigo_ambiente: u32, numero_movel: u32, numero_na_peca: u32) -> String {
    format!(
        "{}-{:02}",
        numero_do_movel(codigo_ambiente, numero_movel),
        numero_na_peca
    )
}

/// Se a peça tem número de verdade: os três números são diferentes de zero. Sem isso, o número
/// que sai (com `0`) não serve de referência e a prancha diz `A DEFINIR`.
pub fn peca_numerada(codigo_ambiente: u32, numero_movel: u32, numero_na_peca: u32) -> bool {
    codigo_ambiente != 0 && numero_movel != 0 && numero_na_peca != 0
}

/// Nome da peça no móvel: o que a pessoa deu à chapa (`Chapa::nome`); senão o nome do papel. Com
/// mais de um trecho na receita, a peça da receita (com chave) leva a letra do trecho, para que
/// duas peças iguais de trechos diferentes não se confundam.
pub fn nome_da_peca_no_movel(chapa: &Chapa, varios_trechos: bool) -> String {
    match chapa.chave() {
        Some(chave) if varios_trechos && chapa.nome.is_none() => format!(
            "{} {}",
            chapa.nome_exibido(),
            nome_do_trecho(usize::from(chave.trecho))
        ),
        _ => chapa.nome_exibido().to_owned(),
    }
}

/// Nome da ferragem: o do item, e, quando ela tem comprimento nominal (a corrediça), o comprimento
/// no fim ("Corrediça telescópica 350"), em milímetros.
pub fn nome_da_ferragem(item: &ItemFerragem, comprimento: Option<Medida>) -> String {
    match comprimento {
        Some(c) => format!("{} {}", item.nome, medida_exata(c)),
        None => item.nome.clone(),
    }
}

/// Medida exata em milímetros, sem unidade: vírgula decimal, até 3 casas, sem zeros à direita
/// (`350`, `716,5`).
pub fn medida_exata(medida: Medida) -> String {
    let um = medida.um();
    let abs = um.unsigned_abs();
    let (inteiro, fracao) = (abs / 1000, format!("{:03}", abs % 1000));
    let digitos = fracao.trim_end_matches('0');
    let mut s = String::new();
    if um < 0 {
        s.push('-');
    }
    s.push_str(&inteiro.to_string());
    if !digitos.is_empty() {
        s.push(',');
        s.push_str(digitos);
    }
    s
}
