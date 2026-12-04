//! Perfil de saída: tudo o que muda de um fornecedor de corte ou de uma máquina CNC para outro.
//!
//! **Nada aqui é fixo para um fornecedor.** O produto atende vários fornecedores e vários
//! tipos de CNC; cada diferença é um campo do [`Perfil`], editado pela empresa e gravado em
//! JSON versionado ([`VERSAO_FORMATO_PERFIL`]). Os perfis de fábrica ([`perfis_de_fabrica`])
//! são só pontos de partida que a empresa duplica e ajusta; o código nunca pergunta "qual
//! fornecedor é este".
//!
//! O perfil é validado ao salvar ([`Perfil::validar`]), nunca na hora do corte: variável
//! desconhecida num modelo de camada, casas decimais demais, separadores iguais etc. são
//! [`ErroPerfil`].

use std::fmt;

use modelo::{Face, Medida};
use serde::{Deserialize, Serialize};

/// Versão do formato JSON do perfil. Sobe quando um campo muda de sentido.
pub const VERSAO_FORMATO_PERFIL: u32 = 1;

/// Variáveis aceitas nos modelos de nome de camada (entre chaves).
pub const VARIAVEIS_DE_CAMADA: [&str; 6] = [
    "diametro",
    "profundidade",
    "face",
    "largura",
    "ferramenta",
    "passante",
];

/// Caracteres que um nome de camada DXF não pode ter.
const PROIBIDOS_EM_CAMADA: [char; 13] = [
    '<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', '=', '`', '\'',
];

/// Perfil de saída completo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Perfil {
    pub versao_formato: u32,
    pub identificacao: Identificacao,
    pub medidas: ConfigMedidas,
    pub lista: ConfigLista,
    pub usinagem: ConfigUsinagem,
}

/// Quem é o perfil e quais saídas ele liga.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Identificacao {
    pub nome: String,
    pub tipo: TipoPerfil,
    pub saidas: SaidasLigadas,
    /// Nome do sistema em `codigos_externos` (do material, da fita e da ferragem) de onde
    /// saem os códigos deste perfil. `None` = sai sempre o nome do catálogo.
    pub sistema_codigo_externo: Option<String>,
}

/// Perfil de um fornecedor de corte ou de uma máquina.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoPerfil {
    Fornecedor,
    Maquina,
}

/// Saídas que o perfil produz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaidasLigadas {
    pub lista: bool,
    pub etiquetas: bool,
    pub dxf: bool,
    pub plano: bool,
    pub orcamento: bool,
}

/// Medidas, arredondamento e limites do fornecedor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigMedidas {
    /// Qual medida vai nas colunas "Comprimento"/"Largura" da lista enviada.
    pub medida_enviada: MedidaEnviada,
    pub desconto_fita: DescontoFita,
    /// Sobra para esquadrejar, somada ao comprimento e à largura de corte (do lado oposto à
    /// origem da peça: L2 e C2). Zero = sem sobra.
    pub sobra_esquadrejar: Medida,
    /// Casas decimais (em mm) das medidas escritas, de 0 a 3.
    pub casas_decimais: u8,
    pub separador_decimal: SeparadorDecimal,
    /// Escrever "mm" depois do número.
    pub escrever_unidade: bool,
    /// Menor peça aceita (lado maior x lado menor, sem considerar giro). `None` = sem limite.
    pub peca_minima: Option<TamanhoPeca>,
    /// Maior peça aceita. `None` = sem limite.
    pub peca_maxima: Option<TamanhoPeca>,
    /// Espessuras de chapa que o fornecedor trabalha. Vazio = todas.
    pub espessuras_aceitas: Vec<Medida>,
}

/// Qual medida o fornecedor recebe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MedidaEnviada {
    /// Medida final, com a fita (o fornecedor desconta).
    Final,
    /// Medida de corte, já descontada a fita (mais a sobra).
    Corte,
}

/// Como decidir se a fita desconta da medida de corte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum DescontoFita {
    /// Vale a regra do padrão construtivo da empresa (cópia dentro da receita do móvel).
    UsarPadraoEmpresa,
    /// A fita desconta quando a espessura dela é maior ou igual a este valor.
    DescontaAPartirDe(Medida),
}

