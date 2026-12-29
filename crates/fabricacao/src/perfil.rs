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

use crate::maquina::ConfigMaquina;

/// Versão do formato JSON do perfil. Sobe quando um campo muda de sentido.
///
/// A 2 é a dos campos da lista sem cabeçalho, do primeiro lado no sentido do veio, da coluna de
/// texto fixo e das colunas e textos novos. A 3 é a da marca de teste e do que conferir no destino.
/// O programa antigo ignoraria esses campos e os apagaria ao salvar, então ele precisa recusar o
/// arquivo (o "não testado" sumiria). O perfil que não usa nada disso grava 1 ou 2 (ver
/// [`Perfil::versao_necessaria`]).
pub const VERSAO_FORMATO_PERFIL: u32 = 3;

/// Nome do sistema do Marcenaria App em `codigos_externos` (o mesmo de `catalogo::SISTEMA_MARCENARIA_APP`).
/// Constante própria: `fabricacao` não depende de `catalogo`, e o `app` tem um teste de que as duas são iguais.
pub const SISTEMA_MARCENARIA_APP: &str = "marcenaria_app";

/// Variáveis aceitas nos modelos de nome de camada (entre chaves).
///
/// Nem toda variável vale em toda operação (ver [`variaveis_da_camada`]): `{diametro}` não
/// existe no contorno, `{largura}` só no rasgo e `{altura}` só no furo de borda.
pub const VARIAVEIS_DE_CAMADA: [&str; 7] = [
    "diametro",
    "profundidade",
    "face",
    "largura",
    "ferramenta",
    "passante",
    "altura",
];

/// Variáveis que a operação de cada modelo de camada ([`Camadas`]) sabe preencher. Usar outra
/// é erro de validação do perfil: sairia texto vazio no nome da camada, em silêncio.
///
/// - `furo_face`: diâmetro, profundidade, face, ferramenta, passante;
/// - `furo_escareado` (de face ou de borda): o mesmo; sem `altura`, que só o furo de borda tem;
/// - `furo_borda`: o mesmo mais `altura`;
/// - `rasgo`: profundidade, face, largura, ferramenta;
/// - `rebaixo`: profundidade, face, ferramenta;
/// - `recorte` e `contorno`: profundidade (a espessura da peça), face, ferramenta, passante
///   (sempre `PASSANTE`: cortam a espessura inteira).
pub fn variaveis_da_camada(campo: &str) -> &'static [&'static str] {
    match campo {
        "furo_face" | "furo_escareado" => {
            &["diametro", "profundidade", "face", "ferramenta", "passante"]
        }
        "furo_borda" => &[
            "diametro",
            "profundidade",
            "face",
            "ferramenta",
            "passante",
            "altura",
        ],
        "rasgo" => &["profundidade", "face", "largura", "ferramenta"],
        "rebaixo" => &["profundidade", "face", "ferramenta"],
        _ => &["profundidade", "face", "ferramenta", "passante"],
    }
}

/// Caracteres que um nome de camada DXF não pode ter.
const PROIBIDOS_EM_CAMADA: [char; 13] = [
    '<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', '=', '`', '\'',
];

/// Maior nome de camada do DXF R12.
pub const TAMANHO_MAXIMO_CAMADA_R12: usize = 31;

/// Tamanho máximo, em caracteres, que cada variável de camada pode escrever, usado para
/// conferir o comprimento de um modelo antes de haver peça. Valores em milímetros: até
/// `999_999` (7 caracteres, com o `_` decimal) para diâmetro, profundidade e largura; face no
/// máximo `PRINCIPAL` (9); passante no máximo `PASSANTE` (8); ferramenta é texto livre do
/// escritor de DXF e entra com 8 (algo como `T12`). Um valor real maior que isso é recusado
/// na hora de escrever ([`renderizar_camada_para`]).
fn tamanho_maximo_da_variavel(nome: &str) -> usize {
    match nome {
        "diametro" | "profundidade" | "largura" | "altura" => 7,
        "face" => 9,
        "passante" => 8,
        _ => 8,
    }
}

/// Menor etiqueta aceita, em milímetros (abaixo disso nada legível cabe).
pub const MENOR_ETIQUETA_LARGURA_MM: f64 = 30.0;
pub const MENOR_ETIQUETA_ALTURA_MM: f64 = 20.0;

/// Perfil de saída completo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Perfil {
    pub versao_formato: u32,
    pub identificacao: Identificacao,
    pub medidas: ConfigMedidas,
    pub lista: ConfigLista,
    pub usinagem: ConfigUsinagem,
    /// Etiquetas de peça (PDF). Ausente no JSON vale o padrão ([`ConfigEtiquetas::default`]).
    #[serde(default)]
    pub etiquetas: ConfigEtiquetas,
    /// Plano de corte (`plano.pdf`), e o arranjo livre se houver. Ausente no JSON vale o padrão ([`ConfigPlano::default`]).
    #[serde(default)]
    pub plano: ConfigPlano,
    /// Cadastro da máquina CNC: mesa, ferramentas e troca automática (ver [`crate::maquina`]).
    /// Ausente ou `None` = o perfil não tem o cadastro. Não é escrito no JSON quando `None`, então
    /// perfil antigo regrava igual byte a byte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maquina: Option<ConfigMaquina>,
    /// Quem é a máquina de `maquina`, como veio no arquivo `.axmaq`: serve à tela e volta ao salvar em
    /// arquivo. Nada dela entra em conta nenhuma. Não é escrito no JSON quando `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ficha_da_maquina: Option<FichaDaMaquina>,
    /// O que só o programa de destino confirma (o formato foi montado pela documentação publicada, sem teste
    /// lá). Um ponto por item, em frase inteira. Vazio = nada a dizer, e não é escrito no JSON.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conferir_no_destino: Vec<String>,
    /// Quem importou a lista deste perfil no destino, quando, e o que viu. `None` = ninguém marcou. Não é
    /// escrito no JSON quando `None`. Mudar o que a lista escreve tira a marca (ver [`Perfil::escreve_a_mesma_lista`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub situacao_do_teste: Option<SituacaoDoTeste>,
}

/// Quem testou a lista deste perfil no programa de destino, e o que aconteceu (ver [`Perfil::situacao_do_teste`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SituacaoDoTeste {
    /// O que foi testado e o que aconteceu.
    pub texto: String,
    /// `AAAA-MM-DD`.
    pub data: String,
    pub quem: String,
}

/// O que o arquivo de máquina diz além do cadastro (ver [`crate::arquivo_de_maquina`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FichaDaMaquina {
    /// O nome da máquina no arquivo. O do perfil pode ser outro.
    pub nome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fabricante: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
    /// O comando numérico (o controlador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comando: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observacoes: Option<String>,
    /// O G-code da peça de prova de quando alguém testou a máquina. O programa guarda o do arquivo e
    /// nunca cria um sozinho: um exemplo gerado sem teste não provaria nada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exemplo_de_saida: Option<Vec<String>>,
}

/// Plano de corte: o que depende da serra do fornecedor. O refilo e o veio vêm do cadastro da
/// chapa, não do perfil.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigPlano {
    /// Espessura do corte da serra, deixada entre duas peças e entre duas faixas. Padrão 4 mm.
    pub espessura_serra: Medida,
    /// Arranjo livre (nesting) das peças na chapa, no lugar da serra. `None` = plano de serra
    /// (guilhotina), como sempre foi. Não é escrito no JSON quando `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nesting: Option<ConfigNesting>,
}

/// Arranjo livre das peças: a fresa que contorna cada peça no lugar da serra. Entre duas peças
/// cabe a fresa mais a folga (ver [`Perfil::fresa_do_nesting`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigNesting {
    /// Diâmetro da fresa que contorna as peças. `None` = a fresa de contorno do cadastro
    /// `maquina`. Não é escrito no JSON quando `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diametro_da_fresa: Option<Medida>,
    /// Sobra além do diâmetro entre duas peças (desvio da fresa, vibração). Zero vale.
    #[serde(default)]
    pub folga: Medida,
}

/// Maior espessura de serra aceita (acima disso é engano de unidade).
pub const SERRA_MAXIMA_MM: f64 = 20.0;

/// Maior diâmetro de fresa de nesting aceito, em mm.
pub const DIAMETRO_MAXIMO_DA_FRESA_MM: f64 = 50.0;

/// Maior folga entre peças aceita no nesting, em mm.
pub const FOLGA_MAXIMA_MM: f64 = 50.0;

impl Default for ConfigPlano {
    fn default() -> Self {
        ConfigPlano {
            espessura_serra: Medida::de_um(4_000),
            nesting: None,
        }
    }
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
    /// Um DXF por chapa, já arranjada (ver [`crate::dxf`]). Exige `plano.nesting`. Ausente ou
    /// falso não é escrito no JSON.
    #[serde(default, skip_serializing_if = "falso")]
    pub chapas: bool,
    /// O programa da máquina (G-code), um por chapa (ver [`crate::saida_gcode`]). Exige `maquina` com
    /// `corte` e `gcode`, e `plano.nesting`. Ausente ou falso não é escrito no JSON.
    #[serde(default, skip_serializing_if = "falso")]
    pub gcode: bool,
}

fn falso(valor: &bool) -> bool {
    !*valor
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
    /// Em que dimensões a sobra vale (ver [`SobraEm`]). Padrão: `sempre`.
    #[serde(default)]
    pub sobra_em: SobraEm,
    /// Em que borda a sobra sai de verdade na máquina (ver [`SobraSaiEm`]). Só muda o quadro
    /// do DXF antes da fita. Padrão: `bordas_l2_c2`.
    #[serde(default)]
    pub sobra_sai_em: SobraSaiEm,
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

/// Onde a sobra para esquadrejar ([`ConfigMedidas::sobra_esquadrejar`]) é somada.
///
/// A sobra é um valor por **dimensão** (comprimento e largura), nunca por borda: nos dois modos
/// ela soma no máximo uma vez em cada dimensão.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SobraEm {
    /// Sempre, nas duas dimensões, com ou sem fita (o comportamento original).
    #[default]
    Sempre,
    /// Só na dimensão que tem fita em pelo menos uma de suas duas bordas (L1/L2 para o
    /// comprimento, C1/C2 para a largura): é a sobra que a coladeira pré-fresa. Conta qualquer
    /// fita colada na borda, descontada da medida de corte ou não.
    SoBordasComFita,
}

impl SobraEm {
    /// Quanto da `sobra` entra numa dimensão cujas bordas têm (`com_fita`) ou não fita.
    pub fn aplicar(self, sobra: Medida, com_fita: bool) -> Medida {
        match self {
            SobraEm::Sempre => sobra,
            SobraEm::SoBordasComFita if com_fita => sobra,
            SobraEm::SoBordasComFita => Medida::ZERO,
        }
    }
}

/// Em que borda a sobra para esquadrejar sai de verdade (é o que decide onde a peça pronta
/// fica dentro do contorno de corte do DXF). A sobra de cada dimensão é a diferença entre a
/// medida de corte e a final menos a fita descontada; aqui só se diz de que lado ela está.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SobraSaiEm {
    /// Padrão: toda a sobra do lado oposto à origem (L2 e C2); as posições contam de L1/C1 e
    /// não mudam.
    #[default]
    BordasL2C2,
    /// Na borda com fita, que a pré-fresa da coladeira apara: L1/C1 se só ela tem fita,
    /// L2/C2 se só ela tem, metade em cada se as duas têm. Dimensão sem fita: L2/C2.
    BordasComFita,
    /// Metade da sobra de cada lado (L1 e L2, C1 e C2), com ou sem fita.
    Dividida,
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
    /// Peças iguais (mesmo móvel, ambiente, material, medidas, fitas, veio e usinagens) numa
    /// linha só. Peças de móveis diferentes **não** se agrupam, mesmo idênticas.
    pub agrupar_iguais: bool,
    /// O que a coluna `Numero` escreve numa linha de peças agrupadas: todos os números ou só o
    /// primeiro. O `orcamento.csv` ignora e escreve todos.
    #[serde(default)]
    pub numero_do_grupo: NumeroDoGrupo,
    pub fita_como: FitaComo,
    /// Escrever as ferragens (uma linha por item, por ambiente) na lista do fornecedor.
    /// Fornecedor cujo importador recusa linha sem medida desliga. O `orcamento.csv` sempre
    /// leva as ferragens (contrato com o Marcenaria App), seja qual for este campo.
    #[serde(default = "verdadeiro")]
    pub incluir_ferragens: bool,
    /// Textos escritos fixos na lista (veio, tipo de material, símbolo da fita).
    #[serde(default)]
    pub textos: TextosDaLista,
    /// Escrever a linha de títulos. Desligado, a primeira linha é a primeira peça (fornecedor cujo
    /// importador não aceita cabeçalho). Ausente no JSON vale ligado.
    #[serde(default = "verdadeiro", skip_serializing_if = "e_verdadeiro")]
    pub cabecalho: bool,
    /// De que lado a peça começa na lista (ver [`PrimeiroLado`]). Ausente no JSON vale `comprimento`.
    #[serde(default, skip_serializing_if = "PrimeiroLado::e_padrao")]
    pub primeiro_lado: PrimeiroLado,
}

impl ConfigLista {
    /// A lista junta peças iguais e não tem coluna `Quantidade` (e a lista está ligada): as repetidas
    /// se perderiam. É o caso que `validar` recusa e que a conversão do formato 1 desliga.
    pub fn junta_sem_quantidade(&self, lista_ligada: bool) -> bool {
        lista_ligada
            && self.agrupar_iguais
            && !self
                .colunas
                .iter()
                .any(|c| c.campo == CampoColuna::Quantidade)
    }
}

fn verdadeiro() -> bool {
    true
}

fn e_verdadeiro(valor: &bool) -> bool {
    *valor
}

