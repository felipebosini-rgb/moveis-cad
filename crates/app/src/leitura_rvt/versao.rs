//! As versões do Revit que o programa aceita. O `leitor_rvt` tenta outras (de 2008 em diante); aqui só entram as
//! que têm um aviso certo para dar, e o resto sai com o caminho pelo IFC.

/// O quanto se confia na leitura de uma versão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Versao {
    /// 2024: a única comparada com o IFC que o próprio Revit exporta.
    EmTeste,
    /// De 2015 a 2023 e de 2025 a 2027: abre, mas ninguém comparou o resultado.
    NaoConferida,
}

/// A versão do `ano`, ou `None` se o programa não a aceita.
pub fn versao(ano: u32) -> Option<Versao> {
    match ano {
        2024 => Some(Versao::EmTeste),
        2015..=2023 | 2025..=2027 => Some(Versao::NaoConferida),
        _ => None,
    }
}