/// Comprimento e largura de uma peça (limites do perfil).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TamanhoPeca {
    pub comprimento: Medida,
    pub largura: Medida,
}

impl TamanhoPeca {
    /// (lado maior, lado menor).
    pub fn lados_ordenados(self) -> (Medida, Medida) {
        (
            self.comprimento.max(self.largura),
            self.comprimento.min(self.largura),
        )
    }
}

/// Separador decimal dos números escritos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparadorDecimal {
    Virgula,
    Ponto,
}

impl SeparadorDecimal {
    pub const fn caractere(self) -> char {
        match self {
            SeparadorDecimal::Virgula => ',',
            SeparadorDecimal::Ponto => '.',
        }
    }
}

/// Lista de corte: colunas e formato do arquivo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigLista {
    /// Colunas na ordem em que saem.
    pub colunas: Vec<Coluna>,
    pub separador: SeparadorColunas,
    pub codificacao: Codificacao,
    /// Peças iguais (mesmo material, medidas, fitas, veio, usinagens e ambiente) numa linha só.
    pub agrupar_iguais: bool,
    pub fita_como: FitaComo,
}

/// Uma coluna da lista: o dado e o título escrito no cabeçalho.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coluna {
    pub campo: CampoColuna,
    pub titulo: String,
}

/// Dados que uma coluna pode trazer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CampoColuna {
    Numero,
    Nome,
    Quantidade,
    ComprimentoCorte,
    LarguraCorte,
    Espessura,
    Comprimento,
    Largura,
    Material,
    TipoMaterial,
    /// Nome do ambiente (o rótulo de rateio do orçamento).
    Etiquetas,
    /// Fita da borda C1 (`y = 0`).
    BordaYmin,
    /// Fita da borda C2 (`y = largura`).
    BordaYmax,
    /// Fita da borda L1 (`x = 0`).
    BordaXmin,
    /// Fita da borda L2 (`x = comprimento`).
    BordaXmax,
    Veio,
    Movel,
    Observacao,
    Ambiente,
}

/// Separador de colunas do arquivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparadorColunas {
    PontoEVirgula,
    Virgula,
    Tabulacao,
}

impl SeparadorColunas {
    pub const fn caractere(self) -> char {
        match self {
            SeparadorColunas::PontoEVirgula => ';',
            SeparadorColunas::Virgula => ',',
            SeparadorColunas::Tabulacao => '\t',
        }
    }
}

/// Codificação do arquivo de texto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Codificacao {
    Utf8,
    Utf8ComBom,
}

/// Como a fita aparece nas colunas de borda.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitaComo {
    Nome,
    Codigo,
    Simbolo,
}

/// Usinagem (DXF e furação): o que a máquina entende.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigUsinagem {
    pub versao_dxf: VersaoDxf,
    pub unidade: UnidadeDxf,
    pub origem: OrigemPeca,
    pub camadas: Camadas,
    /// Diâmetros de broca que a máquina tem. Vazio = qualquer diâmetro.
    pub brocas: Vec<Medida>,
    /// Profundidade máxima de qualquer operação não passante. `None` = sem limite.
    pub profundidade_maxima: Option<Medida>,
    /// A máquina faz furo horizontal (de borda).
    pub aceita_furo_de_borda: bool,
    pub rasgo: FerramentaRasgo,
    /// Faces que a máquina usina; o resto vira operação de bancada.
    pub faces_usinadas: Vec<Face>,
}

/// Versão do DXF escrito.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VersaoDxf {
    R12,
    R2000,
}

/// Unidade das coordenadas do DXF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnidadeDxf {
    Milimetro,
    Centimetro,
    Polegada,
}

/// Onde fica a origem (0, 0) da peça no DXF e para que lado correm os eixos: a partir do
/// `canto`, o eixo X corre ao longo de `eixo_x` e o Y ao longo do outro lado da peça, sempre
/// para dentro da peça.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrigemPeca {
    pub canto: Canto,
    pub eixo_x: LadoDaPeca,
}

/// Canto da peça, olhando a face principal de frente (origem do modelo: inferior esquerdo).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Canto {
    InferiorEsquerdo,
    InferiorDireito,
    SuperiorEsquerdo,
    SuperiorDireito,
}