/// De que lado a peça começa na lista. Com `SentidoDoVeio`, a peça de veio na largura sai girada
/// 90 graus, para que o primeiro lado seja o do sentido do veio (ver o módulo [`crate::lista`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrimeiroLado {
    /// Como sempre foi: o comprimento da peça é o primeiro lado.
    #[default]
    Comprimento,
    /// O primeiro lado é o do sentido do veio: a peça de veio na largura sai girada.
    SentidoDoVeio,
}

impl PrimeiroLado {
    /// Padrão, não escrito no JSON.
    pub fn e_padrao(&self) -> bool {
        *self == PrimeiroLado::Comprimento
    }
}

/// Textos que a lista escreve no lugar de um valor de enumeração. Cada fornecedor usa os
/// seus (`1`/`0`, `S`/`N`, códigos próprios): o padrão reproduz a lista do OpenCutList. O
/// `orcamento.csv` ignora estes campos e usa sempre o padrão ([`TextosDaLista::default`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextosDaLista {
    /// Coluna `Veio` quando o veio corre ao longo do comprimento. Padrão `Comprimento`.
    pub veio_comprimento: String,
    /// Coluna `Veio` quando o veio corre ao longo da largura. Padrão `Largura`.
    pub veio_largura: String,
    /// Coluna `Veio` quando a peça não tem veio (indiferente). Padrão vazio.
    pub veio_indiferente: String,
    /// `Tipo de material` de chapa. Padrão `Chapa`.
    pub tipo_chapa: String,
    /// `Tipo de material` de fita. Padrão `Fita`.
    pub tipo_fita: String,
    /// `Tipo de material` de material avulso (nem chapa nem fita). Padrão `Outro`.
    pub tipo_outro: String,
    /// `Tipo de material` das linhas de ferragem. Padrão `Ferragem` (o leitor do Marcenaria
    /// App reconhece esse texto no orçamento).
    pub tipo_ferragem: String,
    /// Texto das colunas de borda quando `fita_como = simbolo`. Padrão `X`.
    pub simbolo_fita: String,
    /// Coluna `ChapaTemVeio` de chapa com veio. Padrão `S`. Não é escrito no JSON quando é o padrão.
    #[serde(default = "sim_padrao", skip_serializing_if = "texto_sim_padrao")]
    pub chapa_com_veio: String,
    /// Coluna `ChapaTemVeio` de chapa sem veio. Padrão `N`. Não é escrito no JSON quando é o padrão.
    #[serde(default = "nao_padrao", skip_serializing_if = "texto_nao_padrao")]
    pub chapa_sem_veio: String,
    /// Coluna `PodeGirar` de peça que pode girar. Padrão `S`. Não é escrito no JSON quando é o padrão.
    #[serde(default = "sim_padrao", skip_serializing_if = "texto_sim_padrao")]
    pub pode_girar: String,
    /// Coluna `PodeGirar` de peça que não pode girar (veio fixo). Padrão `N`. Não é escrito no JSON
    /// quando é o padrão.
    #[serde(default = "nao_padrao", skip_serializing_if = "texto_nao_padrao")]
    pub nao_pode_girar: String,
}

fn sim_padrao() -> String {
    "S".to_owned()
}

fn nao_padrao() -> String {
    "N".to_owned()
}

fn texto_sim_padrao(texto: &String) -> bool {
    texto == "S"
}

fn texto_nao_padrao(texto: &String) -> bool {
    texto == "N"
}

impl TextosDaLista {
    /// Algum dos quatro textos do formato 2 (veio de chapa e de giro) está fora do padrão.
    fn usa_textos_do_formato_2(&self) -> bool {
        !texto_sim_padrao(&self.chapa_com_veio)
            || !texto_nao_padrao(&self.chapa_sem_veio)
            || !texto_sim_padrao(&self.pode_girar)
            || !texto_nao_padrao(&self.nao_pode_girar)
    }
}

impl Default for TextosDaLista {
    fn default() -> Self {
        TextosDaLista {
            veio_comprimento: "Comprimento".to_owned(),
            veio_largura: "Largura".to_owned(),
            veio_indiferente: String::new(),
            tipo_chapa: "Chapa".to_owned(),
            tipo_fita: "Fita".to_owned(),
            tipo_outro: "Outro".to_owned(),
            tipo_ferragem: "Ferragem".to_owned(),
            simbolo_fita: "X".to_owned(),
            chapa_com_veio: sim_padrao(),
            chapa_sem_veio: nao_padrao(),
            pode_girar: sim_padrao(),
            nao_pode_girar: nao_padrao(),
        }
    }
}

/// Uma coluna da lista: o dado e o título escrito no cabeçalho.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coluna {
    pub campo: CampoColuna,
    pub titulo: String,
    /// O texto escrito em cada linha: só a coluna de `TextoFixo` usa (ver [`CampoColuna::TextoFixo`]).
    /// Ausente no JSON, não é escrito.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texto: Option<String>,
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
    /// Borda inclinada do canto diagonal: `<fita> <comprimento>` por material (várias separadas
    /// por ` + `), vazia sem borda inclinada. Não entra nas colunas padrão dos perfis.
    BordaInclinada,
    /// Fita da borda inclinada de maior comprimento da peça, escrita como as outras fitas
    /// (`FitaComo`: nome, código ou símbolo). O orçamento a usa com o nome ([`colunas_do_orcamento`]).
    FitaDaBordaInclinada,
    /// Comprimento da borda inclinada de maior comprimento da peça, em mm. Só no orçamento.
    ComprimentoDaBordaInclinada,
    /// Nome do material no catálogo, mesmo com `sistema_codigo_externo` (na ferragem, o nome dela).
    NomeDoMaterial,
    /// Comprimento da chapa inteira do cadastro (vazio se o material não é chapa).
    ChapaComprimento,
    /// Largura da chapa inteira do cadastro (vazio se o material não é chapa).
    ChapaLargura,
    /// Se a chapa tem veio (`TextosDaLista::chapa_com_veio` ou `chapa_sem_veio`); vazio se não é chapa.
    ChapaTemVeio,
    /// Se a peça pode girar na chapa, pelo veio (`TextosDaLista::pode_girar` ou `nao_pode_girar`).
    PodeGirar,
    /// O texto da coluna (`Coluna::texto`), igual em toda linha.
    TextoFixo,
}

impl CampoColuna {
    /// Campos que só existem a partir do formato 2 (ver [`VERSAO_FORMATO_PERFIL`]).
    pub const fn e_do_formato_2(self) -> bool {
        matches!(
            self,
            CampoColuna::NomeDoMaterial
                | CampoColuna::ChapaComprimento
                | CampoColuna::ChapaLargura
                | CampoColuna::ChapaTemVeio
                | CampoColuna::PodeGirar
                | CampoColuna::TextoFixo
        )
    }

    /// Todos os dados, na ordem da tela (o combo de "Incluir coluna"). Um dado novo entra aqui
    /// e nos dois `match` abaixo, que não têm `_` de propósito.
    pub const TODOS: [CampoColuna; 28] = [
        CampoColuna::Quantidade,
        CampoColuna::Nome,
        CampoColuna::Comprimento,
        CampoColuna::Largura,
        CampoColuna::ComprimentoCorte,
        CampoColuna::LarguraCorte,
        CampoColuna::Espessura,
        CampoColuna::Material,
        CampoColuna::NomeDoMaterial,
        CampoColuna::TipoMaterial,
        CampoColuna::BordaYmin,
        CampoColuna::BordaYmax,
        CampoColuna::BordaXmin,
        CampoColuna::BordaXmax,
        CampoColuna::Veio,
        CampoColuna::PodeGirar,
        CampoColuna::Numero,
        CampoColuna::Movel,
        CampoColuna::Ambiente,
        CampoColuna::Etiquetas,
        CampoColuna::Observacao,
        CampoColuna::BordaInclinada,
        CampoColuna::FitaDaBordaInclinada,
        CampoColuna::ComprimentoDaBordaInclinada,
        CampoColuna::ChapaComprimento,
        CampoColuna::ChapaLargura,
        CampoColuna::ChapaTemVeio,
        CampoColuna::TextoFixo,
    ];

    /// O nome do dado na tela.
    pub const fn rotulo(self) -> &'static str {
        match self {
            CampoColuna::Quantidade => "Quantidade",
            CampoColuna::Nome => "Nome da peça",
            CampoColuna::Comprimento => "Comprimento",
            CampoColuna::Largura => "Largura",
            CampoColuna::ComprimentoCorte => "Comprimento de corte",
            CampoColuna::LarguraCorte => "Largura de corte",
            CampoColuna::Espessura => "Espessura",
            CampoColuna::Material => "Material",
            CampoColuna::NomeDoMaterial => "Nome do material",
            CampoColuna::TipoMaterial => "Tipo de material",
            CampoColuna::BordaYmin => "Fita C1",
            CampoColuna::BordaYmax => "Fita C2",
            CampoColuna::BordaXmin => "Fita L1",
            CampoColuna::BordaXmax => "Fita L2",
            CampoColuna::Veio => "Veio",
            CampoColuna::PodeGirar => "Pode girar",
            CampoColuna::Numero => "Número da peça",
            CampoColuna::Movel => "Móvel",
            CampoColuna::Ambiente => "Ambiente",
            CampoColuna::Etiquetas => "Etiquetas",
            CampoColuna::Observacao => "Observação",
            CampoColuna::BordaInclinada => "Borda inclinada",
            CampoColuna::FitaDaBordaInclinada => "Fita da borda inclinada",
            CampoColuna::ComprimentoDaBordaInclinada => "Comprimento da borda inclinada",
            CampoColuna::ChapaComprimento => "Comprimento da chapa",
            CampoColuna::ChapaLargura => "Largura da chapa",
            CampoColuna::ChapaTemVeio => "Chapa tem veio",
            CampoColuna::TextoFixo => "Texto fixo",
        }
    }

    /// O que o dado é, em uma frase, para quem escolhe a coluna.
    pub const fn explicacao(self) -> &'static str {
        match self {
            CampoColuna::Quantidade => "Quantas peças iguais a linha junta.",
            CampoColuna::Nome => "Lateral esquerda, porta, prateleira.",
            CampoColuna::Comprimento => "De corte ou final, conforme a medida enviada.",
            CampoColuna::Largura => "De corte ou final, conforme a medida enviada.",
            CampoColuna::ComprimentoCorte => "Sempre o de corte, seja qual for a medida enviada.",
            CampoColuna::LarguraCorte => "Sempre a de corte, seja qual for a medida enviada.",
            CampoColuna::Espessura => "A espessura da chapa.",
            CampoColuna::Material => "O código no sistema escolhido; sem código, o nome.",
            CampoColuna::NomeDoMaterial => {
                "Sempre o nome do cadastro, mesmo com sistema de códigos."
            }
            CampoColuna::TipoMaterial => "Chapa, fita ou ferragem, com os textos da aba Textos.",
            CampoColuna::BordaYmin => "Fita da primeira borda que corre no comprimento.",
            CampoColuna::BordaYmax => "Fita da outra borda que corre no comprimento.",
            CampoColuna::BordaXmin => "Fita da primeira borda que corre na largura.",
            CampoColuna::BordaXmax => "Fita da outra borda que corre na largura.",
            CampoColuna::Veio => "Para que lado o veio corre, com os textos da aba Textos.",
            CampoColuna::PodeGirar => "Se a peça pode girar na chapa, pelo veio.",
            CampoColuna::Numero => "O número que está na etiqueta.",
            CampoColuna::Movel => "O nome do móvel.",
            CampoColuna::Ambiente => "O nome do ambiente.",
            CampoColuna::Etiquetas => "O nome do ambiente, na coluna que o Marcenaria App lê.",
            CampoColuna::Observacao => {
                "Recado da peça: a sobra do arremate para recorte em obra, e o aviso de recorte (ver desenho) quando a peça tem recorte."
            }
            CampoColuna::BordaInclinada => "A fita e o comprimento das bordas do canto diagonal.",
            CampoColuna::FitaDaBordaInclinada => "Só a fita da maior borda inclinada.",
            CampoColuna::ComprimentoDaBordaInclinada => {
                "Só o comprimento da maior borda inclinada."
            }
            CampoColuna::ChapaComprimento => "Da chapa inteira, como está no cadastro.",
            CampoColuna::ChapaLargura => "Da chapa inteira, como está no cadastro.",
            CampoColuna::ChapaTemVeio => "Se a chapa do cadastro tem veio.",
            CampoColuna::TextoFixo => "O mesmo texto em toda linha.",
        }
    }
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
    /// Com BOM (`EF BB BF`), só se a lista tem a linha de títulos: sem ela o BOM grudaria na
    /// primeira célula e a central leria a primeira quantidade errada (ver `lista.rs`).
    Utf8ComBom,
}

