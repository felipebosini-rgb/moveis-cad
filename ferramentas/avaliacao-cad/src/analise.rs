//! O que cada biblioteca devolve, em forma comum: objetos triangulados em milímetros, mais
//! a contagem de sólidos/objetos e os motivos do que não virou triângulo.

use std::collections::BTreeMap;

/// Nomes das bibliotecas avaliadas. `cadmpeg-3dm` e `cadmpeg-step` são os codecs principais;
/// `step-io` é a reserva do STEP.
pub const BIBLIOTECAS: [&str; 3] = ["cadmpeg-3dm", "cadmpeg-step", "step-io"];

/// Um objeto convertido: os triângulos em mm, já no espaço do mundo, Z para cima.
#[derive(Debug, Clone, Default)]
pub struct Objeto {
    pub triangulos: Vec<[[f64; 3]; 3]>,
}

/// Resultado da leitura de um arquivo por uma biblioteca.
#[derive(Debug, Clone, Default)]
pub struct Analise {
    /// Unidade em que a biblioteca entrega as coordenadas (sempre mm após a conversão).
    pub unidade: String,
    /// Eixo para cima que a biblioteca reporta (texto livre).
    pub up_axis: String,
    /// Sólidos (B-rep) ou objetos (malhas soltas) encontrados.
    pub solidos: usize,
    /// Quantos deles viraram triângulos inteiros (todas as faces ou a malha inteira).
    pub convertidos: usize,
    /// Motivos do que não virou triângulo, com contagem.
    pub motivos: BTreeMap<String, usize>,
    /// Objetos convertidos, com triângulos em mm.
    pub objetos: Vec<Objeto>,
    /// Observações (perdas relatadas pelo leitor, entidades descartadas etc.).
    pub observacoes: Vec<String>,
}

impl Analise {
    pub fn motivo(&mut self, texto: impl Into<String>) {
        *self.motivos.entry(texto.into()).or_insert(0) += 1;
    }
}

/// Entrada única: lê `bytes` com a biblioteca `biblioteca` e devolve a análise comum.
/// `Err` é um erro de abertura/leitura da própria biblioteca.
pub fn processar(biblioteca: &str, bytes: &[u8]) -> Result<Analise, String> {
    match biblioteca {
        #[cfg(feature = "cadmpeg-3dm")]
        "cadmpeg-3dm" => crate::rhino::processar(bytes),
        #[cfg(feature = "cadmpeg-step")]
        "cadmpeg-step" => crate::step::processar(bytes),
        #[cfg(feature = "step-io")]
        "step-io" => crate::step_io::processar(bytes),
        outro => Err(format!("biblioteca não compilada nesta build: {outro}")),
    }
}

/// As bibliotecas a rodar para uma extensão (minúscula): 3dm vai só ao cadmpeg; STEP vai ao
/// cadmpeg e à reserva, para a comparação lado a lado.
pub fn bibliotecas_para(extensao: &str) -> &'static [&'static str] {
    match extensao {
        "3dm" => &["cadmpeg-3dm"],
        "step" | "stp" | "p21" => &["cadmpeg-step", "step-io"],
        _ => &[],
    }
}