/// Lado da peça ao longo do qual corre um eixo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoDaPeca {
    Comprimento,
    Largura,
}

/// Modelos de nome de camada por operação. Variáveis: ver [`VARIAVEIS_DE_CAMADA`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Camadas {
    pub furo_face: String,
    pub furo_borda: String,
    pub rasgo: String,
    pub rebaixo: String,
    pub recorte: String,
    pub contorno: String,
}

/// Ferramenta do rasgo: linha de centro (serra) ou retângulo (fresa).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FerramentaRasgo {
    Serra,
    Fresa,
}

/// Problema encontrado ao validar um perfil.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErroPerfil {
    /// Caminho do campo, por exemplo `usinagem.camadas.furo_face`.
    pub campo: String,
    pub mensagem: String,
}

impl fmt::Display for ErroPerfil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.campo, self.mensagem)
    }
}

impl std::error::Error for ErroPerfil {}

fn erro(campo: &str, mensagem: impl Into<String>) -> ErroPerfil {
    ErroPerfil {
        campo: campo.to_owned(),
        mensagem: mensagem.into(),
    }
}

impl Perfil {
    /// Confere o perfil inteiro. Lista vazia = perfil bom para salvar.
    pub fn validar(&self) -> Vec<ErroPerfil> {
        let mut erros = Vec::new();
        if self.versao_formato != VERSAO_FORMATO_PERFIL {
            erros.push(erro(
                "versao_formato",
                format!(
                    "versão {} não é a {} que este programa entende",
                    self.versao_formato, VERSAO_FORMATO_PERFIL
                ),
            ));
        }
        if self.identificacao.nome.trim().is_empty() {
            erros.push(erro("identificacao.nome", "o perfil precisa de um nome"));
        }
        if let Some(sistema) = &self.identificacao.sistema_codigo_externo
            && sistema.trim().is_empty()
        {
            erros.push(erro(
                "identificacao.sistema_codigo_externo",
                "nome do sistema vazio (use nenhum para sair o nome do catálogo)",
            ));
        }
        self.validar_medidas(&mut erros);
        self.validar_lista(&mut erros);
        self.validar_usinagem(&mut erros);
        erros
    }

    fn validar_medidas(&self, erros: &mut Vec<ErroPerfil>) {
        let m = &self.medidas;
        if m.casas_decimais > 3 {
            erros.push(erro(
                "medidas.casas_decimais",
                format!(
                    "{} casas decimais: as medidas têm precisão de 1 µm, o máximo é 3",
                    m.casas_decimais
                ),
            ));
        }
        if m.sobra_esquadrejar.e_negativa() {
            erros.push(erro(
                "medidas.sobra_esquadrejar",
                "a sobra não pode ser negativa",
            ));
        }
        if let DescontoFita::DescontaAPartirDe(limite) = m.desconto_fita
            && limite.e_negativa()
        {
            erros.push(erro(
                "medidas.desconto_fita",
                "o limite não pode ser negativo",
            ));
        }
        for (campo, limite) in [
            ("medidas.peca_minima", m.peca_minima),
            ("medidas.peca_maxima", m.peca_maxima),
        ] {
            if let Some(l) = limite
                && (l.comprimento <= Medida::ZERO || l.largura <= Medida::ZERO)
            {
                erros.push(erro(
                    campo,
                    "comprimento e largura precisam ser maiores que zero",
                ));
            }
        }
        if let (Some(min), Some(max)) = (m.peca_minima, m.peca_maxima) {
            let (min_maior, min_menor) = min.lados_ordenados();
            let (max_maior, max_menor) = max.lados_ordenados();
            if min_maior > max_maior || min_menor > max_menor {
                erros.push(erro(
                    "medidas.peca_minima",
                    "a peça mínima é maior que a máxima",
                ));
            }
        }
        if m.espessuras_aceitas.iter().any(|e| *e <= Medida::ZERO) {
            erros.push(erro(
                "medidas.espessuras_aceitas",
                "espessura precisa ser maior que zero",
            ));
        }
    }