/// Números de peça escritos na coluna `Numero` de uma linha de peças agrupadas. Fornecedor cujo
/// importador trata `Numero` como identificador curto da linha escolhe `Primeiro`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumeroDoGrupo {
    /// Todos os números do grupo, separados por espaço (`A-01-04 A-01-05`).
    #[default]
    Todos,
    /// Só o número da primeira peça do grupo.
    Primeiro,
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
    /// Quando a máquina usina a peça em relação à coladeira de bordas: antes da fita (nesting
    /// e a maioria dos CNC: a peça entra na máquina na medida de corte) ou depois (a peça já
    /// tem a fita colada e entra na medida final). Ausente no JSON vale `antes_da_fita`.
    #[serde(default)]
    pub momento: MomentoDaUsinagem,
    /// Em torno de que eixo a máquina vira a peça para usinar o verso (ver
    /// [`crate::dxf`]): `largura` (padrão) vira como a página de um livro, em torno do eixo
    /// da largura, e o comprimento se espelha; `comprimento` vira em torno do eixo do
    /// comprimento, e a largura se espelha. Ausente no JSON vale `largura`.
    #[serde(default = "virar_em_torno_da_largura")]
    pub virar_em_torno_de: LadoDaPeca,
    /// Um arquivo de DXF por peça ou por grupo da lista (ver [`ArquivoPor`]). Ausente no JSON
    /// vale `peca`.
    #[serde(default)]
    pub arquivo_por: ArquivoPor,
    /// O arquivo do verso leva o contorno da peça. Desligado, só leva as usinagens do verso
    /// (para CAM que corta tudo o que está na camada de contorno e cortaria a peça já solta
    /// uma segunda vez). Ausente no JSON vale `true`.
    #[serde(default = "verdadeiro")]
    pub contorno_no_verso: bool,
    /// Raio da fresa, para o alívio de canto (dogbone). Com ele, cada canto interno de rebaixo,
    /// recorte e rasgo de fresa que cai dentro do contorno ganha um círculo do diâmetro da fresa
    /// no próprio canto, na camada da usinagem: o canto sai vivo, sem o arredondamento do raio
    /// da fresa (ver [`crate::dxf`]). Ausente ou vazio = sem alívio (o padrão).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alivio_de_canto: Option<Medida>,
}

/// Etiquetas de peça: o formato do papel e o que aparece em cada etiqueta.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigEtiquetas {
    /// Folha A4 com grade de etiquetas ou rolo (uma etiqueta por página).
    pub formato: FormatoEtiqueta,
    /// Quais informações saem na etiqueta. Ausente no JSON: tudo ligado.
    #[serde(default)]
    pub campos: CamposDaEtiqueta,
    /// Desenha uma moldura fina em cada etiqueta (útil em papel comum, que se corta à mão; em
    /// folha adesiva pré-cortada costuma ficar desligada). Ausente no JSON vale `false`.
    #[serde(default)]
    pub moldura: bool,
    /// Menor largura de módulo (a barra mais fina) do Code 128, em mm. Código que só cabe com
    /// módulo menor não é impresso: a exportação das etiquetas recusa e aponta a peça. O módulo
    /// é sempre um número inteiro de pontos da impressora (`dpi`) e o mínimo é arredondado
    /// **para cima** em pontos: a 203 dpi, 0,33 mm vira 3 pontos = 0,375 mm. O padrão de 0,25 mm
    /// são 2 pontos a 203 dpi (o ajuste usual da térmica, que lê bem). Ausente no JSON vale 0,25.
    #[serde(default = "modulo_minimo_padrao")]
    pub modulo_minimo_mm: f64,
    /// O que o código de barras guarda: um modelo de texto com as variáveis fechadas `{numero}`
    /// (o número da peça) e `{arquivo_dxf}` (nome do DXF que tem o programa da peça, sem a
    /// extensão; com `usinagem.arquivo_por = grupo` é o primeiro número do grupo). Só vale o
    /// conjunto do Code 128 B (ASCII 32 a 126). Ausente no JSON vale `{numero}`.
    #[serde(default = "conteudo_do_codigo_padrao")]
    pub conteudo_do_codigo: String,
    /// Resolução da impressora, em pontos por polegada. O módulo do código de barras é
    /// arredondado para um número inteiro de pontos (barra de 1,5 ponto sai borrada). Ausente
    /// no JSON vale 203 (térmica comum).
    #[serde(default = "dpi_padrao")]
    pub dpi: u32,
    /// Margem entre a borda da etiqueta e o conteúdo, em mm (impressora de escritório não
    /// imprime nos primeiros milímetros da folha). Ausente no JSON vale 3.
    #[serde(default = "margem_interna_padrao")]
    pub margem_interna_mm: f64,
    /// Calibração da impressora: desloca toda a grade, em mm (x para a direita, y para baixo;
    /// pode ser negativo). Ausente no JSON vale 0.
    #[serde(default)]
    pub deslocamento_x_mm: f64,
    #[serde(default)]
    pub deslocamento_y_mm: f64,
    /// Posição (1 = primeira etiqueta da folha, da esquerda para a direita e de cima para
    /// baixo) onde a primeira etiqueta é impressa: para aproveitar uma folha já usada. Só vale
    /// em folha (no rolo é sempre 1). Ausente no JSON vale 1.
    #[serde(default = "primeira_posicao_padrao")]
    pub primeira_posicao: u32,
}

fn modulo_minimo_padrao() -> f64 {
    0.25
}

fn conteudo_do_codigo_padrao() -> String {
    "{numero}".to_owned()
}

fn dpi_padrao() -> u32 {
    203
}

fn margem_interna_padrao() -> f64 {
    3.0
}

fn primeira_posicao_padrao() -> u32 {
    1
}

impl Default for ConfigEtiquetas {
    fn default() -> Self {
        ConfigEtiquetas {
            formato: FormatoEtiqueta::a4_3x8(),
            campos: CamposDaEtiqueta::default(),
            moldura: false,
            modulo_minimo_mm: modulo_minimo_padrao(),
            conteudo_do_codigo: conteudo_do_codigo_padrao(),
            dpi: dpi_padrao(),
            margem_interna_mm: margem_interna_padrao(),
            deslocamento_x_mm: 0.0,
            deslocamento_y_mm: 0.0,
            primeira_posicao: primeira_posicao_padrao(),
        }
    }
}

impl ConfigEtiquetas {
    /// Posições da primeira folha que ficam vazias (`primeira_posicao` - 1; zero no rolo).
    pub fn posicoes_puladas(&self) -> usize {
        match self.formato {
            FormatoEtiqueta::A4 { .. } => self.primeira_posicao.saturating_sub(1) as usize,
            FormatoEtiqueta::Rolo { .. } => 0,
        }
    }

    /// Páginas para `etiquetas` etiquetas, contando as posições puladas (no mínimo 1).
    pub fn paginas_para(&self, etiquetas: usize) -> usize {
        let por_pagina = self.formato.por_pagina().max(1);
        (etiquetas + self.posicoes_puladas())
            .div_ceil(por_pagina)
            .max(1)
    }
}

/// Formato do papel das etiquetas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatoEtiqueta {
    /// Folha A4 (210 x 297 mm) com `colunas` x `linhas` etiquetas. O tamanho de cada etiqueta
    /// é o que sobra depois das margens e dos espaçamentos, dividido igualmente.
    A4 {
        linhas: u32,
        colunas: u32,
        /// Margem esquerda e direita da folha.
        margem_horizontal: Medida,
        /// Margem de cima e de baixo da folha.
        margem_vertical: Medida,
        /// Espaço entre colunas.
        espacamento_horizontal: Medida,
        /// Espaço entre linhas.
        espacamento_vertical: Medida,
    },
    /// Rolo (térmica ou rolo de adesivo): uma página por etiqueta, do tamanho da etiqueta.
    Rolo { largura: Medida, altura: Medida },
}

/// Largura e altura da folha A4, em milímetros.
pub const A4_LARGURA_MM: f64 = 210.0;
pub const A4_ALTURA_MM: f64 = 297.0;

impl FormatoEtiqueta {
    /// 3 colunas x 8 linhas (70 x 36,9 mm, o tamanho mais comum de folha adesiva), margem de
    /// 0,75 mm em cima e embaixo e nada nos lados.
    pub fn a4_3x8() -> Self {
        FormatoEtiqueta::A4 {
            linhas: 8,
            colunas: 3,
            margem_horizontal: Medida::ZERO,
            margem_vertical: Medida::de_um(750),
            espacamento_horizontal: Medida::ZERO,
            espacamento_vertical: Medida::ZERO,
        }
    }

    /// Tamanho de cada etiqueta, em milímetros (largura, altura). Para `A4` com valores
    /// absurdos (zero linhas ou colunas) devolve zero: [`Perfil::validar`] recusa antes.
    pub fn tamanho_da_etiqueta_mm(&self) -> (f64, f64) {
        match *self {
            FormatoEtiqueta::A4 {
                linhas,
                colunas,
                margem_horizontal,
                margem_vertical,
                espacamento_horizontal,
                espacamento_vertical,
            } => {
                if linhas == 0 || colunas == 0 {
                    return (0.0, 0.0);
                }
                let l = (A4_LARGURA_MM
                    - 2.0 * margem_horizontal.mm()
                    - f64::from(colunas - 1) * espacamento_horizontal.mm())
                    / f64::from(colunas);
                let a = (A4_ALTURA_MM
                    - 2.0 * margem_vertical.mm()
                    - f64::from(linhas - 1) * espacamento_vertical.mm())
                    / f64::from(linhas);
                (l, a)
            }
            FormatoEtiqueta::Rolo { largura, altura } => (largura.mm(), altura.mm()),
        }
    }

    /// Etiquetas por página (1 no rolo).
    pub fn por_pagina(&self) -> usize {
        match *self {
            FormatoEtiqueta::A4 {
                linhas, colunas, ..
            } => (linhas as usize).saturating_mul(colunas as usize),
            FormatoEtiqueta::Rolo { .. } => 1,
        }
    }
}

/// Quais informações saem na etiqueta. O número da peça, o nome e as medidas de corte saem
/// sempre. Ausente no JSON vale `true` em todos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CamposDaEtiqueta {
    #[serde(default = "verdadeiro")]
    pub obra: bool,
    #[serde(default = "verdadeiro")]
    pub ambiente_e_movel: bool,
    #[serde(default = "verdadeiro")]
    pub medidas_finais: bool,
    #[serde(default = "verdadeiro")]
    pub material: bool,
    /// Croqui da peça com as bordas de fita e o veio.
    #[serde(default = "verdadeiro")]
    pub croqui: bool,
    /// Furos no croqui (só saem se a furação da exportação está liberada).
    #[serde(default = "verdadeiro")]
    pub furos: bool,
    #[serde(default = "verdadeiro")]
    pub codigo_de_barras: bool,
}

impl Default for CamposDaEtiqueta {
    fn default() -> Self {
        CamposDaEtiqueta {
            obra: true,
            ambiente_e_movel: true,
            medidas_finais: true,
            material: true,
            croqui: true,
            furos: true,
            codigo_de_barras: true,
        }
    }
}

/// Quantos arquivos de DXF a exportação grava.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArquivoPor {
    /// Padrão: um arquivo para cada número de peça (`A-01-04.dxf` e `A-01-05.dxf`, mesmo
    /// iguais), para quem bipa o código de barras da etiqueta achar o programa.
    #[default]
    Peca,
    /// Um arquivo por grupo de peças iguais da lista (`lista.agrupar_iguais`), com o número da
    /// primeira; o resumo diz a quais outras peças ele vale.
    Grupo,
}

fn virar_em_torno_da_largura() -> LadoDaPeca {
    LadoDaPeca::Largura
}

/// Momento em que a máquina usina a peça, em relação à colagem da fita de borda.
///
/// A profundidade de uma usinagem de borda é medida a partir da **face acabada** (com a
/// fita). Antes da fita a peça é menor pela fita descontada, então a posição vai para
/// coordenadas de corte e a profundidade desconta a fita daquela borda (o furo termina no
/// mesmo ponto da peça pronta). Depois da fita vale tudo como no projeto: medida final,
/// coordenadas finais e profundidade do projeto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MomentoDaUsinagem {
    /// Padrão: nesting e CNC de painel usinam a peça recém-cortada, sem fita.
    #[default]
    AntesDaFita,
    /// Seccionadora, coladeira e só então a furadeira: a peça já vem com fita.
    DepoisDaFita,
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

impl OrigemPeca {
    /// `true` se a origem inverte a figura no DXF (determinante negativo). Com o X ao longo do
    /// comprimento, espelham os cantos de um lado só (`direito` ou `superior`, não os dois); o
    /// canto oposto na diagonal só gira 180 graus e não espelha. Com o X ao longo da largura (a
    /// troca de eixos já é um giro de 90 graus com espelho), espelham os outros dois: o inferior
    /// esquerdo e o superior direito.
    pub fn espelha_a_figura(&self) -> bool {
        let direito = matches!(self.canto, Canto::InferiorDireito | Canto::SuperiorDireito);
        let superior = matches!(self.canto, Canto::SuperiorEsquerdo | Canto::SuperiorDireito);
        let troca = self.eixo_x == LadoDaPeca::Largura;
        (u8::from(direito) + u8::from(superior) + u8::from(troca)) % 2 == 1
    }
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
    /// Furo escareado (de face ou de borda): o DXF não tem como marcar o escareado de outro
    /// jeito, então ele vai numa camada própria. Perfil gravado antes deste campo existir usa
    /// o modelo de fábrica.
    #[serde(default = "camada_furo_escareado_de_fabrica")]
    pub furo_escareado: String,
    pub furo_borda: String,
    pub rasgo: String,
    pub rebaixo: String,
    pub recorte: String,
    pub contorno: String,
}

