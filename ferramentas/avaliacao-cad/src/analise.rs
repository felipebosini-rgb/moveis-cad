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
    // Usado pelos leitores, que só existem com as features ligadas.
    #[allow(dead_code)]
    pub fn motivo(&mut self, texto: impl Into<String>) {
        *self.motivos.entry(texto.into()).or_insert(0) += 1;
    }
}

/// Teto padrão de vértices de uma malha de face no `cadmpeg-tessellate` (a biblioteca usa 200 mil;
/// com coordenada absurda, 200 mil vértices por face levam minutos).
pub const TETO_VERTICES_PADRAO: usize = 20_000;

/// Opções da ferramenta para a leitura (o resto é do codec).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opcoes {
    /// Maior número de vértices de uma malha de face, no tessellate.
    pub teto_vertices: usize,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            teto_vertices: TETO_VERTICES_PADRAO,
        }
    }
}

/// Lê as opções da ferramenta dos argumentos (`--teto-vertices N`). Sem a opção, o padrão.
pub fn opcoes_de_args(args: &[String]) -> Result<Opcoes, String> {
    let mut opcoes = Opcoes::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--teto-vertices" => {
                let valor = args.get(i + 1).ok_or("--teto-vertices pede um número")?;
                opcoes.teto_vertices = valor
                    .parse()
                    .ok()
                    .filter(|n: &usize| *n >= 4)
                    .ok_or_else(|| format!("--teto-vertices inválido: {valor} (mínimo 4)"))?;
                i += 2;
            }
            _ => i += 1,
        }
    }
    Ok(opcoes)
}

/// Entrada única: lê `bytes` com a biblioteca `biblioteca` e devolve a análise comum.
/// `Err` é um erro de abertura/leitura da própria biblioteca.
pub fn processar(biblioteca: &str, bytes: &[u8], opcoes: &Opcoes) -> Result<Analise, String> {
    match biblioteca {
        #[cfg(feature = "cadmpeg-3dm")]
        "cadmpeg-3dm" => crate::rhino::processar(bytes, opcoes),
        #[cfg(feature = "cadmpeg-step")]
        "cadmpeg-step" => crate::step::processar(bytes, opcoes),
        #[cfg(feature = "step-io")]
        "step-io" => crate::step_io::processar(bytes),
        outro => {
            // Sem nenhum leitor compilado, os argumentos não são usados.
            let _ = (bytes, opcoes);
            Err(format!("biblioteca não compilada nesta build: {outro}"))
        }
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

#[cfg(test)]
mod testes {
    use super::*;

    fn args(texto: &[&str]) -> Vec<String> {
        texto.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn sem_opcao_vale_o_padrao_de_20_mil() {
        assert_eq!(opcoes_de_args(&[]).unwrap().teto_vertices, 20_000);
    }

    #[test]
    fn teto_de_vertices_e_lido_dos_argumentos() {
        let opcoes = opcoes_de_args(&args(&["--teto-vertices", "5000"])).unwrap();
        assert_eq!(opcoes.teto_vertices, 5000);
    }

    #[test]
    fn teto_invalido_e_recusado_com_motivo() {
        assert!(opcoes_de_args(&args(&["--teto-vertices"])).is_err());
        assert!(opcoes_de_args(&args(&["--teto-vertices", "abc"])).is_err());
        let baixo = opcoes_de_args(&args(&["--teto-vertices", "3"])).unwrap_err();
        assert!(baixo.contains("mínimo 4"), "{baixo}");
    }
}