    fn validar_lista(&self, erros: &mut Vec<ErroPerfil>) {
        let l = &self.lista;
        if l.colunas.is_empty() {
            erros.push(erro(
                "lista.colunas",
                "a lista precisa de pelo menos uma coluna",
            ));
        }
        let mut vistos: Vec<String> = Vec::new();
        for (i, c) in l.colunas.iter().enumerate() {
            let campo = format!("lista.colunas[{i}].titulo");
            if c.titulo.trim().is_empty() {
                erros.push(erro(&campo, "título vazio"));
            }
            if c.titulo.contains(['\n', '\r']) {
                erros.push(erro(&campo, "título com quebra de linha"));
            }
            let chave = c.titulo.trim().to_lowercase();
            if !chave.is_empty() {
                if vistos.contains(&chave) {
                    erros.push(erro(&campo, format!("título repetido: {}", c.titulo)));
                }
                vistos.push(chave);
            }
        }
        if l.separador.caractere() == self.medidas.separador_decimal.caractere() {
            erros.push(erro(
                "medidas.separador_decimal",
                format!(
                    "o separador decimal '{}' é o mesmo separador de colunas da lista",
                    l.separador.caractere()
                ),
            ));
        }
    }

    fn validar_usinagem(&self, erros: &mut Vec<ErroPerfil>) {
        let u = &self.usinagem;
        for (campo, modelo) in [
            ("furo_face", &u.camadas.furo_face),
            ("furo_borda", &u.camadas.furo_borda),
            ("rasgo", &u.camadas.rasgo),
            ("rebaixo", &u.camadas.rebaixo),
            ("recorte", &u.camadas.recorte),
            ("contorno", &u.camadas.contorno),
        ] {
            if let Err(mensagem) = validar_modelo_de_camada(modelo) {
                erros.push(erro(&format!("usinagem.camadas.{campo}"), mensagem));
            }
        }
        if u.brocas.iter().any(|b| *b <= Medida::ZERO) {
            erros.push(erro(
                "usinagem.brocas",
                "diâmetro de broca precisa ser maior que zero",
            ));
        }
        if let Some(p) = u.profundidade_maxima
            && p <= Medida::ZERO
        {
            erros.push(erro(
                "usinagem.profundidade_maxima",
                "precisa ser maior que zero (ou vazia, sem limite)",
            ));
        }
    }

    /// Arredonda uma medida às casas decimais do perfil (ver [`arredondar_para_casas`]).
    pub fn arredondar(&self, medida: Medida) -> Medida {
        arredondar_para_casas(medida, self.medidas.casas_decimais)
    }
}

/// Arredonda uma medida a `casas` casas decimais de milímetro (meio para longe do zero).
/// Com 3 casas ou mais a medida não muda (a precisão é 1 µm).
pub fn arredondar_para_casas(medida: Medida, casas: u8) -> Medida {
    if casas >= 3 {
        return medida;
    }
    let passo = 10_i32.pow(u32::from(3 - casas));
    let um = medida.um();
    let resto = um % passo;
    let base = um - resto;
    let arredondado = if resto.abs() * 2 >= passo {
        base + passo * um.signum()
    } else {
        base
    };
    Medida::de_um(arredondado)
}

/// Variáveis usadas por um modelo de camada, na ordem em que aparecem. Erro: texto que diz o
/// problema (chave mal fechada, variável desconhecida, caractere proibido em camada DXF).
pub fn variaveis_do_modelo(modelo: &str) -> Result<Vec<String>, String> {
    let mut variaveis = Vec::new();
    let mut nome: Option<String> = None;
    for c in modelo.chars() {
        match (c, nome.as_mut()) {
            ('{', Some(_)) => return Err("chave '{' aberta dentro de outra".to_owned()),
            ('{', None) => nome = Some(String::new()),
            ('}', None) => return Err("'}' sem '{' antes".to_owned()),
            ('}', Some(_)) => {
                let n = nome.take().unwrap_or_default();
                if !VARIAVEIS_DE_CAMADA.contains(&n.as_str()) {
                    return Err(format!(
                        "variável desconhecida {{{n}}} (valem {})",
                        VARIAVEIS_DE_CAMADA
                            .iter()
                            .map(|v| format!("{{{v}}}"))
                            .collect::<Vec<_>>()
                            .join(" ")
                    ));
                }
                variaveis.push(n);
            }
            (c, Some(n)) => n.push(c),
            (c, None) => {
                if PROIBIDOS_EM_CAMADA.contains(&c) || c.is_control() {
                    return Err(format!("caractere '{c}' não pode estar no nome de camada"));
                }
            }
        }
    }
    if nome.is_some() {
        return Err("chave '{' sem '}' no fim".to_owned());
    }
    Ok(variaveis)
}