fn camada_furo_escareado_de_fabrica() -> String {
    "ESCAREADO_D{diametro}_P{profundidade}".to_owned()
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

/// Texto de uma linha só, sem controle, com até `limite` caracteres (o `resumo.txt` tem uma linha por item).
fn so_uma_linha_ate(texto: &str, limite: usize) -> bool {
    !texto.chars().any(char::is_control) && texto.chars().count() <= limite
}

/// `AAAA-MM-DD`: formato, mês de 1 a 12 e dia de 1 a 31. O calendário não é conferido (31 de fevereiro passa).
fn e_data_aaaa_mm_dd(texto: &str) -> bool {
    let b = texto.as_bytes();
    if b.len() != 10 {
        return false;
    }
    let digitos = [0, 1, 2, 3, 5, 6, 8, 9]
        .iter()
        .all(|&i| b[i].is_ascii_digit());
    if !digitos || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let mes: u32 = texto[5..7].parse().unwrap_or(0);
    let dia: u32 = texto[8..10].parse().unwrap_or(0);
    (1..=12).contains(&mes) && (1..=31).contains(&dia)
}

impl Perfil {
    /// Liga o que a CNC precisa: arranjo livre com a fresa do cadastro, usinagem antes da fita na face
    /// principal, rasgo com fresa e a saída de G-code. O resto do perfil fica como está, inclusive a
    /// folga do arranjo e as outras faces usinadas.
    pub(crate) fn ajustar_para_cnc(&mut self) {
        self.identificacao.tipo = TipoPerfil::Maquina;
        self.identificacao.saidas.gcode = true;
        self.plano.nesting = Some(ConfigNesting {
            // Sem diâmetro fixo: vale a fresa de contorno do cadastro, mesmo depois de trocá-la.
            diametro_da_fresa: None,
            folga: self.plano.nesting.map_or(Medida::ZERO, |n| n.folga),
        });
        self.usinagem.momento = MomentoDaUsinagem::AntesDaFita;
        self.usinagem.rasgo = FerramentaRasgo::Fresa;
        if !self.usinagem.faces_usinadas.contains(&Face::Principal) {
            self.usinagem.faces_usinadas.insert(0, Face::Principal);
        }
    }

    /// Diâmetro da fresa que contorna as peças no arranjo livre: o do plano, senão a fresa de
    /// contorno do cadastro `maquina`. `None` sem arranjo livre ou sem diâmetro para ele.
    pub fn fresa_do_nesting(&self) -> Option<Medida> {
        let nesting = self.plano.nesting?;
        nesting.diametro_da_fresa.or_else(|| {
            self.maquina
                .as_ref()
                .and_then(|m| m.fresa_de_contorno())
                .map(|f| f.diametro)
        })
    }

    /// Confere o perfil inteiro. Lista vazia = perfil bom para salvar.
    pub fn validar(&self) -> Vec<ErroPerfil> {
        let mut erros = Vec::new();
        if self.versao_formato == 0 || self.versao_formato > VERSAO_FORMATO_PERFIL {
            erros.push(erro(
                "versao_formato",
                format!(
                    "versão {} não é uma que este programa entende (de 1 a {})",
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
        self.validar_etiquetas(&mut erros);
        self.validar_plano(&mut erros);
        self.validar_teste(&mut erros);
        if let Some(maquina) = &self.maquina {
            crate::maquina::validar(maquina, &mut erros);
        }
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
        // Peça agrupada sem a coluna de quantidade perderia as repetidas em silêncio.
        if l.junta_sem_quantidade(self.identificacao.saidas.lista) {
            erros.push(erro(
                "lista.agrupar_iguais",
                "a lista junta peças iguais numa linha, mas não tem a coluna de quantidade: as peças repetidas se perderiam. Inclua a coluna Quantidade ou desligue o agrupamento",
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
            let campo_do_texto = format!("lista.colunas[{i}].texto");
            match (c.campo, c.texto.as_deref()) {
                (CampoColuna::TextoFixo, None) => erros.push(erro(
                    &campo_do_texto,
                    "a coluna de texto fixo precisa de um texto",
                )),
                (CampoColuna::TextoFixo, Some(t)) if t.trim().is_empty() => {
                    erros.push(erro(&campo_do_texto, "o texto fixo está vazio"));
                }
                (CampoColuna::TextoFixo, Some(t)) if t.contains(['\n', '\r']) => {
                    erros.push(erro(&campo_do_texto, "texto com quebra de linha"));
                }
                (campo_da_coluna, Some(_)) if campo_da_coluna != CampoColuna::TextoFixo => {
                    erros.push(erro(
                        &campo_do_texto,
                        "só a coluna de texto fixo usa o texto",
                    ));
                }
                _ => {}
            }
        }
        if fita_por_codigo_sem_sistema(
            self.identificacao.saidas.lista,
            l,
            self.identificacao.sistema_codigo_externo.as_deref(),
        ) {
            erros.push(erro(
                "identificacao.sistema_codigo_externo",
                "a lista escreve a fita por código, mas o perfil não diz de qual sistema: escolha o sistema ou escreva a fita pelo nome",
            ));
        }
        if l.fita_como == FitaComo::Simbolo && l.textos.simbolo_fita.trim().is_empty() {
            erros.push(erro(
                "lista.textos.simbolo_fita",
                "a fita é escrita como símbolo, mas o símbolo está vazio",
            ));
        }
        let t = &l.textos;
        for (campo, texto) in [
            ("veio_comprimento", &t.veio_comprimento),
            ("veio_largura", &t.veio_largura),
            ("veio_indiferente", &t.veio_indiferente),
            ("tipo_chapa", &t.tipo_chapa),
            ("tipo_fita", &t.tipo_fita),
            ("tipo_outro", &t.tipo_outro),
            ("tipo_ferragem", &t.tipo_ferragem),
            ("simbolo_fita", &t.simbolo_fita),
            ("chapa_com_veio", &t.chapa_com_veio),
            ("chapa_sem_veio", &t.chapa_sem_veio),
            ("pode_girar", &t.pode_girar),
            ("nao_pode_girar", &t.nao_pode_girar),
        ] {
            if texto.contains(['\n', '\r']) {
                erros.push(erro(
                    &format!("lista.textos.{campo}"),
                    "texto com quebra de linha",
                ));
            }
        }
        // Sim e não iguais: a coluna não diz nada, e a peça pode sair com o veio atravessado. Um
        // vazio e um preenchido são diferentes (há importador que usa vazio como "não").
        let tem = |campo: CampoColuna| l.colunas.iter().any(|c| c.campo == campo);
        if tem(CampoColuna::PodeGirar) && t.pode_girar.trim() == t.nao_pode_girar.trim() {
            erros.push(erro(
                "lista.textos.nao_pode_girar",
                "a coluna PodeGirar escreve o mesmo texto para sim e para não: a lista não diz se a peça pode girar",
            ));
        }
        if tem(CampoColuna::ChapaTemVeio) && t.chapa_com_veio.trim() == t.chapa_sem_veio.trim() {
            erros.push(erro(
                "lista.textos.chapa_sem_veio",
                "a coluna ChapaTemVeio escreve o mesmo texto para chapa com e sem veio: a lista não diz se a chapa tem veio",
            ));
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
            ("furo_escareado", &u.camadas.furo_escareado),
            ("furo_borda", &u.camadas.furo_borda),
            ("rasgo", &u.camadas.rasgo),
            ("rebaixo", &u.camadas.rebaixo),
            ("recorte", &u.camadas.recorte),
            ("contorno", &u.camadas.contorno),
        ] {
            let caminho = format!("usinagem.camadas.{campo}");
            match validar_modelo_de_camada(modelo, u.versao_dxf) {
                Err(mensagem) => erros.push(erro(&caminho, mensagem)),
                Ok(()) => {
                    // Só variável que a operação sabe preencher (senão sairia texto vazio).
                    let aceitas = variaveis_da_camada(campo);
                    for v in variaveis_do_modelo(modelo).unwrap_or_default() {
                        if !aceitas.contains(&v.as_str()) {
                            erros.push(erro(
                                &caminho,
                                format!(
                                    "a variável {{{v}}} não existe nessa operação (valem: {})",
                                    aceitas.join(", ")
                                ),
                            ));
                        }
                    }
                }
            }
        }
        // O escritor só grava R12: a trava vale para o DXF por peça e para o DXF por chapa.
        if u.versao_dxf == VersaoDxf::R2000
            && (self.identificacao.saidas.dxf || self.identificacao.saidas.chapas)
        {
            erros.push(erro(
                "usinagem.versao_dxf",
                "R2000 ainda não suportado: use R12 (o escritor de DXF só grava R12)",
            ));
        }
        if u.brocas.iter().any(|b| *b <= Medida::ZERO) {
            erros.push(erro(
                "usinagem.brocas",
                "diâmetro de broca precisa ser maior que zero",
            ));
        }
        if let Some(r) = u.alivio_de_canto
            && r <= Medida::ZERO
        {
            erros.push(erro(
                "usinagem.alivio_de_canto",
                "raio da fresa precisa ser maior que zero (ou vazio, sem alívio de canto)",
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

    /// A marca de teste e o que conferir no destino (formato 3). O texto vai para o `resumo.txt`, que
    /// tem uma linha por item: por isso nada de quebra de linha nem de controle.
    fn validar_teste(&self, erros: &mut Vec<ErroPerfil>) {
        if self.conferir_no_destino.len() > 20 {
            erros.push(erro(
                "conferir_no_destino",
                "use no máximo 20 pontos para conferir",
            ));
        }
        for (i, ponto) in self.conferir_no_destino.iter().enumerate() {
            let campo = format!("conferir_no_destino[{i}]");
            if ponto.trim().is_empty() {
                erros.push(erro(&campo, "ponto vazio"));
            } else if !so_uma_linha_ate(ponto, 300) {
                erros.push(erro(&campo, "use até 300 caracteres, numa linha só"));
            }
        }
        if let Some(situacao) = &self.situacao_do_teste {
            if situacao.quem.trim().is_empty() {
                erros.push(erro("situacao_do_teste.quem", "diga quem testou"));
            } else if !so_uma_linha_ate(&situacao.quem, 80) {
                erros.push(erro(
                    "situacao_do_teste.quem",
                    "use até 80 caracteres, numa linha só",
                ));
            }
            if situacao.texto.trim().is_empty() {
                erros.push(erro("situacao_do_teste.texto", "diga o que foi testado"));
            } else if !so_uma_linha_ate(&situacao.texto, 300) {
                erros.push(erro(
                    "situacao_do_teste.texto",
                    "use até 300 caracteres, numa linha só",
                ));
            }
            if !e_data_aaaa_mm_dd(&situacao.data) {
                erros.push(erro(
                    "situacao_do_teste.data",
                    "use a data no formato AAAA-MM-DD",
                ));
            }
        }
    }

    fn validar_plano(&self, erros: &mut Vec<ErroPerfil>) {
        let serra = self.plano.espessura_serra;
        if serra.e_negativa() || serra.mm() > SERRA_MAXIMA_MM {
            erros.push(erro(
                "plano.espessura_serra",
                format!("use de 0 a {SERRA_MAXIMA_MM} mm (a espessura do corte da serra)"),
            ));
        }
        if let Some(nesting) = self.plano.nesting {
            self.validar_nesting(nesting, erros);
        }
        if self.identificacao.saidas.chapas {
            if self.usinagem.rasgo == FerramentaRasgo::Serra {
                erros.push(erro(
                    "usinagem.rasgo",
                    "o disco da serra é redondo: para chegar ao fundo na ponta do rasgo ele passa dela, e na chapa arranjada marcaria a peça vizinha. Use fresa no rasgo ou desligue o DXF por chapa",
                ));
            }
            if self.plano.nesting.is_none() {
                erros.push(erro(
                    "identificacao.saidas.chapas",
                    "o DXF por chapa precisa do arranjo livre: ligue `plano.nesting` (sem ele não há chapa arranjada)",
                ));
            }
            if !self.usinagem.faces_usinadas.contains(&Face::Principal) {
                erros.push(erro(
                    "usinagem.faces_usinadas",
                    "o DXF por chapa leva a face principal das peças para cima: a face principal precisa estar entre as faces que a máquina usina",
                ));
            }
        }
        if self.identificacao.saidas.gcode {
            self.validar_gcode(erros);
        }
    }

    /// O que a saída de G-code pede. A serra no rasgo e a face principal, com o DXF por chapa também
    /// ligado, já foram apontadas por ele: não repete.
    fn validar_gcode(&self, erros: &mut Vec<ErroPerfil>) {
        const CAMPO: &str = "identificacao.saidas.gcode";
        let falta = match &self.maquina {
            None => Some(
                "o G-code precisa do cadastro da máquina: importe o arquivo da máquina ou desligue o G-code",
            ),
            Some(m) if m.corte.is_none() => Some(
                "o G-code precisa de `maquina.corte` (como a fresa corta a chapa), que falta no cadastro",
            ),
            Some(m) if m.gcode.is_none() => Some(
                "o G-code precisa de `maquina.gcode` (como a máquina lê o programa), que falta no cadastro",
            ),
            Some(_) => None,
        };
        if let Some(mensagem) = falta {
            erros.push(erro(CAMPO, mensagem));
        }
        if self.plano.nesting.is_none() {
            erros.push(erro(
                CAMPO,
                "o G-code precisa do arranjo livre: ligue `plano.nesting` (o plano de serra não deixa espaço para a fresa)",
            ));
        }
        if self.identificacao.saidas.chapas {
            return;
        }
        if self.usinagem.rasgo == FerramentaRasgo::Serra {
            erros.push(erro(
                "usinagem.rasgo",
                "o G-code faz o rasgo com fresa: a serra passaria da ponta e marcaria a peça vizinha. Use fresa no rasgo ou desligue o G-code",
            ));
        }
        if !self.usinagem.faces_usinadas.contains(&Face::Principal) {
            erros.push(erro(
                "usinagem.faces_usinadas",
                "o G-code usina a face principal das peças: ela precisa estar entre as faces que a máquina usina",
            ));
        }
    }

    fn validar_nesting(&self, nesting: ConfigNesting, erros: &mut Vec<ErroPerfil>) {
        match nesting.diametro_da_fresa {
            Some(d) => {
                if d.um() <= 0 || d.um() > 50_000 {
                    erros.push(erro(
                        "plano.nesting.diametro_da_fresa",
                        format!(
                            "use mais de 0 e até {DIAMETRO_MAXIMO_DA_FRESA_MM} mm (o diâmetro da fresa que contorna as peças)"
                        ),
                    ));
                } else if let Some(contorno) = self.maquina.as_ref().and_then(|m| m.fresa_de_contorno())
                    && d < contorno.diametro
                {
                    erros.push(erro(
                        "plano.nesting.diametro_da_fresa",
                        format!(
                            "a fresa de {} mm é menor que a fresa de contorno do cadastro ({} mm): as peças seriam comidas",
                            d.mm(),
                            contorno.diametro.mm()
                        ),
                    ));
                }
            }
            None if self.fresa_do_nesting().is_none() => erros.push(erro(
                "plano.nesting.diametro_da_fresa",
                "o arranjo livre precisa de um diâmetro de fresa: informe `diametro_da_fresa` ou cadastre a fresa de contorno em `maquina`",
            )),
            None => {}
        }
        if nesting.folga.um() < 0 || nesting.folga.um() > 50_000 {
            erros.push(erro(
                "plano.nesting.folga",
                format!("use de 0 a {FOLGA_MAXIMA_MM} mm (sobra entre duas peças, além do diâmetro da fresa)"),
            ));
        }
        if self.usinagem.momento == MomentoDaUsinagem::DepoisDaFita {
            erros.push(erro(
                "usinagem.momento",
                "o arranjo livre põe as peças na chapa crua, então a usinagem é antes da fita: use `antes_da_fita` com `plano.nesting`",
            ));
        }
    }

    fn validar_etiquetas(&self, erros: &mut Vec<ErroPerfil>) {
        let formato = &self.etiquetas.formato;
        match *formato {
            FormatoEtiqueta::A4 {
                linhas,
                colunas,
                margem_horizontal,
                margem_vertical,
                espacamento_horizontal,
                espacamento_vertical,
            } => {
                if !(1..=30).contains(&linhas) {
                    erros.push(erro("etiquetas.formato.linhas", "use de 1 a 30 linhas"));
                }
                if !(1..=10).contains(&colunas) {
                    erros.push(erro("etiquetas.formato.colunas", "use de 1 a 10 colunas"));
                }
                for (campo, valor) in [
                    ("margem_horizontal", margem_horizontal),
                    ("margem_vertical", margem_vertical),
                    ("espacamento_horizontal", espacamento_horizontal),
                    ("espacamento_vertical", espacamento_vertical),
                ] {
                    if valor.e_negativa() || valor.mm() > 100.0 {
                        erros.push(erro(
                            &format!("etiquetas.formato.{campo}"),
                            "use de 0 a 100 mm",
                        ));
                    }
                }
            }
            FormatoEtiqueta::Rolo { largura, altura } => {
                for (campo, valor) in [("largura", largura), ("altura", altura)] {
                    if valor.mm() > 500.0 {
                        erros.push(erro(
                            &format!("etiquetas.formato.{campo}"),
                            "no máximo 500 mm",
                        ));
                    }
                }
            }
        }
        if erros
            .iter()
            .any(|e| e.campo.starts_with("etiquetas.formato."))
        {
            return;
        }
        let (largura, altura) = formato.tamanho_da_etiqueta_mm();
        let cfg = &self.etiquetas;
        if !(0.1..=2.0).contains(&cfg.modulo_minimo_mm) {
            erros.push(erro("etiquetas.modulo_minimo_mm", "use de 0,1 a 2 mm"));
        }
        if let Err(motivo) = crate::etiquetas::validar_conteudo_do_codigo(&cfg.conteudo_do_codigo) {
            erros.push(erro("etiquetas.conteudo_do_codigo", &motivo));
        }
        if !(50..=2400).contains(&cfg.dpi) {
            erros.push(erro(
                "etiquetas.dpi",
                "use de 50 a 2400 pontos por polegada",
            ));
        }
        if !(0.0..=largura.min(altura) / 4.0).contains(&cfg.margem_interna_mm) {
            erros.push(erro(
                "etiquetas.margem_interna_mm",
                "use de 0 até um quarto do menor lado da etiqueta",
            ));
        }
        for (campo, v) in [
            ("deslocamento_x_mm", cfg.deslocamento_x_mm),
            ("deslocamento_y_mm", cfg.deslocamento_y_mm),
        ] {
            if !(-20.0..=20.0).contains(&v) {
                erros.push(erro(&format!("etiquetas.{campo}"), "use de -20 a 20 mm"));
            }
        }
        let por_pagina = u32::try_from(formato.por_pagina()).unwrap_or(u32::MAX);
        if cfg.primeira_posicao < 1 || cfg.primeira_posicao > por_pagina {
            erros.push(erro(
                "etiquetas.primeira_posicao",
                format!("use de 1 a {por_pagina} (etiquetas por folha)"),
            ));
        }
        if largura < MENOR_ETIQUETA_LARGURA_MM || altura < MENOR_ETIQUETA_ALTURA_MM {
            erros.push(erro(
                "etiquetas.formato",
                format!(
                    "etiqueta de {largura:.1} x {altura:.1} mm é pequena demais (mínimo \
                     {MENOR_ETIQUETA_LARGURA_MM} x {MENOR_ETIQUETA_ALTURA_MM} mm)"
                ),
            ));
        }
    }

    /// A versão do formato que o conteúdo pede: 3 se o perfil traz a marca de teste ou o que conferir
    /// no destino (os perfis de Cortecloud e Cut Pro, de fábrica, caem aqui); 2 se usa algum campo ou
    /// valor do formato 2; senão 1 (ver [`VERSAO_FORMATO_PERFIL`]). O perfil que não usa nada novo segue
    /// abrindo no programa antigo e mantém o SHA-256 de antes.
    pub fn versao_necessaria(&self) -> u32 {
        if !self.conferir_no_destino.is_empty() || self.situacao_do_teste.is_some() {
            return 3;
        }
        let lista = &self.lista;
        let usa_formato_2 = !lista.cabecalho
            || !lista.primeiro_lado.e_padrao()
            || lista.textos.usa_textos_do_formato_2()
            || lista
                .colunas
                .iter()
                .any(|c| c.texto.is_some() || c.campo.e_do_formato_2());
        if usa_formato_2 { 2 } else { 1 }
    }

    /// Se os dois perfis escrevem a mesma lista: as colunas, as medidas e o sistema dos códigos. Só o que
    /// muda isso tira a marca de teste ([`Perfil::situacao_do_teste`]); o nome, a máquina e as saídas não.
    pub fn escreve_a_mesma_lista(&self, outro: &Perfil) -> bool {
        self.lista == outro.lista
            && self.medidas == outro.medidas
            && self.identificacao.sistema_codigo_externo
                == outro.identificacao.sistema_codigo_externo
    }

    /// O perfil em JSON, na forma que o `resumo.txt` usa para o SHA-256 do perfil: JSON
    /// indentado de `serde_json::to_string_pretty`, campos na ordem da estrutura. Gravar o
    /// perfil com essa função e tirar o SHA-256 do arquivo reproduz o hash do resumo. A versão
    /// gravada é a que o conteúdo pede ([`Perfil::versao_necessaria`]), não a da memória.
    pub fn para_json(&self) -> String {
        let mut gravado = self.clone();
        gravado.versao_formato = self.versao_necessaria();
        // Só texto, números e enumerações: a serialização não falha.
        serde_json::to_string_pretty(&gravado).unwrap_or_default()
    }

    /// Lê o perfil do JSON (a porta de leitura do catálogo). A versão vem antes do resto: uma mais
    /// nova que a deste programa é recusada com a mensagem de atualizar. Perfil de formato 1 que
    /// junta peças iguais sem coluna de quantidade sai com o agrupamento desligado: o programa
    /// antigo não conferia isso, e uma linha por peça é a saída que não perde peça (a tela não
    /// esconderia o perfil que o cliente já usa). Com `arquivo_por = grupo`, o DXF e as etiquetas
    /// também passam a sair por peça, porque seguem o agrupamento da lista. Quem chama confere o
    /// resto com `validar`.
    pub fn de_json(texto: &str) -> Result<Perfil, String> {
        #[derive(Deserialize)]
        struct SoVersao {
            versao_formato: u32,
        }
        let versao = serde_json::from_str::<SoVersao>(texto)
            .map_err(|e| format!("JSON inválido: {e}"))?
            .versao_formato;
        if versao > VERSAO_FORMATO_PERFIL {
            return Err(format!(
                "perfil feito por uma versão mais nova do programa (formato {versao}; este programa entende até o {VERSAO_FORMATO_PERFIL}): atualize o programa"
            ));
        }
        let mut perfil: Perfil =
            serde_json::from_str(texto).map_err(|e| format!("JSON inválido: {e}"))?;
        if versao == 1
            && perfil
                .lista
                .junta_sem_quantidade(perfil.identificacao.saidas.lista)
        {
            perfil.lista.agrupar_iguais = false;
        }
        // Fita por código sem sistema: a lista já escrevia o nome (sem sistema não há código), então
        // o perfil passa a dizer isso. A mesma regra que `validar` recusa em perfil montado na tela.
        if fita_por_codigo_sem_sistema(
            perfil.identificacao.saidas.lista,
            &perfil.lista,
            perfil.identificacao.sistema_codigo_externo.as_deref(),
        ) {
            perfil.lista.fita_como = FitaComo::Nome;
        }
        Ok(perfil)
    }

    /// Arredonda uma medida às casas decimais do perfil (ver [`arredondar_para_casas`]).
    pub fn arredondar(&self, medida: Medida) -> Medida {
        arredondar_para_casas(medida, self.medidas.casas_decimais)
    }
}

/// Arredonda uma medida a `casas` casas decimais de milímetro (meio para longe do zero).
/// Com 3 casas ou mais a medida não muda (a precisão é 1 µm). A conta é feita em 64 bits;
/// se o resultado não couber na medida (perto de ±2147 m), satura no limite em vez de estourar.
pub fn arredondar_para_casas(medida: Medida, casas: u8) -> Medida {
    if casas >= 3 {
        return medida;
    }
    let passo = 10_i64.pow(u32::from(3 - casas));
    let um = i64::from(medida.um());
    let resto = um % passo;
    let base = um - resto;
    let arredondado = if resto.abs() * 2 >= passo {
        base + passo * um.signum()
    } else {
        base
    };
    let limitado = arredondado.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    // `limitado` está dentro do intervalo de i32.
    Medida::de_um(i32::try_from(limitado).unwrap_or(0))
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

/// Caractere aceito em nome de camada DXF R12: `A-Z 0-9 _ - $`, só maiúsculas, sem espaço
/// nem acento.
fn caractere_de_camada_r12(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '$')
}

fn erro_de_caractere_r12(c: char) -> String {
    let dica = if c.is_lowercase() {
        " (o R12 só aceita maiúsculas, e o programa não converte)"
    } else {
        ""
    };
    format!("caractere '{c}' não vale em camada do DXF R12, que só aceita A-Z 0-9 _ - ${dica}")
}

/// A lista escreve a fita **por código** (`fita_como = Codigo`) numa coluna de borda, com a lista ligada,
/// mas o perfil não diz de qual sistema: sem sistema, a fita sai pelo nome do catálogo. É o caso que
/// `validar` recusa e que a leitura de `de_json` converte para `Nome` (validação e conversão usam esta
/// função, como `junta_sem_quantidade`).
pub fn fita_por_codigo_sem_sistema(
    lista_ligada: bool,
    lista: &ConfigLista,
    sistema: Option<&str>,
) -> bool {
    const COLUNAS_DE_FITA: [CampoColuna; 6] = [
        CampoColuna::BordaYmin,
        CampoColuna::BordaYmax,
        CampoColuna::BordaXmin,
        CampoColuna::BordaXmax,
        CampoColuna::BordaInclinada,
        CampoColuna::FitaDaBordaInclinada,
    ];
    lista_ligada
        && sistema.is_none()
        && lista.fita_como == FitaComo::Codigo
        && lista
            .colunas
            .iter()
            .any(|c| COLUNAS_DE_FITA.contains(&c.campo))
}

/// Confere o nome de camada **já escrito** (variáveis trocadas) conforme a versão do DXF.
///
/// - **R2000**: não vazio, sem os caracteres proibidos pelo DXF (`< > / \ " : ; ? * | = ` '`)
///   nem controle.
/// - **R12**: o dos R2000 mais só `A-Z 0-9 _ - $` (maiúsculas), sem espaço nem acento, de 1 a
///   [`TAMANHO_MAXIMO_CAMADA_R12`] (31) caracteres. **Não há conversão para maiúsculas**: nem a
///   validação nem [`renderizar_camada_para`] trocam `a` por `A`; nome com minúscula é recusado
///   e o perfil precisa escrever o modelo em maiúsculas.
pub fn validar_nome_de_camada(nome: &str, versao: VersaoDxf) -> Result<(), String> {
    if nome.is_empty() {
        return Err("nome de camada vazio".to_owned());
    }
    if let Some(c) = nome
        .chars()
        .find(|c| PROIBIDOS_EM_CAMADA.contains(c) || c.is_control())
    {
        return Err(format!("caractere '{c}' não pode estar no nome de camada"));
    }
    if versao == VersaoDxf::R12 {
        if let Some(c) = nome.chars().find(|c| !caractere_de_camada_r12(*c)) {
            return Err(erro_de_caractere_r12(c));
        }
        let n = nome.chars().count();
        if n > TAMANHO_MAXIMO_CAMADA_R12 {
            return Err(format!(
                "nome de camada com {n} caracteres: o DXF R12 aceita no máximo {TAMANHO_MAXIMO_CAMADA_R12}"
            ));
        }
    }
    Ok(())
}

/// Confere um modelo de camada conforme a versão do DXF: não vazio, chaves bem fechadas, só
/// variáveis conhecidas e, nas partes fixas, só caracteres que a versão aceita (ver
/// [`validar_nome_de_camada`]). Em R12 confere também o comprimento no pior caso: partes
/// fixas mais o tamanho máximo de cada variável (ver [`VARIAVEIS_DE_CAMADA`]; `8` vira `8`,
/// `8,5` vira `8_5`: o ponto decimal é escrito `_`, e o sinal `-` é válido em R12).
pub fn validar_modelo_de_camada(modelo: &str, versao: VersaoDxf) -> Result<(), String> {
    if modelo.trim().is_empty() {
        return Err("modelo de camada vazio".to_owned());
    }
    let variaveis = variaveis_do_modelo(modelo)?;
    if versao != VersaoDxf::R12 {
        return Ok(());
    }
    let mut fixos = 0usize;
    let mut dentro = false;
    for c in modelo.chars() {
        match c {
            '{' => dentro = true,
            '}' => dentro = false,
            c if !dentro => {
                if !caractere_de_camada_r12(c) {
                    return Err(erro_de_caractere_r12(c));
                }
                fixos += 1;
            }
            _ => {}
        }
    }
    let pior_caso = fixos
        + variaveis
            .iter()
            .map(|v| tamanho_maximo_da_variavel(v))
            .sum::<usize>();
    if pior_caso > TAMANHO_MAXIMO_CAMADA_R12 {
        return Err(format!(
            "no pior caso o nome tem {pior_caso} caracteres e o DXF R12 aceita no máximo {TAMANHO_MAXIMO_CAMADA_R12}: encurte o modelo"
        ));
    }
    Ok(())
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
    /// Altura do eixo do furo de borda, contada do verso.
    pub altura: Option<Medida>,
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

/// Escreve o nome da camada e confere que a versão do DXF o aceita (ver
/// [`validar_nome_de_camada`]). É o que o escritor de DXF usa: um valor que estraga o nome
/// (ferramenta com minúscula em R12, variável ausente que deixa o nome vazio, nome longo
/// demais) volta como erro em vez de gravar camada inválida. Não converte maiúsculas.
pub fn renderizar_camada_para(
    modelo: &str,
    v: &Variaveis,
    versao: VersaoDxf,
) -> Result<String, String> {
    let nome = renderizar_camada(modelo, v);
    validar_nome_de_camada(&nome, versao)
        .map(|()| nome.clone())
        .map_err(|e| format!("camada \"{nome}\" (modelo \"{modelo}\"): {e}"))
}

fn valor_da_variavel(nome: &str, v: &Variaveis) -> String {
    match nome {
        "diametro" => v.diametro.map(medida_em_camada).unwrap_or_default(),
        "profundidade" => v.profundidade.map(medida_em_camada).unwrap_or_default(),
        "largura" => v.largura.map(medida_em_camada).unwrap_or_default(),
        "altura" => v.altura.map(medida_em_camada).unwrap_or_default(),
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
        texto: None,
    })
    .collect()
}

/// As colunas do orçamento: as do OpenCutList e, no fim, a fita e o comprimento da borda
/// inclinada (contrato com o Marcenaria App, que as lê pelo nome).
pub fn colunas_do_orcamento() -> Vec<Coluna> {
    let mut colunas = colunas_opencutlist();
    for (campo, titulo) in [
        (CampoColuna::FitaDaBordaInclinada, "Fita da borda inclinada"),
        (
            CampoColuna::ComprimentoDaBordaInclinada,
            "Comprimento da borda inclinada",
        ),
    ] {
        colunas.push(Coluna {
            campo,
            titulo: titulo.to_owned(),
            texto: None,
        });
    }
    colunas
}

fn medidas_de_fabrica() -> ConfigMedidas {
    ConfigMedidas {
        medida_enviada: MedidaEnviada::Corte,
        desconto_fita: DescontoFita::UsarPadraoEmpresa,
        sobra_esquadrejar: Medida::ZERO,
        sobra_em: SobraEm::Sempre,
        sobra_sai_em: SobraSaiEm::BordasL2C2,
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
        numero_do_grupo: NumeroDoGrupo::Todos,
        fita_como: FitaComo::Nome,
        incluir_ferragens: true,
        textos: TextosDaLista::default(),
        cabecalho: true,
        primeiro_lado: PrimeiroLado::default(),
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
            furo_escareado: camada_furo_escareado_de_fabrica(),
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
        momento: MomentoDaUsinagem::AntesDaFita,
        virar_em_torno_de: LadoDaPeca::Largura,
        arquivo_por: ArquivoPor::Peca,
        contorno_no_verso: true,
        alivio_de_canto: None,
    }
}

fn saidas(lista: bool, etiquetas: bool, dxf: bool, plano: bool, orcamento: bool) -> SaidasLigadas {
    SaidasLigadas {
        lista,
        etiquetas,
        dxf,
        plano,
        orcamento,
        chapas: false,
        gcode: false,
    }
}

/// Os perfis que vêm prontos: pontos de partida que a empresa duplica e ajusta.
///
/// 1. "Lista OpenCutList": a planilha que o Marcenaria App lê, mais etiquetas.
/// 2. "DXF genérico de furos": uma camada por diâmetro e profundidade, nomes em português.
/// 3. "Fornecedor padrão (OpenCutList + DXF genérico)": 1 e 2 juntos, até a empresa ter o
///    perfil real do fornecedor dela.
/// 4. "CNC de exemplo (só para ver)": o 3 com uma máquina inventada. Mostra como fica, e não grava
///    G-code (`PF005`).
/// 5. "Cortecloud": a lista colada, sem linha de títulos, com a medida final e milímetro inteiro.
/// 6. "Promob Cut Pro com código": a lista do Cut Pro, uma linha por peça, com os códigos
///    do sistema "Promob Cut Pro".
///
/// O 5 e o 6 vêm **depois** do 4: o exemplo de CNC é clone do último da lista naquele ponto
/// (`perfis.last()`), e um perfil novo antes dele faria o exemplo sair como clone da central.
pub fn perfis_de_fabrica() -> Vec<Perfil> {
    // Versão 1: os três primeiros não usam campo do formato 2 (ver `Perfil::versao_necessaria`); o
    // 4 é cópia do terceiro. Os 5 e 6 são formato 3: têm o que conferir no destino.
    let mut perfis = vec![
        Perfil {
            versao_formato: 1,
            identificacao: Identificacao {
                nome: "Lista OpenCutList".to_owned(),
                tipo: TipoPerfil::Fornecedor,
                saidas: saidas(true, true, false, false, true),
                sistema_codigo_externo: None,
            },
            medidas: medidas_de_fabrica(),
            lista: lista_de_fabrica(),
            usinagem: usinagem_de_fabrica(),
            etiquetas: ConfigEtiquetas::default(),
            plano: ConfigPlano::default(),
            maquina: None,
            ficha_da_maquina: None,
            conferir_no_destino: Vec::new(),
            situacao_do_teste: None,
        },
        Perfil {
            versao_formato: 1,
            identificacao: Identificacao {
                nome: "DXF genérico de furos".to_owned(),
                tipo: TipoPerfil::Maquina,
                saidas: saidas(false, false, true, false, false),
                sistema_codigo_externo: None,
            },
            medidas: medidas_de_fabrica(),
            lista: lista_de_fabrica(),
            usinagem: usinagem_de_fabrica(),
            etiquetas: ConfigEtiquetas::default(),
            plano: ConfigPlano::default(),
            maquina: None,
            ficha_da_maquina: None,
            conferir_no_destino: Vec::new(),
            situacao_do_teste: None,
        },
        Perfil {
            versao_formato: 1,
            identificacao: Identificacao {
                nome: NOME_DO_FORNECEDOR_PADRAO.to_owned(),
                tipo: TipoPerfil::Fornecedor,
                saidas: saidas(true, true, true, true, true),
                sistema_codigo_externo: None,
            },
            medidas: medidas_de_fabrica(),
            lista: lista_de_fabrica(),
            usinagem: usinagem_de_fabrica(),
            etiquetas: ConfigEtiquetas::default(),
            plano: ConfigPlano::default(),
            maquina: None,
            ficha_da_maquina: None,
            conferir_no_destino: Vec::new(),
            situacao_do_teste: None,
        },
    ];
    if let Some(mut exemplo) = perfis.last().cloned() {
        exemplo.identificacao.nome = NOME_DO_EXEMPLO_DE_CNC.to_owned();
        exemplo.maquina = Some(crate::maquina::ConfigMaquina::exemplo());
        exemplo.ficha_da_maquina = Some(FichaDaMaquina {
            nome: "Máquina de exemplo".to_owned(),
            fabricante: None,
            modelo: None,
            comando: None,
            observacoes: Some("As velocidades, rotações, medidas e alturas são inventadas: não use numa máquina.\nServe de modelo: preencha com os dados da sua máquina e só então tire o \"de_exemplo\".".to_owned()),
            exemplo_de_saida: None,
        });
        exemplo.ajustar_para_cnc();
        perfis.push(exemplo);
    }
    // Depois do exemplo de CNC, de propósito (ver o comentário da função).
    // Fontes: só o endereço da ajuda; nada foi copiado delas. Cortecloud: colar sem cabeçalho; "S" ou
    // "1" em "Girar" libera o giro; o modelo de planilha que a página oferece.
    // https://ajuda.cortecloud.com.br/help/como-importar-lista-de-pecas-do-excel-para-o-cortecloud
    perfis.push(perfil_de_central(
        NOME_DA_CORTECLOUD,
        None,
        medidas_da_central(0, SeparadorDecimal::Virgula),
        lista_da_cortecloud(),
        &[
            "A medida da peça é a final, com a fita? O perfil de fábrica manda a final. Se a central espera a de corte, a peça sai do tamanho errado.",
            "As fitas C1 e C2 correm no comprimento, e L1 e L2 na largura? Confira com uma peça de fita em uma borda só de cada tipo.",
            "O comprimento segue o sentido do veio da chapa?",
            "A peça com \"Girar\" vazio fica mesmo sem girar na chapa com veio? S libera o giro.",
            "Cada nome de chapa e de fita foi ligado ao cadastro certo de lá? A lista não leva a espessura: o nome da chapa precisa dizê-la.",
            "O Complemento chegou inteiro? Ele leva o número de cada peça, o mesmo da etiqueta.",
            "O perfil de fábrica escreve milímetro inteiro, sem casa decimal, e não leva furação nem ferragens: combine à parte o que a lista não levar.",
        ],
    ));
    // Cut Pro: ";" de separador, decimal com ponto, layout "simplificado com código de material" (da
    // configuração Completa). Sem a coluna `AlinhamentoVeioItem`, o veio segue a `LarguraItem`, que é o
    // nosso comprimento: por isso `SentidoDoVeio`. Títulos só no arquivo de exemplo.
    // https://suporte.promob.com/hc/pt-br/articles/31121864703761-Cut-Pro-Importar-arquivos
    perfis.push(perfil_de_central(
        NOME_DO_CUT_PRO,
        Some("Promob Cut Pro"),
        medidas_da_central(1, SeparadorDecimal::Ponto),
        lista_do_cut_pro(),
        &[
            "A medida da peça é a final, com a fita? O perfil de fábrica manda a final. Se o Cut Pro espera a de corte, a peça sai do tamanho errado.",
            "Ao importar, escolha o layout simplificado com código de material e milímetro como unidade. Veja se a linha de títulos não virou um item.",
            "As fitas esquerda, superior, direita e inferior caíram nas bordas certas? Confira com uma peça de fita em uma borda só.",
            "A largura do item segue o sentido do veio da chapa? Confira se as peças com veio não ficaram liberadas para girar (\"Rotacionar\").",
            "Os códigos das chapas e das fitas são os do cadastro do Cut Pro? Na planilha do catálogo, escreva o sistema como \"Promob Cut Pro\"; se lá estiver diferente, duplique este perfil, escolha o sistema da lista e salve.",
            "Os acentos das descrições saíram certos?",
            "O perfil de fábrica escreve uma linha por peça, sem quantidade, e não leva furação nem ferragens: combine à parte o que a lista não levar.",
        ],
    ));
    perfis
}

/// Perfil de uma central que recebe a lista colada ou um arquivo importado (o Cut Pro). Nasce no formato 3, porque traz o que conferir no
/// destino (ver `Perfil::versao_necessaria`). Sem máquina, sem ficha e sem marca de teste.
fn perfil_de_central(
    nome: &str,
    sistema: Option<&str>,
    medidas: ConfigMedidas,
    lista: ConfigLista,
    conferir: &[&str],
) -> Perfil {
    Perfil {
        versao_formato: 3,
        identificacao: Identificacao {
            nome: nome.to_owned(),
            tipo: TipoPerfil::Fornecedor,
            saidas: saidas(true, true, false, false, true),
            sistema_codigo_externo: sistema.map(str::to_owned),
        },
        medidas,
        lista,
        usinagem: usinagem_de_fabrica(),
        etiquetas: ConfigEtiquetas::default(),
        plano: ConfigPlano::default(),
        maquina: None,
        ficha_da_maquina: None,
        conferir_no_destino: conferir.iter().map(|p| (*p).to_owned()).collect(),
        situacao_do_teste: None,
    }
}

/// Medidas das centrais de lista colada ou importada: a peça vai com a fita (medida final), que a central confere.
fn medidas_da_central(casas_decimais: u8, separador_decimal: SeparadorDecimal) -> ConfigMedidas {
    ConfigMedidas {
        medida_enviada: MedidaEnviada::Final,
        casas_decimais,
        separador_decimal,
        ..medidas_de_fabrica()
    }
}

/// Uma coluna por par (campo, título), sem texto fixo.
fn colunas_de(pares: &[(CampoColuna, &str)]) -> Vec<Coluna> {
    pares
        .iter()
        .map(|(campo, titulo)| Coluna {
            campo: *campo,
            titulo: (*titulo).to_owned(),
            texto: None,
        })
        .collect()
}

/// Lista da Cortecloud: 11 colunas, sem linha de títulos (a central cola a lista como está), tabulação e
/// `Girar` vazio quando a peça não pode girar (a ajuda diz que S ou 1 libera o giro; vazio é o lado seguro).
fn lista_da_cortecloud() -> ConfigLista {
    ConfigLista {
        colunas: colunas_de(&[
            (CampoColuna::Quantidade, "Quantidade"),
            (CampoColuna::Comprimento, "Comprimento"),
            (CampoColuna::Largura, "Largura"),
            (CampoColuna::Nome, "Função"),
            (CampoColuna::BordaYmin, "Fita C1"),
            (CampoColuna::BordaYmax, "Fita C2"),
            (CampoColuna::BordaXmin, "Fita L1"),
            (CampoColuna::BordaXmax, "Fita L2"),
            (CampoColuna::Material, "Material"),
            // "Complemento" é o número da peça da etiqueta: liga a peça devolvida à etiqueta.
            (CampoColuna::Numero, "Complemento"),
            (CampoColuna::PodeGirar, "Girar"),
        ]),
        separador: SeparadorColunas::Tabulacao,
        codificacao: Codificacao::Utf8,
        agrupar_iguais: true,
        numero_do_grupo: NumeroDoGrupo::Todos,
        fita_como: FitaComo::Nome,
        incluir_ferragens: false,
        textos: TextosDaLista {
            nao_pode_girar: String::new(),
            ..TextosDaLista::default()
        },
        cabecalho: false,
        primeiro_lado: PrimeiroLado::SentidoDoVeio,
    }
}

/// Lista do Cut Pro: 8 colunas com títulos, `;` de separador, uma linha por peça (sem quantidade) e o
/// código da chapa e da fita no lugar do nome. A "largura" do Cut Pro é a horizontal: o nosso comprimento.
fn lista_do_cut_pro() -> ConfigLista {
    ConfigLista {
        colunas: colunas_de(&[
            (CampoColuna::Nome, "Descrição Item"),
            (CampoColuna::Comprimento, "Largura Item"),
            (CampoColuna::Largura, "Profundidade Item"),
            (CampoColuna::Material, "Código Chapa"),
            // L1 é a borda da esquerda; C2, a de cima; L2, a da direita; C1, a de baixo.
            (CampoColuna::BordaXmin, "Fita Lateral Esquerda"),
            (CampoColuna::BordaYmax, "Fita Superior"),
            (CampoColuna::BordaXmax, "Fita Lateral Direita"),
            (CampoColuna::BordaYmin, "Fita Inferior"),
        ]),
        separador: SeparadorColunas::PontoEVirgula,
        codificacao: Codificacao::Utf8,
        agrupar_iguais: false,
        numero_do_grupo: NumeroDoGrupo::Todos,
        fita_como: FitaComo::Codigo,
        incluir_ferragens: false,
        textos: TextosDaLista::default(),
        cabecalho: true,
        primeiro_lado: PrimeiroLado::SentidoDoVeio,
    }
}

/// Nome do perfil de fábrica de onde parte o de uma máquina importada.
pub(crate) const NOME_DO_FORNECEDOR_PADRAO: &str = "Fornecedor padrão (OpenCutList + DXF genérico)";
/// Nome do perfil de fábrica com a máquina inventada.
pub const NOME_DO_EXEMPLO_DE_CNC: &str = "CNC de exemplo (só para ver)";
/// Nome do perfil de fábrica da Cortecloud. É dado do perfil: nenhuma decisão do programa olha para ele.
pub const NOME_DA_CORTECLOUD: &str = "Cortecloud";
/// Nome do perfil de fábrica do Cut Pro. É dado do perfil: nenhuma decisão do programa olha para ele.
pub const NOME_DO_CUT_PRO: &str = "Promob Cut Pro com código";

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
    fn todo_dado_de_coluna_tem_nome_e_explicacao() {
        let distintos: std::collections::HashSet<CampoColuna> =
            CampoColuna::TODOS.into_iter().collect();
        assert_eq!(distintos.len(), 28);
        let rotulos: std::collections::HashSet<&str> =
            CampoColuna::TODOS.iter().map(|c| c.rotulo()).collect();
        assert_eq!(rotulos.len(), 28);
        for c in CampoColuna::TODOS {
            assert!(!c.rotulo().is_empty(), "{c:?} sem rótulo");
            assert!(!c.explicacao().is_empty(), "{c:?} sem explicação");
        }
        for coluna in colunas_do_orcamento() {
            assert!(distintos.contains(&coluna.campo), "{:?}", coluna.campo);
        }
    }

    #[test]
    fn perfis_de_fabrica_sao_validos() {
        let perfis = perfis_de_fabrica();
        assert_eq!(perfis.len(), 6);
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
            altura: Some(Medida::de_mm(9.5).unwrap()),
        };
        assert_eq!(
            renderizar_camada(
                "V_{ferramenta}_{face}_{passante}_{largura}_{diametro}_{profundidade}_{altura}",
                &v
            ),
            "V_T3_VERSO_CEGO_4_125_35_13_9_5"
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
            assert!(
                validar_modelo_de_camada(ruim, VersaoDxf::R2000).is_err(),
                "{ruim:?}"
            );
        }
        for bom in [
            "FURO_D{diametro}",
            "V_DrillSF_{profundidade}",
            "{face}{passante}",
            "X",
        ] {
            assert!(
                validar_modelo_de_camada(bom, VersaoDxf::R2000).is_ok(),
                "{bom:?}"
            );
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
        // Sem colunas não há coluna de quantidade: o agrupamento (ligado no padrão) acusaria também.
        p.lista.agrupar_iguais = false;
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

    #[test]
    fn arredondamento_perto_do_limite_nao_estoura() {
        // i32::MAX em µm com 0 casas: base + passo passaria de i32::MAX (satura).
        for casas in [0, 1, 2, 3] {
            for um in [
                i32::MAX,
                i32::MAX - 1,
                i32::MIN,
                i32::MIN + 1,
                2_147_483_600,
            ] {
                let r = arredondar_para_casas(Medida::de_um(um), casas);
                // Não entra em pânico e continua do lado certo.
                assert_eq!(r.um().signum(), um.signum(), "{um} com {casas} casas");
            }
        }
        assert_eq!(
            arredondar_para_casas(Medida::de_um(i32::MAX), 0),
            Medida::de_um(i32::MAX)
        );
        assert_eq!(
            arredondar_para_casas(Medida::de_um(i32::MAX), 1),
            Medida::de_um(2_147_483_600)
        );
        assert_eq!(
            arredondar_para_casas(Medida::de_um(i32::MIN), 0),
            Medida::de_um(i32::MIN)
        );
        // A conta normal continua igual.
        assert_eq!(
            arredondar_para_casas(Medida::de_um(2_147_483_000), 0),
            Medida::de_um(2_147_483_000)
        );
    }

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).unwrap()
    }

    #[test]
    fn camada_r12_so_aceita_maiusculas_sem_espaco_ou_acento() {
        let r12 = VersaoDxf::R12;
        for ruim in [
            "Furo {diametro}",
            "FURO {diametro}",
            "FURAÇÃO",
            "furo_{diametro}",
            "FURO.{diametro}",
            "FURO/{diametro}",
        ] {
            assert!(validar_modelo_de_camada(ruim, r12).is_err(), "{ruim:?}");
        }
        for bom in [
            "FURO_D{diametro}_P{profundidade}",
            "FURO-{diametro}$",
            "{face}_{passante}",
        ] {
            assert!(validar_modelo_de_camada(bom, r12).is_ok(), "{bom:?}");
        }
        // As mesmas regras "atuais" continuam valendo no R2000.
        for bom in ["Furo {diametro}", "FURAÇÃO", "furo_{diametro}"] {
            assert!(
                validar_modelo_de_camada(bom, VersaoDxf::R2000).is_ok(),
                "{bom:?}"
            );
        }
        let e = validar_modelo_de_camada("furo", r12).unwrap_err();
        assert!(e.contains("maiúsculas"), "{e}");
    }

    #[test]
    fn camada_r12_confere_o_comprimento_no_pior_caso() {
        let r12 = VersaoDxf::R12;
        // 31 caracteres fixos cabem; 32 não.
        let trinta_e_um = "A".repeat(31);
        assert!(validar_modelo_de_camada(&trinta_e_um, r12).is_ok());
        assert!(validar_modelo_de_camada(&format!("{trinta_e_um}B"), r12).is_err());
        // Fixos curtos, mas as variáveis (7 + 7 caracteres no pior caso) estouram.
        let longo = "FURO_BORDA_DIAMETRO_{diametro}_PROF_{profundidade}";
        let e = validar_modelo_de_camada(longo, r12).unwrap_err();
        assert!(e.contains("pior caso"), "{e}");
        assert!(validar_modelo_de_camada(longo, VersaoDxf::R2000).is_ok());
        // Nome já escrito: o limite é de 31 caracteres.
        assert!(validar_nome_de_camada(&"X".repeat(31), r12).is_ok());
        assert!(validar_nome_de_camada(&"X".repeat(32), r12).is_err());
        assert!(validar_nome_de_camada("", r12).is_err());
        assert!(validar_nome_de_camada("", VersaoDxf::R2000).is_err());
    }

    #[test]
    fn valores_renderizados_das_variaveis_valem_em_r12() {
        // Ponto decimal vira `_`, o sinal `-` vale em R12: 8, 8.5, 12.05 e -0.5.
        for (um, texto) in [
            (8_000, "8"),
            (8_500, "8_5"),
            (12_050, "12_05"),
            (999_999, "999_999"),
            (-500, "-0_5"),
        ] {
            let valor = medida_em_camada(Medida::de_um(um));
            assert_eq!(valor, texto);
            assert!(
                validar_nome_de_camada(&valor, VersaoDxf::R12).is_ok(),
                "{valor}"
            );
        }
        // Todas as faces, passante/cego e medidas, nos modelos de fábrica, em R12.
        let p = perfis_de_fabrica().remove(2);
        assert_eq!(p.usinagem.versao_dxf, VersaoDxf::R12);
        let c = &p.usinagem.camadas;
        let v = Variaveis {
            diametro: Some(mm(35.0)),
            profundidade: Some(mm(12.5)),
            largura: Some(mm(999.999)),
            face: Some(Face::Principal),
            passante: Some(true),
            ferramenta: Some("T12".to_owned()),
            altura: Some(mm(999.999)),
        };
        for modelo in [
            &c.furo_face,
            &c.furo_escareado,
            &c.furo_borda,
            &c.rasgo,
            &c.rebaixo,
            &c.recorte,
            &c.contorno,
            "{face}_{passante}_{largura}_{ferramenta}",
        ] {
            let nome = renderizar_camada_para(modelo, &v, VersaoDxf::R12).unwrap();
            assert!(nome.chars().count() <= 31, "{nome}");
        }
        for face in [
            Face::Principal,
            Face::Verso,
            Face::C1,
            Face::C2,
            Face::L1,
            Face::L2,
        ] {
            let v = Variaveis {
                face: Some(face),
                ..Variaveis::default()
            };
            assert!(renderizar_camada_para("{face}", &v, VersaoDxf::R12).is_ok());
        }
        // Valor que estraga o nome volta como erro (ferramenta em minúscula, variável ausente).
        let v = Variaveis {
            ferramenta: Some("t12".to_owned()),
            ..Variaveis::default()
        };
        assert!(renderizar_camada_para("{ferramenta}", &v, VersaoDxf::R12).is_err());
        assert!(renderizar_camada_para("{ferramenta}", &v, VersaoDxf::R2000).is_ok());
        assert!(renderizar_camada_para("{face}", &v, VersaoDxf::R2000).is_err());
    }

    #[test]
    fn perfil_com_camada_invalida_para_a_versao_e_recusado() {
        let mut p = base();
        assert_eq!(p.usinagem.versao_dxf, VersaoDxf::R12);
        p.usinagem.camadas.furo_face = "Furo {diametro}".to_owned();
        p.usinagem.camadas.contorno = "FURAÇÃO".to_owned();
        assert_eq!(
            campos(&p.validar()),
            ["usinagem.camadas.furo_face", "usinagem.camadas.contorno"]
        );
        p.usinagem.versao_dxf = VersaoDxf::R2000;
        // O escritor só grava R12: com o DXF ligado, R2000 é recusado com mensagem clara.
        let erros = p.validar();
        assert_eq!(campos(&erros), ["usinagem.versao_dxf"]);
        assert!(erros[0].mensagem.contains("R2000 ainda não suportado"));
        p.identificacao.saidas.dxf = false;
        assert!(p.validar().is_empty());
    }

    #[test]
    fn campos_novos_ausentes_no_json_usam_o_padrao() {
        let p = base();
        let mut json: serde_json::Value = serde_json::from_str(&p.para_json()).unwrap();
        json["medidas"].as_object_mut().unwrap().remove("sobra_em");
        json["medidas"]
            .as_object_mut()
            .unwrap()
            .remove("sobra_sai_em");
        let lista = json["lista"].as_object_mut().unwrap();
        lista.remove("incluir_ferragens");
        lista.remove("textos");
        let usinagem = json["usinagem"].as_object_mut().unwrap();
        usinagem.remove("momento");
        usinagem.remove("virar_em_torno_de");
        usinagem.remove("arquivo_por");
        usinagem.remove("contorno_no_verso");
        usinagem["camadas"]
            .as_object_mut()
            .unwrap()
            .remove("furo_escareado");
        let lido: Perfil = serde_json::from_value(json).unwrap();
        assert_eq!(lido, p);
        assert!(lido.lista.incluir_ferragens);
        assert_eq!(lido.medidas.sobra_em, SobraEm::Sempre);
        assert_eq!(lido.lista.textos, TextosDaLista::default());
        assert_eq!(lido.usinagem.momento, MomentoDaUsinagem::AntesDaFita);
        assert_eq!(lido.usinagem.virar_em_torno_de, LadoDaPeca::Largura);
        assert_eq!(lido.medidas.sobra_sai_em, SobraSaiEm::BordasL2C2);
        assert_eq!(lido.usinagem.arquivo_por, ArquivoPor::Peca);
        assert!(lido.usinagem.contorno_no_verso);
        assert_eq!(
            lido.usinagem.camadas.furo_escareado,
            "ESCAREADO_D{diametro}_P{profundidade}"
        );
    }

    #[test]
    fn simbolo_de_fita_vazio_so_e_erro_quando_usado() {
        let mut p = base();
        p.lista.textos.simbolo_fita = String::new();
        assert!(p.validar().is_empty());
        p.lista.fita_como = FitaComo::Simbolo;
        assert_eq!(campos(&p.validar()), ["lista.textos.simbolo_fita"]);
    }

    /// Perfil de fábrica com o cadastro de máquina (fresa de contorno de 6 mm, broca de 8 mm).
    fn com_maquina() -> Perfil {
        let mut p = base();
        p.maquina = Some(crate::testes_comuns::cadastro_de_maquina());
        p
    }

    fn com_nesting(diametro: Option<Medida>, folga: Medida) -> Perfil {
        let mut p = base();
        p.plano.nesting = Some(ConfigNesting {
            diametro_da_fresa: diametro,
            folga,
        });
        p
    }

    #[test]
    fn nesting_e_chapas_ausentes_nao_sao_escritos_no_json() {
        let json: serde_json::Value = serde_json::from_str(&base().para_json()).unwrap();
        assert!(json["plano"].get("nesting").is_none());
        assert!(json["identificacao"]["saidas"].get("chapas").is_none());
    }

    #[test]
    fn nesting_e_chapas_vao_e_voltam_no_json() {
        let mut p = com_nesting(Some(mm(6.0)), mm(0.5));
        p.identificacao.saidas.chapas = true;
        let lido: Perfil = serde_json::from_str(&p.para_json()).unwrap();
        assert_eq!(lido, p);
        let json: serde_json::Value = serde_json::from_str(&p.para_json()).unwrap();
        assert_eq!(json["plano"]["nesting"]["folga"], serde_json::json!(0.5));
        // Sem diâmetro informado, a chave não é escrita.
        let sem: Perfil = com_nesting(None, Medida::ZERO);
        let json: serde_json::Value = serde_json::from_str(&sem.para_json()).unwrap();
        assert!(json["plano"]["nesting"].get("diametro_da_fresa").is_none());
    }

    #[test]
    fn nesting_recusa_chave_desconhecida_e_folga_ausente_vale_zero() {
        let mut json = serde_json::to_value(ConfigNesting {
            diametro_da_fresa: None,
            folga: Medida::ZERO,
        })
        .unwrap();
        json.as_object_mut()
            .unwrap()
            .insert("uso".to_owned(), serde_json::json!(1));
        assert!(serde_json::from_value::<ConfigNesting>(json).is_err());
        let vazio: ConfigNesting = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(vazio.folga, Medida::ZERO);
        assert_eq!(vazio.diametro_da_fresa, None);
    }

    #[test]
    fn fresa_do_nesting_vem_do_plano_ou_do_cadastro() {
        assert_eq!(base().fresa_do_nesting(), None);
        assert_eq!(
            com_nesting(Some(mm(10.0)), Medida::ZERO).fresa_do_nesting(),
            Some(mm(10.0))
        );
        assert_eq!(com_nesting(None, Medida::ZERO).fresa_do_nesting(), None);
        let mut p = com_nesting(None, Medida::ZERO);
        p.maquina = Some(crate::testes_comuns::cadastro_de_maquina());
        assert_eq!(p.fresa_do_nesting(), Some(mm(6.0)));
    }

    #[test]
    fn nesting_valido_com_cadastro_e_sem_nesting_nada_muda() {
        assert!(com_maquina().validar().is_empty());
        assert!(com_nesting(Some(mm(6.0)), mm(0.5)).validar().is_empty());
        let mut p = com_nesting(Some(Medida::de_um(50_000)), Medida::de_um(50_000));
        assert!(p.validar().is_empty());
        p.plano.nesting = None;
        assert!(p.validar().is_empty());
    }

    #[test]
    fn nesting_diametro_de_zero_a_50_mm() {
        let p = com_nesting(Some(Medida::ZERO), Medida::ZERO);
        assert_eq!(campos(&p.validar()), ["plano.nesting.diametro_da_fresa"]);
        let p = com_nesting(Some(Medida::de_um(50_001)), Medida::ZERO);
        assert_eq!(campos(&p.validar()), ["plano.nesting.diametro_da_fresa"]);
        let p = com_nesting(Some(Medida::de_um(-1)), Medida::ZERO);
        assert_eq!(campos(&p.validar()), ["plano.nesting.diametro_da_fresa"]);
    }

    #[test]
    fn nesting_folga_de_zero_a_50_mm() {
        let p = com_nesting(Some(mm(6.0)), Medida::ZERO);
        assert!(p.validar().is_empty());
        let p = com_nesting(Some(mm(6.0)), Medida::de_um(50_001));
        assert_eq!(campos(&p.validar()), ["plano.nesting.folga"]);
        let p = com_nesting(Some(mm(6.0)), Medida::de_um(-1));
        assert_eq!(campos(&p.validar()), ["plano.nesting.folga"]);
    }

    #[test]
    fn nesting_sem_diametro_e_sem_fresa_de_contorno_e_erro() {
        let p = com_nesting(None, Medida::ZERO);
        assert_eq!(campos(&p.validar()), ["plano.nesting.diametro_da_fresa"]);
    }

    #[test]
    fn nesting_com_fresa_menor_que_a_de_contorno_do_cadastro_e_erro() {
        let mut p = com_nesting(Some(mm(5.0)), Medida::ZERO);
        p.maquina = Some(crate::testes_comuns::cadastro_de_maquina());
        assert_eq!(campos(&p.validar()), ["plano.nesting.diametro_da_fresa"]);
        p.plano.nesting = Some(ConfigNesting {
            diametro_da_fresa: Some(mm(6.0)),
            folga: Medida::ZERO,
        });
        assert!(p.validar().is_empty());
    }

    #[test]
    fn nesting_com_usinagem_depois_da_fita_e_erro() {
        let mut p = com_nesting(Some(mm(6.0)), Medida::ZERO);
        p.usinagem.momento = MomentoDaUsinagem::DepoisDaFita;
        assert_eq!(campos(&p.validar()), ["usinagem.momento"]);
    }

    #[test]
    fn chapas_sem_nesting_e_erro() {
        let mut p = base();
        p.identificacao.saidas.chapas = true;
        assert_eq!(campos(&p.validar()), ["identificacao.saidas.chapas"]);
    }

    #[test]
    fn chapas_com_face_principal_fora_das_usinadas_e_erro() {
        let mut p = com_nesting(Some(mm(6.0)), Medida::ZERO);
        p.identificacao.saidas.chapas = true;
        assert!(p.validar().is_empty());
        p.usinagem.faces_usinadas = vec![Face::Verso];
        assert_eq!(campos(&p.validar()), ["usinagem.faces_usinadas"]);
    }

    #[test]
    fn r2000_com_so_as_chapas_ligadas_tambem_e_recusado() {
        // A trava do R2000 vale para o DXF por chapa, não só para o DXF por peça: sem ela o
        // perfil passaria na validação e as chapas só falhariam depois de gravar a pasta.
        let mut p = com_nesting(Some(mm(6.0)), Medida::ZERO);
        p.identificacao.saidas.dxf = false;
        p.identificacao.saidas.chapas = true;
        p.usinagem.versao_dxf = VersaoDxf::R2000;
        let erros = p.validar();
        assert_eq!(campos(&erros), ["usinagem.versao_dxf"]);
        assert!(erros[0].mensagem.contains("R2000 ainda não suportado"));
        // Sem nenhuma saída de usinagem ligada, o R2000 não é usado: nada a recusar.
        p.identificacao.saidas.chapas = false;
        assert!(p.validar().is_empty());
    }

    #[test]
    fn chapas_com_rasgo_de_serra_e_erro_no_rasgo() {
        // O disco da serra é redondo: para chegar ao fundo na ponta do rasgo ele passa da ponta,
        // e na chapa arranjada marcaria a peça vizinha. Com a fresa não há o que temer.
        let mut p = com_nesting(Some(mm(6.0)), Medida::ZERO);
        p.identificacao.saidas.chapas = true;
        p.usinagem.rasgo = FerramentaRasgo::Serra;
        let erros = p.validar();
        assert_eq!(campos(&erros), ["usinagem.rasgo"]);
        assert!(erros[0].mensagem.contains("fresa"), "{}", erros[0].mensagem);
        assert!(
            erros[0].mensagem.contains("DXF por chapa"),
            "{}",
            erros[0].mensagem
        );
        p.usinagem.rasgo = FerramentaRasgo::Fresa;
        assert!(p.validar().is_empty());
        // Sem as chapas, a serra no rasgo continua como era (o DXF por peça não muda).
        p.identificacao.saidas.chapas = false;
        p.usinagem.rasgo = FerramentaRasgo::Serra;
        assert!(p.validar().is_empty());
    }

    /// O perfil que a exportação de G-code aceita, com o cadastro de teste completo.
    fn com_gcode() -> Perfil {
        let mut p = com_maquina();
        p.ajustar_para_cnc();
        p.maquina = Some(crate::maquina::ConfigMaquina::exemplo());
        p
    }

    #[test]
    fn gcode_ligado_pede_maquina_corte_dialeto_nesting_fresa_e_face_principal() {
        const SAIDA: &str = "identificacao.saidas.gcode";
        /// O que se tira do perfil, o campo do erro e um trecho da mensagem.
        type Caso = (fn(&mut Perfil), &'static str, &'static str);
        let com = |mudar: fn(&mut Perfil)| {
            let mut p = com_gcode();
            mudar(&mut p);
            p
        };
        assert_eq!(com_gcode().validar(), vec![]);
        let casos: [Caso; 5] = [
            (
                |p| p.maquina.as_mut().unwrap().corte = None,
                SAIDA,
                "maquina.corte",
            ),
            (
                |p| p.maquina.as_mut().unwrap().gcode = None,
                SAIDA,
                "maquina.gcode",
            ),
            (|p| p.plano.nesting = None, SAIDA, "plano.nesting"),
            (
                |p| p.usinagem.rasgo = FerramentaRasgo::Serra,
                "usinagem.rasgo",
                "fresa",
            ),
            (
                |p| p.usinagem.faces_usinadas = vec![Face::Verso],
                "usinagem.faces_usinadas",
                "face principal",
            ),
        ];
        for (mudar, campo, trecho) in casos {
            let mut p = com(mudar);
            let erros = p.validar();
            assert_eq!(campos(&erros), [campo], "{erros:?}");
            assert!(erros[0].mensagem.contains(trecho), "{erros:?}");
            // Com o G-code desligado, nada disso é pedido.
            p.identificacao.saidas.gcode = false;
            assert_eq!(p.validar(), vec![]);
        }
        // Sem máquina nenhuma, falta também o diâmetro da fresa do arranjo.
        let p = com(|p| p.maquina = None);
        assert_eq!(
            campos(&p.validar()),
            ["plano.nesting.diametro_da_fresa", SAIDA]
        );
        // Com as duas saídas por chapa, o mesmo problema não aparece duas vezes.
        let p = com(|p| {
            p.identificacao.saidas.chapas = true;
            p.usinagem.rasgo = FerramentaRasgo::Serra;
        });
        assert_eq!(campos(&p.validar()), ["usinagem.rasgo"]);
    }

    #[test]
    fn json_dos_tres_perfis_antigos_nao_muda_um_byte() {
        // Tirados do programa antes de existir a saída de G-code: o resumo de toda exportação antiga os cita.
        let esperados = [
            "47f01f2c38410991400979fad46918639c3897ca7c826fb69181a04fd1070c82",
            "98edf1688b3e70a7208591009809ec8575c855b194129e79443f1cd007193a5a",
            "90177d65ef5f6cdd95a35bb2b44050f1b2737ea6685453a326d6aeb3dca0f647",
        ];
        for (p, sha) in perfis_de_fabrica().iter().zip(esperados) {
            assert_eq!(
                crate::resumo::sha256_do_perfil(p),
                sha,
                "{}",
                p.identificacao.nome
            );
        }
    }

    #[test]
    fn json_do_exemplo_de_cnc_nao_muda_um_byte() {
        // Fixado antes do F2: o exemplo de CNC é o último da lista e não pode mudar de forma por causa
        // dos perfis novos (ver `perfis_de_fabrica`).
        let exemplo = &perfis_de_fabrica()[3];
        assert_eq!(
            crate::resumo::sha256_do_perfil(exemplo),
            "aa3d1834191228d5f2f0f761446912277521b7c82b722da31b0a3024770f62ce",
            "{}",
            exemplo.identificacao.nome
        );
    }

    #[test]
    fn gcode_ficha_e_marca_de_exemplo_so_vao_ao_json_quando_existem() {
        for p in perfis_de_fabrica().into_iter().take(3) {
            let json: serde_json::Value = serde_json::from_str(&p.para_json()).unwrap();
            assert!(json["identificacao"]["saidas"].get("gcode").is_none());
            assert!(json.get("ficha_da_maquina").is_none());
        }
        let real = com_maquina();
        assert!(!real.para_json().contains("de_exemplo"));
        let exemplo = perfis_de_fabrica().remove(3);
        assert_eq!(exemplo.identificacao.nome, NOME_DO_EXEMPLO_DE_CNC);
        assert!(exemplo.identificacao.saidas.gcode);
        let json = exemplo.para_json();
        assert!(json.contains("\"de_exemplo\": true"), "{json}");
        assert_eq!(serde_json::from_str::<Perfil>(&json).unwrap(), exemplo);
        // Nenhum exemplo de saída inventado.
        assert_eq!(
            exemplo.ficha_da_maquina.and_then(|f| f.exemplo_de_saida),
            None
        );
    }
}