/// Confere um modelo de camada: não vazio, chaves bem fechadas, só variáveis conhecidas.
pub fn validar_modelo_de_camada(modelo: &str) -> Result<(), String> {
    if modelo.trim().is_empty() {
        return Err("modelo de camada vazio".to_owned());
    }
    variaveis_do_modelo(modelo).map(|_| ())
}

/// Valores que um modelo de camada pode usar. Valor ausente (`None`) escreve texto vazio.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variaveis {
    pub diametro: Option<Medida>,
    pub profundidade: Option<Medida>,
    pub face: Option<Face>,
    pub largura: Option<Medida>,
    pub ferramenta: Option<String>,
    pub passante: Option<bool>,
}

/// Medida em mm para nome de camada: sem zeros à direita e com `_` no lugar da vírgula
/// (`8`, `8_5`, `12_75`), para o nome sair igual em qualquer sistema.
pub fn medida_em_camada(medida: Medida) -> String {
    let um = medida.um();
    let sinal = if um < 0 { "-" } else { "" };
    let abs = um.unsigned_abs();
    let (inteiro, fracao) = (abs / 1000, abs % 1000);
    if fracao == 0 {
        format!("{sinal}{inteiro}")
    } else {
        let f = format!("{fracao:03}");
        format!("{sinal}{inteiro}_{}", f.trim_end_matches('0'))
    }
}

fn nome_da_face(face: Face) -> &'static str {
    match face {
        Face::Principal => "PRINCIPAL",
        Face::Verso => "VERSO",
        Face::C1 => "C1",
        Face::C2 => "C2",
        Face::L1 => "L1",
        Face::L2 => "L2",
    }
}

/// Escreve o nome da camada a partir do modelo. Um modelo validado nunca falha; um modelo
/// mal formado sai como está, sem pânico.
pub fn renderizar_camada(modelo: &str, v: &Variaveis) -> String {
    let mut saida = String::new();
    let mut nome: Option<String> = None;
    for c in modelo.chars() {
        match (c, nome.as_mut()) {
            ('{', None) => nome = Some(String::new()),
            ('}', Some(_)) => {
                let n = nome.take().unwrap_or_default();
                saida.push_str(&valor_da_variavel(&n, v));
            }
            (c, Some(n)) => n.push(c),
            (c, None) => saida.push(c),
        }
    }
    if let Some(n) = nome {
        saida.push('{');
        saida.push_str(&n);
    }
    saida
}

fn valor_da_variavel(nome: &str, v: &Variaveis) -> String {
    match nome {
        "diametro" => v.diametro.map(medida_em_camada).unwrap_or_default(),
        "profundidade" => v.profundidade.map(medida_em_camada).unwrap_or_default(),
        "largura" => v.largura.map(medida_em_camada).unwrap_or_default(),
        "face" => v
            .face
            .map(|f| nome_da_face(f).to_owned())
            .unwrap_or_default(),
        "ferramenta" => v.ferramenta.clone().unwrap_or_default(),
        "passante" => v
            .passante
            .map(|p| if p { "PASSANTE" } else { "CEGO" }.to_owned())
            .unwrap_or_default(),
        outro => format!("{{{outro}}}"),
    }
}

/// Colunas do OpenCutList com os títulos que o leitor do Marcenaria App
/// (`lerOpenCutList` em `web/index.html`) reconhece pelo nome.
pub fn colunas_opencutlist() -> Vec<Coluna> {
    use CampoColuna::*;
    [
        (Numero, "Número"),
        (Nome, "Nome"),
        (Quantidade, "Quantidade"),
        (ComprimentoCorte, "Comprimento de corte"),
        (LarguraCorte, "Largura de corte"),
        (Espessura, "Espessura"),
        (Comprimento, "Comprimento"),
        (Largura, "Largura"),
        (Material, "Material"),
        (TipoMaterial, "Tipo de material"),
        (Etiquetas, "Etiquetas"),
        (BordaYmin, "Borda ymin"),
        (BordaYmax, "Borda ymax"),
        (BordaXmin, "Borda xmin"),
        (BordaXmax, "Borda xmax"),
        (Veio, "Veio"),
        (Movel, "Móvel"),
        (Observacao, "Observação"),
    ]
    .into_iter()
    .map(|(campo, titulo)| Coluna {
        campo,
        titulo: titulo.to_owned(),
    })
    .collect()
}

fn medidas_de_fabrica() -> ConfigMedidas {
    ConfigMedidas {
        medida_enviada: MedidaEnviada::Corte,
        desconto_fita: DescontoFita::UsarPadraoEmpresa,
        sobra_esquadrejar: Medida::ZERO,
        casas_decimais: 1,
        separador_decimal: SeparadorDecimal::Virgula,
        escrever_unidade: false,
        peca_minima: None,
        peca_maxima: None,
        espessuras_aceitas: Vec::new(),
    }
}

fn lista_de_fabrica() -> ConfigLista {
    ConfigLista {
        colunas: colunas_opencutlist(),
        separador: SeparadorColunas::PontoEVirgula,
        codificacao: Codificacao::Utf8ComBom,
        agrupar_iguais: true,
        fita_como: FitaComo::Nome,
    }
}

fn usinagem_de_fabrica() -> ConfigUsinagem {
    ConfigUsinagem {
        versao_dxf: VersaoDxf::R12,
        unidade: UnidadeDxf::Milimetro,
        origem: OrigemPeca {
            canto: Canto::InferiorEsquerdo,
            eixo_x: LadoDaPeca::Comprimento,
        },
        camadas: Camadas {
            furo_face: "FURO_D{diametro}_P{profundidade}".to_owned(),
            furo_borda: "FURO_BORDA_D{diametro}_P{profundidade}".to_owned(),
            rasgo: "RASGO_L{largura}_P{profundidade}".to_owned(),
            rebaixo: "REBAIXO_P{profundidade}".to_owned(),
            recorte: "RECORTE".to_owned(),
            contorno: "CONTORNO".to_owned(),
        },
        brocas: Vec::new(),
        profundidade_maxima: None,
        aceita_furo_de_borda: false,
        rasgo: FerramentaRasgo::Fresa,
        faces_usinadas: vec![Face::Principal, Face::Verso],
    }
}

fn saidas(lista: bool, etiquetas: bool, dxf: bool, plano: bool, orcamento: bool) -> SaidasLigadas {
    SaidasLigadas {
        lista,
        etiquetas,
        dxf,
        plano,
        orcamento,
    }
}

/// Os perfis que vêm prontos: pontos de partida que a empresa duplica e ajusta.
///
/// 1. "Lista OpenCutList": a planilha que o Marcenaria App lê, mais etiquetas.
/// 2. "DXF genérico de furos": uma camada por diâmetro e profundidade, nomes em português.
/// 3. "Fornecedor padrão (OpenCutList + DXF genérico)": 1 e 2 juntos, até a empresa ter o
///    perfil real do fornecedor dela.
pub fn perfis_de_fabrica() -> Vec<Perfil> {
    vec![
        Perfil {
            versao_formato: VERSAO_FORMATO_PERFIL,
            identificacao: Identificacao {
                nome: "Lista OpenCutList".to_owned(),
                tipo: TipoPerfil::Fornecedor,
                saidas: saidas(true, true, false, false, true),
                sistema_codigo_externo: None,
            },
            medidas: medidas_de_fabrica(),
            lista: lista_de_fabrica(),
            usinagem: usinagem_de_fabrica(),
        },
        Perfil {
            versao_formato: VERSAO_FORMATO_PERFIL,
            identificacao: Identificacao {
                nome: "DXF genérico de furos".to_owned(),
                tipo: TipoPerfil::Maquina,
                saidas: saidas(false, false, true, false, false),
                sistema_codigo_externo: None,
            },
            medidas: medidas_de_fabrica(),
            lista: lista_de_fabrica(),
            usinagem: usinagem_de_fabrica(),
        },
        Perfil {
            versao_formato: VERSAO_FORMATO_PERFIL,
            identificacao: Identificacao {
                nome: "Fornecedor padrão (OpenCutList + DXF genérico)".to_owned(),
                tipo: TipoPerfil::Fornecedor,
                saidas: saidas(true, true, true, true, true),
                sistema_codigo_externo: None,
            },
            medidas: medidas_de_fabrica(),
            lista: lista_de_fabrica(),
            usinagem: usinagem_de_fabrica(),
        },
    ]
}

#[cfg(test)]
mod testes {
    use super::*;

    fn base() -> Perfil {
        perfis_de_fabrica().remove(2)
    }

    fn campos(erros: &[ErroPerfil]) -> Vec<&str> {
        erros.iter().map(|e| e.campo.as_str()).collect()
    }

    #[test]
    fn perfis_de_fabrica_sao_validos() {
        let perfis = perfis_de_fabrica();
        assert_eq!(perfis.len(), 3);
        for p in &perfis {
            assert_eq!(p.validar(), vec![], "{}", p.identificacao.nome);
        }
    }

    #[test]
    fn perfis_de_fabrica_ida_e_volta_json() {
        for p in perfis_de_fabrica() {
            let json = serde_json::to_string_pretty(&p).expect("serializar");
            let volta: Perfil = serde_json::from_str(&json).expect("ler de volta");
            assert_eq!(volta, p, "{}", p.identificacao.nome);
            assert_eq!(
                serde_json::to_string_pretty(&volta).expect("regravar"),
                json
            );
        }
    }

    #[test]
    fn titulos_do_opencutlist_sao_os_do_leitor() {
        let titulos: Vec<String> = colunas_opencutlist()
            .into_iter()
            .map(|c| c.titulo)
            .collect();
        assert_eq!(
            titulos,
            [
                "Número",
                "Nome",
                "Quantidade",
                "Comprimento de corte",
                "Largura de corte",
                "Espessura",
                "Comprimento",
                "Largura",
                "Material",
                "Tipo de material",
                "Etiquetas",
                "Borda ymin",
                "Borda ymax",
                "Borda xmin",
                "Borda xmax",
                "Veio",
                "Móvel",
                "Observação"
            ]
        );
    }

    #[test]
    fn camadas_de_fabrica_em_portugues() {
        let p = base();
        let v = Variaveis {
            diametro: Some(Medida::de_mm(8.0).unwrap()),
            profundidade: Some(Medida::de_mm(12.5).unwrap()),
            ..Variaveis::default()
        };
        assert_eq!(
            renderizar_camada(&p.usinagem.camadas.furo_face, &v),
            "FURO_D8_P12_5"
        );
        assert_eq!(
            renderizar_camada(&p.usinagem.camadas.contorno, &v),
            "CONTORNO"
        );
    }

    #[test]
    fn renderiza_todas_as_variaveis() {
        let v = Variaveis {
            diametro: Some(Medida::de_mm(35.0).unwrap()),
            profundidade: Some(Medida::de_mm(13.0).unwrap()),
            face: Some(Face::Verso),
            largura: Some(Medida::de_um(4_125)),
            ferramenta: Some("T3".to_owned()),
            passante: Some(false),
        };
        assert_eq!(
            renderizar_camada(
                "V_{ferramenta}_{face}_{passante}_{largura}_{diametro}_{profundidade}",
                &v
            ),
            "V_T3_VERSO_CEGO_4_125_35_13"
        );
        assert_eq!(renderizar_camada("A{face}B", &Variaveis::default()), "AB");
    }

    #[test]
    fn modelo_de_camada_invalido_e_erro() {
        for ruim in [
            "FURO_{profundidae}",
            "FURO_{diametro",
            "FURO_diametro}",
            "FURO_{{diametro}}",
            "FURO:{diametro}",
            "",
            "   ",
        ] {
            assert!(validar_modelo_de_camada(ruim).is_err(), "{ruim:?}");
        }
        for bom in [
            "FURO_D{diametro}",
            "V_DrillSF_{profundidade}",
            "{face}{passante}",
            "X",
        ] {
            assert!(validar_modelo_de_camada(bom).is_ok(), "{bom:?}");
        }
        assert_eq!(
            variaveis_do_modelo("{face}_{diametro}_{face}").unwrap(),
            ["face", "diametro", "face"]
        );
        let mut p = base();
        p.usinagem.camadas.rasgo = "RASGO_{espessura}".to_owned();
        assert_eq!(campos(&p.validar()), ["usinagem.camadas.rasgo"]);
    }

    #[test]
    fn casas_decimais_acima_de_tres_e_erro() {
        let mut p = base();
        p.medidas.casas_decimais = 4;
        assert_eq!(campos(&p.validar()), ["medidas.casas_decimais"]);
        p.medidas.casas_decimais = 3;
        assert!(p.validar().is_empty());
    }

    #[test]
    fn separador_decimal_igual_ao_de_colunas_e_erro() {
        let mut p = base();
        p.lista.separador = SeparadorColunas::Virgula;
        assert_eq!(campos(&p.validar()), ["medidas.separador_decimal"]);
        p.medidas.separador_decimal = SeparadorDecimal::Ponto;
        assert!(p.validar().is_empty());
    }

    #[test]
    fn minima_maior_que_maxima_e_erro() {
        let mut p = base();
        let t = |c: f64, l: f64| TamanhoPeca {
            comprimento: Medida::de_mm(c).unwrap(),
            largura: Medida::de_mm(l).unwrap(),
        };
        p.medidas.peca_minima = Some(t(100.0, 50.0));
        p.medidas.peca_maxima = Some(t(2700.0, 1800.0));
        assert!(p.validar().is_empty());
        p.medidas.peca_minima = Some(t(2800.0, 50.0));
        assert_eq!(campos(&p.validar()), ["medidas.peca_minima"]);
        // Girada vale o mesmo: 50 x 2000 cabe em 2700 x 1800.
        p.medidas.peca_minima = Some(t(50.0, 2000.0));
        assert!(p.validar().is_empty());
    }

    #[test]
    fn sem_coluna_ou_titulo_repetido_e_erro() {
        let mut p = base();
        p.lista.colunas.clear();
        assert_eq!(campos(&p.validar()), ["lista.colunas"]);
        let mut p = base();
        p.lista.colunas[1].titulo = " número ".to_owned();
        assert_eq!(campos(&p.validar()), ["lista.colunas[1].titulo"]);
        p.lista.colunas[1].titulo = String::new();
        assert_eq!(campos(&p.validar()), ["lista.colunas[1].titulo"]);
    }

    #[test]
    fn outros_erros_de_perfil() {
        let mut p = base();
        p.versao_formato = 99;
        p.identificacao.nome = " ".to_owned();
        p.medidas.sobra_esquadrejar = Medida::de_um(-1);
        p.usinagem.brocas = vec![Medida::ZERO];
        p.usinagem.profundidade_maxima = Some(Medida::ZERO);
        p.medidas.espessuras_aceitas = vec![Medida::de_um(-5)];
        let c = campos(&p.validar()).join(",");
        for esperado in [
            "versao_formato",
            "identificacao.nome",
            "medidas.sobra_esquadrejar",
            "usinagem.brocas",
            "usinagem.profundidade_maxima",
            "medidas.espessuras_aceitas",
        ] {
            assert!(c.contains(esperado), "{esperado} em {c}");
        }
    }

    #[test]
    fn arredondamento_por_casas() {
        let m = |um| Medida::de_um(um);
        assert_eq!(arredondar_para_casas(m(18_449), 1), m(18_400));
        assert_eq!(arredondar_para_casas(m(18_450), 1), m(18_500));
        assert_eq!(arredondar_para_casas(m(-18_450), 1), m(-18_500));
        assert_eq!(arredondar_para_casas(m(18_450), 0), m(18_000));
        assert_eq!(arredondar_para_casas(m(18_501), 0), m(19_000));
        assert_eq!(arredondar_para_casas(m(18_456), 3), m(18_456));
        assert_eq!(arredondar_para_casas(m(18_456), 2), m(18_460));
    }

    #[test]
    fn medida_em_camada_sem_zeros_a_direita() {
        assert_eq!(medida_em_camada(Medida::de_mm(8.0).unwrap()), "8");
        assert_eq!(medida_em_camada(Medida::de_mm(8.5).unwrap()), "8_5");
        assert_eq!(medida_em_camada(Medida::de_um(12_050)), "12_05");
        assert_eq!(medida_em_camada(Medida::de_um(-500)), "-0_5");
    }
}
